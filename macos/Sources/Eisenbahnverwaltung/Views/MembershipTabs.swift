import SwiftUI

/// Where a record runs along. The list of trains assembles a train from its
/// side; this one answers the question in front of a single model.
struct TrainMembershipTab: View {
    let itemId: Int
    @Environment(AppModel.self) private var app
    @State private var model = TrainMembershipModel()
    @State private var createsTrain = false

    var body: some View {
        let workspace = app.workspace
        Card {
            SectionHeading(title: t("Züge mit diesem Datensatz")) {
                Menu(t("Zum Zug hinzufügen")) {
                    ForEach(model.available) { train in
                        Button(train.name) { Task { await model.join(train, itemId, in: workspace) } }
                    }
                    if !model.available.isEmpty { Divider() }
                    Button(t("Neuer Zug …")) { createsTrain = true }
                }
                .fixedSize()
                .disabled(!model.isLoaded || model.activity.isBusy)
                .help(t("Angeboten werden alle Züge dieser Sammlung, in denen der Datensatz noch nicht fährt."))
            }
            if let error = model.activity.error, !createsTrain {
                ErrorCard(error: error, dismiss: { model.activity.error = nil })
            }
            if !model.isLoaded {
                BusyMark(isBusy: model.activity.error == nil)
            } else if model.mine.isEmpty {
                EmptyState(
                    title: t("In keinem Zug"),
                    description: t(
                        "Dieser Datensatz gehört noch zu keiner Zusammenstellung. Oben ordnen Sie ihn einem Zug zu — er darf in mehreren fahren."
                    ), symbol: "tram")
                .frame(maxWidth: .infinity)
            } else {
                EntryList(label: t("Züge mit diesem Datensatz"), entries: model.mine, showsTitles: true) { train in
                    [
                        EntryAction(title: t("Zug zeigen"), symbol: "arrow.right.circle", role: .primary) {
                            model.open(train, in: workspace)
                        },
                        EntryAction(title: t("Aus dem Zug lösen"), symbol: "minus.circle", role: .removal) {
                            Task { await model.leave(train, itemId, in: workspace) }
                        },
                    ]
                } row: { train in
                    VStack(alignment: .leading, spacing: 2) {
                        Text(train.name).text(.strong)
                        if let description = train.description?.nonBlank {
                            Text(description).text(.label).foregroundStyle(.secondary)
                        }
                    }
                }
                Text(
                    t(
                        "Ein Datensatz darf in mehreren Zügen fahren. „Aus dem Zug lösen“ nimmt ihn nur aus der Zusammenstellung — der Datensatz selbst bleibt unverändert in Ihrer Sammlung."
                    )
                )
                .text(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
        .task(id: workspace.revision) { await model.load(itemId, in: workspace) }
        .sheet(isPresented: $createsTrain) {
            NewTrainSheet(itemId: itemId, model: model)
                .environment(app)
                .environment(\.textScale, app.textSize.factor)
        }
        .holdsMenuBar(while: createsTrain)
    }
}

struct NewTrainSheet: View {
    let itemId: Int
    let model: TrainMembershipModel
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @State private var name = ""
    @State private var description = ""
    @FocusState private var isNameFocused: Bool

    var body: some View {
        SheetFrame(
            title: t("Neuen Zug anlegen"),
            subtitle: t(
                "„{name}“ fährt gleich darin mit.", ["name": app.workspace.detail?.item.name ?? ""]),
            width: 440, error: model.activity.error
        ) {
            FormField(label: t("Name des Zuges"), text: $name, prompt: t("zum Beispiel Rheingold 1962"))
                .focused($isNameFocused)
            FormField(
                label: t("Beschreibung"), text: $description,
                help: t("Zum Beispiel, wann und wo dieser Zug fährt. Kann leer bleiben."))
        } footer: {
            BusyMark(isBusy: model.activity.isBusy)
            CloseButton(label: t("Abbrechen"))
            Button(t("Zug anlegen")) {
                Task {
                    if await model.create(name: name, description: description, for: itemId, in: app.workspace) {
                        dismiss()
                    }
                }
            }
            .keyboardShortcut(.defaultAction).disabled(name.nonBlank == nil || model.activity.isBusy)
        }
        .onAppear {
            model.activity.error = nil
            isNameFocused = true
        }
    }
}

/// In which layouts this piece is — else it gets installed twice.
///
/// Unlike with trains there is a role: the same piece may be installed and
/// kept in reserve in the same layout.
struct LayoutMembershipTab: View {
    let itemId: Int
    @Environment(AppModel.self) private var app
    @State private var model = LayoutMembershipModel()
    @State private var assigns = false

    var body: some View {
        let workspace = app.workspace
        Card {
            SectionHeading(title: t("Anlagen mit diesem Datensatz")) {
                Button(t("Einer Anlage zuordnen …"), systemImage: "plus") { assigns = true }
                    .disabled(!model.isLoaded || model.activity.isBusy)
            }
            if let error = model.activity.error, !assigns {
                ErrorCard(error: error, dismiss: { model.activity.error = nil })
            }
            if !model.isLoaded {
                BusyMark(isBusy: model.activity.error == nil)
            } else if model.mine.isEmpty {
                EmptyState(
                    title: t("In keiner Anlage"),
                    description: t("Dieses Stück ist noch keiner Anlage zugeordnet."),
                    symbol: "point.topleft.down.to.point.bottomright.curvepath")
                .frame(maxWidth: .infinity)
            } else {
                EntryList(label: t("Anlagen mit diesem Datensatz"), entries: model.mine, showsTitles: true) { entry in
                    [
                        EntryAction(title: t("Anlage zeigen"), symbol: "arrow.right.circle", role: .primary) {
                            model.open(entry.layout, in: workspace)
                        },
                        EntryAction(title: t("Zuordnung lösen"), symbol: "minus.circle", role: .removal) {
                            Task { await model.release(entry, itemId, in: workspace) }
                        },
                    ]
                } row: { entry in
                    LayoutMembershipRow(entry: entry)
                }
            }
        }
        .task(id: workspace.revision) { await model.load(itemId, in: workspace) }
        .sheet(isPresented: $assigns) {
            LayoutAssignmentSheet(itemId: itemId, model: model)
                .environment(app)
                .environment(\.textScale, app.textSize.factor)
        }
        .holdsMenuBar(while: assigns)
    }
}

private struct LayoutMembershipRow: View {
    let entry: LayoutMembership

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.medium) {
            Text("\(Format.decimal(entry.quantity)) ×").monospacedDigit()
            Text(entry.layout.name).text(.strong)
            Badge(text: entry.role.label, tone: entry.role == .missing ? .warning : .neutral)
        }
    }
}

struct LayoutAssignmentSheet: View {
    let itemId: Int
    let model: LayoutMembershipModel
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @State private var draft: LayoutAssignmentDraft
    @FocusState private var isNameFocused: Bool

    init(itemId: Int, model: LayoutMembershipModel) {
        self.itemId = itemId
        self.model = model
        _draft = State(initialValue: LayoutAssignmentDraft(layouts: model.all))
    }

    var body: some View {
        SheetFrame(
            title: t("Einer Anlage zuordnen"), subtitle: app.workspace.detail?.item.name, width: 460,
            error: model.activity.error
        ) {
            LabeledField(label: t("Anlage")) {
                Picker("", selection: $draft.target) {
                    if draft.target == .none { Text(t("Bitte wählen")).tag(LayoutAssignmentDraft.Target.none) }
                    ForEach(model.all) { Text($0.layout.name).tag(LayoutAssignmentDraft.Target.existing($0.id)) }
                    Divider()
                    Text(t("Neue Anlage …")).tag(LayoutAssignmentDraft.Target.new)
                }
                .labelsHidden().carriesCaption()
            }
            if draft.target == .new {
                FormField(
                    label: t("Name der Anlage"), text: $draft.newName, problem: draft.problems[.name],
                    prompt: t("zum Beispiel Kellerbahn")
                )
                .focused($isNameFocused)
            }
            LabeledField(label: t("Rolle")) {
                Picker("", selection: $draft.role) {
                    ForEach(LayoutRole.allCases) { Text($0.label).tag($0) }
                }
                .labelsHidden().pickerStyle(.segmented).fixedSize().carriesCaption()
            }
            CountField(
                label: t("Anzahl"), text: $draft.quantity,
                help: model.alreadyThere(draft).map {
                    t("Dort sind schon {n}. Die neuen kommen dazu.", ["n": Format.decimal($0)])
                }, problem: draft.problems[.quantity])
            FormField(label: t("Notiz"), text: $draft.note, prompt: t("zum Beispiel aus der blauen Kiste"))
        } footer: {
            BusyMark(isBusy: model.activity.isBusy)
            CloseButton(label: t("Abbrechen"))
            Button(t("Zuordnen"), action: assign)
                .keyboardShortcut(.defaultAction).disabled(draft.target == .none || model.activity.isBusy)
        }
        .onAppear {
            model.activity.error = nil
            isNameFocused = draft.target == .new
        }
        .onChange(of: draft.target) { if draft.target == .new { isNameFocused = true } }
    }

    private func assign() {
        guard let assignment = draft.collect() else { return }
        Task {
            if await model.assign(assignment, itemId, in: app.workspace) {
                dismiss()
            } else if let created = model.leftOver {
                draft.target = .existing(created)
            }
        }
    }
}
