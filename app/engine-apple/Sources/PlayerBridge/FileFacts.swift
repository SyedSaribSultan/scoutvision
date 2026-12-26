// What a file says about itself, read without playing it.
import AetherEngine
import AetherLibavformat
import AetherLibavutil
import Foundation

/// Where a film lies: a file, or the address inside this Mac of one that is still arriving.
enum FilmPlace {
    static func isArriving(_ path: String) -> Bool { path.hasPrefix("http://127.0.0.1:") }
    static func url(_ path: String) -> URL {
        isArriving(path) ? URL(string: path) ?? URL(fileURLWithPath: path) : URL(fileURLWithPath: path)
    }
    /// Lighter copies are a list of parts, and the engine's probe reads no lists. The first part says the same.
    static func isInParts(_ path: String) -> Bool { isArriving(path) && path.hasSuffix(".m3u8") }
    static func forFacts(_ path: String) -> String {
        isInParts(path) ? url(path).deletingLastPathComponent().appendingPathComponent("first.mp4").absoluteString : path
    }
    static func isThere(_ path: String) -> Bool { isArriving(path) || FileManager.default.fileExists(atPath: path) }
}

struct FileFacts: Sendable {
    let probe: Probe
    /// How much wider a pixel is than it is tall. 1 for nearly every film, not for DVD rips.
    let pixelShape: Double
    /// Whether a sound or subtitle track runs on after the picture has ended.
    let outlastsPicture: Bool

    /// The last file read. The shell probes a film right before it opens it, so opening reads nothing twice.
    private static let last = Last()
    private final class Last: @unchecked Sendable {
        private let lock = NSLock()
        private var path = ""
        private var facts: FileFacts?
        subscript(wanted: String) -> FileFacts? {
            get { lock.withLock { wanted == path ? facts : nil } }
            set { lock.withLock { path = wanted; facts = newValue } }
        }
    }

    static func known(path: String) -> FileFacts? { last[path] }

    /// Blocks. The engine's probe finds the tracks and the picture, the container has the rest.
    static func read(path: String) throws -> FileFacts {
        let place = FilmPlace.forFacts(path), url = FilmPlace.url(place), isArriving = FilmPlace.isArriving(path)
        guard FilmPlace.isThere(path) else { throw CocoaError(.fileNoSuchFile, userInfo: [NSFilePathErrorKey: path]) }
        var options = LoadOptions()
        options.skipsContainerAttachments = true
        // The Atmos pass answers for one track, by default the first. The others are asked below.
        var source = try AetherEngine.probe(url: url, options: options, detecting: isArriving ? [] : [.atmos, .hdr10Plus])
        var tracks = source.audioTracks
        // Looking for Atmos reads on into the film. In one still arriving that part may not be here.
        for (index, track) in tracks.enumerated() where !isArriving && track.mayHideAtmos {
            source = try AetherEngine.probe(
                url: url, options: options, detecting: .atmos, atmosDetection: .init(targetTrackID: track.id))
            if let answered = source.audioTracks.first(where: { $0.id == track.id }) { tracks[index] = answered }
        }
        let container = Container(path: place)
        // The file's own length is that of its longest track. The film is over when the picture is.
        let whole = source.durationSeconds.isFinite ? source.durationSeconds : 0
        let pictureEnd = container.pictureEnd ?? whole
        let outlasts = !FilmPlace.isInParts(path) && whole - pictureEnd > 0.5
        let facts = FileFacts(
            probe: Probe(
                duration: outlasts ? pictureEnd : whole,
                audio: tracks.map { AudioTrack($0, title: container.titles[$0.id]) },
                subtitles: source.subtitleTracks.map { SubtitleTrack($0, title: container.titles[$0.id]) },
                chapters: container.chapters,
                picture: Picture(source, pixelShape: container.pixelShape)),
            pixelShape: container.pixelShape, outlastsPicture: outlasts)
        last[path] = facts
        return facts
    }
}

/// Chapters, track titles, pixel shape and where the picture ends. The engine's probe does not report them.
private struct Container {
    var chapters: [Chapter] = []
    var titles: [Int: String] = [:]
    var pixelShape = 1.0
    var pictureEnd: Double?

    /// Reads the header and the last moment of the film, so it costs a few milliseconds.
    init(path: String) {
        let deadline = UnsafeMutablePointer<UInt64>.allocate(capacity: 1)
        deadline.initialize(to: .max)
        defer { deadline.deallocate() }
        var context = avformat_alloc_context()
        context?.pointee.interrupt_callback = AVIOInterruptCB(
            callback: { $0!.load(as: UInt64.self) < DispatchTime.now().uptimeNanoseconds ? 1 : 0 }, opaque: deadline)
        // "file:" keeps a colon in the name from being read as a protocol.
        guard avformat_open_input(&context, FilmPlace.isArriving(path) ? path : "file:" + path, nil, nil) == 0, let file = context else { return }
        defer { avformat_close_input(&context) }

        var video: Int?
        for index in 0..<Int(file.pointee.nb_streams) {
            guard let stream = file.pointee.streams[index], let format = stream.pointee.codecpar else { continue }
            titles[index] = Self.title(stream.pointee.metadata)
            if format.pointee.codec_type == AVMEDIA_TYPE_VIDEO, stream.pointee.disposition & AV_DISPOSITION_ATTACHED_PIC == 0 {
                video = video ?? index
                let shape = av_guess_sample_aspect_ratio(file, stream, nil)
                if shape.num > 0, shape.den > 0, pixelShape == 1 { pixelShape = Double(shape.num) / Double(shape.den) }
            }
        }
        for index in 0..<Int(file.pointee.nb_chapters) {
            guard let chapter = file.pointee.chapters[index]?.pointee, chapter.time_base.den > 0 else { continue }
            let start = Double(chapter.start) * Double(chapter.time_base.num) / Double(chapter.time_base.den)
            chapters.append(Chapter(title: Self.title(chapter.metadata) ?? "", start: max(0, start)))
        }
        chapters.sort { $0.start < $1.start }
        // The engine numbers untitled chapters the same way while playing.
        for index in chapters.indices where chapters[index].title.isEmpty { chapters[index].title = "Chapter \(index + 1)" }

        // Without an index the whole file would be read to find the last picture. Such a file keeps its own length.
        guard !FilmPlace.isArriving(path) else { return }
        deadline.pointee = DispatchTime.now().uptimeNanoseconds + 400_000_000
        if let video { pictureEnd = Self.end(of: video, in: file) }
    }

    /// When the last picture leaves the screen. Nil if that takes too long to find.
    private static func end(of video: Int, in file: UnsafeMutablePointer<AVFormatContext>) -> Double? {
        guard let stream = file.pointee.streams[video]?.pointee, stream.time_base.den > 0, file.pointee.duration > 0 else { return nil }
        let unit = Double(stream.time_base.num) / Double(stream.time_base.den)
        let whole = Int64(Double(file.pointee.duration) / Double(AV_TIME_BASE) / unit)
        for index in 0..<Int(file.pointee.nb_streams) where index != video { file.pointee.streams[index]?.pointee.discard = AVDISCARD_ALL }
        guard av_seek_frame(file, Int32(video), whole, AVSEEK_FLAG_BACKWARD) >= 0 else { return nil }
        var packet = av_packet_alloc()
        defer { av_packet_free(&packet) }
        guard let packet else { return nil }
        var end: Int64?, answer = av_read_frame(file, packet)
        while answer >= 0 {
            let (time, length) = (packet.pointee.pts, packet.pointee.duration)
            if Int(packet.pointee.stream_index) == video, time >= 0 { end = max(end ?? 0, time + length) }
            av_packet_unref(packet)
            answer = av_read_frame(file, packet)
        }
        // Stopped before the end of the file, by the clock or by damage, this proves nothing.
        let first = max(0, file.pointee.start_time == Int64.min ? 0 : Double(file.pointee.start_time) / Double(AV_TIME_BASE))
        guard answer == -541_478_725, let end else { return nil }
        return Double(end) * unit - first
    }

    private static func title(_ metadata: OpaquePointer?) -> String? {
        guard let entry = av_dict_get(metadata, "title", nil, 0), let value = entry.pointee.value else { return nil }
        let text = String(cString: value).trimmingCharacters(in: .whitespacesAndNewlines)
        return text.isEmpty ? nil : text
    }
}

private extension TrackInfo {
    /// TrueHD that no pass has answered for yet, or Dolby Digital Plus not known to carry Atmos.
    var mayHideAtmos: Bool {
        switch codec {
        case "truehd": return trueHDAtmos == nil && profile?.contains("Atmos") != true
        case "eac3": return !isAtmos
        default: return false
        }
    }
}
