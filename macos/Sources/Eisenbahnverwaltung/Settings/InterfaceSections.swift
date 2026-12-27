import SwiftUI

/// The local interface. „Other programs on this computer may read your
/// collection“ says what it does; „enables the REST API“ would not.
struct InterfaceSections: View {
    @State private var model: InterfaceModel
    @State private var asksForWriting = false

    init(model: InterfaceModel) { _model = State(initialValue: model) }

    var body: some View {
        Section(t("Schnittstelle für andere Programme")) {
            Explanation(
                t(
                    "Damit dürfen andere Programme auf diesem Rechner Ihre Sammlung lesen — etwa eine Auswertung, die Sie selbst schreiben, oder ein Sprachmodell, das auf Ihrem Rechner läuft. Die Verbindung geht nur auf diesem Rechner; sie verlässt Ihren Rechner nicht."
                ))
            Toggle(isOn: Binding(get: { model.isOn }, set: { on in Task { await model.turn(on: on) } })) {
                Text(t("Schnittstelle für andere Programme öffnen"))
                Explanation(
                    t("Ab Werk aus. Solange sie aus ist, nimmt die Eisenbahnverwaltung keine Anfragen an."))
            }
            .disabled(model.activity.isBusy || model.state == nil)
            if let error = model.activity.error { ErrorCard(error: error) }
            if let key = model.key { NewKey(key: key) { model.forgetKey() } }
        }
        .task { await model.load() }
        .onDisappear { model.forgetKey() }
        if model.isOn {
            Section {
                InterfacePlace(model: model)
                LabeledContent(t("Andere Programme dürfen:")) {
                    HStack(spacing: Space.medium) {
                        Text(model.state?.mayWrite == true ? t("lesen und ändern") : t("nur lesen")).text(.strong)
                        // A button and no switch: a switch turns before anyone
                        // was asked. Allowing less is never the dangerous way.
                        if model.state?.mayWrite == true {
                            Button(t("Ändern nicht mehr erlauben")) { Task { await model.allowWriting(false) } }
                        } else {
                            Button(t("Ändern erlauben …")) { asksForWriting = true }
                        }
                    }
                }
                Button(t("Neues Kennwort vergeben")) { Task { await model.renewKey() } }
                    .help(t("Das bisherige Kennwort gilt dann nicht mehr."))
            } footer: {
                Explanation(
                    t(
                        "Löschen, Sicherungen zurückspielen und Profile verwalten geht nie über die Schnittstelle — nur hier im Fenster."
                    ))
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .disabled(model.activity.isBusy)
            .confirmationDialog(t("Ändern erlauben?"), isPresented: $asksForWriting) {
                Button(t("Ändern erlauben")) { Task { await model.allowWriting(true) } }
                Button(t("Abbrechen"), role: .cancel) {}
            } message: {
                Text(
                    t(
                        "Wollen Sie wirklich erlauben, dass andere Programme Ihre Sammlung ändern? Ein Fehler in einem solchen Programm ändert dann Ihre Daten."
                    ))
            }
            if let commands = model.commands { InterfaceCommandList(commands: commands) }
        }
    }
}

/// The only place and the only moment in which the key can be read.
private struct NewKey: View {
    let key: String
    let done: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: Space.medium) {
            Warning(t("Notieren Sie dieses Kennwort jetzt. Es wird nicht noch einmal angezeigt."))
            CopyableText(text: key)
            Explanation(
                t(
                    "Ein Programm weist sich damit aus. Wer es hat, darf so viel, wie unten eingestellt ist — geben Sie es nur Programmen, denen Sie vertrauen."
                ))
            Button(t("Kennwort ist notiert"), action: done)
        }
    }
}

private struct InterfacePlace: View {
    @Bindable var model: InterfaceModel
    @Environment(\.textScale) private var scale

    var body: some View {
        LabeledContent(t("Adresse")) { CopyableText(text: model.address("aufruf")) }
        LabeledContent {
            CopyableText(text: model.address("mcp"))
        } label: {
            Text(t("Für ein Sprachmodell"))
            Explanation(
                t(
                    "Wer ein Sprachmodell auf diesem Rechner betreibt, trägt die zweite Adresse und das Kennwort dort ein. Das Modell bekommt dann Werkzeuge, mit denen es Ihre Sammlung durchsuchen kann — löschen kann es nichts."
                ))
        }
        LabeledContent {
            HStack(spacing: Space.medium) {
                TextField("", text: $model.port)
                    .labelsHidden().textFieldStyle(.roundedBorder).frame(width: 80 * scale)
                    .accessibilityLabel(t("Anschluss"))
                    .onSubmit { Task { await model.applyPort() } }
                Button(t("Anschluss übernehmen")) { Task { await model.applyPort() } }
                    .disabled(!model.portIsChanged || model.portProblem != nil)
            }
        } label: {
            Text(t("Anschluss"))
            if let problem = model.portProblem {
                Label(problem, systemImage: "exclamationmark.circle.fill").text(.label).foregroundStyle(.red)
            } else {
                Explanation(t("Zwischen 1024 und 65535. Ab Werk 4711."))
            }
        }
    }
}

/// From the list the application itself uses, so it is never out of date.
private struct InterfaceCommandList: View {
    let commands: InterfaceCommands

    var body: some View {
        Section {
            DisclosureGroup(t("Verfügbare Aufrufe")) {
                list(t("Lesend ({anzahl})", ["anzahl": commands.lesend.count]), commands.lesend)
                list(t("Ändernd ({anzahl})", ["anzahl": commands.schreibend.count]), commands.schreibend)
            }
        }
    }

    private func list(_ title: String, _ names: [String]) -> some View {
        VStack(alignment: .leading, spacing: Space.small) {
            Text(title).text(.strong)
            Text(names.joined(separator: ", ")).text(.label).monospaced().textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}
