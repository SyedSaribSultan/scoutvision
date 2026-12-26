// Turns the engine's subtitle cues into the contract's, and pictures into PNG data URLs.
import AetherEngine
import Foundation
import ImageIO
import UniformTypeIdentifiers

/// One per subtitle slot. Works on its own queue, because a PNG takes milliseconds the main thread needs.
final class CueConverter: @unchecked Sendable {
    private let queue = DispatchQueue(label: "scoutvision.cues", qos: .userInitiated)
    /// Finished pictures by cue id. Only touched on the queue.
    private var pictures: [Int: String] = [:]

    /// `shift` is added to every time. `frame` is the coded size of the video picture.
    func convert(_ cues: [SubtitleCue], shift: Double, frame: CGSize, done: @escaping @MainActor ([Cue]) -> Void) {
        queue.async { [self] in
            var kept: [Int: String] = [:]
            let converted = cues.compactMap { cue -> Cue? in
                guard let body = body(of: cue, frame: frame, kept: &kept) else { return nil }
                return Cue(id: cue.id, start: cue.startTime + shift, end: cue.endTime + shift, body: body)
            }
            pictures = kept
            DispatchQueue.main.async { MainActor.assumeIsolated { done(converted) } }
        }
    }

    /// Cue ids start over with a new film.
    func forget() { queue.async { [self] in pictures = [:] } }

    private func body(of cue: SubtitleCue, frame: CGSize, kept: inout [Int: String]) -> CueBody? {
        switch cue.body {
        case .text(let text): return .text(runs: [TextRun(text: text)], align: Self.align(cue.placement))
        case .richText(let runs): return .text(runs: runs.map(TextRun.init), align: Self.align(cue.placement))
        case .image(let image):
            guard let src = pictures[cue.id] ?? Self.dataURL(image.cgImage) else { return nil }
            kept[cue.id] = src
            return .picture(src: src, box: Self.box(image, frame: frame))
        }
    }

    /// The contract has the nine numpad places only. A cue pinned to a point goes to the place it is nearest to.
    private static func align(_ placement: SubtitleTextPlacement?) -> Int {
        guard let point = placement?.position else { return placement?.alignment ?? 2 }
        let column = point.x < 1 / 3 ? 1 : point.x > 2 / 3 ? 3 : 2
        return column + (point.y < 1 / 3 ? 6 : point.y > 2 / 3 ? 0 : 3)
    }

    private static func dataURL(_ image: CGImage) -> String? {
        let data = NSMutableData()
        guard let file = CGImageDestinationCreateWithData(data, UTType.png.identifier as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(file, image, nil)
        guard CGImageDestinationFinalize(file) else { return nil }
        return "data:image/png;base64," + data.base64EncodedString()
    }

    /// The disc places a cue on its own canvas, often 16:9, while the film may be cropped to a wider shape.
    /// The canvas has the film's width and is centred on it, so its height reaches past the picture.
    /// A cue written into the black bar is moved inside: the interface only draws within the picture.
    static func box(_ image: SubtitleImage, frame: CGSize) -> CGRect {
        var box = image.position
        let canvas = image.canvasSize
        if canvas.width > 0, canvas.height > 0, frame.width > 0, frame.height > 0 {
            let height = canvas.height * frame.width / canvas.width / frame.height
            box.origin.y = 0.5 + (box.origin.y - 0.5) * height
            box.size.height *= height
        }
        box.origin.x = max(0, min(box.origin.x, 1 - box.width))
        box.origin.y = max(0, min(box.origin.y, 1 - box.height))
        return box
    }
}

private extension TextRun {
    init(_ run: SubtitleTextRun) {
        let color = run.color.map { String(format: "#%02X%02X%02X", $0.r, $0.g, $0.b) }
        self.init(text: run.text, bold: run.isBold, italic: run.isItalic, underline: run.isUnderlined, color: color)
    }
}
