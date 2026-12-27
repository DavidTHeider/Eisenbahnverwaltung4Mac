import SwiftUI

struct IntroductionSheet: View {
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        SheetFrame(
            title: t("Willkommen bei der Eisenbahnverwaltung"),
            subtitle: t("Vier Dinge, die den Umgang mit der Anwendung erklären. Sie finden sie später im Menü „Hilfe“ wieder.")
        ) {
            ForEach(Help.introduction) { part in
                VStack(alignment: .leading, spacing: Space.small) {
                    Text(t(part.title)).text(.headline)
                    Text(t(part.text)).fixedSize(horizontal: false, vertical: true)
                }
            }
        } footer: {
            Button(t("Los geht’s")) { dismiss() }.keyboardShortcut(.defaultAction)
        }
        .onDisappear { Preferences.store.set(true, forKey: "introductionSeen") }
    }
}

struct HelpSheet: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        let view = app.workspace.view
        SheetFrame(
            title: t("Hilfe: {ansicht}", ["ansicht": t(view.rawValue)]), subtitle: t(Help.about(view).summary),
            width: 680, height: 640
        ) {
            ForEach(Help.about(view).points, id: \.self) { point in
                HStack(alignment: .firstTextBaseline, spacing: Space.medium) {
                    Text("•").accessibilityHidden(true)
                    Text(t(point)).fixedSize(horizontal: false, vertical: true)
                }
            }
            SectionHeading(title: t("Die anderen Ansichten")).padding(.top, Space.large)
            ForEach(ViewName.allCases.filter { $0 != view }) { other in
                VStack(alignment: .leading, spacing: 2) {
                    Text(t(other.rawValue)).text(.strong)
                    Text(t(Help.about(other).summary)).fixedSize(horizontal: false, vertical: true)
                }
            }
            SectionHeading(title: t("Tastenkürzel")).padding(.top, Space.large)
            Grid(alignment: .leading, horizontalSpacing: Space.huge, verticalSpacing: Space.small) {
                ForEach(AppCommand.all.filter { $0.shortcut != nil }) { command in
                    GridRow {
                        Text(t(command.title))
                        Text(command.shortcut?.label ?? "").monospaced().foregroundStyle(.secondary)
                    }
                }
            }
            Text(t("Alle Befehle — auch die ohne Kürzel — finden Sie mit ⌘K."))
        } footer: {
            Button(t("Diagnose exportieren")) {
                app.sheet = nil
                Task { await app.exportDiagnostics() }
            }
            CloseButton()
        }
    }
}

/// Every command, found by typing a word that comes to mind.
struct CommandPalette: View {
    @Environment(AppModel.self) private var app
    @State private var text = ""
    @State private var selection: String?
    @FocusState private var isFocused: Bool

    var body: some View {
        let found = AppCommand.matching(text)
        VStack(spacing: 0) {
            TextField(t("Was möchten Sie tun?"), text: $text)
                .textFieldStyle(.plain).text(.title).padding(Space.large).focused($isFocused)
                .onSubmit { run(found.first { $0.id == selection } ?? found.first) }
                .onKeyPress(.downArrow) { step(1, in: found) }
                .onKeyPress(.upArrow) { step(-1, in: found) }
            Divider()
            ScrollViewReader { proxy in
                List(found, selection: $selection) { command in
                    Button { run(command) } label: {
                        HStack {
                            Text(t(command.title))
                            Text(t(command.group.rawValue)).text(.caption).foregroundStyle(.secondary)
                            Spacer()
                            Text(command.shortcut?.label ?? "").monospaced().foregroundStyle(.secondary)
                        }
                        .foregroundStyle(command.isEnabled(in: app) ? .primary : .tertiary)
                        .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                }
                .onChange(of: selection) { proxy.scrollTo(selection) }
            }
            .overlay { if found.isEmpty { Text(t("Kein Befehl passt dazu.")).foregroundStyle(.secondary) } }
        }
        .frame(width: 560, height: 420)
        .onAppear {
            isFocused = true
            selection = found.first?.id
        }
        .onChange(of: text) { selection = AppCommand.matching(text).first?.id }
        .background {
            Button("") { app.sheet = nil }.keyboardShortcut(.cancelAction).hidden()
        }
    }

    private func step(_ offset: Int, in found: [AppCommand]) -> KeyPress.Result {
        guard !found.isEmpty else { return .handled }
        let index = found.firstIndex { $0.id == selection } ?? -1
        selection = found[min(max(index + offset, 0), found.count - 1)].id
        return .handled
    }

    private func run(_ command: AppCommand?) {
        guard let command, command.isEnabled(in: app) else { return }
        app.sheet = nil
        command.run(app)
    }
}

struct AreaSheet: View {
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @State private var target: Area?
    @State private var copies = false

    var body: some View {
        let current = app.workspace.detail?.item.area ?? .collection
        SheetFrame(
            title: t("Bereich wechseln"),
            subtitle: t(
                "„{name}“ steht in: {bereich}",
                ["name": app.workspace.detail?.item.name ?? "", "bereich": current.label]),
            width: 420
        ) {
            Picker(t("Wohin?"), selection: $target) {
                ForEach(Area.allCases.filter { $0 != current }) { Text($0.label).tag(Area?.some($0)) }
            }
            .pickerStyle(.radioGroup)
            Picker(t("Wie?"), selection: $copies) {
                Text(t("Verschieben — der Datensatz wechselt den Bereich")).tag(false)
                Text(t("Kopieren — hier bleibt er stehen, dort entsteht ein zweiter")).tag(true)
            }
            .pickerStyle(.radioGroup)
        } footer: {
            CloseButton(label: t("Abbrechen"))
            Button(copies ? t("Kopieren") : t("Verschieben")) {
                guard let target else { return }
                dismiss()
                app.workspace.changeArea(target, copy: copies)
            }
            .keyboardShortcut(.defaultAction).disabled(target == nil)
        }
        .onAppear { target = Area.allCases.first { $0 != current } }
    }
}

struct MoveToCollectionSheet: View {
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @State private var target: Int?

    var body: some View {
        let others = app.workspace.collections.filter { $0.id != app.workspace.collectionId }
        SheetFrame(
            title: t("In eine andere Sammlung"),
            subtitle: t(
                "„{name}“ zieht um, mit Bildern, Dokumenten und Werkstatt. Aus Zügen und Anlagen dieser Sammlung wird es dabei gelöst.",
                ["name": app.workspace.detail?.item.name ?? ""]),
            width: 440
        ) {
            if others.isEmpty {
                Text(t("Es gibt noch keine zweite Sammlung."))
            } else {
                Picker(t("Sammlung"), selection: $target) {
                    ForEach(others) { Text($0.name).tag(Int?.some($0.id)) }
                }
                .pickerStyle(.radioGroup)
            }
        } footer: {
            CloseButton(label: t("Abbrechen"))
            if others.isEmpty {
                Button(t("Sammlungen …")) { app.sheet = .collections }
            } else {
                Button(t("Verschieben")) {
                    guard let target else { return }
                    dismiss()
                    app.workspace.moveToCollection(target)
                }
                .keyboardShortcut(.defaultAction).disabled(target == nil)
            }
        }
        .onAppear { target = others.first?.id }
    }
}
