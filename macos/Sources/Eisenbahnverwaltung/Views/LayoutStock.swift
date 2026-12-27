import SwiftUI

/// What is in a layout: installed, set aside or still to be bought.
struct LayoutStock: View {
    let model: LayoutsModel
    let layout: Layout

    @Environment(AppModel.self) private var app
    @State private var form: Form?

    private enum Form: Identifiable {
        case pieces
        case entry(LayoutItem)

        var id: String {
            switch self {
            case .pieces: "pieces"
            case .entry(let entry): entry.id
            }
        }
    }

    var body: some View {
        VStack(spacing: 0) {
            if hasHeading {
                heading.padding(Space.large)
                Divider()
            }
            if !model.isShown {
                Spacer(minLength: 0)
            } else if model.contents.isEmpty {
                EmptyState(
                    title: t("Noch nichts zugeordnet"),
                    description: t(
                        "Ordnen Sie dieser Anlage Datensätze zu — was verbaut ist, was bereitliegt und was noch fehlt."),
                    symbol: "shippingbox", actionLabel: t("Stücke hinzufügen …"), action: { form = .pieces }
                )
                .frame(maxHeight: .infinity)
            } else {
                PieceTable(model: model) { form = .entry($0) }
                KindTable(kinds: model.kinds)
            }
        }
        .sheet(item: $form) { form in
            Group {
                switch form {
                case .pieces: PiecePicker(model: model, layout: layout)
                case .entry(let entry): LayoutEntrySheet(model: model, entry: entry)
                }
            }
            .inSheet(of: app)
        }
        .holdsMenuBar(while: form != nil)
        .printable { document() }
    }

    /// Three zeros and a second button would only repeat that nothing is there.
    private var hasHeading: Bool { !model.contents.isEmpty || layout.description?.nonBlank != nil }

    private var heading: some View {
        VStack(alignment: .leading, spacing: Space.large) {
            if let description = layout.description?.nonBlank {
                Text(description).foregroundStyle(.secondary).lineLimit(3).textSelection(.enabled)
            }
            if !model.contents.isEmpty {
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: Space.huge) {
                        sums
                        Spacer(minLength: 0)
                        HStack(spacing: Space.medium) { buttons }
                    }
                    VStack(alignment: .leading, spacing: Space.medium) {
                        HStack(spacing: Space.huge) { sums }
                        HStack(spacing: Space.medium) { buttons }
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func document() -> PrintDocument? {
        guard model.isShown else { return nil }
        let sums = LayoutRole.allCases.map { $0.counted(model.sum($0)) }.joined(separator: " · ")
        return LayoutPaper.document(layout, contents: model.contents, kinds: model.kinds, sums: sums)
    }

    private var sums: some View {
        ForEach(LayoutRole.allCases) { role in
            Fact(label: role.label, value: Format.decimal(model.sum(role))).fixedSize()
        }
    }

    @ViewBuilder
    private var buttons: some View {
        Button(t("Stücke hinzufügen …"), systemImage: "plus") { form = .pieces }.fixedSize()
        PrintViewButton()
    }
}

/// The pieces. Role and number change right in the row, the note in a sheet.
private struct PieceTable: View {
    let model: LayoutsModel
    let edit: (LayoutItem) -> Void

    @Environment(AppModel.self) private var app
    @Environment(\.textScale) private var scale
    @State private var selection: Set<LayoutItem.ID> = []
    @State private var order: [KeyPathComparator<LayoutItem>] = []
    @State private var width: CGFloat = .infinity

    var body: some View {
        let images = app.workspace.primaryImages
        // The name matters more than the picture where only one has room.
        let hasPictures = width >= 520 * scale
        Table(model.contents.sorted(using: order), selection: $selection, sortOrder: $order) {
            TableColumn(t("Stück"), value: \.item.name) { entry in
                HStack(spacing: Space.medium) {
                    if hasPictures { Thumbnail(imageId: images[entry.item.id]) }
                    VStack(alignment: .leading, spacing: 1) {
                        Text(entry.item.name).text(.body).lineLimit(2)
                        if let maker = entry.item.text("manufacturer") {
                            Text(maker).text(.caption).foregroundStyle(.secondary).lineLimit(1)
                        }
                    }
                }
                .help(entry.item.name)
            }
            .width(min: 120, ideal: 120)
            TableColumn(t("Rolle"), value: \.roleOrder) { entry in RolePicker(entry: entry, model: model) }
                .width(118)
            TableColumn(t("Anzahl"), value: \.quantity) { entry in QuantityStepper(entry: entry, model: model) }
                .width(44 * scale + 28)
            TableColumn(t("Notiz"), value: \.notes.orEmpty) { entry in
                HStack(spacing: Space.small) {
                    Text(entry.notes ?? "").text(.body).lineLimit(1).help(entry.notes ?? "")
                    Spacer(minLength: 0)
                    Button(t("Zuordnung ändern …"), systemImage: "pencil") { edit(entry) }
                        .labelStyle(.iconOnly).buttonStyle(.borderless)
                        .help(t("Rolle, Anzahl und Notiz ändern"))
                }
            }
            .width(min: 40, ideal: 60)
        }
        .contextMenu(forSelectionType: LayoutItem.ID.self) { ids in menu(entries(ids)) } primaryAction: { ids in
            if let entry = entries(ids).first { app.workspace.jump(to: entry.item.id) }
        }
        .onDeleteCommand { Task { await model.release(entries(selection)) } }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
        .accessibilityLabel(t("Inhalt der Anlage"))
    }

    private func entries(_ ids: Set<LayoutItem.ID>) -> [LayoutItem] { model.contents.filter { ids.contains($0.id) } }

    @ViewBuilder
    private func menu(_ entries: [LayoutItem]) -> some View {
        if let entry = entries.first {
            if entries.count == 1 {
                Button(t("Datensatz öffnen")) { app.workspace.jump(to: entry.item.id) }
                Button(t("Zuordnung ändern …")) { edit(entry) }
                Divider()
            }
            Menu(t("Rolle")) {
                ForEach(LayoutRole.allCases) { role in
                    Button(role.label) { Task { await model.setRole(role, of: entries) } }
                        .disabled(entries.allSatisfy { $0.role == role })
                }
            }
            Divider()
            Button(t("Zuordnung lösen")) { Task { await model.release(entries) } }
        }
    }
}

private struct RolePicker: View {
    let entry: LayoutItem
    let model: LayoutsModel

    var body: some View {
        Picker(
            t("Rolle"),
            selection: Binding(get: { entry.role }, set: { role in Task { await model.setRole(role, of: [entry]) } })
        ) {
            ForEach(LayoutRole.allCases) { Text($0.label).tag($0) }
        }
        .labelsHidden().text(.body)
        .disabled(model.activity.isBusy && !model.isStepping)
    }
}

private struct QuantityStepper: View {
    let entry: LayoutItem
    let model: LayoutsModel

    var body: some View {
        HStack(spacing: Space.small) {
            Text(Format.decimal(entry.quantity)).text(.body).monospacedDigit()
                .frame(maxWidth: .infinity, alignment: .trailing)
            Stepper(
                t("Anzahl"), onIncrement: { step(1) }, onDecrement: entry.quantity > 1 ? { step(-1) } : nil
            )
            .labelsHidden()
        }
        .accessibilityElement(children: .combine)
        .accessibilityValue(Format.decimal(entry.quantity))
    }

    private func step(_ offset: Int) { Task { await model.step(entry, by: offset) } }
}

/// How many curves, how many turnouts — and is it enough?
private struct KindTable: View {
    let kinds: [PartsLine]
    @State private var isOpen = true
    @State private var height: CGFloat = 0

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Divider()
            DisclosureGroup(isExpanded: $isOpen) {
                // As high as its lines, up to the point where it would crowd
                // out the pieces.
                ScrollView {
                    lines.onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
                }
                .scrollBounceBehavior(.basedOnSize)
                .frame(height: min(height, 150))
            } label: {
                Text(t("Nach Bauart zusammengezählt")).text(.strong)
            }
            .padding(.horizontal, Space.large)
            .padding(.vertical, Space.medium)
        }
    }

    private var lines: some View {
        Grid(alignment: .leading, horizontalSpacing: Space.huge, verticalSpacing: Space.small) {
            GridRow {
                Text(t("Bauart")).frame(maxWidth: .infinity, alignment: .leading)
                ForEach(LayoutRole.allCases) { Text($0.label).fixedSize().gridColumnAlignment(.trailing) }
            }
            .text(.label).foregroundStyle(.secondary)
            Divider()
            ForEach(kinds) { line in
                GridRow {
                    Text(line.label).lineLimit(2)
                    ForEach(LayoutRole.allCases) { role in
                        let count = line.count(role)
                        Text(Format.decimal(count)).monospacedDigit().foregroundStyle(count == 0 ? .secondary : .primary)
                            .accessibilityLabel(role.counted(count))
                    }
                }
            }
        }
        .text(.body)
        .padding(.top, Space.medium)
        .padding(.trailing, Space.medium)
    }
}

extension PartsLine {
    /// The core puts the kind together in German: „Bogen, R 437,5 mm, 24,3°“.
    /// Only the first word has a translation; a kind of the user's own stays.
    @MainActor var label: String {
        guard Language.shared.isEnglish else { return gattung }
        let parts = gattung.components(separatedBy: ", ")
        guard let word = parts.first, t(word) != word else { return gattung }
        let sizes = parts.dropFirst().map { $0.replacingOccurrences(of: ",", with: ".") }
        return ([t(word)] + sizes).joined(separator: ", ")
    }

    func count(_ role: LayoutRole) -> Int {
        switch role {
        case .installed: verbaut
        case .planned: vorgesehen
        case .missing: fehlt
        }
    }
}

extension LayoutItem {
    fileprivate var roleOrder: Int { LayoutRole.allCases.firstIndex(of: role) ?? 0 }
}
