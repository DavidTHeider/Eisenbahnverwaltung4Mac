import SwiftUI

/// The two doors there are: one outwards, to look for a newer version, and one
/// inwards, for programs on this computer. Both are shut unless opened here.
struct NetworkSettings: View {
    let app: AppModel

    var body: some View {
        Form {
            UpdateSection(app: app)
            InterfaceSections(model: InterfaceModel(kernel: app.kernel))
        }
        .formStyle(.grouped)
    }
}

private struct UpdateSection: View {
    let app: AppModel

    var body: some View {
        @Bindable var updates = app.updates
        Section(t("Neue Fassungen")) {
            Explanation(
                t(
                    "Die Eisenbahnverwaltung arbeitet vollständig auf Ihrem Rechner. Ohne die folgende Einstellung baut sie überhaupt keine Netzverbindung auf."
                ))
            Toggle(isOn: $updates.isWanted) {
                Text(t("Beim Start nach neuen Fassungen suchen"))
                Explanation(
                    t(
                        "Fragt beim Start bei GitHub nach der neuesten Veröffentlichung. Dabei geht nichts über Sie hinaus — keine Kennung, keine Fassung, nichts aus Ihrer Sammlung."
                    ))
            }
            // Asked at once: a switch that shows nothing until tomorrow looks
            // broken.
            .onChange(of: updates.isWanted) { check() }
            if updates.isWanted {
                HStack(alignment: .firstTextBaseline, spacing: Space.medium) {
                    BusyMark(isBusy: updates.state == .checking)
                    Text(updates.state.explanation(current: app.info?.version ?? ""))
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityAddTraits(.updatesFrequently)
                    Spacer()
                    if case .available(_, let page) = updates.state {
                        Link(t("Zur Fassung auf GitHub"), destination: page)
                    } else {
                        Button(t("Jetzt suchen"), action: check).disabled(updates.state == .checking)
                    }
                }
            }
        }
    }

    private func check() {
        guard let version = app.info?.version else { return }
        Task { await app.updates.checkIfWanted(current: version) }
    }
}

extension Updates.State {
    /// „Nothing found“ and „cannot find anything“ must not sound the same.
    @MainActor func explanation(current: String) -> String {
        switch self {
        case .off: t("Es wurde noch nicht gesucht.")
        case .checking: t("Es wird gesucht …")
        case .current: t("Sie haben die neueste Fassung ({fassung}).", ["fassung": current])
        case .noNetwork:
            t("Es kam keine brauchbare Antwort — vielleicht besteht gerade keine Verbindung zum Internet. Beim nächsten Start wird es erneut versucht.")
        case .nothingPublished:
            t(
                "Die Suche findet nichts: GitHub kennt zu diesem Programm keine abrufbare Veröffentlichung. Solange das so bleibt, meldet die Einstellung nie eine neue Fassung."
            )
        case .refused(tooManyRequests: true):
            t(
                "GitHub hat die Anfrage abgewiesen, weil von dieser Verbindung aus zu viele kamen. Beim nächsten Start wird es erneut versucht."
            )
        case .refused(tooManyRequests: false):
            t("GitHub hat die Anfrage abgewiesen. Beim nächsten Start wird es erneut versucht.")
        case .available(let version, _): t("Fassung {fassung} ist verfügbar", ["fassung": version])
        }
    }
}
