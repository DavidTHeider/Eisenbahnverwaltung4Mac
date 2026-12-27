import SwiftUI

/// The hits as a table. Columns can be moved, resized and hidden with a right
/// click on the heading; a click on it sorts — for all views, because there is
/// one order for all of them.
struct ItemTable: View {
    @Environment(AppModel.self) private var app
    @State private var layout = Self.storedLayout()
    @State private var marked: Int?

    private static let layoutKey = "listColumns"

    var body: some View {
        let workspace = app.workspace
        Table(
            workspace.items,
            selection: $marked,
            sortOrder: Binding(get: { order }, set: { sort(by: $0) }),
            columnCustomization: $layout
        ) {
            column("name", \.name).width(min: 190, ideal: 240).customizationID("name").disabledCustomizationBehavior(.visibility)
            column("inventory_number", \.inventoryNumber.orEmpty).customizationID("inventory_number")
            column("manufacturer", \.manufacturer.orEmpty).customizationID("manufacturer")
            column("category", \.category.orEmpty).customizationID("category")
            TableColumn(t("Bereich")) { Text($0.area.label).text(.body) }.customizationID("area")
            column("scale", \.scale.orEmpty).customizationID("scale").defaultVisibility(.hidden)
            column("epoch", \.epoch.orEmpty).customizationID("epoch").defaultVisibility(.hidden)
            column("storage_location", \.storageLocation.orEmpty)
                .customizationID("storage_location").defaultVisibility(.hidden)
            column("condition", \.condition.orEmpty).customizationID("condition").defaultVisibility(.hidden)
        }
        .modifier(OpenRecordMenu())
        .modifier(RecordMark(marked: $marked))
        .overlay {
            if workspace.items.isEmpty {
                EmptyState(
                    title: t("Keine Datensätze in dieser Liste"),
                    description: t("Sobald die aktuelle Suche Treffer liefert, erscheint hier die Tabelle."),
                    symbol: "list.bullet")
            }
        }
        .onChange(of: layout) { Self.store(layout) }
        .printable { document() }
    }

    private func column(
        _ field: String, _ value: KeyPath<ItemSummary, String>
    ) -> TableColumn<ItemSummary, ItemOrder, some View, Text> {
        TableColumn(app.workspace.caption(field), sortUsing: ItemOrder(field: field)) { item in
            Text(item[keyPath: value]).text(.body).lineLimit(1).help(item[keyPath: value])
        }
    }

    private var order: [ItemOrder] {
        let sort = app.workspace.query.sort
        return (sort.isEmpty ? [Sorting()] : sort).map {
            ItemOrder(field: $0.field, order: $0.descending ? .reverse : .forward)
        }
    }

    private func sort(by order: [ItemOrder]) {
        let sort = order.prefix(2).map { Sorting(field: $0.field, descending: $0.order == .reverse) }
        Task { await app.workspace.setSort(sort) }
    }

    private static func storedLayout() -> TableColumnCustomization<ItemSummary> {
        guard let data = Preferences.store.data(forKey: layoutKey) else { return .init() }
        return (try? JSONDecoder().decode(TableColumnCustomization<ItemSummary>.self, from: data)) ?? .init()
    }

    private static func store(_ layout: TableColumnCustomization<ItemSummary>) {
        Preferences.store.set(try? JSONEncoder().encode(layout), forKey: layoutKey)
    }

    private func document() -> PrintDocument? {
        let workspace = app.workspace
        let fields: [(String, KeyPath<ItemSummary, String>)] = [
            ("name", \.name), ("inventory_number", \.inventoryNumber.orEmpty),
            ("manufacturer", \.manufacturer.orEmpty), ("category", \.category.orEmpty),
            ("scale", \.scale.orEmpty), ("epoch", \.epoch.orEmpty),
            ("storage_location", \.storageLocation.orEmpty), ("condition", \.condition.orEmpty),
        ]
        let shown = fields.filter { field, _ in
            switch layout[visibility: field] {
            case .hidden: false
            case .visible: true
            default: ["name", "inventory_number", "manufacturer", "category"].contains(field)
            }
        }
        return PrintTable.document(
            title: t("Liste"), subtitle: workspace.status,
            headings: shown.map { workspace.caption($0.0) },
            rows: workspace.items.map { item in shown.map { item[keyPath: $0.1] } })
    }
}

/// Only says what is asked for; the sorting itself happens in the database.
struct ItemOrder: SortComparator, Hashable {
    let field: String
    var order: SortOrder = .forward

    func compare(_ lhs: ItemSummary, _ rhs: ItemSummary) -> ComparisonResult { .orderedSame }
}

extension Optional where Wrapped == String {
    var orEmpty: String { self ?? "" }
}

/// A table on paper. Long texts take a second line instead of ending in dots:
/// paper has no tooltip.
struct PrintTable: View {
    let headings: [String]
    let rows: [[String]]
    /// Columns with numbers, flush right.
    var trailing: Set<Int> = []

    private nonisolated static let size: CGFloat = 9
    private nonisolated static let gap: CGFloat = 10
    private static let rowGap: CGFloat = 3

    static func document(
        title: String, subtitle: String, headings: [String], rows: [[String]], trailing: Set<Int> = [],
        footer: [String]? = nil
    ) -> PrintDocument {
        let landscape = headings.count > 5
        let total = Paper.contentWidth(landscape: landscape)
        let widths = widths(of: [headings] + rows + (footer.map { [$0] } ?? []), trailing: trailing, total: total)
        let heading = Row(headings, widths: widths, weight: .semibold)
        let content =
            rows.map { Row($0, widths: widths, weight: .regular) }
            + (footer.map { [Row($0, widths: widths, weight: .semibold)] } ?? [])
        let page = PrintDocument(title: title, landscape: landscape, pages: []).size.height
        let room =
            page - Paper.frameHeight(title: title, subtitle: subtitle, width: total) - heading.height - 2 * rowGap
        let pages = Paper.pages(
            content.map { PaperBlock(height: $0.height + rowGap, view: AnyView($0.view(widths, trailing))) }, height: room)
        return PrintDocument(
            title: title, landscape: landscape,
            pages: pages.enumerated().map { index, blocks in
                AnyView(
                    PrintPage(title: title, subtitle: subtitle, number: index + 1, count: pages.count) {
                        VStack(alignment: .leading, spacing: rowGap) {
                            heading.view(widths, trailing)
                            Rectangle().fill(.black).frame(height: 0.5)
                            ForEach(blocks.indices, id: \.self) { blocks[$0].view }
                        }
                    })
            })
    }

    var body: some View {
        let total = Paper.contentWidth(landscape: false)
        let widths = Self.widths(of: [headings] + rows, trailing: trailing, total: total)
        VStack(alignment: .leading, spacing: Self.rowGap) {
            Row(headings, widths: widths, weight: .semibold).view(widths, trailing)
            Rectangle().fill(.black).frame(height: 0.5)
            ForEach(rows.indices, id: \.self) { index in
                Row(rows[index], widths: widths, weight: .regular).view(widths, trailing)
            }
        }
    }

    /// Numbers take what they need. Of the rest every text column gets what it
    /// asks for; if that is too much, the wide ones give way first.
    static func widths(of rows: [[String]], trailing: Set<Int>, total: CGFloat) -> [CGFloat] {
        let count = rows.first?.count ?? 0
        guard count > 0 else { return [] }
        let wanted = (0..<count).map { column in
            // Measured in semibold, the wider of the two.
            let longest = Set(rows.map { $0[column] }).sorted { $0.count > $1.count }.prefix(40)
            return (longest.map { Paper.width($0, size: size, weight: .semibold) }.max() ?? 0) + 1
        }
        var widths = wanted.enumerated().map { trailing.contains($0.offset) ? max($0.element, 60) : 0 }
        var left = total - CGFloat(count - 1) * gap - widths.reduce(0, +)
        var open = (0..<count).filter { !trailing.contains($0) }.sorted { wanted[$0] < wanted[$1] }
        while let column = open.first {
            let share = left / CGFloat(open.count)
            widths[column] = max(open.count == 1 ? left : min(wanted[column], share), 1)
            left -= widths[column]
            open.removeFirst()
        }
        return widths
    }

    private struct Row {
        let cells: [[String]]
        let weight: Font.Weight
        let height: CGFloat

        init(_ texts: [String], widths: [CGFloat], weight: Font.Weight) {
            cells = zip(texts, widths).map { text, width in
                Paper.lines(text, width: width, size: PrintTable.size, weight: weight == .semibold ? .semibold : .regular)
            }
            self.weight = weight
            height = CGFloat(cells.map(\.count).max() ?? 1) * Paper.lineHeight(PrintTable.size)
        }

        func view(_ widths: [CGFloat], _ trailing: Set<Int>) -> some View {
            HStack(alignment: .top, spacing: PrintTable.gap) {
                ForEach(cells.indices, id: \.self) { column in
                    let isNumber = trailing.contains(column)
                    PaperLines(
                        lines: cells[column], size: PrintTable.size, weight: weight,
                        alignment: isNumber ? .trailing : .leading
                    )
                    .frame(width: widths[column], alignment: isNumber ? .topTrailing : .topLeading)
                }
            }
            .frame(height: height, alignment: .top)
        }
    }
}
