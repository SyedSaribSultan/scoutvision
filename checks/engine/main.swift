// Plays one film through the C functions of docs/CONTRACT.md and compares what the engine reports with
// mediainfo, with the clock, and with what AVPlayer itself holds. Started by run.sh.
import AppKit
import AVFoundation
import MediaPlayer
import WebKit

typealias JSON = [String: Any]

// MARK: - The C functions

func function<F>(_ name: String, _: F.Type) -> F {
    guard let library = dlopen(ProcessInfo.processInfo.environment["SV_BRIDGE"]!, RTLD_NOW),
          let symbol = dlsym(library, name) else { fatalError(String(cString: dlerror())) }
    return unsafeBitCast(symbol, to: F.self)
}
typealias Text = UnsafeMutablePointer<CChar>
typealias OnEvent = @convention(c) (UnsafePointer<CChar>) -> Void
typealias TakesText = @convention(c) (UnsafePointer<CChar>) -> Void

func take(_ text: Text?) -> String {
    guard let text else { return "" }
    defer { function("sv_free", (@convention(c) (Text?) -> Void).self)(text) }
    return String(cString: text)
}
func probeText(_ path: String) -> String {
    take(function("sv_probe", (@convention(c) (UnsafePointer<CChar>) -> Text?).self)(path))
}
func cover(_ path: String, _ duration: Double, _ output: String) -> String {
    take(function("sv_cover", (@convention(c) (UnsafePointer<CChar>, Double, UnsafePointer<CChar>) -> Text?).self)(path, duration, output))
}
func still(_ path: String, _ seconds: Double, _ output: String) -> String {
    take(function("sv_still", (@convention(c) (UnsafePointer<CChar>, Double, UnsafePointer<CChar>) -> Text?).self)(path, seconds, output))
}
func preview(_ path: String, _ seconds: Double, _ output: String) -> String {
    take(function("sv_preview", (@convention(c) (UnsafePointer<CChar>, Double, UnsafePointer<CChar>) -> Text?).self)(path, seconds, output))
}
func parse(_ text: String) -> JSON { (try? JSONSerialization.jsonObject(with: Data(text.utf8))) as? JSON ?? [:] }
func write(_ value: JSON) -> String { String(decoding: try! JSONSerialization.data(withJSONObject: value), as: UTF8.self) }

// MARK: - Notes

let output = CommandLine.arguments[1], film = CommandLine.arguments[2], mode = CommandLine.arguments[3]
var failures = 0
var events: [JSON] = []

/// Every message is kept, and run.sh has TypeScript compare them with contract.ts.
@MainActor func keep(_ text: String, as kind: String) {
    let path = "\(output).\(kind).json"
    if !FileManager.default.fileExists(atPath: path) { FileManager.default.createFile(atPath: path, contents: nil) }
    let file = FileHandle(forWritingAtPath: path)!
    file.seekToEndOfFile()
    file.write(Data((text + ",\n").utf8))
    try? file.close()
}
@MainActor func check(_ passed: Bool, _ what: String, _ detail: String = "") {
    if !passed { failures += 1 }
    note((passed ? "ok      " : "FAILED  ") + what + (detail.isEmpty ? "" : ": " + detail))
}
func note(_ text: String) { print(text); fflush(stdout) }
func f(_ number: Double) -> String { String(format: "%.2f", number) }

// MARK: - Driving the engine

@MainActor func send(_ command: JSON) { function("sv_command", TakesText.self)(write(command)) }
@MainActor func snapshot() -> JSON {
    let text = take(function("sv_snapshot", (@convention(c) () -> Text?).self)())
    keep(text, as: "Snapshot")
    return parse(text)
}
@MainActor func position() -> Double { snapshot()["position"] as? Double ?? -1 }
@MainActor func state() -> String { snapshot()["state"] as? String ?? "" }
@MainActor func last(_ type: String, since: Int = 0) -> JSON? { events[since...].last { $0["type"] as? String == type } }
func sleep(_ seconds: Double) async { try? await Task.sleep(for: .seconds(seconds)) }
@MainActor func wait(_ seconds: Double, until done: @MainActor () -> Bool) async -> Bool {
    let end = Date().addingTimeInterval(seconds)
    while Date() < end { if done() { return true }; await sleep(0.05) }
    return done()
}
func beside(_ id: Int, _ path: String) -> JSON {
    ["id": id, "path": path, "language": "eng", "isForced": false, "isHearingImpaired": true]
}
@MainActor func open(_ path: String, at start: Double = 0, audio: Int? = nil, subtitle: Int? = nil,
                     files: [JSON] = [], heights: Bool = false) {
    function("sv_open", TakesText.self)(write([
        "path": path, "startPosition": start, "audioId": audio ?? NSNull(), "subtitleId": subtitle ?? NSNull(),
        "externalSubtitles": files, "heights": heights, "clearVoices": "off", "nightSound": false, "title": "Test film", "subtitle": "Season 1, episode 1", "volume": 0.5, "muted": false,
    ]))
}
/// Runs a blocking function on a worker thread, as the shell does. Returns its answer and the seconds it took.
func timed(_ work: @escaping @Sendable () -> String) async -> (String, Double) {
    let started = Date()
    let text = await withCheckedContinuation { reply in DispatchQueue.global().async { reply.resume(returning: work()) } }
    return (text, Date().timeIntervalSince(started))
}

// MARK: - What AVPlayer holds, found without asking the engine

let window = NSWindow(contentRect: .init(x: -3000, y: -3000, width: 960, height: 540), styleMask: .borderless, backing: .buffered, defer: false)
@MainActor func player() -> AVPlayer? {
    func find(_ layer: CALayer) -> AVPlayer? {
        if let player = (layer as? AVPlayerLayer)?.player { return player }
        return (layer.sublayers ?? []).lazy.compactMap(find).first
    }
    func find(_ view: NSView) -> AVPlayer? { view.layer.flatMap(find) ?? view.subviews.lazy.compactMap(find).first }
    return find(window.contentView!)
}
/// The four-letter name of the sound AVPlayer is given, and its channels.
@MainActor func soundInPlayer() async -> String {
    for track in player()?.currentItem?.tracks ?? [] {
        guard let asset = track.assetTrack, asset.mediaType == .audio,
              let format = try? await asset.load(.formatDescriptions).first else { continue }
        let code = CMFormatDescriptionGetMediaSubType(format)
        let name = String([24, 16, 8, 0].map { Character(UnicodeScalar(UInt8(code >> $0 & 0xFF))) })
        return "\(name), \(CMAudioFormatDescriptionGetStreamBasicDescription(format)?.pointee.mChannelsPerFrame ?? 0) channels"
    }
    return "unknown"
}
func run(_ tool: String, _ arguments: [String]) -> String {
    let process = Process(), pipe = Pipe()
    process.executableURL = URL(fileURLWithPath: tool)
    process.arguments = arguments
    process.standardOutput = pipe
    try? process.run()
    let data = pipe.fileHandleForReading.readDataToEndOfFile()
    process.waitUntilExit()
    return String(decoding: data, as: UTF8.self)
}

// MARK: - The probe against mediainfo

@MainActor func compareProbe(_ probe: JSON) {
    let tool = ["/opt/homebrew/bin/mediainfo", "/usr/local/bin/mediainfo"].first { FileManager.default.isExecutableFile(atPath: $0) }
    guard let tool else { return check(false, "mediainfo is installed") }
    let tracks = (parse(run(tool, ["--Output=JSON", film]))["media"] as? JSON)?["track"] as? [JSON] ?? []
    func all(_ type: String) -> [JSON] { tracks.filter { $0["@type"] as? String == type } }
    func text(_ track: JSON, _ key: String) -> String { track[key] as? String ?? "" }
    let general = all("General").first ?? [:], video = all("Video").first ?? [:]

    // A sound track may run on after the picture.
    let length = min(Double(text(general, "Duration")) ?? 0, Double(text(video, "Duration")) ?? .infinity)
    check(abs(length - (probe["duration"] as? Double ?? 0)) < 1, "length", f(length) + " s")

    let codecs = ["MLP FBA": "truehd", "E-AC-3": "eac3", "AC-3": "ac3", "DTS": "dts", "AAC": "aac", "FLAC": "flac", "Opus": "opus",
                  "PGS": "pgs", "VobSub": "vobsub", "UTF-8": "subrip", "ASS": "ass"]
    func languageAgrees(_ ours: Any?, _ theirs: String) -> Bool {
        guard let ours = ours as? String, !ours.isEmpty, ours != "und" else { return theirs.isEmpty }
        // Matroska writes the older codes for these languages, which Foundation does not know.
        let older = ["chi": "zh", "fre": "fr", "ger": "de", "dut": "nl", "cze": "cs", "gre": "el", "rum": "ro", "slo": "sk", "ice": "is", "may": "ms"]
        return Locale.Language(identifier: older[ours] ?? ours).languageCode?.identifier(.alpha2)
            == Locale.Language(identifier: theirs).languageCode?.identifier(.alpha2)
    }
    func compare(_ ours: [JSON], _ theirs: [JSON], _ name: String, _ rest: (JSON, JSON) -> [String]) {
        var wrong = ours.count == theirs.count ? [] : ["\(ours.count) here, \(theirs.count) in mediainfo"]
        for (our, their) in zip(ours, theirs) {
            let id = our["id"] as? Int ?? -1
            func differs(_ what: String) { wrong.append("track \(id) \(what)") }
            if String(id) != text(their, "StreamOrder") { differs("id, mediainfo has \(text(their, "StreamOrder"))") }
            if our["codec"] as? String != codecs[text(their, "Format")] { differs("codec \(our["codec"] ?? "") for \(text(their, "Format"))") }
            if !languageAgrees(our["language"], text(their, "Language")) { differs("language \(our["language"] ?? "") for \(text(their, "Language"))") }
            if (our["title"] as? String ?? "") != text(their, "Title") { differs("title \(our["title"] ?? "") for \(text(their, "Title"))") }
            if our["isDefault"] as? Bool != (text(their, "Default") == "Yes") { differs("default flag") }
            rest(our, their).forEach(differs)
        }
        check(wrong.isEmpty, "\(ours.count) \(name) tracks agree with mediainfo, ids included", wrong.prefix(6).joined(separator: "; "))
    }
    compare(probe["audio"] as? [JSON] ?? [], all("Audio"), "sound") { our, their in
        var wrong: [String] = []
        if String(our["channels"] as? Int ?? 0) != text(their, "Channels") { wrong.append("channels \(our["channels"] ?? 0) for \(text(their, "Channels"))") }
        let features = text(their, "Format_Commercial_IfAny") + " " + text(their, "Format_AdditionalFeatures")
        let heights = features.contains("Atmos") || features.contains("JOC") ? "atmos" : features.contains("DTS:X") || features.contains("XLL X") ? "dtsx" : ""
        if (our["objects"] as? String ?? "") != heights { wrong.append("heights \(our["objects"] ?? "") for \"\(heights)\"") }
        return wrong
    }
    compare(probe["subtitles"] as? [JSON] ?? [], all("Text"), "subtitle") { our, their in
        our["isForced"] as? Bool != (text(their, "Forced") == "Yes") ? ["forced flag"] : []
    }

    // mediainfo writes chapters as "_00_29_58_833": "en:Credits".
    let menu = (all("Menu").first?["extra"] as? JSON ?? [:]).filter { $0.key.hasPrefix("_") }.sorted { $0.key < $1.key }
    let chapters = probe["chapters"] as? [JSON] ?? []
    var wrong = menu.count == chapters.count ? [] : ["\(chapters.count) here, \(menu.count) in mediainfo"]
    for (chapter, (time, name)) in zip(chapters, menu) {
        let parts = time.split(separator: "_").compactMap { Double($0) }
        let start = parts.count == 4 ? parts[0] * 3600 + parts[1] * 60 + parts[2] + parts[3] / 1000 : -1
        if abs(start - (chapter["start"] as? Double ?? -9)) > 0.002 { wrong.append("\(chapter["title"] ?? "") starts at \(chapter["start"] ?? "")") }
        let title = (name as? String ?? "").replacing(/^[a-z]{2,3}(-[A-Z]+)?:/, with: "")
        if !title.isEmpty, title != chapter["title"] as? String { wrong.append("\(chapter["title"] ?? "") for \(title)") }
    }
    check(wrong.isEmpty, "\(chapters.count) chapters agree with mediainfo", wrong.prefix(4).joined(separator: "; "))

    let picture = probe["picture"] as? JSON ?? [:]
    check("\(picture["width"] ?? 0)x\(picture["height"] ?? 0)" == "\(text(video, "Width"))x\(text(video, "Height"))"
          && abs((picture["frameRate"] as? Double ?? 0) - (Double(text(video, "FrameRate")) ?? 0)) < 0.01, "picture size and frame rate",
          "\(picture["width"] ?? 0)x\(picture["height"] ?? 0), \(f(picture["frameRate"] as? Double ?? 0))")
    check(picture["bitDepth"] as? Int == Int(text(video, "BitDepth")), "bit depth", "\(picture["bitDepth"] ?? "")")
    let format = text(video, "HDR_Format"), profile = picture["dolbyVisionProfile"] as? String
    let curve = text(video, "transfer_characteristics")
    let source = format.contains("Dolby Vision") ? "dolbyVision" : format.contains("2094") ? "hdr10plus" : curve == "PQ" ? "hdr10" : curve == "HLG" ? "hlg" : "sdr"
    // "dvhe.08 / " is profile 8.
    let number = text(video, "HDR_Format_Profile").firstMatch(of: /dv..\.(\d+)/).flatMap { Int($0.1) }
    check(picture["source"] as? String == source && profile.flatMap { Int($0.prefix { $0 != "." }) } == number, "picture kind",
          "\(picture["source"] ?? "") \(profile ?? "")")
}

// MARK: - Playing

@MainActor func playFilm() async {
    let (text, cold) = await timed { probeText(film) }
    keep(text, as: "Probe")
    let (_, warm) = await timed { probeText(film) }
    note("        probe took \(Int(cold * 1000)) ms, again \(Int(warm * 1000)) ms")
    let facts = parse(text)
    compareProbe(facts)

    let length = facts["duration"] as? Double ?? 0
    let audio = facts["audio"] as? [JSON] ?? [], subtitles = facts["subtitles"] as? [JSON] ?? []
    let start = (length * 0.2).rounded()

    // A cue every 5 s with its own number, so a wrong time shows at once.
    let file = output + " Test.en.srt"
    func stamp(_ t: Int) -> String { String(format: "%02d:%02d:%02d,000", t / 3600, t / 60 % 60, t % 60) }
    let lines = (0..<Int(length) / 5).map { "\($0 + 1)\n\(stamp($0 * 5)) --> \(stamp($0 * 5 + 2))\n{\\an8}<i>Line</i> <font color=\"#ff8000\">\($0 * 5)</font>\n" }
    try! lines.joined(separator: "\n").write(toFile: file, atomically: true, encoding: .utf8)

    let opened = Date()
    open(film, at: start, subtitle: 10000, files: [beside(10000, file)])
    let started = await wait(40) { last("firstFrame") != nil && state() == "playing" }
    let landed = position()
    check(started, "plays", "first frame after \(f(Date().timeIntervalSince(opened))) s")
    guard started else { return note("        state \(state()), error \(last("error") ?? [:])") }
    check(abs(landed - start) < 3, "starts where asked", "\(f(landed)) for \(f(start))")
    _ = await wait(15) { position() > start + 2 && last("sound") != nil && last("picture") != nil }

    let tracks = last("tracks") ?? [:]
    func ids(_ list: Any?) -> [Int] { (list as? [JSON] ?? []).compactMap { $0["id"] as? Int } }
    check(ids(tracks["audio"]) == ids(audio) && ids(tracks["subtitles"]) == ids(subtitles) + [10000], "same track ids as the probe, and the file beside")
    let external = (tracks["subtitles"] as? [JSON])?.last ?? [:]
    check(external["isExternal"] as? Bool == true && external["isHearingImpaired"] as? Bool == true && external["isForced"] as? Bool == false
          && external["language"] as? String == "eng" && tracks["subtitleId"] as? Int == 10000, "the file beside keeps its flags and is on from the start")
    let changed = zip((tracks["audio"] as? [JSON] ?? []) + (tracks["subtitles"] as? [JSON] ?? []), audio + subtitles)
        .filter { !NSDictionary(dictionary: $0).isEqual(to: $1) }
    check(changed.isEmpty, "tracks described as in the probe", changed.prefix(2).map { "\($0.0) for \($0.1)" }.joined(separator: "; "))
    func chapters(_ source: JSON?) -> [String] {
        (source?["chapters"] as? [JSON] ?? []).map { "\(f($0["start"] as? Double ?? -1)) \($0["title"] ?? "")" }
    }
    check(chapters(last("chapters")) == chapters(facts), "same chapters while playing")
    let picture = last("picture")?["picture"] as? JSON ?? [:]
    check(events.count { $0["type"] as? String == "picture" } == 1, "one word on the picture")
    note("        picture \(picture["source"] ?? "") \(picture["dolbyVisionProfile"] as? String ?? ""), shown as \(picture["shown"] ?? "")")

    // The clock.
    var from = events.count
    let before = position(), clock = Date()
    await sleep(4)
    let count = events[from...].count { $0["type"] as? String == "position" }
    let ran = position() - before, passed = Date().timeIntervalSince(clock)
    check((14...18).contains(count), "4 positions a second", "\(count) in \(f(passed)) s")
    check(abs(ran - passed) < 0.3, "runs at normal speed", "\(f(ran)) s in \(f(passed)) s")
    func keepsDisplayOn() -> Bool {
        run("/usr/bin/pmset", ["-g", "assertions"]).split(separator: "\n").contains { $0.contains("pid \(getpid())(") && $0.contains("PreventUserIdleDisplaySleep") }
    }
    check(keepsDisplayOn(), "keeps the display on")
    // The engine writes the length of the whole file here, also when the picture ends sooner.
    let card = MPNowPlayingInfoCenter.default()
    let shown = card.nowPlayingInfo ?? [:]
    check(shown[MPMediaItemPropertyTitle] as? String == "Test film" && shown[MPMediaItemPropertyArtist] as? String == "Season 1, episode 1"
          && (shown[MPMediaItemPropertyPlaybackDuration] as? Double ?? 0) > length - 1 && card.playbackState == .playing,
          "Now Playing shows the film", "at \(f(shown[MPNowPlayingInfoPropertyElapsedPlaybackTime] as? Double ?? -1))")

    // The keys themselves need a finger. What the system offers can be read.
    let keys = MPRemoteCommandCenter.shared()
    send(["type": "mediaKeys", "previous": false, "next": true])
    check(await wait(1) { keys.nextTrackCommand.isEnabled && !keys.previousTrackCommand.isEnabled && !keys.skipForwardCommand.isEnabled },
          "the next key is on, and the previous one off")
    send(["type": "mediaKeys", "previous": false, "next": false])
    check(await wait(1) { keys.skipForwardCommand.isEnabled }, "without either, the system offers its jumps")

    await checkStills(length)
    await checkPreviews(length)

    // Pause and seek.
    send(["type": "pause"])
    check(await wait(2) { state() == "paused" }, "pauses")
    await sleep(0.5)
    check(!keepsDisplayOn(), "and lets the display sleep")
    check(card.playbackState == .paused, "Now Playing is paused too")
    from = events.count
    let standing = position()
    await sleep(1.5)
    let while_ = events[from...].compactMap { $0["type"] as? String }.filter { $0 != "cues" }
    check(while_.isEmpty && position() == standing, "silent while paused", while_.joined(separator: " "))
    func seek(_ target: Double, _ name: String, _ wanted: String) async {
        from = events.count
        let asked = Date()
        send(["type": "seek", "position": target, "exact": true])
        let arrived = await wait(20) { events.count > from && state() == wanted && abs(position() - target) < 0.5 }
        let at = position()
        check(arrived && abs(at - target) < 0.5, name, "\(f(at)) for \(f(target)) after \(f(Date().timeIntervalSince(asked))) s")
        let said = last("position", since: from)?["position"] as? Double ?? -9
        check(abs(said - target) < 0.5, "and an event says so", f(said))
    }
    await seek(0, "seeks to the start while paused", "paused")
    await seek(start + 60, "seeks while paused", "paused")
    send(["type": "play"])
    check(await wait(5) { state() == "playing" }, "plays again")
    await seek((length * 0.5).rounded(), "seeks while playing", "playing")

    // Speed and volume.
    send(["type": "speed", "speed": 1.5])
    await sleep(1)
    let (a, t) = (position(), Date())
    await sleep(3)
    let rate = (position() - a) / Date().timeIntervalSince(t)
    check(abs(rate - 1.5) < 0.12 && snapshot()["speed"] as? Double == 1.5, "speed 1.5", "measured \(f(rate))")
    send(["type": "speed", "speed": 1])
    send(["type": "volume", "volume": 0.8])
    check(snapshot()["volume"] as? Double == 0.8 && last("volume")?["volume"] as? Double == 0.8, "volume is reported")
    send(["type": "mute", "muted": true])
    check(snapshot()["muted"] as? Bool == true && snapshot()["volume"] as? Double == 0.8, "mute keeps the volume")
    send(["type": "mute", "muted": false])
    check(player().map { $0.volume == 0 || $0.isMuted } ?? false, "SV_MUTE keeps AVPlayer silent", "asked 0.8, AVPlayer has \(player()?.volume ?? -1)")

    await checkSubtitles(subtitles)
    await checkSound(audio)
    await checkShaping()

    from = events.count
    let spot = position()
    send(["type": "audioDelay", "seconds": 0.2])
    let went = await wait(20) { state() == "playing" && position() > spot + 2 }
    check(went && snapshot()["audioDelay"] as? Double == 0.2 && position() < spot + 8 && last("error", since: from) == nil,
          "audio delay while playing", "\(f(spot)) to \(f(position()))")

    // Other audio tracks while paused, back and forth: the film must stay paused and in place. This is a race
    // that a quiet Mac wins, so it needs the repeats, and the other films beside it.
    if audio.count > 1 {
        send(["type": "pause"])
        _ = await wait(2) { state() == "paused" }
        let place = position()
        from = events.count
        var switched = true
        for track in [audio.prefix(2), audio.prefix(2), audio.prefix(2)].joined() {
            send(["type": "audioTrack", "id": track["id"] as! Int])
            switched = await wait(20) { snapshot()["audioId"] as? Int == track["id"] as? Int && state() == "paused" } && switched
            await sleep(1.5)
        }
        let places = events[from...].compactMap { $0["position"] as? Double } + [position()]
        check(switched && state() == "paused" && places.allSatisfy { abs($0 - place) < 0.5 }, "other audio tracks while paused", "\(state()), \(f(place)), then " + places.map(f).joined(separator: " "))
        await seek(5, "and seeks from there", "paused")
    }

    from = events.count
    send(["type": "stop"])
    check(await wait(2) { state() == "idle" }, "stops")
    await sleep(0.5)
    check(last("error", since: from) == nil, "without an error")
    check((card.nowPlayingInfo ?? [:]).isEmpty && card.playbackState != .playing, "and Now Playing is empty")
}

/// Taken while the film plays, which must not notice. The pictures stay in the folder to be looked at.
@MainActor func checkStills(_ length: Double) async {
    for part in [0.1, 0.35, 0.8] {
        let path = "\(output) still \(Int(part * 100)).jpg"
        let (before, clock, from) = (position(), Date(), events.count)
        let (error, seconds) = await timed { still(film, length * part, path) }
        let image = (try? Data(contentsOf: URL(fileURLWithPath: path))).flatMap { NSBitmapImageRep(data: $0) }
        check(error.isEmpty && image?.pixelsWide == 544 && seconds < 10, "a still at \(Int(part * 100))%",
              error + "\(image?.pixelsWide ?? 0)x\(image?.pixelsHigh ?? 0) in \(f(seconds)) s")
        let states = events[from...].filter { $0["type"] as? String == "state" }
        check(states.isEmpty && abs(position() - before - Date().timeIntervalSince(clock)) < 0.3, "and the film plays on")
    }
    let (error, seconds) = await timed { cover(film, length, output + " cover.jpg") }
    check(error.isEmpty && seconds < 20, "a cover", error + "in \(f(seconds)) s")
    let folder = URL(fileURLWithPath: output).deletingLastPathComponent().path
    let left = (try? FileManager.default.contentsOfDirectory(atPath: folder))?.filter { $0.hasSuffix(".part") } ?? []
    check(left.isEmpty, "no half-written picture is left")
}

/// A row of them, as when the pointer runs along the timeline. The film must not stumble over it.
@MainActor func checkPreviews(_ length: Double) async {
    let (before, clock, from) = (position(), Date(), events.count)
    var times: [Double] = [], wrong: [String] = []
    for step in 0..<20 {
        let path = "\(output) preview.jpg", place = length * Double(step * 7 % 20) / 20
        let (error, seconds) = await timed { preview(film, place, path) }
        let image = (try? Data(contentsOf: URL(fileURLWithPath: path))).flatMap { NSBitmapImageRep(data: $0) }
        times.append(seconds)
        if !error.isEmpty || !(200...320).contains(image?.pixelsWide ?? 0) { wrong.append("at \(f(place)) \(error)") }
    }
    let sorted = times.sorted()
    check(wrong.isEmpty && sorted[10] < 0.4 && sorted[19] < 2, "20 pictures for the timeline",
          "the first in \(f(times[0])) s, half within \(f(sorted[10])) s, the slowest \(f(sorted[19])) s. " + wrong.prefix(3).joined(separator: "; "))
    let states = events[from...].filter { $0["type"] as? String == "state" }
    check(states.isEmpty && abs(position() - before - Date().timeIntervalSince(clock)) < 0.3, "and the film plays on")
}

/// Every kind of sound shaping while the film plays, and the way back. Nothing is heard here, but it must not stumble.
@MainActor func checkShaping() async {
    for (voices, night) in [("some", false), ("more", true), ("off", true), ("off", false)] {
        let (from, before, clock) = (events.count, position(), Date())
        send(["type": "shapeSound", "clearVoices": voices, "nightSound": night])
        await sleep(2.5)
        let went = position() - before, passed = Date().timeIntervalSince(clock)
        let sound = snapshot()["sound"] as? JSON ?? [:]
        check(state() == "playing" && last("error", since: from) == nil && went > 0.5 && went < passed + 1,
              "voices \(voices), night \(night)", "\(f(went)) s in \(f(passed)) s, \(sound["delivery"] ?? ""), \(sound["detail"] ?? ""). AVPlayer has \(await soundInPlayer())")
        _ = await wait(15) { position() > before + 3 }
    }
    let from = events.count
    for level in [0.5, 0, 1] { send(["type": "fade", "level": level]) }
    check(snapshot()["volume"] as? Double == 0.8 && last("volume", since: from) == nil, "fading leaves the volume as it was set")
}

@MainActor func checkSubtitles(_ subtitles: [JSON]) async {
    func cues(_ slot: String) -> [JSON] {
        events.last { $0["type"] as? String == "cues" && $0["slot"] as? String == slot }?["cues"] as? [JSON] ?? []
    }
    func start(_ cue: JSON) -> Double { cue["start"] as? Double ?? -1 }
    func body(_ cue: JSON) -> JSON { cue["body"] as? JSON ?? [:] }

    // One of each kind the film has. A forced track can stay empty for an hour, so not those.
    for codec in ["pgs", "vobsub", "subrip", "ass"] {
        guard let track = subtitles.first(where: { track in
            let title = track["title"] as? String ?? ""
            return track["codec"] as? String == codec && track["isForced"] as? Bool == false && !title.contains(/(?i)frc|forced/)
        }), let id = track["id"] as? Int else { continue }
        let asked = Date()
        send(["type": "subtitleTrack", "slot": "main", "id": id])
        let arrived = await wait(60) {
            snapshot()["subtitleId"] as? Int == id && cues("main").contains { start($0) > position() - 8 && body($0)["type"] as? String == track["kind"] as? String }
        }
        check(arrived, "\(codec) cues arrive (track \(id))", "\(cues("main").count) after \(f(Date().timeIntervalSince(asked))) s")
        guard arrived, let cue = cues("main").last else { continue }
        let content = body(cue)
        if track["kind"] as? String == "picture" {
            let sides = ["x", "y", "width", "height"].map { content[$0] as? Double ?? -1 }
            let data = Data(base64Encoded: (content["src"] as? String ?? "").replacing("data:image/png;base64,", with: "")) ?? Data()
            let image = NSBitmapImageRep(data: data)
            check(image != nil && sides.allSatisfy { (0...1).contains($0) } && sides[0] + sides[2] <= 1.0001 && sides[1] + sides[3] <= 1.0001,
                  "its picture fits the film", "\(image?.pixelsWide ?? 0)x\(image?.pixelsHigh ?? 0) at " + sides.map(f).joined(separator: " "))
            try? data.write(to: URL(fileURLWithPath: "\(output) \(codec).png"))
        } else {
            let words = (content["runs"] as? [JSON] ?? []).compactMap { $0["text"] as? String }.joined()
            check(!words.isEmpty, "its text", words.replacing("\n", with: " / "))
        }
    }

    await stepThrough(subtitles)

    // The file beside the film, in the second slot and with known times.
    let main = snapshot()["subtitleId"] as? Int
    send(["type": "subtitleTrack", "slot": "second", "id": 10000])
    func inTime(_ shift: Double) -> Bool {
        let list = cues("second").filter { abs(start($0) - position()) < 60 }
        return !list.isEmpty && list.allSatisfy { cue in
            let number = Double((body(cue)["runs"] as? [JSON])?.last?["text"] as? String ?? "") ?? -99
            return abs(start(cue) - number - shift) < 0.05
        }
    }
    let shown = await wait(10) { inTime(0) && snapshot()["secondSubtitleId"] as? Int == 10000 }
    check(shown && snapshot()["subtitleId"] as? Int == main, "second slot shows a file at its own times", "\(cues("second").count) cues")
    let styled = body(cues("second").first ?? [:]), runs = styled["runs"] as? [JSON] ?? []
    check(styled["align"] as? Int == 8 && runs.first?["italic"] as? Bool == true
          && (runs.last?["color"] as? String)?.lowercased() == "#ff8000", "italic, colour and place", write(styled))
    send(["type": "subtitleDelay", "seconds": 1.5])
    check(await wait(3) { inTime(1.5) }, "subtitle delay moves the cues")
    send(["type": "subtitleDelay", "seconds": 0])
    for slot in ["main", "second"] { send(["type": "subtitleTrack", "slot": slot, "id": NSNull()]) }
    check(await wait(3) { cues("main").isEmpty && cues("second").isEmpty && snapshot()["subtitleId"] is NSNull }, "both slots turn off")

    let added = output + " Added.srt"
    try! "1\n00:00:00,000 --> 09:00:00,000\nAdded\n".write(toFile: added, atomically: true, encoding: .utf8)
    send(["type": "addSubtitle", "path": added])
    check(await wait(5) { cues("main").count == 1 && snapshot()["subtitleId"] as? Int == 20000 }, "a file added while playing is shown, as track 20000")
}

/// Goes through ten minutes of the film at double speed and in jumps, with both slots on. Cues must stay a
/// small window around the playhead, and every line must be there well before it is due.
@MainActor func stepThrough(_ subtitles: [JSON]) async {
    let picture = subtitles.first { $0["kind"] as? String == "picture" && ($0["title"] as? String)?.contains(/(?i)frc|forced/) != true }
    if let id = picture?["id"] as? Int { send(["type": "subtitleTrack", "slot": "main", "id": id]) }
    send(["type": "subtitleTrack", "slot": "second", "id": 10000])
    let from = events.count
    var late: [String] = [], held = 0
    let begin = position()
    for delay in [0.0, 20, -20] {
        send(["type": "subtitleDelay", "seconds": delay])
        send(["type": "speed", "speed": 2])
        for jump in [0.0, 200, -20] {
            if jump != 0 { send(["type": "seek", "position": position() + jump, "exact": true]) }
            await sleep(0.7)
            // The file has a cue every 5 s, so the ones around the playhead are known.
            for _ in 0..<50 {
                await sleep(0.1)
                guard state() == "playing" else { continue }
                let now = position()
                let starts = Set((events.last { $0["type"] as? String == "cues" && $0["slot"] as? String == "second" }?["cues"] as? [JSON] ?? [])
                    .compactMap { ($0["start"] as? Double).map { Int($0.rounded()) } })
                held = max(held, starts.count)
                let first = Int(((now - 25) / 5).rounded(.up)) * 5
                let missing = stride(from: first, to: Int(now + 55), by: 5).filter { !starts.contains($0) }
                if !missing.isEmpty { late.append("at \(f(now)) no \(missing.prefix(3)), delay \(delay)") }
            }
        }
    }
    send(["type": "speed", "speed": 1])
    send(["type": "subtitleDelay", "seconds": 0])
    let messages = events[from...].filter { $0["type"] as? String == "cues" }
    let sizes = messages.map { write($0).utf8.count }
    let most = messages.map { ($0["cues"] as? [JSON])?.count ?? 0 }.max() ?? 0
    check(late.isEmpty, "every line is there from 25 s behind to 55 s ahead", late.isEmpty ? "\(f(begin)) to \(f(position()))" : "\(late.count) times, " + late.prefix(3).joined(separator: "; "))
    check((sizes.max() ?? 0) < 1_500_000 && most < 80, "cues stay a window", "\(messages.count) messages in 50 s of both slots, the largest \((sizes.max() ?? 0) / 1000) kB with at most \(most) cues")
    var repeats = 0
    for slot in ["main", "second"] {
        let list = messages.filter { $0["slot"] as? String == slot }
        repeats += zip(list, list.dropFirst()).count { NSDictionary(dictionary: $0).isEqual(to: $1) }
    }
    check(repeats == 0, "and never repeat", "\(repeats) repeats")
    if let id = picture?["id"] as? Int { send(["type": "subtitleTrack", "slot": "main", "id": id]) }
    send(["type": "subtitleTrack", "slot": "second", "id": NSNull()])
}

/// One track of each kind, and what must become of it. AVPlayer's own format is the second witness.
@MainActor func checkSound(_ audio: [JSON]) async {
    var seen: Set<String> = []
    for track in audio {
        guard let id = track["id"] as? Int, let codec = track["codec"] as? String else { continue }
        let profile = track["profile"] as? String ?? "", heights = track["objects"] as? String ?? ""
        guard seen.insert("\(codec) \(profile) \(heights)").inserted, seen.count <= 4 else { continue }
        let isLossless = codec == "truehd" || profile.contains("MA")
        let (from, before) = (events.count, position())
        let already = snapshot()["audioId"] as? Int == id
        send(["type": "audioTrack", "id": id])
        let arrived = await wait(25) {
            snapshot()["audioId"] as? Int == id && state() == "playing" && (already || position() > before + 1)
        }
        let sound = snapshot()["sound"] as? JSON ?? [:], delivery = sound["delivery"] as? String ?? ""
        let witness = await soundInPlayer()
        let channels = track["channels"] as? Int ?? 0
        let right = isLossless ? delivery == "lossless" && witness.lowercased().hasPrefix("flac, \(channels) ")
            : heights == "atmos" ? delivery == "untouched" && witness.contains("+3") || delivery == "untouched" && witness.hasPrefix("ec-3") : delivery != "none"
        check(player().map { $0.volume == 0 } ?? false, "AVPlayer is silent")
        check(arrived && right, "track \(id), \(codec) \(profile), \(channels) channels: \(delivery)", "\(sound["detail"] ?? ""). AVPlayer has \(witness)")
        guard !already else { continue }
        let flow = events[from...]
        let steps = flow.compactMap { $0["position"] as? Double }
        check(steps.allSatisfy { abs($0 - before) < 8 } && !flow.contains { $0["type"] as? String == "tracks" && $0["audioId"] is NSNull }
              && flow.count { $0["type"] as? String == "sound" } <= 1 && !flow.contains { $0["type"] as? String == "picture" },
              "no zero position, lost track or flicker on the way", steps.prefix(3).map(f).joined(separator: " "))
        check(abs(position() - before) < 8 && last("error", since: from) == nil, "and the film goes on", "\(f(before)) to \(f(position()))")
        check(snapshot()["subtitleId"] as? Int == 20000, "with the same subtitles")
    }
}

// MARK: - Errors, films opened over each other, and the end

@MainActor func oddCases() async {
    func fails(_ path: String, _ kinds: [String], _ name: String) async {
        let from = events.count
        open(path)
        _ = await wait(20) { last("error", since: from) != nil }
        let error = last("error", since: from)?["error"] as? JSON ?? [:]
        check(kinds.contains(error["kind"] as? String ?? "") && state() == "error", name, "\(error["kind"] ?? "nothing"), \(error["message"] ?? "")")
    }
    let junk = output + " junk.mkv"
    try! Data((0..<300_000).map { _ in UInt8.random(in: 0...255) }).write(to: URL(fileURLWithPath: junk))
    await fails(output + " gone.mkv", ["notFound"], "a missing file")
    await fails(junk, ["cannotOpen", "unsupported"], "a file that is no film")
    let refused = parse(probeText(junk))["error"] as? String
    check(refused != nil, "the probe refuses it", refused ?? "")
    let noStill = still(junk, 10, output + " junk.jpg")
    check(!noStill.isEmpty && !FileManager.default.fileExists(atPath: output + " junk.jpg"), "and so does the still", noStill)

    let (text, _) = await timed { probeText(film) }
    let length = parse(text)["duration"] as? Double ?? 0
    let (error, seconds) = await timed { still(film, length, output + " still end.jpg") }
    note("        a still at the very end: \(error.isEmpty ? "made" : error), \(f(seconds)) s")

    // Opened twice in a row, then a third time once the second has begun to load. Commands follow at once.
    var from = events.count
    open(film, at: 100)
    open(film, at: 200)
    await sleep(0.3)
    // A quick film may rightly have told its place by now.
    let third = events.count
    open(film, at: 300)
    send(["type": "audioDelay", "seconds": 0.1])
    send(["type": "subtitleDelay", "seconds": -0.5])
    send(["type": "speed", "speed": 1.25])
    check(await wait(30) { state() == "playing" && position() > 300.5 }, "the last film opened wins", f(position()))
    check(last("error", since: from) == nil, "and the others are not errors")
    let now = snapshot()
    check(now["audioDelay"] as? Double == 0.1 && now["subtitleDelay"] as? Double == -0.5 && now["speed"] as? Double == 1.25, "commands sent while it loads count")
    let positions = events[third...].filter { $0["type"] as? String == "position" }.compactMap { $0["position"] as? Double }
    check(positions.allSatisfy { $0 >= 299 }, "no position of a film left behind", positions.prefix(4).map(f).joined(separator: " "))

    from = events.count
    let words = output + " Second.srt"
    try! "1\n00:00:00,000 --> 09:00:00,000\nSecond\n".write(toFile: words, atomically: true, encoding: .utf8)
    send(["type": "addSubtitle", "path": words])
    send(["type": "subtitleTrack", "slot": "second", "id": 20000])
    send(["type": "speed", "speed": 1])
    send(["type": "seek", "position": length - 4, "exact": true])
    check(await wait(20) { state() == "ended" }, "ends", "\(f(position())) of \(f(length))")
    send(["type": "play"])
    check(await wait(20) { state() == "playing" && (0.3...10).contains(position()) }, "plays again from the start", f(position()))
    check(await wait(5) { snapshot()["subtitleId"] as? Int == 20000 && snapshot()["secondSubtitleId"] as? Int == 20000 }, "with the same subtitles in both slots")
    send(["type": "seek", "position": length, "exact": true])
    check(await wait(20) { state() == "ended" }, "a jump to the very end ends it too", f(position()))
    send(["type": "stop"])
}

@MainActor func heights() async {
    let (text, _) = await timed { probeText(film) }
    let track = (parse(text)["audio"] as? [JSON] ?? []).first { $0["codec"] as? String == "truehd" && $0["objects"] as? String == "atmos" }
    guard let track else { return check(false, "the film has TrueHD Atmos") }
    open(film, at: 1200, audio: track["id"] as? Int, heights: true)
    check(await wait(40) { state() == "playing" && position() > 1203 && snapshot()["sound"] is JSON }, "plays with heights asked for")
    let sound = snapshot()["sound"] as? JSON ?? [:]
    check(sound["delivery"] as? String == "heights", "and reports them", "\(sound["detail"] ?? ""). AVPlayer has \(await soundInPlayer())")
    send(["type": "stop"])
}

// MARK: - Start

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
window.contentView = NSView(frame: .init(x: 0, y: 0, width: 960, height: 540))
window.contentView!.addSubview(WKWebView(frame: window.contentView!.bounds))
window.orderBack(nil)
let refused = take(function("sv_attach", (@convention(c) (UnsafeMutableRawPointer, OnEvent) -> Text?).self)(
    Unmanaged.passUnretained(window).toOpaque()) { text in
        let text = String(cString: text)
        MainActor.assumeIsolated { keep(text, as: "PlayerEvent"); events.append(parse(text)) }
    })
check(refused.isEmpty, "attaches", refused)

Task { @MainActor in
    switch mode {
    case "odd": await oddCases()
    case "heights": await heights()
    default: await playFilm()
    }
    exit(failures == 0 ? 0 : 1)
}
app.run()
