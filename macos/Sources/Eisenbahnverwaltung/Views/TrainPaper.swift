import SwiftUI

/// A train on paper: its vehicles in order, with picture, number and length.
@MainActor
enum TrainPaper {
    private static let perPage = 14

    static func document(
        _ train: Train, parts: [Item], overview: TrainOverview, missingLengths: Int, missingValues: Int,
        pictures: [Int: CGImage], caption: @escaping (String) -> String
    ) -> PrintDocument {
        let pages = parts.pages(of: perPage)
        let sums = [
            "\(t("Bestandteile")): \(Format.decimal(overview.itemCount))",
            sum(t("Gesamtlänge"), Format.length(overview.totalLengthMm), missingLengths),
            sum(t("Gesamtwert"), Format.euro(overview.totalValue ?? 0), missingValues),
        ]
        return PrintDocument(
            title: train.name,
            pages: pages.enumerated().map { index, parts in
                AnyView(
                    PrintPage(
                        title: train.name, subtitle: train.description?.nonBlank, number: index + 1, count: pages.count
                    ) {
                        Vehicles(
                            parts: parts, offset: index * perPage, pictures: pictures,
                            caption: caption)
                        if index == pages.count - 1 {
                            VStack(alignment: .leading, spacing: 2) { ForEach(sums, id: \.self) { Text($0) } }
                                .font(.system(size: 10, weight: .semibold))
                                .padding(.top, 6)
                        }
                    })
            })
    }

    private static func sum(_ label: String, _ value: String, _ missing: Int) -> String {
        missing == 0 ? "\(label): \(value)" : "\(label): \(value) (\(Format.missingNote(missing)))"
    }

    private struct Vehicles: View {
        let parts: [Item]
        let offset: Int
        let pictures: [Int: CGImage]
        let caption: (String) -> String

        var body: some View {
            VStack(spacing: 0) {
                line(
                    position: "", picture: Color.clear.frame(height: 1), name: Text(caption("name")), maker: caption("manufacturer"),
                    number: caption("inventory_number"), length: t("Länge")
                )
                .fontWeight(.semibold).padding(.bottom, 4)
                Rectangle().fill(.black).frame(height: 0.5)
                ForEach(Array(parts.enumerated()), id: \.element.id) { index, part in
                    line(
                        position: "\(offset + index + 1).", picture: picture(of: part), name: Text(part.name),
                        maker: part.text("manufacturer") ?? "", number: part.text("inventory_number") ?? "",
                        length: Format.length(part.number("length_mm"))
                    )
                    .frame(height: 42)
                    Rectangle().fill(.black.opacity(0.2)).frame(height: 0.5)
                }
            }
            .font(.system(size: 9.5))
        }

        private func line(
            position: String, picture: some View, name: Text, maker: String, number: String, length: String
        ) -> some View {
            HStack(spacing: 8) {
                Text(position).monospacedDigit().frame(width: 22, alignment: .trailing)
                picture.frame(width: 62)
                name.lineLimit(2).frame(maxWidth: .infinity, alignment: .leading)
                Text(maker).lineLimit(2).frame(width: 100, alignment: .leading)
                Text(number).lineLimit(1).minimumScaleFactor(0.7).frame(width: 90, alignment: .leading)
                Text(length).monospacedDigit().lineLimit(1).frame(width: 56, alignment: .trailing)
            }
        }

        @ViewBuilder
        private func picture(of part: Item) -> some View {
            if let image = pictures[part.id] {
                Image(decorative: image, scale: 1).resizable().aspectRatio(contentMode: .fit).frame(height: 36)
            } else {
                Color.clear.frame(height: 36)
            }
        }
    }
}
