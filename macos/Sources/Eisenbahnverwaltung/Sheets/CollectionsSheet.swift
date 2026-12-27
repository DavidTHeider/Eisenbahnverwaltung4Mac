import SwiftUI

/// Several collections, one of them open.
struct CollectionsSheet: View {
    @Environment(AppModel.self) private var app

    var body: some View { Content(model: CollectionsModel(workspace: app.workspace)) }

    private struct Content: View {
        @Environment(AppModel.self) private var app
        @State var model: CollectionsModel
        @State private var editing: Int?

        var body: some View {
            let collections = app.workspace.collections
            SheetFrame(
                title: t("Sammlungen"),
                subtitle: t(
                    "Sie können mehrere Sammlungen führen — etwa eine eigene und eine geerbte. Es ist immer genau eine geöffnet."
                ),
                width: 620, height: 540, error: model.activity.error, scrolls: false
            ) {
                List {
                    ForEach(collections) { collection in
                        if editing == collection.id {
                            CollectionEditor(collection: collection, model: model) { editing = nil }
                        } else {
                            CollectionRow(
                                collection: collection, isOpen: collection.id == app.workspace.collectionId,
                                isOnly: collections.count < 2, isFirst: collection.id == collections.first?.id,
                                isLast: collection.id == collections.last?.id, model: model
                            ) {
                                editing = collection.id
                            }
                        }
                    }
                    .onMove { from, to in
                        var ids = collections.map(\.id)
                        ids.move(fromOffsets: from, toOffset: to)
                        Task { await model.reorder(ids) }
                    }
                }
                .listStyle(.bordered(alternatesRowBackgrounds: false))
                .accessibilityLabel(t("Vorhandene Sammlungen"))
                NewCollection(model: model)
            } footer: {
                SheetMessage(text: model.message)
                CloseButton().disabled(editing != nil)
            }
            .confirmationDialog(
                t("„{name}“ löschen?", ["name": model.deletion?.collection.name ?? ""]),
                isPresented: Binding(get: { model.deletion != nil }, set: { if !$0 { model.deletion = nil } }),
                presenting: model.deletion
            ) { deletion in
                Button(deletion.contents.isEmpty ? t("Löschen") : t("Mitsamt Inhalt löschen"), role: .destructive) {
                    delete(deletion)
                }
                Button(t("Abbrechen"), role: .cancel) {}
            } message: { deletion in
                Text(deletion.explanation)
            }
        }

        private func delete(_ deletion: CollectionsModel.Deletion) {
            let workspace = app.workspace
            guard deletion.collection.id == workspace.collectionId, workspace.isDirty else {
                Task { await model.delete(deletion) }
                return
            }
            // The record on screen goes with it. The question about it belongs
            // to the window.
            app.sheet = nil
            workspace.whenSaved { [model] in
                if await model.delete(deletion) == false { workspace.error = model.activity.error }
            }
        }
    }
}

private struct CollectionRow: View {
    @Environment(AppModel.self) private var app
    let collection: Collection
    let isOpen: Bool
    let isOnly: Bool
    let isFirst: Bool
    let isLast: Bool
    let model: CollectionsModel
    let edit: () -> Void

    var body: some View {
        HStack(spacing: Space.medium) {
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: Space.medium) {
                    Text(collection.name).text(.strong)
                    if isOpen { Badge(text: t("geöffnet"), tone: .accent) }
                }
                if let description = collection.description?.nonBlank {
                    Text(description).text(.label).foregroundStyle(.secondary).lineLimit(2)
                }
            }
            Spacer()
            if !isOpen { Button(t("Öffnen"), action: open) }
            RowMenu(name: collection.name) { actions }
        }
        .padding(.vertical, Space.small)
        .contentShape(.rect)
        .onTapGesture(count: 2) { if !isOpen { open() } }
        .contextMenu { actions }
    }

    @ViewBuilder
    private var actions: some View {
        if !isOpen { Button(t("Öffnen"), action: open) }
        Button(t("Name und Beschreibung ändern"), action: edit)
        if !isOnly {
            Divider()
            Button(t("Nach oben")) { Task { await model.move(collection, by: -1) } }.disabled(isFirst)
            Button(t("Nach unten")) { Task { await model.move(collection, by: 1) } }.disabled(isLast)
        }
        Divider()
        // Locked with its reason rather than missing.
        Button(
            isOnly ? t("Löschen (es muss immer eine Sammlung geben)") : t("Löschen …"), role: .destructive
        ) { Task { await model.askDelete(collection) } }
        .disabled(isOnly)
    }

    private func open() {
        app.sheet = nil
        app.workspace.requestCollection(collection.id)
    }
}

private struct CollectionEditor: View {
    let collection: Collection
    let model: CollectionsModel
    let done: () -> Void
    @State private var name: String
    @State private var description: String
    @FocusState private var isFocused: Bool

    init(collection: Collection, model: CollectionsModel, done: @escaping () -> Void) {
        self.collection = collection
        self.model = model
        self.done = done
        _name = State(initialValue: collection.name)
        _description = State(initialValue: collection.description ?? "")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.medium) {
            FormField(label: t("Name"), text: $name).focused($isFocused)
            FormField(
                label: t("Beschreibung"), text: $description,
                help: t("Wofür diese Sammlung steht — etwa „Nachlass Onkel Karl“."))
            HStack {
                Spacer()
                Button(t("Abbrechen"), action: done).keyboardShortcut(.cancelAction)
                Button(t("Übernehmen"), action: save).buttonStyle(.borderedProminent)
                    .disabled(name.nonBlank == nil)
            }
        }
        .padding(.vertical, Space.medium)
        .onSubmit(save)
        .onAppear { isFocused = true }
    }

    private func save() {
        guard name.nonBlank != nil else { return }
        Task { if await model.save(collection, name: name, description: description) { done() } }
    }
}

private struct NewCollection: View {
    let model: CollectionsModel
    @State private var name = ""

    var body: some View {
        HStack(alignment: .top, spacing: Space.medium) {
            LabeledField(label: t("Neue Sammlung"), help: t("Zum Beispiel „Spur N“ oder „Nachlass Onkel Karl“.")) {
                HStack(spacing: Space.medium) {
                    TextField("", text: $name).textFieldStyle(.roundedBorder).carriesCaption().onSubmit(create)
                    Button(t("Anlegen"), action: create).disabled(name.nonBlank == nil || model.activity.isBusy)
                }
            }
        }
    }

    private func create() {
        Task { if await model.create(name: name) { name = "" } }
    }
}
