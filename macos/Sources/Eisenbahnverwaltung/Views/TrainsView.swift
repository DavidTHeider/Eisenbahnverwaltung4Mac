import SwiftUI

/// The trains on the left, the chosen one with its vehicles on the right.
///
/// A train owns an order and no records: whatever is removed or deleted here,
/// the vehicles stay in the collection.
struct TrainsView: View {
    @Environment(AppModel.self) private var app

    var body: some View { Content(model: TrainsModel(workspace: app.workspace)) }

    private enum Form: Identifiable {
        case new
        case edit(Train)
        case vehicles

        var id: String {
            switch self {
            case .new: "new"
            case .edit(let train): "edit-\(train.id)"
            case .vehicles: "vehicles"
            }
        }
    }

    private struct Content: View {
        @Environment(AppModel.self) private var app
        @Environment(\.textScale) private var scale
        @State var model: TrainsModel
        @State private var form: Form?
        @State private var leaving: Train?
        @State private var width: CGFloat = 760

        var body: some View {
            Group {
                if model.isLoaded, model.trains.isEmpty {
                    VStack(spacing: 0) {
                        problem
                        EmptyState(
                            title: t("Noch keine Züge"),
                            description: t(
                                "Stellen Sie Loks und Wagen zu einem Zug zusammen. Die Datensätze bleiben dabei unverändert in Ihrer Sammlung."
                            ),
                            symbol: "tram", actionLabel: t("Neuen Zug anlegen"), action: { form = .new }
                        )
                        .frame(maxHeight: .infinity)
                    }
                } else {
                    HStack(spacing: 0) {
                        TrainList(model: model, create: { form = .new }, edit: { form = .edit($0) }, delete: { leaving = $0 })
                            .frame(width: min(220 * scale, width * 0.34))
                        Divider()
                        VStack(spacing: 0) {
                            problem
                            if let train = model.selected {
                                TrainDetail(
                                    model: model, train: train, add: { form = .vehicles },
                                    edit: { form = .edit(train) }, delete: { leaving = train })
                            } else {
                                Spacer(minLength: 0)
                            }
                        }
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                    }
                }
            }
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
            .task(id: LoadKey(app.workspace)) { await model.load() }
            .sheet(item: $form) { sheet(for: $0).inSheet(of: app) }
            .holdsMenuBar(while: form != nil)
            .confirmationDialog(
                t("Zug „{name}“ löschen?", ["name": leaving?.name ?? ""]),
                isPresented: Binding(get: { leaving != nil }, set: { if !$0 { leaving = nil } }), presenting: leaving
            ) { train in
                Button(t("Zug löschen"), role: .destructive) { Task { await model.delete(train) } }
                Button(t("Abbrechen"), role: .cancel) {}
            } message: { _ in
                Text(
                    t(
                        "Nur die Zusammenstellung wird gelöscht. Die zugeordneten Datensätze bleiben erhalten und stehen weiterhin in Ihrer Sammlung — auch in anderen Zügen."
                    ))
            }
            .printable { await document() }
        }

        @ViewBuilder
        private var problem: some View {
            if let error = model.activity.error, form == nil {
                ErrorCard(error: error, dismiss: { model.activity.error = nil }).padding(Space.large)
            }
        }

        @ViewBuilder
        private func sheet(for form: Form) -> some View {
            switch form {
            case .new: TrainSheet(model: model, train: nil)
            case .edit(let train): TrainSheet(model: model, train: train)
            case .vehicles:
                RecordPicker(
                    title: t("Zum Zug hinzufügen"),
                    subtitle: t("Zug „{name}“ — die Fahrzeuge kommen in der Reihenfolge ans Ende, in der Sie sie ankreuzen.", ["name": model.selected?.name ?? ""]),
                    excluded: Set(model.parts.map(\.id)), activity: model.activity, add: model.add
                ) {}
            }
        }

        private func document() async -> PrintDocument? {
            guard let train = model.selected, let overview = model.overview, model.isShown else { return nil }
            let images = app.workspace.primaryImages
            let parts = model.parts
            let pictures = await PrintPictures.load(
                parts.compactMap { images[$0.id] }, kernel: app.kernel, pixels: 260)
            return TrainPaper.document(
                train, parts: parts, overview: overview, missingLengths: model.missing("length_mm"),
                missingValues: model.missing("collector_value"),
                pictures: images.compactMapValues { pictures[$0] }, caption: app.workspace.caption)
        }
    }
}

/// When a view that loads for itself has to load again.
struct LoadKey: Equatable {
    let collection: Int
    let revision: Int

    @MainActor init(_ workspace: WorkspaceModel) {
        collection = workspace.collectionId
        revision = workspace.revision
    }
}

private struct TrainList: View {
    let model: TrainsModel
    let create: () -> Void
    let edit: (Train) -> Void
    let delete: (Train) -> Void

    var body: some View {
        VStack(spacing: 0) {
            List(selection: Binding(get: { model.selectedId }, set: { id in if let id { Task { await model.show(id) } } })) {
                ForEach(model.trains) { train in
                    VStack(alignment: .leading, spacing: 1) {
                        Text(train.name).text(.body).lineLimit(1)
                        if let description = train.description?.nonBlank {
                            Text(description).text(.caption).foregroundStyle(.secondary).lineLimit(1)
                        }
                    }
                    .help(train.name)
                    .accessibilityElement(children: .combine)
                }
            }
            .contextMenu(forSelectionType: Int.self) { ids in
                if let train = train(ids) {
                    Button(t("Name und Beschreibung …")) { edit(train) }
                    Divider()
                    Button(t("Zug löschen …"), role: .destructive) { delete(train) }
                }
            } primaryAction: { ids in
                if let train = train(ids) { edit(train) }
            }
            .onDeleteCommand { if let train = model.selected { delete(train) } }
            .accessibilityLabel(t("Züge"))
            Divider()
            Button(t("Neuer Zug …"), systemImage: "plus", action: create)
                .buttonStyle(.borderless).lineLimit(1)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(Space.medium)
        }
    }

    private func train(_ ids: Set<Int>) -> Train? { model.trains.first { ids.contains($0.id) } }
}

private struct TrainSheet: View {
    let model: TrainsModel
    let train: Train?
    @Environment(\.dismiss) private var dismiss
    @State private var name: String
    @State private var description: String
    @FocusState private var isNameFocused: Bool

    init(model: TrainsModel, train: Train?) {
        self.model = model
        self.train = train
        _name = State(initialValue: train?.name ?? "")
        _description = State(initialValue: train?.description ?? "")
    }

    var body: some View {
        SheetFrame(
            title: train == nil ? t("Neuen Zug anlegen") : t("Zug ändern"), width: 440, error: model.activity.error
        ) {
            FormField(label: t("Name des Zuges"), text: $name, prompt: t("zum Beispiel Rheingold 1962"))
                .focused($isNameFocused)
            FormField(
                label: t("Beschreibung"), text: $description,
                help: t("Zum Beispiel, wann und wo dieser Zug fährt. Kann leer bleiben."))
        } footer: {
            BusyMark(isBusy: model.activity.isBusy)
            CloseButton(label: t("Abbrechen"))
            Button(train == nil ? t("Zug anlegen") : t("Speichern")) {
                Task { if await model.save(name: name, description: description, to: train) { dismiss() } }
            }
            .keyboardShortcut(.defaultAction).disabled(name.nonBlank == nil || model.activity.isBusy)
        }
        .onAppear {
            model.activity.error = nil
            isNameFocused = true
        }
    }
}
