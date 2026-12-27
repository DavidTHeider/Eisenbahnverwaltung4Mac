import SwiftUI

/// One catalogue: how it is used, what the records hold beside it, its entries.
struct CatalogDetail: View {
    @Environment(AppModel.self) private var app
    @Bindable var model: CatalogsModel
    @Binding var isEditing: Bool
    @State private var selection: Int?
    @State private var renaming: Int?

    var body: some View {
        VStack(alignment: .leading, spacing: Space.large) {
            Text(app.workspace.caption(model.field ?? "")).text(.title).accessibilityAddTraits(.isHeader)
            entryList
                .onKeyPress(.return) { startRenaming() }
                .onDeleteCommand(perform: deleteSelected)
            NewEntry(model: model)
        }
        .onChange(of: renaming) { isEditing = renaming != nil }
        .onChange(of: model.field) {
            renaming = nil
            selection = nil
        }
    }

    /// One list for everything: it scrolls as a whole and stays usable at every
    /// size of text.
    private var entryList: some View {
        ScrollViewReader { proxy in
            List(selection: $selection) {
                Group {
                    CatalogUse(model: model)
                    if !model.foreign.isEmpty { ForeignValues(model: model) }
                    EntriesHeading(model: model)
                }
                // A list sets a font of its own, which would not grow with the
                // chosen size of text.
                .text(.body).selectionDisabled().listRowSeparator(.hidden)
                rows
                if model.shown.isEmpty { empty.selectionDisabled() }
            }
            .listStyle(.bordered(alternatesRowBackgrounds: false))
            .onChange(of: model.entries.map(\.id)) { (before: [Int], now: [Int]) in
                // A new one stands at the end, possibly out of sight.
                if now.count == before.count + 1, let last = now.last { proxy.scrollTo(last) }
            }
        }
    }

    private var rows: some View {
        // The order of a filtered list says nothing about the whole one.
        let mover: ((IndexSet, Int) -> Void)? = model.filter.folded.isEmpty ? { move($0, $1) } : nil
        return ForEach(model.shown) { entry in
            CatalogEntryRow(entry: entry, model: model, renaming: $renaming)
        }
        .onMove(perform: mover)
    }

    @ViewBuilder
    private var empty: some View {
        if model.filter.nonBlank == nil {
            EmptyState(
                title: t("Noch keine Einträge"),
                description: t(
                    "Legen Sie unten an, was bei diesem Feld immer wieder vorkommt — oder übernehmen Sie, was schon in Ihren Datensätzen steht."
                ),
                symbol: "list.bullet", actionLabel: t("Vorhandene Werte übernehmen"),
                action: { Task { await model.offerExisting() } })
        } else {
            EmptyState(
                title: t("Nichts gefunden"),
                description: t("Kein Eintrag dieses Katalogs enthält den Suchtext."), symbol: "magnifyingglass")
        }
    }

    private func move(_ from: IndexSet, _ to: Int) {
        var ids = model.entries.map(\.id)
        ids.move(fromOffsets: from, toOffset: to)
        Task { await model.reorder(ids) }
    }

    private func deleteSelected() {
        guard renaming == nil, let entry = model.entries.first(where: { $0.id == selection }) else { return }
        Task { await model.askDelete(entry) }
    }

    private func startRenaming() -> KeyPress.Result {
        guard renaming == nil, let entry = model.entries.first(where: { $0.id == selection }), !entry.isSystem
        else { return .ignored }
        renaming = entry.id
        return .handled
    }
}

/// What the catalogue does while a record is entered.
private struct CatalogUse: View {
    let model: CatalogsModel
    @State private var showsScopes = false

    var body: some View {
        VStack(alignment: .leading, spacing: Space.medium) {
            Picker(selection: Binding(get: { model.isBound }, set: { on in Task { await model.setBound(on) } })) {
                Text(t("Einträge vorschlagen, anderes bleibt erlaubt")).text(.body).tag(false)
                Text(t("Nur Einträge dieser Liste zulassen")).text(.body).tag(true)
            } label: {
                Text(t("Beim Erfassen")).text(.body)
            }
            .pickerStyle(.radioGroup)
            if model.showsScopes {
                HStack(spacing: Space.medium) {
                    Button(t("Unterschiede zwischen den Sammlungen …")) { showsScopes = true }
                        .popover(isPresented: $showsScopes, arrowEdge: .bottom) {
                            CatalogScopes(model: model).padding(Space.huge)
                        }
                    if model.setting?.collectionSpecific == true {
                        Badge(text: t("eigene Einstellung"), tone: .accent)
                    }
                }
            }
        }
        .padding(.vertical, Space.medium)
        .disabled(model.activity.isBusy)
    }
}

private struct CatalogScopes: View {
    let model: CatalogsModel

    var body: some View {
        VStack(alignment: .leading, spacing: Space.medium) {
            Picker(
                t("Diese Einstellungen gelten"),
                selection: Binding(
                    get: { model.setting?.collectionSpecific ?? false },
                    set: { own in Task { await model.setOwnSetting(own) } })
            ) {
                Text(t("in allen Sammlungen")).tag(false)
                Text(t("nur in dieser Sammlung")).tag(true)
            }
            Picker(
                t("Woher die Werte kommen"),
                selection: Binding(
                    get: { model.setting?.scope ?? .combined }, set: { scope in Task { await model.setScope(scope) } })
            ) {
                Text(t("aus beiden Quellen")).tag(CatalogScope.combined)
                Text(t("nur, was überall gilt")).tag(CatalogScope.global)
                Text(t("nur aus dieser Sammlung")).tag(CatalogScope.collection)
            }
        }
        .fixedSize(horizontal: true, vertical: false)
    }
}

/// Only while the field is bound: values in the records beside the list.
private struct ForeignValues: View {
    let model: CatalogsModel

    var body: some View {
        Card {
            HStack {
                Text(t("Werte, die der Katalog nicht kennt")).text(.strong)
                Spacer()
                if model.foreign.count > 1 {
                    Button(t("Alle in den Katalog übernehmen")) { adopt(model.foreign.map(\.value)) }
                }
            }
            Text(t("Diese Werte stehen in Ihren Datensätzen. Sie bleiben dort, solange Sie nichts anderes sagen."))
                .text(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            ForEach(model.foreign) { value in
                HStack(spacing: Space.medium) {
                    Text(value.value).lineLimit(1)
                    Text(Format.plural(value.count, t("Datensatz"), t("Datensätze")))
                        .text(.caption).foregroundStyle(.secondary)
                    Spacer()
                    Button(t("In den Katalog übernehmen")) { adopt([value.value]) }
                    Menu(t("Ersetzen durch")) {
                        ForEach(model.offered) { entry in
                            Button(entry.value) { Task { _ = await model.replace(value, by: entry.value) } }
                        }
                    }
                    .fixedSize().disabled(model.offered.isEmpty)
                }
            }
        }
        .disabled(model.activity.isBusy)
        .padding(.vertical, Space.small)
    }

    private func adopt(_ values: [String]) { Task { _ = await model.adoptForeign(values) } }
}

private struct EntriesHeading: View {
    @Environment(\.textScale) private var scale
    @Bindable var model: CatalogsModel

    var body: some View {
        VStack(alignment: .leading, spacing: Space.small) {
            HStack(spacing: Space.medium) {
                Text(t("Einträge der Liste")).text(.headline).accessibilityAddTraits(.isHeader)
                Spacer()
                TextField("", text: $model.filter, prompt: Text(t("Suchen …")))
                    .textFieldStyle(.roundedBorder).text(.body).frame(maxWidth: 180 * scale)
                    .accessibilityLabel(t("Einträge durchsuchen"))
                Menu {
                    Button(t("Vorhandene Werte übernehmen …")) { Task { await model.offerExisting() } }
                    Button(t("Nach dem Alphabet ordnen")) { Task { await model.sortByName() } }
                        .disabled(model.entries.count < 2)
                } label: {
                    Image(systemName: "ellipsis.circle")
                }
                .menuStyle(.borderlessButton).menuIndicator(.hidden).fixedSize()
                .help(t("Weitere Aktionen")).accessibilityLabel(t("Weitere Aktionen"))
            }
            if model.shown.contains(where: \.isSystem) {
                Text(
                    t(
                        "Mitgelieferte Einträge lassen sich weder umbenennen noch löschen. Wer sie nicht braucht, nimmt sie über „Nicht mehr anbieten“ aus der Auswahl."
                    )
                )
                .text(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.top, Space.medium)
    }
}
