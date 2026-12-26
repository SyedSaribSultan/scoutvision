// Small pictures of a film, for its cards.
import AetherEngine
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

enum Still {
    private static let width = 544.0
    /// The average brightness, 0 to 255, from which one can tell what a small picture shows.
    private static let enoughLight = 45.0
    private struct Failure: LocalizedError { let errorDescription: String? }

    /// Where a film was left, from the nearest keyframe. The exact picture can take a second in 4K, and
    /// quitting and the library wait for this one. Blocks.
    static func write(path: String, seconds: Double, to output: String) throws {
        guard FileManager.default.fileExists(atPath: path) else { throw Failure(errorDescription: "The file is no longer there.") }
        try save(withoutBars(keyframe(path: path, seconds: seconds, width: Int(width))), to: output)
    }

    /// A picture that stands for the whole film: past the logos, before anything is given away, and not a dark one.
    static func writeCover(path: String, duration: Double, to output: String) throws {
        var best: (image: CGImage, light: Double)?
        for part in [0.2, 0.25, 0.31, 0.38, 0.46] {
            guard let image = image(path: path, seconds: duration * part) else { continue }
            let light = Pixels(image).light
            if light > best?.light ?? -1 { best = (image, light) }
            if light >= enoughLight { break }
        }
        guard let best else { throw Failure(errorDescription: "No picture could be made.") }
        try save(best.image, to: output)
    }

    private static let previews = Previews()

    /// A tiny picture for the timeline.
    static func writePreview(path: String, seconds: Double, to output: String) throws {
        try save(keyframe(path: path, seconds: seconds, width: 320), to: output)
    }

    /// The nearest keyframe comes at once. The file stays open between two pictures of the same film,
    /// and closes by itself when nobody asks for a while.
    private static func keyframe(path: String, seconds: Double, width: Int) throws -> CGImage {
        final class Result: @unchecked Sendable { var image: CGImage? }
        let result = Result(), done = DispatchSemaphore(value: 0)
        Task.detached(priority: .userInitiated) {
            result.image = await previews.image(path: path, seconds: seconds, width: width)
            done.signal()
        }
        done.wait()
        guard let image = result.image else { throw Failure(errorDescription: "No picture could be made at \(seconds) s.") }
        return image
    }

    private actor Previews {
        private var path = ""
        private var extractor: FrameExtractor?

        func image(path: String, seconds: Double, width: Int) async -> CGImage? {
            if path != self.path {
                let old = extractor
                self.path = path
                extractor = FrameExtractor(url: URL(fileURLWithPath: path))
                await old?.shutdown()
            }
            return await extractor?.thumbnail(at: max(0, seconds), maxWidth: width)
        }
    }

    private static func save(_ image: CGImage, to output: String) throws {
        // Renamed when complete, so nobody ever reads half a picture.
        let unfinished = output + ".\(UUID().uuidString).part"
        defer { unlink(unfinished) }
        guard let file = CGImageDestinationCreateWithURL(
            URL(fileURLWithPath: unfinished) as CFURL, UTType.jpeg.identifier as CFString, 1, nil)
        else { throw Failure(errorDescription: "The picture could not be written.") }
        CGImageDestinationAddImage(file, image, [kCGImageDestinationLossyCompressionQuality: 0.8] as CFDictionary)
        guard CGImageDestinationFinalize(file), rename(unfinished, output) == 0 else {
            throw Failure(errorDescription: "The picture could not be written.")
        }
    }

    /// Blocks. Opens the file a second time and decodes at low priority, so a film that plays goes on undisturbed.
    /// The engine turns HDR and Dolby Vision into ordinary colours.
    private static func image(path: String, seconds: Double) -> CGImage? {
        final class Result: @unchecked Sendable { var image: CGImage? }
        let result = Result(), done = DispatchSemaphore(value: 0)
        let extractor = FrameExtractor(url: URL(fileURLWithPath: path))
        // Time is the real limit. The others only have to allow a long stretch between keyframes of a 4K disc.
        let limits = ProbeLimits(maxInputBytes: 1 << 30, maxPackets: 100_000, maxPacketBytes: 1 << 26, timeBudget: 9)
        Task.detached(priority: .utility) {
            result.image = await extractor.boundedSnapshot(
                at: seconds, maxSize: CGSize(width: width, height: 4 * width), limits: limits, cancellation: .init())?.image
            done.signal()
            await extractor.shutdown()
        }
        done.wait()
        return result.image.map(withoutBars)
    }

    private static func withoutBars(_ image: CGImage) -> CGImage {
        Pixels(image).withoutBars.flatMap(image.cropping) ?? image
    }
}

/// The brightness of every pixel, 0 to 255.
private struct Pixels {
    private let width: Int, height: Int
    private var values: [UInt8]

    init(_ image: CGImage) {
        (width, height) = (image.width, image.height)
        values = [UInt8](repeating: 0, count: width * height)
        values.withUnsafeMutableBytes { bytes in
            let context = CGContext(
                data: bytes.baseAddress, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width,
                space: CGColorSpace(name: CGColorSpace.genericGrayGamma2_2)!, bitmapInfo: CGImageAlphaInfo.none.rawValue)
            context?.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
        }
    }

    var light: Double { Double(values.reduce(0) { $0 + Int($1) }) / Double(max(1, values.count)) }

    /// The picture inside its black bars, or nil when it has none.
    /// Bars come in equal pairs. Anything else that is black at an edge belongs to the scene.
    var withoutBars: CGRect? {
        let isBlack = { (value: UInt8) in value < 8 }
        let rows = (0..<height).map { y in values[y * width..<(y + 1) * width].allSatisfy(isBlack) }
        let columns = (0..<width).map { x in stride(from: x, to: values.count, by: width).allSatisfy { isBlack(values[$0]) } }
        let (top, side) = (bar(rows), bar(columns))
        guard top + side > 0 else { return nil }
        return CGRect(x: side, y: top, width: width - 2 * side, height: height - 2 * top)
    }

    private func bar(_ lines: [Bool]) -> Int {
        let (first, last) = (lines.prefix { $0 }.count, lines.reversed().prefix { $0 }.count)
        // One line more, because the edge of a bar is blurred.
        return min(first, last) > 2 && abs(first - last) <= 4 && first < lines.count / 3 ? max(first, last) + 1 : 0
    }
}
