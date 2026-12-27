import CoreImage
import CoreImage.CIFilterBuiltins
import SwiftUI

/// What stands in the code on a box: the inventory number, trimmed, as plain
/// bytes. Labels that are already glued on say the same — do not change this.
enum LabelCode {
    /// Nil: no code. An umlaut would be read back as something else, because
    /// readers guess the encoding; no code is better than a wrong one. And the
    /// name is no substitute for the number: it is not unique.
    static func content(for inventoryNumber: String?) -> String? {
        guard let number = inventoryNumber?.nonBlank, number.utf8.count <= 106,
            number.unicodeScalars.allSatisfy({ (0x20...0x7e).contains($0.value) })
        else { return nil }
        return number
    }

    private static let context = CIContext(options: [.useSoftwareRenderer: true])

    /// The dark modules, row by row, without a quiet zone.
    static func modules(_ content: String) -> [[Bool]] {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(content.utf8)
        filter.correctionLevel = "M"
        guard let image = filter.outputImage else { return [] }
        let side = Int(image.extent.width)
        var pixels = [UInt8](repeating: 255, count: side * side)
        context.render(
            image, toBitmap: &pixels, rowBytes: side, bounds: image.extent, format: .L8,
            colorSpace: CGColorSpaceCreateDeviceGray())
        let rows = (0..<side).map { row in (0..<side).map { pixels[row * side + $0] < 128 } }
        // CoreImage adds a border of one module; ours is four, as the norm wants.
        return rows.dropFirst().dropLast().map { Array($0.dropFirst().dropLast()) }
    }
}

/// The code as lines, not as a picture: sharp at any size, on any printer.
struct LabelCodeShape: Shape {
    static let quietZone = 4
    let modules: [[Bool]]

    func path(in rect: CGRect) -> Path {
        var path = Path()
        guard !modules.isEmpty else { return path }
        let module = min(rect.width, rect.height) / CGFloat(modules.count + 2 * Self.quietZone)
        for (row, line) in modules.enumerated() {
            var column = 0
            while column < line.count {
                guard line[column] else {
                    column += 1
                    continue
                }
                // Neighbours in one stroke, or hairlines show between them.
                let start = column
                while column < line.count, line[column] { column += 1 }
                path.addRect(
                    CGRect(
                        x: rect.minX + CGFloat(start + Self.quietZone) * module,
                        y: rect.minY + CGFloat(row + Self.quietZone) * module,
                        width: CGFloat(column - start) * module, height: module))
            }
        }
        return path
    }
}

/// How the labels lie on the paper. Measures in millimetres, as on the packet.
struct LabelFormat: Identifiable, Equatable, Sendable {
    let id: String
    let title: String
    let columns: Int
    let rows: Int
    let width: CGFloat
    let height: CGFloat
    var left: CGFloat = 0
    var top: CGFloat = 0
    var gap: CGFloat = 0
    /// Lines to cut along, on ordinary paper.
    var hasLines = false

    var perPage: Int { columns * rows }

    static let all: [LabelFormat] = [
        LabelFormat(
            id: "schneiden", title: /* t */ "Normales Papier, zum Ausschneiden", columns: 3, rows: 7, width: 60,
            height: 38, left: 15, top: 15.5, hasLines: true),
        LabelFormat(id: "70x37", title: /* t */ "Etikettenbogen 70 × 37 mm (24 Stück)", columns: 3, rows: 8, width: 70, height: 37, top: 0.5),
        LabelFormat(
            id: "63x38", title: /* t */ "Etikettenbogen 63,5 × 38,1 mm (21 Stück)", columns: 3, rows: 7, width: 63.5,
            height: 38.1, left: 7.2, top: 15.1, gap: 2.5),
        LabelFormat(
            id: "99x38", title: /* t */ "Etikettenbogen 99,1 × 38,1 mm (14 Stück)", columns: 2, rows: 7, width: 99.1,
            height: 38.1, left: 4.7, top: 15.1, gap: 2.5),
    ]

    /// Where a label lies, in points.
    func frame(at index: Int) -> CGRect {
        let point = 72 / 25.4
        let column = CGFloat(index % columns)
        let row = CGFloat(index / columns)
        return CGRect(
            x: (left + column * (width + gap)) * point, y: (top + row * height) * point, width: width * point,
            height: height * point)
    }
}

struct LabelContent: Identifiable, Equatable {
    let id: Int
    let number: String?
    let name: String
    let location: String?
    let code: String?

    init(_ item: ItemSummary) {
        id = item.id
        number = item.inventoryNumber?.nonBlank
        name = item.name
        location = item.storageLocation?.nonBlank
        code = LabelCode.content(for: item.inventoryNumber)
    }
}

/// The labels, spread over sheets.
struct LabelSheet {
    let format: LabelFormat
    let count: Int
    let withCode: Int
    /// Nil: a place that is already used up.
    let pages: [[LabelContent?]]

    init(items: [ItemSummary], format: LabelFormat, skipped: Int = 0) {
        let labels = items.map(LabelContent.init)
        self.format = format
        count = labels.count
        withCode = labels.count { $0.code != nil }
        pages = (Array(repeating: nil, count: min(skipped, format.perPage - 1)) + labels).pages(of: format.perPage)
    }

    @MainActor var document: PrintDocument {
        PrintDocument(title: t("Etiketten"), pages: pages.map { AnyView(LabelPage(labels: $0, format: format)) })
    }
}
