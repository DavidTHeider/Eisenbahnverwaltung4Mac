import CoreImage.CIFilterBuiltins
import SwiftUI

/// A QR code as its modules, drawn as areas and not as an enlarged picture:
/// the edges stay sharp at every size.
struct QRCode: Equatable {
    let side: Int
    /// Row by row from the top, true is black.
    private let modules: [Bool]

    init?(_ text: String) {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(text.utf8)
        filter.correctionLevel = "M"
        guard let output = filter.outputImage,
            let image = CIContext().createCGImage(output, from: output.extent),
            image.width == image.height
        else { return nil }
        side = image.width
        var pixels = [UInt8](repeating: 255, count: side * side)
        let size = side
        let isDrawn = pixels.withUnsafeMutableBytes { bytes in
            guard
                let context = CGContext(
                    data: bytes.baseAddress, width: size, height: size, bitsPerComponent: 8, bytesPerRow: size,
                    space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue)
            else { return false }
            context.draw(image, in: CGRect(x: 0, y: 0, width: size, height: size))
            return true
        }
        guard isDrawn else { return nil }
        modules = pixels.map { $0 < 128 }
    }

    /// The black areas, `step` points per module.
    func path(step: CGFloat) -> Path {
        Path { path in
            for (index, isBlack) in modules.enumerated() where isBlack {
                path.addRect(
                    CGRect(x: CGFloat(index % side) * step, y: CGFloat(index / side) * step, width: step, height: step))
            }
        }
    }
}

struct QRCodeView: View {
    private let code: QRCode?
    private let side: CGFloat

    init(text: String, side: CGFloat = 200) {
        code = QRCode(text)
        self.side = side
    }

    var body: some View {
        if let code {
            // Whole points per module, so no edge falls between two pixels.
            let step = max(1, (side / CGFloat(code.side)).rounded(.down))
            code.path(step: step)
                .fill(.black, style: FillStyle(antialiased: false))
                .frame(width: CGFloat(code.side) * step, height: CGFloat(code.side) * step)
                // Cameras need the white edge, in dark mode too.
                .padding(step * 3)
                .background(.white, in: .rect(cornerRadius: 6))
        }
    }
}
