import SwiftUI

/// Creates a layout, or changes one.
struct LayoutSheet: View {
    let model: LayoutsModel
    let layout: Layout?
    @Environment(\.dismiss) private var dismiss
    @State private var draft: LayoutDraft
    @FocusState private var isNameFocused: Bool

    init(model: LayoutsModel, layout: Layout?) {
        self.model = model
        self.layout = layout
        _draft = State(initialValue: layout.map(LayoutDraft.init) ?? LayoutDraft())
    }

    var body: some View {
        SheetFrame(
            title: layout == nil ? t("Neue Anlage") : t("Anlage bearbeiten"), width: 480, error: model.activity.error
        ) {
            FormField(label: t("Name der Anlage"), text: $draft.name, prompt: t("zum Beispiel Kellerbahn"))
                .focused($isNameFocused)
            FormField(label: t("Beschreibung"), text: $draft.description, help: t("Zum Beispiel Maße und Standort. Kann leer bleiben."))
            LabeledField(label: t("Gleissystem"), help: t("Aus der Liste oder ein eigenes Wort.")) {
                HStack(spacing: Space.small) {
                    TextField("", text: $draft.trackSystem).labelsHidden().textFieldStyle(.roundedBorder).carriesCaption()
                    Menu {
                        ForEach(model.trackSystems) { system in Button(system.name) { draft.choose(system) } }
                    } label: {
                        Image(systemName: "chevron.up.chevron.down")
                    }
                    .menuStyle(.borderlessButton).menuIndicator(.hidden).fixedSize()
                    .disabled(model.trackSystems.isEmpty)
                    .help(t("Gleissystem aus der Liste wählen"))
                    .accessibilityLabel(t("Gleissystem aus der Liste wählen"))
                }
            }
            FormField(label: t("Spurweite"), text: $draft.gauge, prompt: t("zum Beispiel H0"))
        } footer: {
            BusyMark(isBusy: model.activity.isBusy)
            CloseButton(label: t("Abbrechen"))
            Button(layout == nil ? t("Anlage anlegen") : t("Speichern"), action: save)
                .keyboardShortcut(.defaultAction).disabled(draft.fields == nil || model.activity.isBusy)
        }
        .onAppear {
            model.activity.error = nil
            isNameFocused = true
        }
        .task { await model.loadTrackSystems() }
    }

    private func save() {
        guard let fields = draft.fields else { return }
        Task { if await model.save(fields, to: layout) { dismiss() } }
    }
}

/// Role, number and note of one piece.
struct LayoutEntrySheet: View {
    let model: LayoutsModel
    let entry: LayoutItem
    @Environment(\.dismiss) private var dismiss
    @State private var role: LayoutRole
    @State private var quantity: String
    @State private var note: String
    @State private var problem: String?

    init(model: LayoutsModel, entry: LayoutItem) {
        self.model = model
        self.entry = entry
        _role = State(initialValue: entry.role)
        _quantity = State(initialValue: Format.input(Double(entry.quantity)))
        _note = State(initialValue: entry.notes ?? "")
    }

    var body: some View {
        SheetFrame(title: t("Zuordnung ändern"), subtitle: entry.item.name, width: 440, error: model.activity.error) {
            RoleChoice(role: $role)
            CountField(
                label: t("Anzahl"), text: $quantity,
                help: alreadyThere.map { t("Dort sind schon {n}. Die neuen kommen dazu.", ["n": Format.decimal($0)]) },
                problem: problem)
            FormField(label: t("Notiz"), text: $note, prompt: t("zum Beispiel aus der blauen Kiste"))
        } footer: {
            BusyMark(isBusy: model.activity.isBusy)
            CloseButton(label: t("Abbrechen"))
            Button(t("Speichern"), action: save).keyboardShortcut(.defaultAction).disabled(model.activity.isBusy)
        }
        .onAppear { model.activity.error = nil }
    }

    /// The other role holds this piece too: then the numbers come together.
    private var alreadyThere: Int? {
        guard role != entry.role else { return nil }
        return model.contents.first { $0.item.id == entry.item.id && $0.role == role }?.quantity
    }

    private func save() {
        guard let count = Numbers.count(quantity) else {
            problem = t("Bitte geben Sie eine ganze Zahl ab 1 ein.")
            return
        }
        problem = nil
        Task { if await model.change(entry, role: role, quantity: count, note: note) { dismiss() } }
    }
}

/// Records for a layout, all of them in one role and number.
struct PiecePicker: View {
    let model: LayoutsModel
    let layout: Layout
    @State private var role = LayoutRole.installed
    @State private var quantity = "1"

    var body: some View {
        RecordPicker(
            title: t("Stücke hinzufügen"), subtitle: t("Anlage „{name}“", ["name": layout.name]),
            note: model.note, activity: model.activity,
            add: { await model.add($0, role: role, quantity: Numbers.count(quantity) ?? 1) },
            isReady: Numbers.count(quantity) != nil
        ) {
            HStack(alignment: .top, spacing: Space.huge) {
                RoleChoice(role: $role)
                CountField(
                    label: t("Anzahl je Datensatz"), text: $quantity,
                    problem: Numbers.count(quantity) == nil ? t("Bitte geben Sie eine ganze Zahl ab 1 ein.") : nil)
            }
        }
    }
}

private struct RoleChoice: View {
    @Binding var role: LayoutRole

    var body: some View {
        LabeledField(label: t("Rolle")) {
            Picker("", selection: $role) {
                ForEach(LayoutRole.allCases) { Text($0.label).tag($0) }
            }
            .labelsHidden().pickerStyle(.segmented).fixedSize().carriesCaption()
        }
    }
}
