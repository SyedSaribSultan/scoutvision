// The player contract in Swift. The definition is app/ui/src/contract.ts: change them together.
import Foundation

/// Writes an empty value as null. Swift leaves empty fields out, and the contract always has them.
@propertyWrapper
struct OrNull<Value: Codable & Equatable & Sendable>: Encodable, Equatable, Sendable {
    var wrappedValue: Value?
    init(wrappedValue: Value?) { self.wrappedValue = wrappedValue }

    func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        if let wrappedValue { try container.encode(wrappedValue) } else { try container.encodeNil() }
    }
}

func json(_ value: some Encodable) -> String {
    let encoder = JSONEncoder()
    encoder.outputFormatting = .withoutEscapingSlashes
    guard let data = try? encoder.encode(value) else { return "{}" }
    return String(decoding: data, as: UTF8.self)
}

// MARK: - What the film is

enum PlayState: String, Codable { case idle, loading, playing, paused, seeking, waiting, ended, error }
enum HeightSound: String, Codable { case atmos, dtsx }
enum SubtitleKind: String, Codable { case text, picture }
enum DynamicRange: String, Codable { case sdr, hdr10, hdr10plus, hlg, dolbyVision }
enum Delivery: String, Codable { case untouched, lossless, heights, reencoded, decoded, none }
enum SubtitleSlot: String, Codable, CaseIterable { case main, second }
/// How far speech is lifted out of the rest.
enum ClearVoices: String, Decodable, Sendable { case off, some, more }
enum ErrorKind: String, Codable { case notFound, cannotOpen, unsupported, interrupted, other }

struct AudioTrack: Encodable, Equatable, Sendable {
    var id: Int
    @OrNull var title: String?
    @OrNull var language: String?
    var codec: String
    @OrNull var profile: String?
    var channels: Int
    @OrNull var objects: HeightSound?
    var isDefault: Bool
    var isCommentary: Bool
    var isDescription: Bool
}

struct SubtitleTrack: Encodable, Equatable, Sendable {
    var id: Int
    @OrNull var title: String?
    @OrNull var language: String?
    var codec: String
    var kind: SubtitleKind
    var isDefault: Bool
    var isForced: Bool
    var isHearingImpaired: Bool
    var isExternal: Bool
}

struct Chapter: Encodable, Equatable, Sendable { var title: String; var start: Double }

struct Picture: Codable, Equatable, Sendable {
    var width: Int
    var height: Int
    var frameRate: Double
    var bitDepth: Int
    var codec: String
    var source: DynamicRange
    var dolbyVisionProfile: String?
    var shown: DynamicRange

    // Written by hand because the profile must appear as null.
    func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(width, forKey: .width)
        try container.encode(height, forKey: .height)
        try container.encode(frameRate, forKey: .frameRate)
        try container.encode(bitDepth, forKey: .bitDepth)
        try container.encode(codec, forKey: .codec)
        try container.encode(source, forKey: .source)
        try container.encode(dolbyVisionProfile, forKey: .dolbyVisionProfile)
        try container.encode(shown, forKey: .shown)
    }
}

struct Sound: Codable, Equatable, Sendable { var delivery: Delivery; var detail: String }
struct PlayerError: Codable, Equatable, Sendable { var kind: ErrorKind; var message: String }

struct Probe: Encodable, Sendable {
    var duration: Double
    var audio: [AudioTrack]
    var subtitles: [SubtitleTrack]
    var chapters: [Chapter]
    @OrNull var picture: Picture?
}

// MARK: - Subtitles

struct TextRun: Encodable, Equatable, Sendable {
    var text: String
    var bold = false
    var italic = false
    var underline = false
    @OrNull var color: String? = nil
}

enum CueBody: Encodable, Sendable {
    case text(runs: [TextRun], align: Int)
    case picture(src: String, box: CGRect)

    private enum Key: String, CodingKey { case type, runs, align, src, x, y, width, height }
    func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: Key.self)
        switch self {
        case .text(let runs, let align):
            try container.encode("text", forKey: .type)
            try container.encode(runs, forKey: .runs)
            try container.encode(align, forKey: .align)
        case .picture(let src, let box):
            try container.encode("picture", forKey: .type)
            try container.encode(src, forKey: .src)
            try container.encode(box.minX, forKey: .x)
            try container.encode(box.minY, forKey: .y)
            try container.encode(box.width, forKey: .width)
            try container.encode(box.height, forKey: .height)
        }
    }
}

struct Cue: Encodable, Sendable { var id: Int; var start: Double; var end: Double; var body: CueBody }

// MARK: - Everything known right now

struct Snapshot: Encodable {
    /// Which film it is belongs to the shell. The engine only knows a path.
    @OrNull var film: String? = nil
    var state = PlayState.idle
    var position = 0.0
    var buffered = 0.0
    var duration = 0.0
    var audio: [AudioTrack] = []
    var subtitles: [SubtitleTrack] = []
    @OrNull var audioId: Int? = nil
    @OrNull var subtitleId: Int? = nil
    @OrNull var secondSubtitleId: Int? = nil
    var chapters: [Chapter] = []
    @OrNull var picture: Picture? = nil
    @OrNull var sound: Sound? = nil
    var firstFrame = false
    var volume = 1.0
    var muted = false
    var speed = 1.0
    var audioDelay = 0.0
    var subtitleDelay = 0.0
    @OrNull var error: PlayerError? = nil
}

// MARK: - Events to the shell. `opened` is the shell's own.

struct StateEvent: Encodable { let type = "state"; var state: PlayState }
struct PositionEvent: Encodable { let type = "position"; var position, buffered: Double }
struct DurationEvent: Encodable { let type = "duration"; var duration: Double }
struct TracksEvent: Encodable {
    let type = "tracks"
    var audio: [AudioTrack]
    var subtitles: [SubtitleTrack]
    @OrNull var audioId: Int?
    @OrNull var subtitleId: Int?
    @OrNull var secondSubtitleId: Int?
}
struct ChaptersEvent: Encodable { let type = "chapters"; var chapters: [Chapter] }
struct PictureEvent: Encodable { let type = "picture"; var picture: Picture }
struct SoundEvent: Encodable { let type = "sound"; var sound: Sound }
struct FirstFrameEvent: Encodable { let type = "firstFrame" }
struct CuesEvent: Encodable { let type = "cues"; var slot: SubtitleSlot; var cues: [Cue] }
struct VolumeEvent: Encodable { let type = "volume"; var volume: Double; var muted: Bool }
struct SpeedEvent: Encodable { let type = "speed"; var speed: Double }
struct DelaysEvent: Encodable { let type = "delays"; var audio, subtitles: Double }
struct ErrorEvent: Encodable { let type = "error"; var error: PlayerError }
enum MediaKey: String, Encodable { case previous, next }
struct MediaKeyEvent: Encodable { let type = "mediaKey"; var key: MediaKey }

// MARK: - Messages from the shell

struct ExternalSubtitle: Decodable, Sendable {
    var id: Int
    var path: String
    var language: String?
    var isForced = false
    var isHearingImpaired = false
}

struct EngineOpen: Decodable, Sendable {
    var path: String
    var title: String
    var subtitle: String?
    var startPosition: Double
    var audioId: Int?
    var subtitleId: Int?
    var externalSubtitles: [ExternalSubtitle]
    var heights: Bool
    var clearVoices = ClearVoices.off
    var nightSound = false
    var volume: Double
    var muted: Bool
}

enum Command: Decodable {
    case play, pause, toggle, stop
    case seek(position: Double, exact: Bool)
    case speed(Double), volume(Double), mute(Bool)
    case audioTrack(Int)
    case subtitleTrack(SubtitleSlot, id: Int?)
    case addSubtitle(path: String, language: String?)
    case audioDelay(Double), subtitleDelay(Double)
    case mediaKeys(previous: Bool, next: Bool)
    case shapeSound(ClearVoices, night: Bool)
    case fade(Double)

    private enum Kind: String, Decodable {
        case play, pause, toggle, stop, seek, speed, volume, mute, audioTrack, subtitleTrack, addSubtitle
        case audioDelay, subtitleDelay, mediaKeys, shapeSound, fade
    }
    private enum Key: String, CodingKey {
        case type, position, exact, speed, volume, muted, id, slot, path, language, seconds, previous, next, clearVoices, nightSound, level
    }

    init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: Key.self)
        func number(_ key: Key) throws -> Double { try fields.decode(Double.self, forKey: key) }
        switch try fields.decode(Kind.self, forKey: .type) {
        case .play: self = .play
        case .pause: self = .pause
        case .toggle: self = .toggle
        case .stop: self = .stop
        case .seek: self = .seek(position: try number(.position), exact: try fields.decode(Bool.self, forKey: .exact))
        case .speed: self = .speed(try number(.speed))
        case .volume: self = .volume(try number(.volume))
        case .mute: self = .mute(try fields.decode(Bool.self, forKey: .muted))
        case .audioTrack: self = .audioTrack(try fields.decode(Int.self, forKey: .id))
        case .subtitleTrack:
            self = .subtitleTrack(try fields.decode(SubtitleSlot.self, forKey: .slot),
                                  id: try fields.decodeIfPresent(Int.self, forKey: .id))
        case .addSubtitle:
            self = .addSubtitle(path: try fields.decode(String.self, forKey: .path),
                                language: try fields.decodeIfPresent(String.self, forKey: .language))
        case .audioDelay: self = .audioDelay(try number(.seconds))
        case .subtitleDelay: self = .subtitleDelay(try number(.seconds))
        case .mediaKeys:
            self = .mediaKeys(previous: try fields.decode(Bool.self, forKey: .previous),
                              next: try fields.decode(Bool.self, forKey: .next))
        case .shapeSound:
            self = .shapeSound(try fields.decode(ClearVoices.self, forKey: .clearVoices),
                               night: try fields.decode(Bool.self, forKey: .nightSound))
        case .fade: self = .fade(try number(.level))
        }
    }
}
