import SwiftUI

struct SparePartSheet: View {
    let itemId: Int
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @State private var draft: SparePartDraft
    @State private var activity = Activity()
    @FocusState private var isNameFocused: Bool

    init(itemId: Int, part: SparePart?) {
        self.itemId = itemId
        _draft = State(initialValue: part.map(SparePartDraft.init) ?? SparePartDraft())
    }

    var body: some View {
        SheetFrame(
            title: draft.id == nil ? t("Neues Ersatzteil") : t("Ersatzteil ändern"),
            subtitle: app.workspace.detail?.item.name, width: 480, error: activity.error
        ) {
            FormField(
                label: t("Bezeichnung des Ersatzteils"), text: $draft.name, problem: draft.problems[.name],
                prompt: t("zum Beispiel Haftreifen")
            )
            .focused($isNameFocused)
            HStack(alignment: .top, spacing: Space.large) {
                FormField(label: t("Teilenummer"), text: $draft.number)
                FormField(label: t("Hersteller des Ersatzteils"), text: $draft.manufacturer)
            }
            CountField(
                label: t("Menge"), text: $draft.quantity, help: t("Wie viele Stück Sie davon haben."),
                problem: draft.problems[.quantity])
            FormField(label: t("Notizen zum Ersatzteil"), text: $draft.notes)
        } footer: {
            BusyMark(isBusy: activity.isBusy)
            CloseButton(label: t("Abbrechen"))
            Button(t("Ersatzteil speichern"), action: save)
                .keyboardShortcut(.defaultAction).disabled(activity.isBusy)
        }
        .onAppear { isNameFocused = true }
    }

    private func save() {
        guard !activity.isBusy, let fields = draft.collect() else { return }
        Task {
            // Refused by the core, the sheet stays with everything in it.
            if await activity.run({ try await draft.save(fields, to: itemId, in: app.workspace) }) { dismiss() }
        }
    }
}

struct MaintenanceSheet: View {
    let itemId: Int
    let kinds: [String]
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @State private var draft: MaintenanceDraft
    @State private var activity = Activity()
    @FocusState private var isTitleFocused: Bool

    init(itemId: Int, event: MaintenanceEvent?, kinds: [String]) {
        self.itemId = itemId
        self.kinds = kinds
        _draft = State(initialValue: event.map { MaintenanceDraft($0, kinds: kinds) } ?? MaintenanceDraft())
    }

    var body: some View {
        SheetFrame(
            title: draft.id == nil ? t("Neuer Eintrag") : t("Eintrag ändern"),
            subtitle: app.workspace.detail?.item.name, width: 520, error: activity.error
        ) {
            FormField(
                label: t("Titel"), text: $draft.title, problem: draft.problems[.title],
                prompt: t("zum Beispiel Getriebe geölt")
            )
            .focused($isTitleFocused)
            HStack(alignment: .top, spacing: Space.large) {
                LabeledField(
                    label: t("Art der Arbeit"),
                    help: draft.kind == MaintenanceDraft.ownKind
                        ? nil : t("„Andere Art“ lässt Sie ein eigenes Wort verwenden.")
                ) {
                    Picker("", selection: $draft.kind) {
                        ForEach(kinds, id: \.self) { Text(t($0)).tag($0) }
                        Divider()
                        Text(t("Andere Art …")).tag(MaintenanceDraft.ownKind)
                    }
                    .labelsHidden().carriesCaption()
                }
                if draft.kind == MaintenanceDraft.ownKind {
                    FormField(
                        label: t("Eigene Art"), text: $draft.customKind, help: t("Zum Beispiel „Lackierung“."),
                        problem: draft.problems[.kind])
                }
            }
            HStack(alignment: .top, spacing: Space.large) {
                LabeledField(
                    label: t("Datum"), help: t("Wann die Arbeit erledigt war. Kann leer bleiben."),
                    problem: draft.problems[.date]
                ) { DateEntry(text: $draft.date) }
                FormField(
                    label: t("Kosten"), text: $draft.cost,
                    help: t("Was die Arbeit gekostet hat, in Euro. Kann leer bleiben."),
                    problem: draft.problems[.cost])
            }
            VStack(alignment: .leading, spacing: Space.small) {
                FormField(
                    label: t("Betriebsstunden bei dieser Arbeit"), text: $draft.hours,
                    help: t(
                        "Der Stand des Modells, als die Arbeit erledigt war. Damit rechnet die Werkstatt aus, wie lange sie her ist. Kann leer bleiben."
                    ), problem: draft.problems[.hours])
                if let current = app.workspace.detail?.item.number("operating_hours"),
                    draft.hours != Format.input(current)
                {
                    Button(t("Heutigen Stand übernehmen: {n}", ["n": Format.decimal(current)])) {
                        draft.hours = Format.input(current)
                    }
                    .buttonStyle(.link).text(.label)
                }
            }
            FormField(label: t("Notizen zur Wartung"), text: $draft.notes)
        } footer: {
            BusyMark(isBusy: activity.isBusy)
            CloseButton(label: t("Abbrechen"))
            Button(t("Wartung speichern"), action: save)
                .keyboardShortcut(.defaultAction).disabled(activity.isBusy)
        }
        .onAppear { isTitleFocused = true }
    }

    private func save() {
        guard !activity.isBusy, let fields = draft.collect() else { return }
        Task {
            if await activity.run({ try await draft.save(fields, to: itemId, in: app.workspace) }) { dismiss() }
        }
    }
}

/// How many pieces: typed, or stepped with the arrows beside it.
struct CountField: View {
    let label: String
    @Binding var text: String
    var help: String?
    var problem: String?
    @Environment(\.textScale) private var scale

    var body: some View {
        LabeledField(label: label, help: help, problem: problem) {
            HStack(spacing: Space.small) {
                TextField("", text: $text)
                    .labelsHidden().textFieldStyle(.roundedBorder).text(.body).frame(width: 70 * scale)
                    .carriesCaption()
                Stepper(
                    label, onIncrement: { step(1) },
                    onDecrement: (Numbers.count(text) ?? 1) > 1 ? { step(-1) } : nil
                )
                .labelsHidden()
            }
        }
    }

    private func step(_ offset: Int) { text = Format.input(Double(max(1, (Numbers.count(text) ?? 0) + offset))) }
}
