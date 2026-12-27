import SwiftUI

/// The data sheet on A4, over as many pages as it needs.
@MainActor
enum DataSheetPaper {
    private nonisolated static let size: CGFloat = 9.5
    private static let gap: CGFloat = 20

    static func document(_ sheet: DataSheet, picture: CGImage?, landscape: Bool) -> PrintDocument {
        let width = Paper.contentWidth(landscape: landscape)
        var blocks: [PaperBlock] = []
        if let picture { blocks.append(self.picture(picture, width: width, height: landscape ? 200 : 250)) }
        for section in sheet.sections {
            blocks.append(.gap(12))
            blocks.append(heading(section.title))
            blocks += rows(section.rows, width: width, columns: landscape ? 3 : 2)
            if let text = section.text { blocks += self.text(text, width: width) }
        }
        return Paper.document(
            title: sheet.title, subtitle: sheet.badges.map { "\($0.label): \($0.value)" }.joined(separator: " · "),
            blocks: blocks, landscape: landscape)
    }

    private static func picture(_ image: CGImage, width: CGFloat, height: CGFloat) -> PaperBlock {
        let factor = min(width / CGFloat(max(image.width, 1)), height / CGFloat(max(image.height, 1)))
        let size = CGSize(width: CGFloat(image.width) * factor, height: CGFloat(image.height) * factor)
        return PaperBlock(
            height: size.height,
            view: AnyView(
                Image(decorative: image, scale: 1).resizable().frame(width: size.width, height: size.height)
                    .frame(width: width)))
    }

    private static func heading(_ title: String) -> PaperBlock {
        PaperBlock(
            height: 20, keepsWithNext: true,
            view: AnyView(Text(title).font(.system(size: 11, weight: .semibold)).lineLimit(1)))
    }

    private static func text(_ text: String, width: CGFloat) -> [PaperBlock] {
        Paper.lines(text, width: width, size: size).map { line in
            PaperBlock(height: Paper.lineHeight(size), view: AnyView(PaperLines(lines: [line], size: size)))
        }
    }

    private struct Cell: Identifiable {
        let id: Int
        let label: [String]
        let value: [String]
        let isTotal: Bool

        var height: CGFloat { CGFloat(max(label.count, value.count)) * Paper.lineHeight(size) + 5 }
    }

    /// Caption left, value right, in columns; a value too long for that gets
    /// the whole width and may run over the end of the page.
    private static func rows(_ rows: [DataSheet.Row], width: CGFloat, columns: Int) -> [PaperBlock] {
        let cellWidth = (width - CGFloat(columns - 1) * gap) / CGFloat(columns)
        var blocks: [PaperBlock] = []
        var line: [Cell] = []
        func finishLine() {
            guard !line.isEmpty else { return }
            blocks.append(block(line, cellWidth: cellWidth))
            line = []
        }
        for row in rows {
            let cell = cell(row, width: cellWidth)
            if max(cell.value.count, cell.label.count) > 6 {
                finishLine()
                blocks += text("\(row.label): \(row.value)", width: width)
            } else {
                line.append(cell)
                if line.count == columns { finishLine() }
            }
        }
        finishLine()
        return blocks
    }

    private static func cell(_ row: DataSheet.Row, width: CGFloat) -> Cell {
        let weight: NSFont.Weight = row.isTotal ? .semibold : .regular
        // One point more than measured: digits of equal width are a bit wider.
        let wanted = Paper.width(row.value, size: size, weight: weight) + 1
        let valueWidth = min(wanted, width * 0.55)
        return Cell(
            id: row.id, label: Paper.lines(row.label, width: width - valueWidth - 8, size: size, weight: weight),
            value: Paper.lines(row.value, width: valueWidth, size: size, weight: weight), isTotal: row.isTotal)
    }

    private static func block(_ cells: [Cell], cellWidth: CGFloat) -> PaperBlock {
        let height = cells.map(\.height).max() ?? 0
        return PaperBlock(
            height: height + 2,
            view: AnyView(
                HStack(alignment: .top, spacing: gap) {
                    ForEach(cells) { cell in
                        HStack(alignment: .top, spacing: 0) {
                            PaperLines(lines: cell.label, size: size, weight: cell.isTotal ? .semibold : .regular)
                                .foregroundStyle(.black.opacity(cell.isTotal ? 1 : 0.6))
                            Spacer(minLength: 0)
                            PaperLines(
                                lines: cell.value, size: size, weight: cell.isTotal ? .semibold : .regular,
                                alignment: .trailing)
                        }
                        .frame(width: cellWidth, height: height, alignment: .top)
                        .overlay(alignment: .bottom) { Rectangle().fill(.black.opacity(0.15)).frame(height: 0.5) }
                    }
                }))
    }
}
