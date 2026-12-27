import AppKit
import ImageIO
import SwiftUI

/// Pictures of the collection, scaled down off the main thread and kept while
/// they are of use. A photo of twelve megapixels never gets into the window.
@MainActor
final class ImageStore {
    private let kernel: Kernel
    private let cache = NSCache<NSString, NSImage>()

    init(kernel: Kernel) {
        self.kernel = kernel
        cache.totalCostLimit = 128 * 1024 * 1024
    }

    /// Which filling of the cache this is. A picture asked for before it was
    /// emptied may belong to a record that has given its number away.
    private var filling = 0

    func clear() {
        filling += 1
        cache.removeAllObjects()
    }

    func cached(_ id: Int, points: CGFloat) -> NSImage? { cache.object(forKey: key(id, points)) }

    /// Nil when the file is missing or no picture.
    func image(_ id: Int, points: CGFloat) async -> NSImage? {
        if let known = cached(id, points: points) { return known }
        let mine = filling
        guard let path = try? await kernel.mediaPath(.image, id), !Task.isCancelled else { return nil }
        let pixels = points * (NSScreen.main?.backingScaleFactor ?? 2)
        guard let image = await Self.load(path, pixels: pixels) else { return nil }
        let result = NSImage(cgImage: image, size: .zero)
        guard mine == filling else { return nil }
        cache.setObject(result, forKey: key(id, points), cost: image.width * image.height * 4)
        return result
    }

    private func key(_ id: Int, _ points: CGFloat) -> NSString { "\(id)@\(Int(points))" as NSString }

    @concurrent
    private nonisolated static func load(_ path: String, pixels: CGFloat) async -> CGImage? {
        let url = URL(fileURLWithPath: path) as CFURL
        guard let source = CGImageSourceCreateWithURL(url, [kCGImageSourceShouldCache: false] as CFDictionary)
        else { return nil }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceShouldCacheImmediately: true,
            kCGImageSourceThumbnailMaxPixelSize: Int(pixels),
        ]
        return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
    }
}

/// A picture of the collection. Without one, or while it loads, a quiet
/// placeholder of the same size stands there and nothing jumps.
struct MediaImage: View {
    enum Fit { case fit, fill }

    let id: Int?
    /// Longest side in points, for scaling down.
    let points: CGFloat
    var fit = Fit.fit
    /// Called when a picture is recorded but cannot be shown.
    var onFailure: (() -> Void)?

    @Environment(AppModel.self) private var app
    @State private var image: NSImage?

    var body: some View {
        ZStack {
            if let image {
                Image(nsImage: image)
                    .resizable()
                    .aspectRatio(contentMode: fit == .fit ? .fit : .fill)
            } else {
                Rectangle().fill(.quaternary.opacity(0.5))
                Image(systemName: "photo").foregroundStyle(.tertiary).imageScale(.large)
            }
        }
        .accessibilityHidden(true)
        .task(id: id) {
            guard let id else {
                image = nil
                return
            }
            image = app.images.cached(id, points: points)
            guard image == nil else { return }
            let loaded = await app.images.image(id, points: points)
            guard !Task.isCancelled else { return }
            image = loaded
            if loaded == nil { onFailure?() }
        }
    }
}
