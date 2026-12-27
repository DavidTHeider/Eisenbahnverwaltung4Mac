import SwiftUI

/// A locked collection asks for its password. Fills the window: behind it is
/// nothing that could be used.
struct UnlockView: View {
    @Environment(AppModel.self) private var app

    var body: some View { UnlockForm(model: LockModel(app: app)) }
}

private struct UnlockForm: View {
    @State var model: LockModel
    @State private var password = ""
    @State private var code = ""
    @State private var usesCode = false
    @FocusState private var isFocused: Bool

    private var entered: String { usesCode ? code : password }

    var body: some View {
        GateFrame(
            symbol: "lock.fill", title: t("Ihre Sammlung ist verschlossen"),
            subtitle: usesCode
                ? t("Bitte geben Sie einen Ihrer ausgedruckten Wiederherstellungscodes ein.")
                : t("Bitte geben Sie das Kennwort ein, mit dem Sie sie verschlossen haben.")
        ) {
            if let error = model.activity.error { ErrorCard(error: error) }
            if usesCode {
                FormField(
                    label: t("Wiederherstellungscode"), text: $code,
                    help: t("Einer der zehn Codes, die Sie beim Verschließen ausgedruckt haben.")
                )
                .focused($isFocused)
            } else {
                PasswordField(label: t("Kennwort"), text: $password).focused($isFocused)
            }
        } footer: {
            Button(t("Aufschließen"), action: open)
                .keyboardShortcut(.defaultAction)
                .disabled(model.activity.isBusy || entered.trimmed.isEmpty)
            BusyMark(isBusy: model.activity.isBusy)
            Spacer()
            if model.app.profiles?.profiles.isEmpty == false {
                Button(t("Anderes Profil …")) { model.app.sheet = .profiles }
            }
            // Offered, not hidden: whoever forgot the password cannot get at
            // the settings to look for another way in.
            if model.hasRecoveryCodes {
                Button(usesCode ? t("Doch das Kennwort eingeben") : t("Kennwort vergessen?")) {
                    usesCode.toggle()
                    model.activity.error = nil
                    isFocused = true
                }
                .buttonStyle(.link)
            }
        }
        .onAppear { isFocused = true }
        .onDisappear(perform: forget)
    }

    private func open() {
        guard !entered.trimmed.isEmpty else { return }
        model.open(password: usesCode ? nil : password, recoveryCode: usesCode ? code : nil, then: forget)
    }

    private func forget() {
        password = ""
        code = ""
    }
}
