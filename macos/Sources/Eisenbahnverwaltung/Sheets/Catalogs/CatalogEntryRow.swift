import SwiftUI

struct CatalogEntryRow: View {
    let entry: CatalogEntry
    let model: CatalogsModel
    @Binding var renaming: Int?

    var body: some View {
        if renaming == entry.id {
            EntryEditor(entry: entry, model: model) { renaming = nil }
        } else {
            HStack(spacing: Space.medium) {
                Text(entry.value).text(.body).lineLimit(1)
                    .foregroundStyle(entry.active && !entry.hidden ? .primary : .secondary)
                // Said in words, and only where it is not the usual case.
                if entry.origin == .collection { Badge(text: t("nur diese Sammlung"), tone: .accent) }
                if !entry.active { Badge(text: t("wird nicht angeboten"), tone: .warning) }
                if entry.hidden { Badge(text: t("hier ausgeblendet"), tone: .warning) }
                Spacer()
                if entry.isSystem { Text(t("mitgeliefert")).text(.caption).foregroundStyle(.secondary) }
                RowMenu(name: entry.value) { actions }
            }
            .contentShape(.rect)
            .simultaneousGesture(TapGesture(count: 2).onEnded { if !entry.isSystem { renaming = entry.id } })
            .contextMenu { actions }
        }
    }

    @ViewBuilder
    private var actions: some View {
        Button(t("Umbenennen")) { renaming = entry.id }.disabled(entry.isSystem)
        Divider()
        Button(t("Nach oben")) { run { await model.move(entry, by: -1) } }.disabled(!model.canMove(entry, by: -1))
        Button(t("Nach unten")) { run { await model.move(entry, by: 1) } }.disabled(!model.canMove(entry, by: 1))
        Divider()
        Button(entry.active ? t("Nicht mehr anbieten") : t("Wieder anbieten")) {
            run { await model.setOffered(entry, !entry.active) }
        }
        // Only for entries that apply everywhere: the others are retired or
        // deleted right here.
        if entry.origin == .global, model.showsScopes {
            Button(entry.hidden ? t("In dieser Sammlung wieder einblenden") : t("In dieser Sammlung ausblenden")) {
                run { await model.setHidden(entry, !entry.hidden) }
            }
        }
        Divider()
        Button(t("Löschen"), role: .destructive) { run { await model.askDelete(entry) } }.disabled(entry.isSystem)
    }

    private func run(_ work: @escaping @MainActor () async -> Void) { Task { await work() } }
}

private struct EntryEditor: View {
    let entry: CatalogEntry
    let model: CatalogsModel
    let done: () -> Void
    @State private var value: String
    @FocusState private var isFocused: Bool

    init(entry: CatalogEntry, model: CatalogsModel, done: @escaping () -> Void) {
        self.entry = entry
        self.model = model
        self.done = done
        _value = State(initialValue: entry.value)
    }

    var body: some View {
        HStack(spacing: Space.medium) {
            TextField("", text: $value).textFieldStyle(.roundedBorder).text(.body).focused($isFocused)
                .accessibilityLabel(t("Neuer Name"))
                .onSubmit(save)
                .onExitCommand(perform: done)
            Button(t("Übernehmen"), action: save).disabled(value.nonBlank == nil)
            Button(t("Abbrechen"), action: done)
        }
        .onAppear { isFocused = true }
    }

    private func save() {
        guard value.nonBlank != nil else { return }
        Task { if await model.rename(entry, to: value) { done() } }
    }
}

/// Always in sight below the list. Return adds, and the next one can follow.
struct NewEntry: View {
    let model: CatalogsModel
    @State private var value = ""
    @State private var everywhere = true
    @FocusState private var isFocused: Bool

    var body: some View {
        HStack(spacing: Space.medium) {
            TextField("", text: $value, prompt: Text(t("Neuer Eintrag")))
                .textFieldStyle(.roundedBorder).focused($isFocused).onSubmit(add)
                .accessibilityLabel(t("Neuer Eintrag"))
            // Where the scope already decides there is nothing to choose.
            if model.showsScopes, model.setting?.scope == .combined {
                Picker(t("Gilt"), selection: $everywhere) {
                    Text(t("in allen Sammlungen")).tag(true)
                    Text(t("nur in dieser Sammlung")).tag(false)
                }
                .fixedSize()
            }
            Button(t("Ergänzen"), action: add).disabled(value.nonBlank == nil || model.activity.isBusy)
        }
        .onChange(of: model.field) { value = "" }
    }

    private func add() {
        Task {
            if await model.add(value, everywhere: everywhere) { value = "" }
            isFocused = true
        }
    }
}
