import SwiftUI

/// The stock of a layout on paper: every piece with its role, and the count by
/// kind — the shopping list for the next fair.
@MainActor
enum LayoutPaper {
    /// In points: what a page holds below its heading, and what a line takes.
    private static let room: CGFloat = 660
    private static let pieceHeight: CGFloat = 25
    private static let kindHeight: CGFloat = 15.5
    private static let kindHeading: CGFloat = 55

    private struct Page {
        var pieces: [LayoutItem] = []
        var kinds: [PartsLine] = []
    }

    static func document(_ layout: Layout, contents: [LayoutItem], kinds: [PartsLine], sums: String) -> PrintDocument {
        let title = t("Bestand der Anlage „{name}“", ["name": layout.name])
        let subtitle = [layout.kind, layout.description?.nonBlank, sums].compactMap { $0 }.joined(separator: " — ")
        let pages = split(contents, kinds)
        return PrintDocument(
            title: title,
            pages: pages.enumerated().map { index, page in
                AnyView(
                    PrintPage(title: title, subtitle: subtitle, number: index + 1, count: pages.count) {
                        if !page.pieces.isEmpty { Pieces(pieces: page.pieces, height: pieceHeight) }
                        if !page.kinds.isEmpty { Kinds(kinds: page.kinds) }
                    })
            })
    }

    /// The count goes below the pieces if it fits there as a whole.
    private static func split(_ pieces: [LayoutItem], _ kinds: [PartsLine]) -> [Page] {
        var pages = pieces.pages(of: Int(room / pieceHeight)).map { Page(pieces: $0) }
        guard !kinds.isEmpty, let last = pages.last else { return pages }
        let needed = CGFloat(kinds.count) * kindHeight + kindHeading
        if CGFloat(last.pieces.count) * pieceHeight + needed <= room {
            pages[pages.count - 1].kinds = kinds
        } else {
            pages += kinds.pages(of: Int((room - kindHeading) / kindHeight)).map { Page(kinds: $0) }
        }
        return pages
    }

    private struct Pieces: View {
        let pieces: [LayoutItem]
        let height: CGFloat

        var body: some View {
            VStack(spacing: 0) {
                line(Text(t("Stück")), Text(t("Notiz")), t("Rolle"), t("Anzahl")).fontWeight(.semibold).padding(.bottom, 4)
                Rectangle().fill(.black).frame(height: 0.5)
                ForEach(pieces) { piece in
                    line(name(piece.item), Text(piece.notes ?? ""), piece.role.label, Format.decimal(piece.quantity))
                        .frame(height: height - 0.5)
                    Rectangle().fill(.black.opacity(0.2)).frame(height: 0.5)
                }
            }
            .font(.system(size: 9))
        }

        private func name(_ item: Item) -> Text {
            guard let maker = item.text("manufacturer") else { return Text(item.name) }
            return Text("\(Text(item.name))\n\(Text(maker).font(.system(size: 7.5)).foregroundStyle(.secondary))")
        }

        private func line(_ name: Text, _ note: Text, _ role: String, _ count: String) -> some View {
            HStack(spacing: 10) {
                name.lineLimit(2).frame(maxWidth: .infinity, alignment: .leading)
                note.lineLimit(2).minimumScaleFactor(0.8).frame(maxWidth: .infinity, alignment: .leading)
                Text(role).frame(width: 64, alignment: .leading)
                Text(count).monospacedDigit().frame(width: 44, alignment: .trailing)
            }
        }
    }

    private struct Kinds: View {
        let kinds: [PartsLine]

        var body: some View {
            VStack(alignment: .leading, spacing: 8) {
                Text(t("Nach Bauart zusammengezählt")).font(.system(size: 11, weight: .semibold))
                PrintTable(
                    headings: [t("Bauart")] + LayoutRole.allCases.map(\.label),
                    rows: kinds.map { line in
                        [line.label] + LayoutRole.allCases.map { Format.decimal(line.count($0)) }
                    }, trailing: [1, 2, 3])
            }
            .padding(.top, 10)
        }
    }
}
