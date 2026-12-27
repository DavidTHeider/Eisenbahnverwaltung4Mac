import SwiftUI

/// Everything the application can be told to do. Menu bar, command palette and
/// help all read this one list.
@MainActor
struct AppCommand: Identifiable {
    enum Group: String, CaseIterable {
        case record = "Datensatz"
        case search = "Suchen"
        case view = "Ansicht"
        case data = "Daten"
        case display = "Darstellung"
        case help = "Hilfe"
    }

    let id: String
    let title: String
    let group: Group
    var shortcut: KeyboardShortcut?
    var keywords: [String] = []
    var needsRecord = false
    let run: @MainActor (AppModel) -> Void

    func isEnabled(in app: AppModel) -> Bool {
        guard app.takesCommands else { return false }
        if app.ownEditing != nil, id == "record.duplicate" || id == "record.delete" { return true }
        if id == "display.media" { return app.workspace.view.isAboutRecord }
        return !needsRecord || app.workspace.selectedId != nil
    }

    static func matching(_ text: String) -> [AppCommand] {
        let words = text.folded.split(separator: " ")
        return all.filter { command in
            let haystack = ([t(command.title), command.title, t(command.group.rawValue)] + command.keywords)
                .joined(separator: " ").folded
            return words.allSatisfy { haystack.contains($0) }
        }
    }

    static func command(_ id: String) -> AppCommand? { all.first { $0.id == id } }

    static let all: [AppCommand] = record + search + views + data + display + settings + help

    private static let record: [AppCommand] = [
        AppCommand(
            id: "record.new", title: "Neuer Datensatz", group: .record, shortcut: .init("n"),
            keywords: ["anlegen", "hinzufügen", "erfassen"], run: { $0.workspace.createRecord() }),
        AppCommand(
            id: "record.save", title: "Speichern", group: .record, shortcut: .init("s"),
            keywords: ["sichern", "übernehmen"], needsRecord: true,
            run: { app in Task { await app.workspace.save() } }),
        AppCommand(
            id: "record.duplicate", title: "Duplizieren", group: .record, shortcut: .init("d"),
            keywords: ["kopieren", "zwilling"], needsRecord: true, run: { $0.duplicate() }),
        AppCommand(
            id: "record.undo", title: "Rückgängig", group: .record, shortcut: .init("z"),
            keywords: ["zurück", "undo"], run: { $0.undo() }),
        AppCommand(
            id: "record.redo", title: "Wiederholen", group: .record,
            shortcut: .init("z", modifiers: [.command, .shift]), keywords: ["vorwärts", "redo"],
            run: { $0.redo() }),
        AppCommand(
            id: "record.area", title: "Bereich wechseln …", group: .record,
            keywords: ["verschieben", "kopieren", "sammlung", "suchliste", "verkäufe"], needsRecord: true,
            run: { $0.sheet = .area }),
        AppCommand(
            id: "record.collection", title: "In eine andere Sammlung …", group: .record,
            keywords: ["verschieben", "umziehen"], needsRecord: true, run: { $0.sheet = .moveToCollection }),
        AppCommand(
            id: "record.seen", title: "Als gesehen bestätigen", group: .record,
            shortcut: .init("g", modifiers: [.command, .shift]),
            keywords: ["inventur", "vorhanden", "da", "gefunden"], needsRecord: true,
            run: { $0.workspace.confirmSeen() }),
        AppCommand(
            id: "record.delete", title: "Löschen", group: .record, shortcut: .init(.delete),
            keywords: ["papierkorb", "entfernen", "wegwerfen"], needsRecord: true, run: { $0.requestDelete() }),
        AppCommand(
            id: "record.next", title: "Nächster Datensatz", group: .record,
            shortcut: .init(.downArrow, modifiers: .option), run: { $0.workspace.requestStep(1) }),
        AppCommand(
            id: "record.previous", title: "Voriger Datensatz", group: .record,
            shortcut: .init(.upArrow, modifiers: .option), run: { $0.workspace.requestStep(-1) }),
    ]

    private static let search: [AppCommand] = [
        AppCommand(
            id: "search.focus", title: "Suche", group: .search, shortcut: .init("f"),
            keywords: ["finden", "schnellsuche"], run: { $0.focusSearch() }),
        AppCommand(
            id: "search.filter", title: "Filter und Sortierung", group: .search,
            shortcut: .init("f", modifiers: [.command, .option]), keywords: ["eingrenzen", "ordnen"],
            run: { $0.showsFilter.toggle() }),
        AppCommand(
            id: "search.all", title: "Alle anzeigen", group: .search, keywords: ["zurücksetzen", "alles"],
            run: { app in Task { await app.workspace.showAll() } }),
    ]

    private static let views: [AppCommand] = ViewName.allCases.enumerated().map { index, view in
        AppCommand(
            id: "view.\(view.rawValue)", title: view.rawValue, group: .view,
            shortcut: .init(KeyEquivalent(Character("\(index + 1)"))), keywords: ["ansicht", "wechseln", "anzeigen"],
            run: { $0.workspace.view = view })
    }

    private static let data: [AppCommand] = [
        AppCommand(
            id: "data.import", title: "Importieren …", group: .data, shortcut: .init("i"),
            keywords: ["csv", "excel", "xlsx", "einlesen"], run: { $0.sheet = .importTable }),
        AppCommand(
            id: "data.legacy", title: "Alte Sammlung übernehmen …", group: .data,
            keywords: ["import", "datenbank", "umzug"], run: { $0.sheet = .importLegacy }),
        AppCommand(
            id: "data.export", title: "Exportieren …", group: .data, shortcut: .init("e"),
            keywords: ["csv", "excel", "xlsx", "ausgeben"], run: { $0.sheet = .export }),
        AppCommand(
            id: "data.print", title: "Drucken …", group: .data, shortcut: .init("p"),
            keywords: ["papier", "pdf", "ausdruck", "blatt"],
            run: { app in Task { await app.printCurrentView() } }),
        AppCommand(
            id: "data.labels", title: "Etiketten drucken …", group: .data,
            keywords: ["aufkleber", "schachtel", "regal", "qr", "code"], run: { $0.sheet = .labels }),
        AppCommand(
            id: "data.backup", title: "Sicherungen …", group: .data,
            keywords: ["backup", "sichern", "zurückspielen", "wiederherstellen"], run: { $0.sheet = .backups }),
        AppCommand(
            id: "data.trash", title: "Papierkorb …", group: .data, keywords: ["gelöscht", "wiederherstellen"],
            run: { $0.sheet = .trash }),
        AppCommand(
            id: "data.collections", title: "Sammlungen …", group: .data,
            keywords: ["wechseln", "anlegen", "umbenennen"], run: { $0.sheet = .collections }),
        AppCommand(
            id: "data.profiles", title: "Profile …", group: .data,
            keywords: ["benutzer", "person", "wechseln", "anderer"], run: { $0.sheet = .profiles }),
        AppCommand(
            id: "data.catalogs", title: "Kataloge …", group: .data,
            keywords: ["auswahlliste", "werteliste", "vorschläge", "hersteller", "zustand"],
            run: { $0.sheet = .catalogs }),
        AppCommand(
            id: "data.stock", title: "Ersatzteilbestand …", group: .data,
            keywords: ["lager", "vorrat", "haftreifen"], run: { $0.sheet = .stock }),
        AppCommand(
            id: "data.duplicates", title: "Doppelt erfasst …", group: .data,
            keywords: ["dublette", "zweimal", "inventarnummer"], run: { $0.sheet = .duplicates }),
    ]

    private static let display: [AppCommand] = [
        AppCommand(
            id: "display.larger", title: "Schrift größer", group: .display, shortcut: .init("+"),
            keywords: ["schriftgröße", "vergrößern", "zoom", "lesbar"], run: { $0.stepTextSize(1) }),
        AppCommand(
            id: "display.smaller", title: "Schrift kleiner", group: .display, shortcut: .init("-"),
            keywords: ["schriftgröße", "verkleinern", "zoom"], run: { $0.stepTextSize(-1) }),
        AppCommand(
            id: "display.reset", title: "Schrift auf Normal", group: .display, shortcut: .init("0"),
            keywords: ["schriftgröße", "zurücksetzen", "zoom"], run: { $0.textSize = .normal }),
        AppCommand(
            id: "display.media", title: "Medien ein- oder ausblenden", group: .display,
            shortcut: .init("m", modifiers: [.command, .option]), keywords: ["bilder", "dokumente", "rechts"],
            run: { $0.presentsMedia.toggle() }),
        AppCommand(
            id: "display.fieldHelp", title: "Erläuterungen ein- oder ausblenden", group: .display,
            keywords: ["hilfe", "felder", "hinweise"], run: { $0.showsFieldHelp.toggle() }),
    ]

    private static let settings: [AppCommand] = [
        AppCommand(
            id: "settings.display", title: "Einstellungen …", group: .display,
            keywords: ["sprache", "language", "englisch", "deutsch", "schriftart", "dunkel", "hell", "erscheinungsbild"],
            run: { $0.showSettings(.display) }),
        AppCommand(
            id: "settings.captions", title: "Feldbeschriftungen …", group: .display,
            keywords: ["feld", "umbenennen", "eigene", "namen"], run: { $0.showSettings(.captions) }),
        AppCommand(
            id: "settings.password", title: "Kennwort …", group: .display,
            keywords: ["passwort", "verschließen", "schloss", "schützen", "verschlüsseln", "wiederherstellungscodes"],
            run: { $0.showSettings(.password) }),
        AppCommand(
            id: "settings.network", title: "Netz …", group: .display,
            keywords: ["update", "neue fassung", "aktualisieren", "internet", "schnittstelle", "programme"],
            run: { $0.showSettings(.network) }),
    ]

    private static let help: [AppCommand] = [
        AppCommand(
            id: "help.show", title: "Hilfe zu dieser Ansicht", group: .help, shortcut: .init("?"),
            keywords: ["anleitung", "tastenkürzel", "shortcuts"], run: { $0.sheet = .help }),
        AppCommand(
            id: "help.introduction", title: "Einführung", group: .help, keywords: ["willkommen", "erste schritte"],
            run: { $0.sheet = .introduction }),
        AppCommand(
            id: "help.diagnostics", title: "Diagnose exportieren", group: .help,
            keywords: ["protokoll", "log", "support", "fehler"],
            run: { app in Task { await app.exportDiagnostics() } }),
        AppCommand(
            id: "help.about", title: "Über die Eisenbahnverwaltung …", group: .help,
            keywords: ["fassung", "version", "lizenz", "stückliste", "impressum"], run: { $0.sheet = .about }),
    ]
}

extension KeyboardShortcut {
    /// „⇧⌘Z“, for help and palette.
    var label: String {
        var text = ""
        if modifiers.contains(.control) { text += "⌃" }
        if modifiers.contains(.option) { text += "⌥" }
        if modifiers.contains(.shift) { text += "⇧" }
        if modifiers.contains(.command) { text += "⌘" }
        switch key {
        case .delete: text += "⌫"
        case .upArrow: text += "↑"
        case .downArrow: text += "↓"
        case .return: text += "↩"
        default: text += String(key.character).uppercased()
        }
        return text
    }
}

/// The menu bar.
struct MenuBar: Commands {
    let app: AppModel?
    @Environment(\.openWindow) private var openWindow

    var body: some Commands {
        CommandGroup(replacing: .appInfo) { item("help.about") }
        CommandGroup(replacing: .newItem) { item("record.new") }
        // Closing stands in this group as well and would be gone with it.
        CommandGroup(replacing: .saveItem) {
            item("record.save")
            Divider()
            Button(t("Fenster schließen")) { NSApp.keyWindow?.performClose(nil) }.keyboardShortcut("w")
        }
        // Closed while the settings are open, the main window is not in the list.
        CommandGroup(before: .windowList) {
            Button(t("Sammlung zeigen")) { openWindow(id: MainWindow.id) }
                .keyboardShortcut("0", modifiers: [.command, .option])
            Divider()
        }
        CommandGroup(replacing: .importExport) {
            item("data.import")
            item("data.legacy")
            item("data.export")
        }
        CommandGroup(replacing: .printItem) {
            item("data.print")
            item("data.labels")
        }
        CommandGroup(replacing: .undoRedo) {
            item("record.undo")
            item("record.redo")
        }
        CommandGroup(after: .textEditing) {
            item("search.focus")
            item("search.filter")
            item("search.all")
        }
        CommandGroup(before: .toolbar) {
            ForEach(ViewName.allCases) { item("view.\($0.rawValue)") }
            Divider()
            item("display.larger")
            item("display.smaller")
            item("display.reset")
            Divider()
            item("display.media")
            item("display.fieldHelp")
            Divider()
        }
        CommandMenu(t("Datensatz")) {
            item("record.duplicate")
            item("record.area")
            item("record.collection")
            item("record.seen")
            Divider()
            item("record.next")
            item("record.previous")
            Divider()
            item("record.delete")
        }
        CommandMenu(t("Gleisplan")) { PlanMenu(app: app) }
        CommandMenu(t("Daten")) {
            item("data.collections")
            item("data.profiles")
            item("data.catalogs")
            Divider()
            item("data.backup")
            item("data.trash")
            Divider()
            item("data.stock")
            item("data.duplicates")
        }
        CommandGroup(replacing: .help) {
            item("help.show")
            item("help.introduction")
            Button(t("Alle Befehle …")) { app?.sheet = .palette }
                .keyboardShortcut("k").disabled(app?.takesCommands != true || app?.hasOpenForm == true)
            Divider()
            item("help.diagnostics", always: true)
        }
    }

    @ViewBuilder
    private func item(_ id: String, always: Bool = false) -> some View {
        if let command = AppCommand.command(id) {
            Button(t(command.title)) { if let app { command.run(app) } }
                .keyboardShortcut(command.shortcut)
                .disabled(app.map { !(always || command.isEnabled(in: $0)) || $0.sheet != nil || $0.hasOpenForm } ?? true)
        }
    }
}

/// The track plan in the menu bar: where people look first, and the only way
/// for somebody without a mouse.
private struct PlanMenu: View {
    let app: AppModel?

    var body: some View {
        if let app, let layouts = app.layouts {
            Group {
                Picker(
                    t("Anlage"),
                    selection: Binding(get: { layouts.selectedId ?? 0 }, set: { id in Task { await layouts.show(id) } })
                ) {
                    ForEach(layouts.layouts) { Text($0.layout.name).tag($0.id) }
                }
                Divider()
                if let planner = app.planner { items(planner) }
            }
            .disabled(app.hasOpenForm || !app.takesCommands)
        } else {
            Button(t("Anlagen zeigen")) { app?.workspace.view = .layouts }
                .disabled(app?.takesCommands != true || app?.hasOpenForm == true)
        }
    }

    @ViewBuilder
    private func items(_ planner: PlannerOnScreen) -> some View {
        let model = planner.model
        Menu(t("Figur")) { PlanFigureItems(model: model) }
        Menu(t("Objekt")) { PlanObjectItems(model: model) }
        Button(t("Eigene Maße …")) { planner.open(.dimensions) }
        Button(t("Lücke schließen")) { planner.open(.gap) }.disabled((model.plan?.openEnds.count ?? 0) < 2)
        Divider()
        Group {
            Button(t("Drehen")) { model.rotateSelection() }
            Button(t("Spiegeln")) { model.mirrorSelection() }.disabled(model.selection.pieces.isEmpty)
            Button(t("Verdoppeln")) { model.duplicateSelection() }
            Button(t("Entfernen")) { model.deleteSelection() }
        }
        .disabled(model.selection.isEmpty)
        Button(t("Alles markieren")) { model.selectAll() }
        Button(t("Ganzen Plan zeigen")) { model.fit() }
        Divider()
        PlanFileItems(model: model, importPlan: planner.importPlan, open: planner.open)
        Button(t("Plan drucken …")) { planner.open(.print) }.disabled(model.plan?.isEmpty != false)
    }
}
