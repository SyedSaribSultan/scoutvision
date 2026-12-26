// The one player of the app: AetherEngine, its view under the web page, and what the shell knows about both.
import AetherEngine
import AppKit
import Combine
import MediaPlayer
import WebKit

@MainActor
final class EngineHost {
    typealias Callback = @convention(c) (UnsafePointer<CChar>) -> Void
    static let shared = EngineHost()

    private(set) var engine: AetherEngine!
    private var view: AetherPlayerView?
    private var send: Callback?
    private var subscriptions: Set<AnyCancellable> = []

    /// Everything reported so far. An event goes out when a value here changes.
    private var now = Snapshot()
    private var film: EngineOpen?
    /// Set when the picture is over although the file is not. The engine would wait for more of it.
    private var isOver = false
    /// What the sleep timer leaves of the volume.
    private var fade = 1.0
    private var facts: FileFacts?
    /// Subtitle files, in the order the engine knows them: those beside the film, then those added while watching.
    /// The engine numbers them itself, so ids are translated on their way in and out.
    private var files: [ExternalSubtitle] = []
    private static let firstAddedID = 20000

    /// Counts openings, so a slow one cannot speak for the film that replaced it.
    private var opening = 0
    /// Counts seeks, so only the newest is corrected.
    private var seeks = 0
    /// False from an opening until the engine takes the film. What it says before that is about the last one.
    private var isCurrent = false
    /// Commands given while the film loads. They wait, because the engine has nothing to apply them to yet.
    private var waiting: [Command]?

    private var nextPosition = Date.distantPast
    /// The engine's clock starts near 0 when it loads or rebuilds a film, wherever the film is. False until
    /// it has caught up with the last known position.
    private var clockRuns = false
    /// Another audio track or audio delay makes the engine load the film anew. What it says of tracks and
    /// sound on the way is unfinished, so it is read again at the end.
    private var isRebuilding: Bool { now.state == .loading && now.firstFrame }
    private var cues: [SubtitleSlot: CueFeed] = [.main: CueFeed(), .second: CueFeed()]
    private var cueStep = -1.0
    private var origin = FilmOrigin()
    /// The picture has more to say after the engine rebuilt it.
    private let pictureChanged = PassthroughSubject<Void, Never>()
    /// Held while a film runs, so the display stays on. AVPlayer does not promise that for every window.
    private var awake: NSObjectProtocol?

    /// Automated checks run silent: SV_MUTE=1 keeps the sound off whatever is asked.
    private let isSilenced = ProcessInfo.processInfo.environment["SV_MUTE"].map { !$0.isEmpty && $0 != "0" } ?? false

    // MARK: - Window

    /// Puts the video view under the web view and makes the web view see-through.
    /// The window itself stays solid black, so the desktop never shows.
    func attach(window: NSWindow, onEvent: @escaping Callback) -> String? {
        send = onEvent
        guard view == nil else { return nil }
        guard let content = window.contentView, let web = Self.webView(in: content) else { return "no web view in the window" }
        guard let parent = web.superview else { return "the web view has no parent to hold the video" }
        if ProcessInfo.processInfo.environment["SV_LOG"] != nil {
            EngineLog.handler = { line in FileHandle.standardError.write(Data((line + "\n").utf8)) }
        }
        do { engine = try AetherEngine() } catch { return "the engine did not start: \(error)" }
        let video = AetherPlayerView(frame: web.frame)
        video.autoresizingMask = [.width, .height]
        parent.addSubview(video, positioned: .below, relativeTo: web)
        web.setValue(false, forKey: "drawsBackground")
        window.backgroundColor = .black
        engine.bind(view: video)
        view = video
        useMediaKeys()
        reachForDelay()
        subscribe()
        return nil
    }

    private static func webView(in view: NSView) -> WKWebView? {
        if let web = view as? WKWebView { return web }
        for child in view.subviews { if let web = webView(in: child) { return web } }
        return nil
    }

    /// The engine fills the system's Now Playing panel and hears the media keys. The keys then do what the
    /// same command from the interface does, so a play after the end starts the film again.
    private func useMediaKeys() {
        engine.ownsVideoNowPlayingSession = true
        engine.ownsVideoNowPlayingCommands = true
        engine.ownsSoftwareNowPlaying = true
        engine.ownsAudioNowPlaying = true
        engine.nowPlayingCommandInterceptor = { [weak self] key in
            guard let self, film != nil else { return false }
            switch key {
            case .play: perform(.play)
            case .pause: perform(.pause)
            case .togglePlayPause: perform(.toggle)
            case .skip(let seconds): perform(.seek(position: snapshot().position + seconds, exact: true))
            case .changePosition(let position): perform(.seek(position: position, exact: true))
            // Answered by the handlers of offerMediaKeys.
            case .nextTrack, .previousTrack: return false
            }
            return true
        }
    }

    /// A key without a film to go to is off. With both off, the system's panel shows its 10 second buttons instead.
    private func offerMediaKeys(previous: Bool, next: Bool) {
        let press = { [weak self] (key: MediaKey) in { @MainActor () -> Void in self?.emit(MediaKeyEvent(key: key)) } }
        engine.setNowPlayingTrackCommands(next: next ? press(.next) : nil, previous: previous ? press(.previous) : nil)
    }

    // MARK: - Opening

    func open(_ request: EngineOpen) {
        guard engine != nil else { return }
        files = request.externalSubtitles
        now.audioDelay = 0
        now.subtitleDelay = 0
        now.volume = min(max(request.volume, 0), 1)
        now.muted = request.muted
        now.speed = 1
        fade = 1
        load(request)
        emit(VolumeEvent(volume: now.volume, muted: now.muted))
        emit(SpeedEvent(speed: now.speed))
        emit(DelaysEvent(audio: 0, subtitles: 0))
    }

    private func load(_ request: EngineOpen) {
        opening += 1
        isCurrent = false
        isOver = false
        film = request
        facts = FileFacts.known(path: request.path)
        waiting = []
        now = Snapshot(
            state: now.state, position: request.startPosition, volume: now.volume, muted: now.muted, speed: now.speed,
            audioDelay: now.audioDelay, subtitleDelay: now.subtitleDelay)
        origin = FilmOrigin()
        cues.values.forEach { $0.reset() }
        reachForDelay()
        offerMediaKeys(previous: false, next: false)
        var card = [MPMediaItemPropertyTitle: request.title]
        card[MPMediaItemPropertyArtist] = request.subtitle
        engine.setNowPlayingInfo(card)
        setState(.loading)
        applyVolume()

        let turn = opening
        Task {
            // The shell has always probed the film by now. This covers a caller that did not.
            if facts == nil {
                let read = await Self.readInBackground(request.path)
                guard turn == opening else { return }
                switch read {
                case .success(let read): facts = read
                case .failure where !FilmPlace.isThere(request.path):
                    return fail(.init(kind: .notFound, message: "The file is no longer there."))
                case .failure: break  // The engine gives its own reason below.
                }
            }
            isCurrent = true
            do {
                try await engine.load(
                    url: FilmPlace.url(request.path),
                    startPosition: request.startPosition > 0 ? request.startPosition : nil,
                    options: options(for: request), audioSourceStreamIndex: request.audioId.map(Int32.init))
            } catch is CancellationError {
                return  // Another film or a stop took over. Not a failure.
            } catch {
                guard turn == opening else { return }
                // The engine published the reason with its kind before it threw. Without one, the text is all there is.
                if let info = engine.errorInfo { fail(info) } else {
                    fail(.init(kind: .cannotOpen, message: error.localizedDescription))
                }
                return
            }
            guard turn == opening else { return }
            engine.setRate(Float(now.speed))
            refreshAll()
            let commands = waiting ?? []
            waiting = nil
            commands.forEach(perform)
        }
    }

    private nonisolated static func readInBackground(_ path: String) async -> Result<FileFacts, Error> {
        await withCheckedContinuation { reply in
            DispatchQueue.global(qos: .userInitiated).async { reply.resume(returning: Result { try FileFacts.read(path: path) }) }
        }
    }

    private func options(for request: EngineOpen) -> LoadOptions {
        var options = LoadOptions()
        // TrueHD and DTS-HD MA reach the output as lossless 7.1. Dolby Digital Plus Atmos is never touched.
        options.audioBridgeMode = .lossless
        if request.heights { options.objectAudioRendering = .render(.l714) }
        options.audioDelaySeconds = now.audioDelay
        options.audioShaping = Self.shaping(request.clearVoices, night: request.nightSound)
        options.externalSubtitles = files.map(Self.external)
        options.initialSubtitleTrackID = request.subtitleId.flatMap(engineID)
        options.skipsContainerAttachments = true
        // Reads the film a second time for thumbnails nobody shows.
        options.generatesBackgroundScrubPreviews = false
        // Films are local. By default the engine may keep a quarter of the free disk as cache.
        options.sessionCacheByteBudget = 0
        options.vodStartsPromptly = true
        return options
    }

    /// Voices in the centre channel rise by a clearly heard step or two. Night sound is the engine's own setting for it.
    private static func shaping(_ voices: ClearVoices, night: Bool) -> AudioShaping {
        let lift = switch voices { case .off: 0.0; case .some: 5.0; case .more: 9.0 }
        return AudioShaping(dialogueGainDB: lift, compressor: night ? .night : nil)
    }

    private static func external(_ file: ExternalSubtitle) -> ExternalSubtitleTrack {
        let url = URL(fileURLWithPath: file.path)
        return ExternalSubtitleTrack(
            url: url, name: url.lastPathComponent, language: file.language, isForced: file.isForced,
            isHearingImpaired: file.isHearingImpaired)
    }

    /// Nil for a track that is not there, such as a deleted file the shell still remembers.
    private func engineID(_ id: Int) -> Int? {
        if let place = files.firstIndex(where: { $0.id == id }) { return AetherEngine.externalSubtitleTrackIDBase + place }
        return facts?.probe.subtitles.contains { $0.id == id } == true ? id : nil
    }

    private func contractID(_ id: Int) -> Int {
        let place = id - AetherEngine.externalSubtitleTrackIDBase
        return files.indices.contains(place) ? files[place].id : id
    }

    /// Plays the same film again. The engine is finished with a film once it has ended.
    private func reopen(at position: Double) {
        guard var request = film else { return }
        request.startPosition = position
        request.audioId = now.audioId
        request.subtitleId = now.subtitleId
        let second = now.secondSubtitleId
        load(request)
        if let second { waiting = [.subtitleTrack(.second, id: second)] }
    }

    // MARK: - Commands

    func perform(_ command: Command) {
        guard engine != nil else { return }
        if waiting != nil, command.needsFilm { waiting?.append(command); return }
        switch command {
        case .play: if now.state == .ended { reopen(at: 0) } else { engine.play() }
        case .pause: engine.pause()
        case .toggle: if now.state == .ended { reopen(at: 0) } else { engine.togglePlayPause() }
        case .stop: stop()
        case .seek(let position, let exact): seek(to: position, exact: exact)
        case .speed(let speed):
            guard speed > 0 else { return }
            now.speed = min(speed, Double(engine.maxSupportedRate))
            engine.setRate(Float(now.speed))
            emit(SpeedEvent(speed: now.speed))
        case .volume(let volume): now.volume = min(max(volume, 0), 1); applyVolume(); emitVolume()
        case .mute(let muted): now.muted = muted; applyVolume(); emitVolume()
        case .audioTrack(let id): engine.selectAudioTrack(index: id)
        case .subtitleTrack(let slot, let id): select(id, in: slot)
        case .addSubtitle(let path, let language):
            // A file dropped twice is the same track.
            if let known = files.first(where: { $0.path == path }) { return select(known.id, in: .main) }
            let file = ExternalSubtitle(
                id: max(Self.firstAddedID, (files.map(\.id).max() ?? 0) + 1), path: path, language: language)
            files.append(file)
            _ = engine.addExternalSubtitleTrack(Self.external(file))
            select(file.id, in: .main)
        case .audioDelay(let seconds):
            // The engine's own limit. Before it has the film, the value goes in with the opening.
            now.audioDelay = min(max(seconds, -2), 2)
            if isCurrent { engine.setAudioDelay(now.audioDelay) }
            emitDelays()
        case .subtitleDelay(let seconds):
            now.subtitleDelay = seconds
            reachForDelay()
            emitDelays()
            SubtitleSlot.allCases.forEach(refreshCues)
        case .mediaKeys(let previous, let next): offerMediaKeys(previous: previous, next: next)
        case .shapeSound(let voices, let night):
            film?.clearVoices = voices
            film?.nightSound = night
            if isCurrent { engine.setAudioShaping(Self.shaping(voices, night: night)) }
        case .fade(let level): fade = min(max(level, 0), 1); applyVolume()
        }
    }

    private func stop() {
        opening += 1
        film = nil
        waiting = nil
        isCurrent = false
        engine.setNowPlayingInfo([:])
        engine.stop()
        now = Snapshot(state: now.state, volume: now.volume, muted: now.muted)
        cues.values.forEach { $0.reset() }
        setState(.idle)
    }

    private func seek(to position: Double, exact: Bool) {
        let target = max(0, now.duration > 0 ? min(position, now.duration) : position)
        if now.state == .ended { return reopen(at: target) }
        if outlastsPicture, target > now.duration - 1 { return finish() }
        if !clockRuns { now.position = target }
        seeks += 1
        let (turn, film) = (seeks, opening)
        Task {
            await engine.seek(to: target, exact: exact)
            guard turn == seeks, film == opening, now.state != .ended else { return }
            // Without a usable index in the file, the engine can land most of a second away. It then knows
            // where its pieces really begin, so a second try lands closer.
            if exact, abs(engine.clock.currentTime - target) > 0.4 { await engine.seek(to: target, exact: true) }
            // After a landing the clock is right, also near the start, where `tick` would not believe it.
            guard turn == seeks, film == opening, now.state != .ended, abs(engine.clock.currentTime - target) < 2 else { return }
            clockRuns = true
            now.position = engine.clock.currentTime
            emitPosition()
        }
    }

    private var outlastsPicture: Bool { facts?.outlastsPicture == true && now.duration > 0 }

    private func finish() {
        isOver = true
        engine.pause()
        clockRuns = false
        now.position = now.duration
        setState(.ended)
        emit(PositionEvent(position: now.position, buffered: now.position))
    }

    private func select(_ id: Int?, in slot: SubtitleSlot) {
        guard let id else { return slot == .main ? engine.clearSubtitle() : engine.clearSecondarySubtitle() }
        guard let track = engineID(id) else { return }
        if slot == .main { engine.selectSubtitleTrack(index: track) } else { engine.selectSecondarySubtitleTrack(index: track) }
    }

    private func applyVolume() { engine.volume = isSilenced || now.muted ? 0 : Float(now.volume * fade) }

    /// How far around the playhead the engine keeps picture subtitles: as far back as the window of cues, and
    /// no further ahead than it must. A delay needs that much more of one side.
    private func reachForDelay() {
        engine.maximumSubtitleDelaySeconds = 30 + max(0, now.subtitleDelay)
        engine.maximumSubtitleAdvanceSeconds = 15 + max(0, -now.subtitleDelay)
    }

    // MARK: - From the engine

    private func subscribe() {
        // A published value arrives just before it is stored. The hop to the next turn lets every handler
        // read the engine itself, and folds changes made together into one event.
        func on<P: Publisher>(_ publisher: P, _ handle: @escaping @MainActor (EngineHost) -> Void) where P.Failure == Never {
            publisher.receive(on: DispatchQueue.main).sink { [weak self] _ in
                MainActor.assumeIsolated { if let self, self.isCurrent { handle(self) } }
            }.store(in: &subscriptions)
        }
        // Every state in turn, unlike the rest: a rebuilt film is loading for a tenth of a second, and one that
        // was paused must not miss it.
        engine.$playbackPhase.receive(on: DispatchQueue.main).sink { [weak self] phase in
            MainActor.assumeIsolated { if let self, self.isCurrent { self.refreshState(phase) } }
        }.store(in: &subscriptions)
        on(engine.clock.$currentTime) { $0.tick() }
        on(engine.$duration) { $0.refreshDuration() }
        on(Publishers.Merge(engine.$audioTracks.map { _ in }, engine.$subtitleTracks.map { _ in })) { $0.refreshTracks() }
        on(Publishers.Merge3(engine.$activeAudioTrackIndex, engine.$activeSubtitleTrackIndex,
                             engine.$activeSecondarySubtitleTrackIndex)) { $0.refreshTracks() }
        on(engine.$mediaChapters) { $0.refreshChapters() }
        on(engine.$hasFirstFrameReadyForDisplay) { $0.refreshFirstFrame() }
        // Dolby Vision is confirmed a moment after the first frame. Waiting for it avoids a flash of "HDR10".
        on(Publishers.Merge4(engine.$hasFirstFrameReadyForDisplay.map { _ in }, engine.$sourceVideoFormat.map { _ in },
                             engine.$dynamicRangeState.map { _ in }, pictureChanged)
            .debounce(for: .milliseconds(300), scheduler: DispatchQueue.main)) { $0.refreshPicture() }
        on(Publishers.Merge(engine.$audioDelivery.map { _ in }, engine.$activeAudioDecoder.map { _ in })) { $0.refreshSound() }
        // Cues arrive in bursts, one publication each.
        on(engine.$subtitleCues.throttle(for: .milliseconds(100), scheduler: DispatchQueue.main, latest: true)) { $0.refreshCues(.main) }
        on(engine.$secondarySubtitleCues.throttle(for: .milliseconds(100), scheduler: DispatchQueue.main, latest: true)) { $0.refreshCues(.second) }
    }

    private func refreshAll() {
        refreshDuration()
        refreshTracks()
        refreshChapters()
        refreshFirstFrame()
        refreshSound()
        SubtitleSlot.allCases.forEach(refreshCues)
        refreshState(engine.playbackPhase)
    }

    private func refreshState(_ phase: PlaybackPhase) {
        guard !isOver else { return }
        let state = PlayState(phase)
        if state == .error {
            if let info = engine.errorInfo { fail(info) }
            return
        }
        // While a film loads the engine passes through idle. The shell asked for neither.
        if state == .idle, film != nil { return }
        if state == .waiting, outlastsPicture, engine.clock.currentTime > now.duration - 2 { return finish() }
        let rebuilt = isRebuilding && state != .loading
        setState(state)
        guard rebuilt else { return }
        refreshTracks()
        pictureChanged.send()
        refreshSound()
        // Rebuilt while paused, the engine's clock stays near 0 until something moves, and its next rebuild
        // would resume there. A seek to where the film already is sets it right.
        if state == .paused, !clockRuns { seek(to: now.position, exact: true) }
    }

    private func setState(_ state: PlayState) {
        guard state != now.state else { return }
        // The last word on the position before it stands still, or after it jumped.
        if isCurrent, [.playing, .seeking, .waiting].contains(now.state) { emitPosition() }
        let landed = now.state == .seeking || now.state == .loading
        now.state = state
        if state == .loading { clockRuns = false }
        keepAwake()
        emit(StateEvent(state: state))
        if landed { SubtitleSlot.allCases.forEach(refreshCues) }
    }

    private func keepAwake() {
        let runs = [.playing, .seeking, .waiting].contains(now.state)
        if runs, awake == nil {
            awake = ProcessInfo.processInfo.beginActivity(options: [.userInitiated, .idleDisplaySleepDisabled], reason: "A film is playing")
        } else if !runs, let held = awake {
            ProcessInfo.processInfo.endActivity(held)
            awake = nil
        }
    }

    func fail(_ error: PlayerError) {
        guard now.error != error else { return }
        now.error = error
        emit(ErrorEvent(error: error))
        now.state = .error
        keepAwake()
        emit(StateEvent(state: .error))
    }

    private func fail(_ info: PlaybackErrorInfo) {
        var error = PlayerError(kind: ErrorKind(info.kind), message: info.message)
        if let film, !FileManager.default.fileExists(atPath: film.path) { error.kind = .notFound }
        fail(error)
    }

    /// The engine's clock ticks 10 times a second. The shell gets 4.
    private func tick() {
        let time = engine.clock.currentTime
        if abs(time - now.position) < 10 || time > 10 { clockRuns = true }
        guard now.state == .playing else { return }
        if outlastsPicture, time > now.duration - 0.1 { return finish() }
        if !engine.isSeeking, origin.learn(engine.clock.sourceTime - engine.clock.currentTime) {
            SubtitleSlot.allCases.forEach(refreshCues)
        }
        let step = (time / CueFeed.step).rounded(.down)
        if step != cueStep { cueStep = step; SubtitleSlot.allCases.forEach(refreshCues) }
        let moment = Date()
        guard moment >= nextPosition else { return }
        nextPosition = max(nextPosition.addingTimeInterval(0.25), moment.addingTimeInterval(0.1))
        emitPosition()
    }

    private func emitPosition() {
        readClock()
        emit(PositionEvent(position: now.position, buffered: now.buffered))
    }

    private func readClock() {
        let time = engine.clock.currentTime
        // Only a jump leads back to the start. Otherwise 0 means that the film is being rebuilt.
        guard clockRuns, time >= 1 || now.position < 10 || now.state == .seeking else { return }
        now.position = time
        now.buffered = max(now.position, engine.clock.bufferedPosition)
    }

    private func refreshDuration() {
        guard engine.duration.isFinite, engine.duration > 0 else { return }
        let duration = facts?.outlastsPicture == true ? min(engine.duration, facts?.probe.duration ?? .infinity) : engine.duration
        guard duration != now.duration else { return }
        now.duration = duration
        emit(DurationEvent(duration: now.duration))
    }

    private func refreshTracks() {
        // The probe knows titles and Atmos. The playing engine learns of DTS:X on its way.
        let known = facts?.probe
        let audio = engine.audioTracks.map { track in
            let probed = known?.audio.first { $0.id == track.id }
            var audio = AudioTrack(track, title: probed?.title)
            audio.objects = audio.objects ?? probed?.objects
            audio.profile = probed?.profile ?? audio.profile
            return audio
        }
        let subtitles = engine.subtitleTracks.map { track in
            var subtitle = SubtitleTrack(track, title: track.isExternal ? track.name : known?.subtitles.first { $0.id == track.id }?.title)
            subtitle.id = contractID(track.id)
            return subtitle
        }
        guard !isRebuilding, !audio.isEmpty || !subtitles.isEmpty else { return }
        let (audioId, main, second) = (
            engine.activeAudioTrackIndex, engine.activeSubtitleTrackIndex.map(contractID),
            engine.activeSecondarySubtitleTrackIndex.map(contractID))
        guard audio != now.audio || subtitles != now.subtitles || audioId != now.audioId
            || main != now.subtitleId || second != now.secondSubtitleId else { return }
        now.audio = audio
        now.subtitles = subtitles
        now.audioId = audioId
        now.subtitleId = main
        now.secondSubtitleId = second
        emit(TracksEvent(audio: audio, subtitles: subtitles, audioId: audioId, subtitleId: main, secondSubtitleId: second))
        refreshSound()
    }

    private func refreshChapters() {
        let chapters = engine.mediaChapters.map { Chapter(title: $0.name, start: $0.startSeconds) }
        guard !chapters.isEmpty, chapters != now.chapters else { return }
        now.chapters = chapters
        emit(ChaptersEvent(chapters: chapters))
    }

    /// Waits for the first frame, because only then "shown" is a fact.
    private func refreshPicture() {
        guard !isRebuilding, engine.hasFirstFrameReadyForDisplay, engine.sourceVideoWidth > 0 else { return }
        let picture = Picture(
            width: Picture.shown(engine.sourceVideoWidth, facts?.pixelShape ?? 1), height: Int(engine.sourceVideoHeight),
            frameRate: engine.sourceVideoFrameRate ?? 0, bitDepth: engine.sourceVideoStreamFormat?.bitDepth ?? 0,
            codec: engine.sourceVideoCodecName ?? "",
            source: DynamicRange(engine.sourceVideoFormat),
            dolbyVisionProfile: Picture.profile(engine.sourceDVProfile, base: engine.sourceDVBLCompatID),
            shown: DynamicRange(engine.dynamicRangeState.videoFormat))
        guard picture != now.picture else { return }
        now.picture = picture
        emit(PictureEvent(picture: picture))
    }

    private func refreshFirstFrame() {
        guard engine.hasFirstFrameReadyForDisplay, !now.firstFrame else { return }
        now.firstFrame = true
        emit(FirstFrameEvent())
    }

    private func refreshSound() {
        guard !isRebuilding else { return }
        let track = now.audio.first { $0.id == now.audioId }
        guard let sound = Sound(engine.audioDelivery, label: engine.activeAudioDecoder, track: track), sound != now.sound else { return }
        now.sound = sound
        emit(SoundEvent(sound: sound))
    }

    // MARK: - Subtitles

    /// Sends the cues around the playhead: from 30 s behind it to 60 s ahead. A picture subtitle weighs tens of
    /// kilobytes, and each message replaces the one before, so a whole film would not do.
    /// The delay and the file's own start time go into the cue times here, so the interface compares a cue
    /// with `position` and nothing else.
    private func refreshCues(_ slot: SubtitleSlot) {
        guard isCurrent, !isRebuilding, let feed = cues[slot] else { return }
        let shift = now.subtitleDelay - origin.seconds
        let position = clockRuns ? engine.clock.currentTime : now.position
        // The window moves in steps, so the message changes every few seconds and not with every line.
        let from = (position / CueFeed.step).rounded(.down) * CueFeed.step
        let window = (from - 30)...(from + CueFeed.step + 60)
        let list = (slot == .main ? engine.subtitleCues : engine.secondarySubtitleCues).filter {
            $0.endTime + shift > window.lowerBound && $0.startTime + shift < window.upperBound
        }
        let frame = CGSize(width: Int(engine.sourceVideoWidth), height: Int(engine.sourceVideoHeight))
        feed.offer(list, at: position, shift: shift, frame: frame) { [weak self] cues in self?.emit(CuesEvent(slot: slot, cues: cues)) }
    }

    // MARK: - To the shell

    func snapshot() -> Snapshot {
        if isCurrent, engine != nil { readClock() }
        return now
    }

    private func emitVolume() { emit(VolumeEvent(volume: now.volume, muted: now.muted)) }
    private func emitDelays() { emit(DelaysEvent(audio: now.audioDelay, subtitles: now.subtitleDelay)) }
    private func emit(_ event: some Encodable) { json(event).withCString { send?($0) } }
}

/// The cues of one slot: sends a list when it differs from the last one sent.
@MainActor
private final class CueFeed {
    static let step = 5.0
    private struct Mark: Hashable { var id: Int; var start: Double; var end: Double }
    private let converter = CueConverter()
    private var sent: Set<Mark> = []
    private var sentStep = -1.0
    private var turn = 0

    func offer(_ cues: [SubtitleCue], at position: Double, shift: Double, frame: CGSize, send: @escaping @MainActor ([Cue]) -> Void) {
        let marks = Set(cues.map { Mark(id: $0.id, start: $0.startTime + shift, end: $0.endTime + shift) })
        let step = (position / Self.step).rounded(.down)
        // The engine finds picture cues one by one, well ahead. They wait for the next step unless they are due.
        let isDue = marks.symmetricDifference(sent).contains { $0.start < position + 2 * Self.step }
        guard marks != sent, isDue || step != sentStep || marks.isEmpty else { return }
        sent = marks
        sentStep = step
        turn += 1
        let mine = turn
        converter.convert(cues, shift: shift, frame: frame) { [weak self] converted in
            if self?.turn == mine { send(converted) }
        }
    }

    /// For another film. A list still being converted is dropped.
    func reset() {
        sent = []
        sentStep = -1
        turn += 1
        converter.forget()
    }
}

/// Where the film's own timestamps begin. Cues are stamped with those, while the position starts at 0.
/// The engine shows both clocks but not the difference, and one reading is off by up to a tick.
private struct FilmOrigin {
    private(set) var seconds = 0.0
    private var readings: [Double] = []

    /// True when the origin turned out to be another one. Nearly every film starts at 0.
    mutating func learn(_ difference: Double) -> Bool {
        readings.append(difference)
        guard readings.count >= 5 else { return false }
        let middle = readings.sorted()[2]
        let isSteady = readings.allSatisfy { abs($0 - middle) < 0.3 }
        readings.removeAll()
        let found = abs(middle) < 0.25 ? 0 : middle
        guard isSteady, abs(found - seconds) > 0.25 else { return false }
        seconds = found
        return true
    }
}

private extension Command {
    /// What only a loaded film can answer. Volume, delays and stopping work at any time.
    var needsFilm: Bool {
        switch self {
        case .play, .pause, .toggle, .seek, .speed, .audioTrack, .subtitleTrack, .addSubtitle: true
        case .stop, .volume, .mute, .audioDelay, .subtitleDelay, .mediaKeys, .shapeSound, .fade: false
        }
    }
}
