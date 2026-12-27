import SwiftUI

/// What the fields are called. Applies as soon as a field is left.
struct CaptionSettings: View {
    let app: AppModel

    var body: some View {
        if app.workspace.isReady {
            CaptionForm(app: app)
        } else {
            NeedsCollection(isLocked: app.isLocked)
        }
    }
}

private struct CaptionForm: View {
    let app: AppModel
    @State private var model: CaptionsModel

    init(app: AppModel) {
        self.app = app
        _model = State(initialValue: CaptionsModel(workspace: app.workspace))
    }

    var body: some View {
        Form {
            Section {
                Explanation(
                    t("Links steht die vorgegebene Beschriftung, rechts können Sie Ihre eigene eintragen. Sie ändert nur, wie das Feld heißt — nicht, was darin steht.")
                        + " " + t("Leeren heißt: Es gilt wieder die vorgegebene, und die wird mit der Sprache übersetzt."))
                if let error = model.activity.error { ErrorCard(error: error) }
            }
            ForEach(Fields.groups) { group in
                Section(t(group.title)) {
                    ForEach(group.fields) { CaptionRow(model: model, field: $0.name, own: model.own($0.name)) }
                }
            }
            Section {
                LabeledContent {
                    Button(t("Kataloge …")) {
                        NSApp.windows.first { $0.canBecomeMain && $0.isVisible && $0 != NSApp.keyWindow }?
                            .makeKeyAndOrderFront(nil)
                        app.sheet = .catalogs
                    }
                } label: {
                    Text(t("Was die Felder zur Auswahl anbieten, pflegen Sie in den Katalogen."))
                }
            }
        }
        .formStyle(.grouped)
        .task(id: Language.shared.choice) { await model.load() }
    }
}

private struct CaptionRow: View {
    let model: CaptionsModel
    let field: String
    /// What applies right now. Empty: the shipped one.
    let own: String
    @State private var text = ""
    @FocusState private var isFocused: Bool

    var body: some View {
        let shipped = model.shippedCaption(field)
        LabeledContent {
            HStack(spacing: Space.small) {
                TextField("", text: $text)
                    .multilineTextAlignment(.leading).labelsHidden().textFieldStyle(.roundedBorder).focused($isFocused)
                    .accessibilityLabel(t("Eigene Beschriftung für „{feld}“", ["feld": shipped]))
                    .onSubmit(apply)
                Button {
                    text = ""
                    apply()
                } label: {
                    Image(systemName: "arrow.uturn.backward")
                }
                .buttonStyle(.borderless)
                .opacity(own.isEmpty ? 0 : 1).disabled(own.isEmpty)
                .help(t("Auf Vorgabe zurücksetzen"))
                .accessibilityLabel(t("Auf Vorgabe zurücksetzen"))
                .accessibilityHidden(own.isEmpty)
            }
        } label: {
            Text(shipped).fontWeight(own.isEmpty ? .regular : .semibold)
        }
        .onChange(of: own, initial: true) { text = own }
        .onChange(of: isFocused) { if !isFocused { apply() } }
        .onDisappear(perform: apply)
    }

    private func apply() {
        guard text.trimmed != own else { return }
        Task {
            await model.set(field, to: text)
            // Typed the shipped one, or it did not work: show what applies.
            text = model.own(field)
        }
    }
}
