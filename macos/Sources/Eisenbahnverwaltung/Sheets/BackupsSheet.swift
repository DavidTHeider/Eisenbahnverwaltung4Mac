import SwiftUI

/// Backups: make one, keep a copy elsewhere, bring one back.
struct BackupsSheet: View {
    @Environment(AppModel.self) private var app

    var body: some View { Content(model: BackupsModel(workspace: app.workspace)) }

    private struct Content: View {
        @State var model: BackupsModel

        var body: some View {
            Group {
                if let choice = model.choice {
                    RestoreQuestion(model: model, choice: choice)
                } else {
                    BackupList(model: model)
                }
            }
            .interactiveDismissDisabled(model.work != nil)
            .task { await model.load() }
        }
    }
}

struct BackupList: View {
    @Environment(AppModel.self) private var app
    @Bindable var model: BackupsModel
    @State private var selection: String?

    var body: some View {
        SheetFrame(
            title: t("Sicherungen"),
            subtitle: t(
                "Die Eisenbahnverwaltung sichert vor jeder Umstellung automatisch. Hier legen Sie zusätzlich selbst eine an — oder spielen eine zurück."
            ),
            width: 720, height: 620,
            // Without an open collection the reason for that is worth knowing.
            error: model.activity.error ?? (app.workspace.isReady ? nil : app.workspace.error), scrolls: false
        ) {
            if app.workspace.isReady {
                NewBackup(model: model)
            } else {
                Label(
                    app.isLocked
                        ? t("Ihre Sammlung ist verschlossen. Zum Öffnen schließen Sie dieses Fenster und geben Ihr Kennwort ein.")
                        : t("Ihre Sammlung lässt sich gerade nicht öffnen. Wählen Sie eine Sicherung, um sie zurückzuholen."),
                    systemImage: app.isLocked ? "lock" : "lifepreserver"
                )
                .text(.strong).fixedSize(horizontal: false, vertical: true)
            }
            if model.files.isEmpty, model.hasLoaded, !model.activity.isBusy {
                EmptyState(
                    title: t("Noch keine Sicherung"),
                    description: t("Legen Sie eine an, bevor Sie größere Änderungen vornehmen."),
                    symbol: "externaldrive")
            } else {
                table
            }
        } footer: {
            SheetMessage(text: model.message, busy: busyText)
            Button(t("Andere Sicherung holen …"), action: bringIn).disabled(model.activity.isBusy)
                .help(t("Eine Sicherung von einem Stick, aus einem anderen Ordner oder von einem anderen Mac"))
            CloseButton().disabled(model.work != nil)
        }
    }

    private var busyText: String? {
        switch model.work {
        case .creating: t("Die Sicherung wird angelegt — bei vielen Bildern dauert das einen Augenblick.")
        case .copying: t("Die Kopie wird geschrieben …")
        case .fetching: t("Die Sicherung wird geholt …")
        default: nil
        }
    }

    private var table: some View {
        Table(model.files, selection: $selection) {
            TableColumn(t("Zeitpunkt")) { file in
                HStack(spacing: Space.small) {
                    Text(BackupsModel.moment(of: file)).text(.body).monospacedDigit().lineLimit(1)
                    if file.isEncrypted {
                        Image(systemName: "lock.fill").foregroundStyle(.secondary)
                            .help(t("Mit Kennwort geschützt")).accessibilityLabel(t("Mit Kennwort geschützt"))
                    }
                }
            }
            .width(min: 130, ideal: 170)
            TableColumn(t("Art")) { Text(BackupsModel.label(of: $0.kind)).text(.body).lineLimit(1) }
                .width(min: 90, ideal: 160)
            TableColumn(t("Größe")) { Text(Format.bytes($0.bytes)).text(.body).monospacedDigit().lineLimit(1) }
                .width(min: 60, ideal: 80)
            TableColumn(t("Aktionen")) { file in
                HStack(spacing: Space.medium) {
                    Button(t("Zurückspielen …")) { restore(file) }.buttonStyle(.bordered)
                    Button { copy(file) } label: { Image(systemName: "square.and.arrow.up") }
                        .buttonStyle(.borderless)
                        .help(t("Kopie ablegen …")).accessibilityLabel(t("Kopie ablegen …"))
                }
                .text(.body).disabled(model.activity.isBusy)
            }
            .width(min: 160, ideal: 200)
        }
        .contextMenu(forSelectionType: String.self) { ids in
            if let file = model.files.first(where: { ids.contains($0.id) }) {
                Button(t("Zurückspielen …")) { restore(file) }
                Button(t("Kopie ablegen …")) { copy(file) }
            }
        } primaryAction: { ids in
            if let file = model.files.first(where: { ids.contains($0.id) }) { restore(file) }
        }
        .accessibilityLabel(t("Vorhandene Sicherungen, neueste zuerst"))
    }

    private func restore(_ file: BackupFile) { Task { await model.choose(file) } }

    private func bringIn() {
        Task {
            guard let path = await FilePanels.open(t("Welche Sicherung möchten Sie holen?"), FilePanels.anyBackup)
            else { return }
            _ = await model.bringIn(path)
        }
    }

    private func copy(_ file: BackupFile) {
        Task {
            let ending = (file.filename as NSString).pathExtension
            guard
                let path = await FilePanels.save(
                    t("Kopie der Sicherung ablegen"), suggested: file.filename, [ending])
            else { return }
            _ = await model.copy(file, to: path)
        }
    }
}

private struct NewBackup: View {
    @Bindable var model: BackupsModel

    var body: some View {
        Card {
            HStack {
                Toggle(t("Diese Sicherung mit einem Kennwort schützen"), isOn: $model.protects)
                    .help(
                        t(
                            "Eine Sicherung ist das Einzige, was Ihren Rechner verlässt. Mit Kennwort kann niemand hineinsehen, der die Datei findet — auch die Dateinamen nicht."
                        ))
                Spacer()
                Button(t("Sicherung anlegen"), action: create)
                    .buttonStyle(.borderedProminent).disabled(!model.canCreate)
            }
            if model.protects {
                HStack(alignment: .top, spacing: Space.large) {
                    FormField(
                        label: t("Kennwort"), text: $model.password,
                        help: t("Am besten ein ganzer Satz, den Sie sich merken können."), isSecure: true)
                    FormField(
                        label: t("Kennwort wiederholen"), text: $model.repeated, problem: model.passwordProblem,
                        isSecure: true)
                }
                .onSubmit(create)
                Label {
                    Text(
                        t(
                            "Ohne dieses Kennwort lässt sich die Sicherung nicht mehr öffnen — von niemandem, auch nicht vom Hersteller. Schreiben Sie es auf und bewahren Sie es woanders auf als die Sicherung."
                        )
                    )
                    .fixedSize(horizontal: false, vertical: true)
                } icon: {
                    Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                }
            }
        }
    }

    private func create() { Task { await model.create() } }
}

/// The one question before everything is replaced.
struct RestoreQuestion: View {
    @Environment(AppModel.self) private var app
    @Bindable var model: BackupsModel
    let choice: BackupsModel.Choice

    var body: some View {
        SheetFrame(
            title: t("Stand vom {stand} zurückspielen?", ["stand": BackupsModel.moment(of: choice.file)]), width: 560,
            error: model.activity.error
        ) {
            if let contents = choice.contents {
                BackupFacts(contents: contents)
            } else {
                Text(t("Diese Sicherung ist mit einem Kennwort geschützt. Was darin steht, zeigt sich erst danach."))
                    .fixedSize(horizontal: false, vertical: true)
                FormField(label: t("Kennwort"), text: $model.restorePassword, isSecure: true).onSubmit(restore)
            }
            Card {
                Text(t("Ihr heutiger Stand wird ersetzt.")).text(.strong)
                Text(
                    app.workspace.isReady
                        ? t(
                            "Verloren geht er nicht: Vorher legt die Anwendung davon eine automatische Sicherung an. Sie steht danach oben in der Liste."
                        )
                        : t(
                            "Verloren geht er nicht: Die Dateien, die sich nicht öffnen lassen, kommen in einen Ordner „beschaedigt-…“ neben Ihren Daten."
                        )
                )
                .fixedSize(horizontal: false, vertical: true)
            }
        } footer: {
            SheetMessage(
                text: "", busy: model.work == .restoring ? t("Die Sicherung wird zurückgespielt …") : nil)
            Button(t("Abbrechen")) { model.cancelChoice() }
                .keyboardShortcut(.cancelAction).disabled(model.work != nil)
            Button(t("Zurückspielen"), role: .destructive, action: restore)
                .buttonStyle(.borderedProminent).tint(.red).disabled(!model.canRestore)
        }
    }

    private func restore() {
        guard model.canRestore else { return }
        guard app.workspace.isDirty else {
            Task { [app, model] in if await model.restore() { app.sheet = nil } }
            return
        }
        // The question about the open record belongs to the window.
        app.sheet = nil
        app.workspace.whenSaved { [app, model] in
            guard await model.restore() == false else { return }
            app.workspace.error = model.activity.error
        }
    }
}

private struct BackupFacts: View {
    let contents: BackupContents

    var body: some View {
        HStack(alignment: .top, spacing: Space.huge * 1.5) {
            if let items = contents.items { Fact(label: t("Datensätze").asLabel, value: Format.decimal(items)) }
            if let collections = contents.collections {
                Fact(label: t("Sammlungen"), value: Format.decimal(collections))
            }
            if !contents.nurSammlung {
                Fact(label: t("Bilder"), value: Format.decimal(contents.images))
                Fact(label: t("Dokumente"), value: Format.decimal(contents.documents))
            }
        }
        Group {
            if contents.verschlosseneSammlung {
                Text(
                    t(
                        "Diese Sammlung ist verschlossen. Deshalb lässt sich hier nicht zählen, was in ihr steht.")
                        + " "
                        + t(
                            "Zurückspielen können Sie sie trotzdem. Danach fragt die Anwendung nach dem Kennwort, das beim Sichern galt."
                        ))
            }
            if contents.kind == .migration {
                Text(
                    t(
                        "Diese Sicherung entstand automatisch, bevor Ihre Sammlung auf einen neuen Stand gebracht wurde."
                    ))
            }
            if contents.nurSammlung {
                Text(t("Sie enthält nur die Sammlung selbst."))
                Text(t("Ihre Bilder und Dokumente bleiben unverändert, wie sie jetzt sind.")).text(.strong)
            }
            if !contents.hasDatabase {
                Label(t("In dieser Datei steckt keine Sammlung."), systemImage: "exclamationmark.triangle.fill")
                    .foregroundStyle(.orange)
            }
        }
        .fixedSize(horizontal: false, vertical: true)
    }
}
