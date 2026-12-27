import SwiftUI

/// The sheets on top of the list of profiles.
struct ProfileQuestionSheet: View {
    let model: ProfilesModel
    let question: ProfilesModel.Question

    var body: some View {
        switch question {
        case .code(let profile):
            CodeSheet(
                title: t("Code eingeben"),
                explanation: t("„{name}“ ist mit einem zweiten Faktor geschützt.", ["name": profile.name]),
                action: t("Öffnen")
            ) { try await model.unlock(profile, code: $0) }
        case .turnOff(let profile):
            CodeSheet(
                title: t("Zweiten Faktor ausschalten"),
                explanation: t(
                    "Zum Ausschalten brauchen wir noch einmal einen Code — sonst könnte ihn jeder abschalten, der gerade vor dem Rechner sitzt."),
                action: t("Ausschalten")
            ) { try await model.turnOff(profile, code: $0) }
        case .turnOn(let profile, let proposal):
            if let codes = model.codes {
                RecoveryCodesView(codes: codes) {
                    model.question = nil
                    model.codes = nil
                }
            } else {
                SecondFactorSetup(proposal: proposal) { try await model.turnOn(profile, proposal, code: $0) }
            }
        }
    }
}

/// Asks for a code from the phone, or a recovery code.
private struct CodeSheet: View {
    let title: String
    let explanation: String
    let action: String
    let submit: @MainActor (String) async throws -> Void
    @State private var code = ""
    @State private var activity = Activity()
    @FocusState private var isFocused: Bool

    var body: some View {
        SheetFrame(title: title, subtitle: explanation, width: 420, error: activity.error) {
            FormField(
                label: t("Code aus Ihrer Authenticator-App"), text: $code,
                help: t("Kein Telefon zur Hand? Einer Ihrer Wiederherstellungscodes geht hier auch.")
            )
            .focused($isFocused)
        } footer: {
            BusyMark(isBusy: activity.isBusy)
            CloseButton(label: t("Abbrechen"))
            Button(action) { Task { await send() } }
                .keyboardShortcut(.defaultAction).disabled(activity.isBusy || code.trimmed.isEmpty)
        }
        .onAppear { isFocused = true }
    }

    private func send() async {
        let entered = code
        // Right or wrong, it is used up.
        code = ""
        await activity.run { try await submit(entered) }
        isFocused = true
    }
}

private struct SecondFactorSetup: View {
    let proposal: SecondFactorProposal
    let submit: @MainActor (String) async throws -> Void
    @State private var code = ""
    @State private var activity = Activity()
    @FocusState private var isFocused: Bool
    @Environment(\.textScale) private var scale

    var body: some View {
        SheetFrame(title: t("Zweiten Faktor einschalten"), width: 580, error: activity.error) {
            HStack(alignment: .top, spacing: Space.huge) {
                QRCodeView(text: proposal.adresse, side: 200)
                    .accessibilityElement()
                    .accessibilityLabel(t("Der Code für Ihre Authenticator-App"))
                    .accessibilityAddTraits(.isImage)
                VStack(alignment: .leading, spacing: Space.large) {
                    Text(
                        t(
                            "Fotografieren Sie diesen Code mit Ihrer Authenticator-App und geben Sie danach die sechs Ziffern ein, die sie zeigt."
                        )
                    )
                    .fixedSize(horizontal: false, vertical: true)
                    FormField(label: t("Die sechs Ziffern aus der App"), text: $code, prompt: "123456")
                        .focused($isFocused)
                        .frame(maxWidth: 200 * scale)
                }
            }
            VStack(alignment: .leading, spacing: Space.small) {
                Text(t("Wenn das Fotografieren nicht geht, tippen Sie diese Zeichen in der App ein:"))
                    .text(.label).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                CopyableText(text: proposal.base32, display: proposal.base32.inGroupsOfFour)
            }
            Divider()
            Text(
                t(
                    "Der zweite Faktor schützt davor, dass jemand sich an Ihren laufenden Rechner setzt und Ihr Profil öffnet. Er schützt die Dateien nicht: wer sich an Ihrer Festplatte zu schaffen macht, kommt an die Sammlung. Dagegen hilft nur, die Festplatte zu verschlüsseln — das ist ein Häkchen in den Einstellungen Ihres Betriebssystems."
                )
            )
            .text(.label).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        } footer: {
            BusyMark(isBusy: activity.isBusy)
            CloseButton(label: t("Abbrechen"))
            Button(t("Einschalten")) { Task { await send() } }
                .keyboardShortcut(.defaultAction).disabled(activity.isBusy || code.trimmed.isEmpty)
        }
        .onAppear { isFocused = true }
    }

    private func send() async {
        let entered = code
        code = ""
        await activity.run { try await submit(entered) }
        isFocused = true
    }
}

extension String {
    /// „ABCD EFGH“ — the eye finds its place again while typing.
    var inGroupsOfFour: String {
        stride(from: 0, to: count, by: 4).map { String(dropFirst($0).prefix(4)) }.joined(separator: " ")
    }
}
