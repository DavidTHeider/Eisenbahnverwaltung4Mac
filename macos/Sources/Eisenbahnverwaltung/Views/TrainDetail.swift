import SwiftUI

/// One train: what it is, what it adds up to, and its vehicles in order.
struct TrainDetail: View {
    let model: TrainsModel
    let train: Train
    let add: () -> Void
    let edit: () -> Void
    let delete: () -> Void

    @Environment(AppModel.self) private var app
    @Environment(\.textScale) private var scale
    @State private var selection: Set<Int> = []
    @State private var width: CGFloat = .infinity

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: Space.large) {
                heading
                if model.isShown { facts }
            }
            .padding(Space.large)
            Divider()
            if !model.isShown {
                Spacer(minLength: 0)
            } else if model.parts.isEmpty {
                EmptyState(
                    title: t("Noch keine Bestandteile"),
                    description: t(
                        "Ordnen Sie diesem Zug Datensätze zu — Lok, Wagen, Zubehör. Die Datensätze bleiben dabei in Ihrer Sammlung und dürfen in mehreren Zügen fahren."
                    ),
                    symbol: "tram", actionLabel: t("Zum Zug hinzufügen …"), action: add
                )
                .frame(maxHeight: .infinity)
            } else {
                vehicles
                Divider()
                tools
            }
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
        .onChange(of: train.id) { selection = [] }
    }

    private var heading: some View {
        ViewThatFits(in: .horizontal) {
            HStack(alignment: .top, spacing: Space.medium) {
                name
                Spacer(minLength: Space.large)
                HStack(spacing: Space.medium) { buttons }
            }
            VStack(alignment: .leading, spacing: Space.medium) {
                name
                HStack(spacing: Space.medium) { buttons }
            }
        }
    }

    private var name: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(train.name).text(.title).lineLimit(2).accessibilityAddTraits(.isHeader)
            if let description = train.description?.nonBlank {
                Text(description).foregroundStyle(.secondary).lineLimit(3)
            }
        }
        .textSelection(.enabled)
    }

    @ViewBuilder
    private var buttons: some View {
        Button(t("Zum Zug hinzufügen …"), systemImage: "plus", action: add).fixedSize()
        RowMenu(name: train.name) {
            Button(t("Name und Beschreibung …"), action: edit)
            Button(t("Drucken …")) { Task { await app.printCurrentView() } }
            Divider()
            Button(t("Zug löschen …"), role: .destructive, action: delete)
        }
    }

    private var facts: some View {
        WrappingRow(spacing: Space.huge) {
            Fact(label: t("Bestandteile"), value: Format.decimal(model.parts.count))
            SumFact(
                label: t("Gesamtlänge"), value: Format.length(model.overview?.totalLengthMm),
                missing: model.missing("length_mm"))
            SumFact(
                label: t("Gesamtwert"), value: Format.euro(model.overview?.totalValue ?? 0),
                missing: model.missing("collector_value"))
        }
    }

    private var vehicles: some View {
        List(selection: $selection) {
            ForEach(Array(model.parts.enumerated()), id: \.element.id) { index, part in
                VehicleRow(
                    position: index + 1, part: part, imageId: app.workspace.primaryImages[part.id],
                    isNarrow: width < 320 * scale)
            }
            .onMove { from, to in Task { await model.move(from: from, to: to) } }
        }
        .contextMenu(forSelectionType: Int.self) { ids in menu(ids) } primaryAction: { ids in
            if let id = ids.first { app.workspace.jump(to: id) }
        }
        .onDeleteCommand { remove(selection) }
        .accessibilityLabel(t("Bestandteile des Zuges"))
    }

    @ViewBuilder
    private func menu(_ ids: Set<Int>) -> some View {
        if let id = ids.first, ids.count == 1 {
            Button(t("Datensatz öffnen")) { app.workspace.jump(to: id) }
            Divider()
            Button(t("Nach oben")) { move(id, by: -1) }.disabled(!model.canMove(id, by: -1))
            Button(t("Nach unten")) { move(id, by: 1) }.disabled(!model.canMove(id, by: 1))
            Divider()
        }
        if !ids.isEmpty { Button(t("Aus dem Zug lösen")) { remove(ids) } }
    }

    /// The same without a mouse and without knowing about the right click.
    private var tools: some View {
        let single = selection.count == 1 ? selection.first : nil
        return VStack(alignment: .leading, spacing: Space.small) {
            HStack(spacing: Space.medium) {
                Button(t("Nach oben"), systemImage: "arrow.up") { if let single { move(single, by: -1) } }
                    .keyboardShortcut(.upArrow, modifiers: [.command, .control])
                    .disabled(single.map { !model.canMove($0, by: -1) } ?? true)
                    .help(t("Nach oben") + " (⌃⌘↑)")
                Button(t("Nach unten"), systemImage: "arrow.down") { if let single { move(single, by: 1) } }
                    .keyboardShortcut(.downArrow, modifiers: [.command, .control])
                    .disabled(single.map { !model.canMove($0, by: 1) } ?? true)
                    .help(t("Nach unten") + " (⌃⌘↓)")
                Button(t("Aus dem Zug lösen"), systemImage: "minus.circle") { remove(selection) }
                    .labelStyle(.titleOnly)
                    .disabled(selection.isEmpty || model.activity.isBusy)
                    .help(t("Der Datensatz bleibt dabei in Ihrer Sammlung.") + " (⌫)")
                Spacer(minLength: 0)
            }
            .labelStyle(.iconOnly)
            Text(t("Die Reihenfolge ändern Sie durch Ziehen oder mit den Pfeilen. Ein Doppelklick öffnet den Datensatz."))
                .text(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
        .padding(.horizontal, Space.large)
        .padding(.vertical, Space.medium)
    }

    private func move(_ id: Int, by offset: Int) { Task { await model.move(id, by: offset) } }

    private func remove(_ ids: Set<Int>) {
        guard !ids.isEmpty else { return }
        Task {
            await model.remove(ids)
            selection.subtract(ids)
        }
    }
}

/// A sum — and what it leaves out, where something is not entered.
struct SumFact: View {
    let label: String
    let value: String
    let missing: Int

    var body: some View {
        VStack(alignment: .leading, spacing: 1) {
            Fact(label: label, value: value)
            if missing > 0 { Text(Format.missingNote(missing)).text(.caption).foregroundStyle(.secondary) }
        }
        .accessibilityElement(children: .combine)
    }
}

private struct VehicleRow: View {
    let position: Int
    let part: Item
    let imageId: Int?
    /// No room beside the name: the length goes below it.
    let isNarrow: Bool
    @Environment(\.textScale) private var scale

    var body: some View {
        HStack(spacing: Space.medium) {
            Text("\(position).").text(.body).monospacedDigit().foregroundStyle(.secondary)
                .frame(minWidth: 24 * scale, alignment: .trailing)
            Thumbnail(imageId: imageId)
            VStack(alignment: .leading, spacing: 1) {
                Text(part.name).text(.body).lineLimit(isNarrow ? 2 : 1)
                Text(facts).text(.caption).foregroundStyle(.secondary).lineLimit(1)
                if isNarrow { length }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if part.area != .collection { Badge(text: part.area.label, tone: .accent).fixedSize() }
            if !isNarrow { length }
        }
        .padding(.vertical, 2)
        .help(part.name)
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder
    private var length: some View {
        if let length = part.number("length_mm") {
            Text(Format.length(length)).text(.label).monospacedDigit().foregroundStyle(.secondary).fixedSize()
        }
    }

    private var facts: String {
        ["manufacturer", "category", "inventory_number"].compactMap(part.text).joined(separator: " · ")
    }
}

extension Format {
    /// Nothing known about any vehicle is no length of zero.
    static func length(_ millimetres: Double?) -> String {
        guard let millimetres, millimetres > 0 else { return "—" }
        return "\(decimal(millimetres)) mm"
    }
}
