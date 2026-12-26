// Turns the engine's own types into the contract's.
import AetherEngine
import Foundation

extension AudioTrack {
    init(_ track: TrackInfo, title: String?) {
        self.init(
            id: track.id, title: title, language: track.language,
            // The engine names the decoder. Only this one differs from the format's name.
            codec: track.codec == "dca" ? "dts" : track.codec,
            profile: track.profile, channels: track.channels, objects: nil, isDefault: track.isDefault,
            isCommentary: track.isCommentary, isDescription: track.isVisualImpaired)
        if track.isDTSX { objects = .dtsx } else if track.isAtmos || track.profile?.contains("Atmos") == true { objects = .atmos }
    }

    /// Lossless in the file. A lossy track carried without further loss is not "lossless sound".
    var isLossless: Bool {
        ["truehd", "mlp", "flac", "alac"].contains(codec) || codec.hasPrefix("pcm_")
            || (codec == "dts" && profile?.contains("MA") == true)
    }
}

extension SubtitleTrack {
    /// The engine names the decoder. These are the short names of the formats.
    private static let formats = ["pgssub": "pgs", "dvdsub": "vobsub", "dvbsub": "dvb", "srt": "subrip", "ssa": "ass"]
    private static let pictures: Set = ["pgs", "vobsub", "dvb", "xsub"]

    init(_ track: TrackInfo, title: String?) {
        let codec = Self.formats[track.codec] ?? track.codec
        self.init(
            id: track.id, title: title, language: track.language, codec: codec,
            kind: Self.pictures.contains(codec) ? .picture : .text, isDefault: track.isDefault,
            isForced: track.isForced, isHearingImpaired: track.isHearingImpaired, isExternal: track.isExternal)
    }
}

extension DynamicRange {
    init(_ format: VideoFormat) {
        switch format {
        case .sdr: self = .sdr
        case .hdr10: self = .hdr10
        case .hdr10Plus: self = .hdr10plus
        case .hlg: self = .hlg
        case .dolbyVision: self = .dolbyVision
        }
    }
}

extension Picture {
    init?(_ source: SourceProbe, pixelShape: Double) {
        guard source.videoWidth > 0, source.videoHeight > 0 else { return nil }
        let range = DynamicRange(source.videoFormat)
        self.init(
            width: Self.shown(source.videoWidth, pixelShape), height: Int(source.videoHeight),
            frameRate: source.videoFrameRate ?? 0, bitDepth: source.videoStreamFormat?.bitDepth ?? 0, codec: source.videoCodecName ?? "", source: range,
            dolbyVisionProfile: Self.profile(source.dvProfile, base: source.dvBLCompatID), shown: range)
    }

    /// The picture's width as seen, so width by height is the film's true shape.
    static func shown(_ width: Int32, _ pixelShape: Double) -> Int { Int((Double(width) * pixelShape).rounded()) }

    /// Profiles 8 and 10 are named with the kind of picture underneath, such as 8.1. The others are not.
    static func profile(_ profile: Int?, base: Int?) -> String? {
        guard let profile else { return nil }
        guard profile == 8 || profile == 10, let base else { return String(profile) }
        return "\(profile).\(base)"
    }
}

extension Sound {
    /// `delivery` is the engine's typed answer. For a converted track only its label says converted to what:
    /// "TRUEHD → FLAC bridge", "DTS → EAC3 bridge", "TRUEHD Atmos → PCM 7.1.4". The version is pinned, and
    /// the check in checks/engine plays each case.
    init?(_ delivery: AudioDelivery, label: String?, track: AudioTrack?) {
        let label = label ?? ""
        switch delivery {
        case .none: return nil
        case .noAudioInSource: self.init(delivery: .none, detail: "The file has no sound")
        case .droppedNoPipeline: self.init(delivery: .none, detail: "The engine could not deliver this track")
        case .streamCopy, .playerManaged: self.init(delivery: .untouched, detail: label)
        case .decoded: self.init(delivery: .decoded, detail: label)
        case .bridged:
            guard !label.isEmpty else { return nil }
            if label.contains("EAC3 bridge") { self.init(delivery: .reencoded, detail: label)
            } else if !label.contains(" bridge") { self.init(delivery: .heights, detail: label)
            } else { self.init(delivery: track?.isLossless == true ? .lossless : .decoded, detail: label) }
        }
    }
}

extension PlayState {
    init(_ phase: PlaybackPhase) {
        switch phase {
        case .idle: self = .idle
        case .loading: self = .loading
        case .playing: self = .playing
        case .paused: self = .paused
        case .seeking: self = .seeking
        case .rebuffering, .stalled: self = .waiting
        case .ended: self = .ended
        case .error: self = .error
        }
    }
}

extension ErrorKind {
    init(_ kind: PlaybackErrorKind) {
        switch kind {
        case .sourceOpenFailed, .customSourceProbeFailed, .sourceRefused, .sourceCertificateRejected:
            self = .cannotOpen
        case .dolbyVisionRequiresHardware, .noPlayableTrackWithinBudget, .encryptedWithoutKey, .decryptionFailed,
             .audioBridgeProducedNoOutput, .hlsFormatUnsupported:
            self = .unsupported
        case .vodSourceFailed, .softwarePipelineFailed, .reloadFailed, .audioTrackSwitchFailed, .liveSourceUnavailable:
            self = .interrupted
        default: self = .other
        }
    }
}
