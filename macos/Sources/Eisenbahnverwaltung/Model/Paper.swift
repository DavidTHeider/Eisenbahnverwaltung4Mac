import AppKit
import SwiftUI

/// A piece of a printed page whose height is known before it is drawn.
struct PaperBlock {
    let height: CGFloat
    /// A heading at the foot of a page belongs on the next one.
    var keepsWithNext = false
    /// Falls away at the top of a page.
    var isGap = false
    let view: AnyView

    static func gap(_ height: CGFloat) -> PaperBlock {
        PaperBlock(height: height, isGap: true, view: AnyView(Color.clear))
    }
}

/// Breaks text into lines and blocks into pages, by calculation. What is
/// calculated cannot be cut off by the edge of the paper.
enum Paper {
    static func lineHeight(_ size: CGFloat) -> CGFloat { (size * 1.3).rounded(.up) }

    static func width(_ text: String, size: CGFloat, weight: NSFont.Weight = .regular) -> CGFloat {
        NSAttributedString(string: text, attributes: [.font: NSFont.systemFont(ofSize: size, weight: weight)])
            .size().width.rounded(.up)
    }

    /// The lines of a text at a width. Words longer than a line are broken.
    static func lines(_ text: String, width: CGFloat, size: CGFloat, weight: NSFont.Weight = .regular) -> [String] {
        let font = NSFont.systemFont(ofSize: size, weight: weight)
        let paragraphs = text.replacingOccurrences(of: "\r\n", with: "\n").components(separatedBy: .newlines)
        return paragraphs.flatMap { paragraph -> [String] in
            let whole = NSAttributedString(string: paragraph, attributes: [.font: font])
            guard whole.length > 0 else { return [""] }
            let typesetter = CTTypesetterCreateWithAttributedString(whole)
            var lines: [String] = []
            var start = 0
            while start < whole.length {
                let length = max(CTTypesetterSuggestLineBreak(typesetter, start, Double(width)), 1)
                let line = (paragraph as NSString).substring(with: NSRange(location: start, length: length))
                lines.append(line.trimmingCharacters(in: .whitespaces))
                start += length
            }
            return lines
        }
    }

    static func pages(_ blocks: [PaperBlock], height: CGFloat) -> [[PaperBlock]] {
        var pages: [[PaperBlock]] = [[]]
        var used: CGFloat = 0
        for (index, block) in blocks.enumerated() {
            var needed = block.height
            if block.keepsWithNext, index + 1 < blocks.count { needed += blocks[index + 1].height }
            if used + needed > height, !(pages.last ?? []).isEmpty {
                pages.append([])
                used = 0
            }
            if block.isGap, used == 0 { continue }
            pages[pages.count - 1].append(block)
            used += block.height
        }
        if pages.count > 1, pages.last?.isEmpty == true { pages.removeLast() }
        return pages
    }

    /// What `PrintPage` takes for itself: margins, foot, spacing and heading.
    @MainActor
    static func frameHeight(title: String, subtitle: String, width: CGFloat) -> CGFloat {
        2 * PrintPage<EmptyView>.margin + 46
            + CGFloat(lines(title, width: width, size: 16, weight: .semibold).count) * 20
            + CGFloat(lines(subtitle, width: width, size: 9).count) * 12
    }

    /// The finished pages, with the heading every printed page has.
    @MainActor
    static func document(title: String, subtitle: String, blocks: [PaperBlock], landscape: Bool = false) -> PrintDocument {
        let size = PrintDocument(title: title, landscape: landscape, pages: []).size
        let width = contentWidth(landscape: landscape)
        let pages = pages(blocks, height: size.height - frameHeight(title: title, subtitle: subtitle, width: width))
        return PrintDocument(
            title: title, landscape: landscape,
            pages: pages.enumerated().map { index, blocks in
                AnyView(
                    PrintPage(title: title, subtitle: subtitle, number: index + 1, count: pages.count) {
                        VStack(alignment: .leading, spacing: 0) {
                            ForEach(blocks.indices, id: \.self) { index in
                                blocks[index].view.frame(width: width, height: blocks[index].height, alignment: .topLeading)
                            }
                        }
                    })
            })
    }

    @MainActor
    static func contentWidth(landscape: Bool) -> CGFloat {
        PrintDocument(title: "", landscape: landscape, pages: []).size.width - 2 * PrintPage<EmptyView>.margin
    }
}

/// Lines that were broken by calculation, drawn exactly as calculated.
struct PaperLines: View {
    let lines: [String]
    let size: CGFloat
    var weight = Font.Weight.regular
    var alignment = HorizontalAlignment.leading

    var body: some View {
        VStack(alignment: alignment, spacing: 0) {
            ForEach(lines.indices, id: \.self) { index in
                Text(lines[index]).font(.system(size: size, weight: weight)).lineLimit(1).fixedSize()
                    .frame(height: Paper.lineHeight(size))
            }
        }
    }
}
