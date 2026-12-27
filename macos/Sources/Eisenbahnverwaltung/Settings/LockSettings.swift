import SwiftUI

/// Locking the collection. The tone is half of it: what a forgotten password
/// costs has to be said before it is set, not in a help text.
struct LockSettings: View {
    let app: AppModel
    @State private var model: LockModel
    @State private var sheet: Step?

    private enum Step: String, Identifiable {
        case lock, remove
        var id: String { rawValue }
    }

    init(app: AppModel) {
        self.app = app
        _model = State(initialValue: LockModel(app: app))
    }

    var body: some View {
        if app.workspace.isReady {
            form
                .task { await app.refreshLock() }
                .sheet(item: $sheet) { step in
                    Group {
                        if step == .lock { LockSheet(model: model) } else { RemoveLockSheet(model: model) }
                    }
                    .environment(\.textScale, app.textSize.factor)
                    .environment(\.locale, Language.shared.locale)
                }
        } else {
            NeedsCollection(isLocked: app.isLocked)
        }
    }

    private var form: some View {
        Form {
            Section {
                LabeledContent {
                    if model.isLocked {
                        Button(t("Verschluss aufheben …")) { sheet = .remove }
                    } else {
                        Button(t("Sammlung verschließen …")) { sheet = .lock }
                    }
                } label: {
                    Label {
                        Text(
                            model.isLocked
                                ? t("Ihre Sammlung ist mit einem Kennwort verschlossen.")
                                : t("Ihre Sammlung ist nicht verschlossen."))
                    } icon: {
                        Image(systemName: model.isLocked ? "lock.fill" : "lock.open")
                            .foregroundStyle(model.isLocked ? .green : .secondary)
                    }
                }
            } footer: {
                VStack(alignment: .leading, spacing: Space.medium) {
                    if model.isLocked {
                        Explanation(t("Beim Start fragt die Anwendung nach dem Kennwort."))
                    } else {
                        Explanation(
                            t(
                                "Ohne Kennwort liegt Ihre Sammlung als gewöhnliche Datei auf der Festplatte. Wer sie in die Hand bekommt, kann sie lesen — auch ohne die Eisenbahnverwaltung."
                            ))
                        Explanation(t("Ist sie verschlossen, fragt die Anwendung beim Start nach dem Kennwort."))
                    }
                    Explanation(LockSheet.limits)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .formStyle(.grouped)
    }
}

struct LockSheet: View {
    let model: LockModel
    @Environment(\.dismiss) private var dismiss
    @State private var password = ""
    @State private var repetition = ""
    @FocusState private var isFocused: Bool

    /// Only the database is encrypted. Whoever believes more is protected than
    /// is will be careless with the rest.
    static var limits: String {
        t("Verschlossen werden die Datensätze. Bilder, Dokumente und schon vorhandene Sicherungen bleiben gewöhnliche Dateien.")
    }

    private var differs: Bool { !repetition.isEmpty && repetition != password }
    private var isComplete: Bool { !password.trimmed.isEmpty && repetition == password }

    var body: some View {
        if let codes = model.codes {
            RecoveryCodesView(codes: codes) {
                dismiss()
                model.codes = nil
            }
        } else {
            question
        }
    }

    private var question: some View {
        SheetFrame(title: t("Sammlung verschließen?"), width: 500, error: model.activity.error) {
            Warning(
                t(
                    "Wenn Sie dieses Kennwort vergessen, ist Ihre Sammlung verloren — auch der Hersteller kommt nicht daran. Sie bekommen deshalb zehn Wiederherstellungscodes zum Ausdrucken."
                ))
            PasswordField(
                label: t("Kennwort"), text: $password,
                help: t("Am besten ein ganzer Satz, den Sie sich merken können.")
            )
            .focused($isFocused)
            PasswordField(
                label: t("Kennwort wiederholen"), text: $repetition,
                problem: differs ? t("Die beiden Eingaben sind verschieden.") : nil)
            Explanation(LockSheet.limits)
        } footer: {
            BusyMark(isBusy: model.activity.isBusy)
            CloseButton(label: t("Abbrechen")).disabled(model.activity.isBusy)
            Button(t("Verschließen")) { Task { await lock() } }
                .keyboardShortcut(.defaultAction).disabled(model.activity.isBusy || !isComplete)
        }
        .interactiveDismissDisabled(model.activity.isBusy)
        .onAppear {
            model.activity.error = nil
            isFocused = true
        }
    }

    private func lock() async {
        guard await model.lock(password: password) else { return }
        password = ""
        repetition = ""
    }
}

struct RemoveLockSheet: View {
    let model: LockModel
    @Environment(\.dismiss) private var dismiss
    @State private var password = ""
    @FocusState private var isFocused: Bool

    var body: some View {
        SheetFrame(
            title: t("Verschluss aufheben?"),
            subtitle: t(
                "Danach liegt Ihre Sammlung wieder als gewöhnliche Datei auf der Festplatte. Zum Bestätigen geben Sie Ihr Kennwort ein."
            ), width: 440, error: model.activity.error
        ) {
            PasswordField(label: t("Kennwort"), text: $password).focused($isFocused)
        } footer: {
            BusyMark(isBusy: model.activity.isBusy)
            CloseButton(label: t("Abbrechen")).disabled(model.activity.isBusy)
            Button(t("Verschluss aufheben")) {
                Task {
                    guard await model.removeLock(password: password) else { return }
                    password = ""
                    dismiss()
                }
            }
            .keyboardShortcut(.defaultAction).disabled(model.activity.isBusy || password.trimmed.isEmpty)
        }
        .onAppear {
            model.activity.error = nil
            isFocused = true
        }
    }
}
