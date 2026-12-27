import SwiftUI

/// The catalogue on paper: what an insurance or a buyer asks for.
@MainActor
enum CataloguePaper {
    private static let columns = 3
    private static let rows = 4

    static func document(
        _ items: [ItemSummary], pictures: [Int: CGImage], showsPrices: Bool, caption: @escaping (String) -> String
    ) -> PrintDocument {
        let sum = PriceSum(items.map(\.collectorValue))
        // Without a date it proves nothing: today's would look like that of 2019.
        let subtitle = t(
            "Stand: {datum} · {anzahl} Datensätze",
            ["datum": Format.date(Dates.today), "anzahl": Format.decimal(items.count)])
        let pages = items.pages(of: columns * rows)
        return PrintDocument(
            title: t("Katalog"),
            pages: pages.enumerated().map { index, items in
                AnyView(
                    PrintPage(title: t("Katalog"), subtitle: subtitle, number: index + 1, count: pages.count) {
                        Page(
                            items: items, pictures: pictures,
                            showsPrices: showsPrices, numberCaption: caption("inventory_number"))
                        if showsPrices, index == pages.count - 1 {
                            VStack(alignment: .leading, spacing: 1) {
                                Text(t("Sammlerwert insgesamt: {betrag}", ["betrag": Format.euro(sum.total)]))
                                    .font(.system(size: 10, weight: .semibold))
                                Text(Format.missingNote(sum.missing)).font(.system(size: 8))
                            }
                        }
                    })
            })
    }

    private struct Page: View {
        let items: [ItemSummary]
        let pictures: [Int: CGImage]
        let showsPrices: Bool
        let numberCaption: String

        var body: some View {
            Grid(horizontalSpacing: 12, verticalSpacing: 10) {
                ForEach(Array(items.pages(of: columns).enumerated()), id: \.offset) { _, line in
                    GridRow {
                        ForEach(line) { item in
                            Entry(
                                item: item, picture: pictures[item.id], showsPrice: showsPrices,
                                numberCaption: numberCaption)
                        }
                        ForEach(line.count..<columns, id: \.self) { _ in Color.clear.frame(height: 1) }
                    }
                }
            }
        }
    }

    private struct Entry: View {
        let item: ItemSummary
        let picture: CGImage?
        let showsPrice: Bool
        let numberCaption: String

        var body: some View {
            VStack(alignment: .leading, spacing: 2) {
                ZStack {
                    if let picture {
                        Image(decorative: picture, scale: 1).resizable().aspectRatio(contentMode: .fit)
                    } else {
                        Rectangle().strokeBorder(.black.opacity(0.25), style: .init(lineWidth: 0.5, dash: [3]))
                        Text(t("Kein Bild")).font(.system(size: 8)).foregroundStyle(.black.opacity(0.6))
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading).frame(height: 96)
                Text(item.name).font(.system(size: 9.5, weight: .semibold)).lineLimit(2).minimumScaleFactor(0.7)
                Group {
                    if let number = item.inventoryNumber?.nonBlank { Text("\(numberCaption): \(number)") }
                    Text(facts).lineLimit(2)
                    if showsPrice, let value = item.collectorValue { Text(Format.euro(value)).monospacedDigit() }
                }
                .font(.system(size: 8)).lineLimit(1).minimumScaleFactor(0.7)
                Spacer(minLength: 0)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .frame(height: 154)
        }

        private var facts: String {
            [item.category, item.manufacturer, item.scale, item.area == .collection ? nil : item.area.label]
                .compactMap { $0?.nonBlank }.joined(separator: " · ")
        }
    }
}
