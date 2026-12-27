import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

/// Pictures for paper. They are kept as small JPEGs until a page is drawn, and
/// go into the PDF that way: a catalogue of five thousand pieces would
/// otherwise take gigabytes.
@MainActor
enum PrintPictures {
    /// Image id to picture. What is missing or unreadable is left out.
    static func load(_ ids: [Int], kernel: Kernel, pixels: Int) async -> [Int: CGImage] {
        await withTaskGroup(of: (Int, CGImage?).self) { group in
            var found: [Int: CGImage] = [:]
            var waiting = ids.makeIterator()
            func next() {
                guard let id = waiting.next() else { return }
                group.addTask {
                    guard let path = try? await kernel.mediaPath(.image, id) else { return (id, nil) }
                    return (id, await reduced(path, pixels: pixels))
                }
            }
            for _ in 0..<8 { next() }
            for await (id, image) in group {
                found[id] = image
                next()
            }
            return found
        }
    }

    @concurrent
    private nonisolated static func reduced(_ path: String, pixels: Int) async -> CGImage? {
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: pixels,
        ]
        let data = NSMutableData()
        guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, nil),
            let small = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary),
            let target = CGImageDestinationCreateWithData(data, UTType.jpeg.identifier as CFString, 1, nil)
        else { return nil }
        CGImageDestinationAddImage(target, onWhite(small), [kCGImageDestinationLossyCompressionQuality: 0.85] as CFDictionary)
        guard CGImageDestinationFinalize(target), let provider = CGDataProvider(data: data) else { return nil }
        return CGImage(
            jpegDataProviderSource: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
    }

    /// JPEG knows no transparency and would turn it black.
    private nonisolated static func onWhite(_ image: CGImage) -> CGImage {
        guard ![.none, .noneSkipFirst, .noneSkipLast].contains(image.alphaInfo),
            let context = CGContext(
                data: nil, width: image.width, height: image.height, bitsPerComponent: 8, bytesPerRow: 0,
                space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
        else { return image }
        let place = CGRect(x: 0, y: 0, width: image.width, height: image.height)
        context.setFillColor(.white)
        context.fill(place)
        context.draw(image, in: place)
        return context.makeImage() ?? image
    }
}
