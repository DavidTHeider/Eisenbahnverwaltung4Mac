import SwiftUI

/// What the hits cost and are worth, with sums that name their gaps.
struct PriceTableView: View {
    @Environment(AppModel.self) private var app
    @Environment(\.textScale) private var scale
    @State private var marked: Int?

    var body: some View {
        let workspace = app.workspace
        VStack(spacing: 0) {
            if workspace.items.isEmpty {
                NoHits(
                    title: t("Noch keine Preisdaten verfügbar"),
                    description: t(
                        "Die Preistabelle zeigt Kaufpreis, Verkaufspreis und Sammlerwert, sobald die aktuelle Auswahl Datensätze enthält."
                    ),
                    symbol: "eurosign.circle"
                )
                .frame(maxHeight: .infinity)
            } else {
                IncompleteNote()
                table
                Divider()
                PriceTotals(items: workspace.items)
            }
        }
        .printable { document() }
    }

    private var table: some View {
        let workspace = app.workspace
        return Table(
            workspace.items,
            selection: $marked,
            sortOrder: Binding(get: { order }, set: { sort(by: $0) })
        ) {
            TableColumn(workspace.caption("name"), sortUsing: ItemOrder(field: "name")) { (item: ItemSummary) in
                Text(item.name).text(.body).lineLimit(1).help(item.name)
            }
            .width(min: 140, ideal: 190)
            amount(.purchase)
            amount(.sale)
            amount(.collector)
        }
        .modifier(OpenRecordMenu())
        .modifier(RecordMark(marked: $marked))
        .accessibilityLabel(t("Preise der aktuellen Auswahl, mit Summen je Spalte"))
    }

    private func amount(_ column: PriceColumn) -> some TableColumnContent<ItemSummary, ItemOrder> {
        TableColumn(app.workspace.caption(column.rawValue), sortUsing: ItemOrder(field: column.rawValue)) { item in
            let value = item[keyPath: column.value]
            Text(Format.price(value)).text(.body).monospacedDigit().lineLimit(1)
                .foregroundStyle(value == nil ? .secondary : .primary)
                .frame(maxWidth: .infinity, alignment: .trailing)
        }
        .width(min: 104 * scale, ideal: 104 * scale)
        .alignment(.trailing)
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

    private func document() -> PrintDocument? {
        let workspace = app.workspace
        let columns = PriceColumn.allCases
        let sums = columns.map { column in PriceSum(workspace.items.map { $0[keyPath: column.value] }) }
        let gaps = zip(columns, sums).filter { $1.missing > 0 }.map { column, sum in
            "\(workspace.caption(column.rawValue)): \(Format.missingNote(sum.missing))"
        }
        let count = Format.plural(workspace.total, t("Datensatz"), t("Datensätze"))
        return PrintTable.document(
            title: t("Preistabelle"), subtitle: ([count] + gaps).joined(separator: " · "),
            headings: (["name"] + columns.map(\.rawValue)).map(workspace.caption),
            rows: workspace.items.map { item in
                [item.name] + columns.map { Format.price(item[keyPath: $0.value]) }
            },
            trailing: [1, 2, 3], footer: [t("Summe")] + sums.map { Format.euro($0.total) })
    }
}

/// A sum over half a list looks like a sum and is none.
private struct IncompleteNote: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        let workspace = app.workspace
        if let error = workspace.loadingMoreFailed {
            HStack(spacing: Space.medium) {
                Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange).accessibilityHidden(true)
                Text(t("Die übrigen Datensätze ließen sich nicht laden — die Summen bleiben unvollständig."))
                Text(error.code).text(.caption).foregroundStyle(.secondary).textSelection(.enabled)
                Spacer(minLength: 0)
                Button(t("Noch einmal versuchen")) { Task { await workspace.loadEverything() } }
            }
            .padding(Space.medium)
        } else if !workspace.isComplete {
            HStack(spacing: Space.medium) {
                BusyMark(isBusy: true)
                Text(t("Es werden noch Datensätze geladen — die Summen sind noch nicht vollständig."))
                Spacer(minLength: 0)
            }
            .padding(Space.medium)
        }
    }
}

private struct PriceTotals: View {
    @Environment(AppModel.self) private var app
    let items: [ItemSummary]

    var body: some View {
        let sums = PriceColumn.allCases.map { column in
            (column: column, sum: PriceSum(items.map { $0[keyPath: column.value] }))
        }
        ViewThatFits(in: .horizontal) {
            HStack(alignment: .top, spacing: Space.huge) {
                PrintViewButton()
                Spacer()
                Text(t("Summe")).text(.headline)
                ForEach(sums, id: \.column) { total($0.column, $0.sum, .trailing) }
            }
            VStack(alignment: .leading, spacing: Space.medium) {
                HStack {
                    Text(t("Summe")).text(.headline)
                    Spacer()
                    PrintViewButton()
                }
                ForEach(sums, id: \.column) { total($0.column, $0.sum, .leading) }
            }
        }
        .padding(Space.large)
        .background(.bar)
    }

    private func total(_ column: PriceColumn, _ sum: PriceSum, _ side: HorizontalAlignment) -> some View {
        VStack(alignment: side, spacing: 2) {
            Text(app.workspace.caption(column.rawValue)).text(.label).foregroundStyle(.secondary)
            Text(Format.euro(sum.total)).text(.headline).monospacedDigit().textSelection(.enabled)
            // Always there, so the three sums stand on one line.
            Text(sum.missing > 0 ? Format.missingNote(sum.missing) : " ").text(.caption).foregroundStyle(.secondary)
        }
        .fixedSize()
        .accessibilityElement(children: .combine)
    }
}
