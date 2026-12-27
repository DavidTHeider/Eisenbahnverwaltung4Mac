import SwiftUI

/// The record: six tabs of fields, then workshop, trains and layouts.
struct RecordView: View {
    @Environment(AppModel.self) private var app
    @State private var tab = Fields.groups.first?.title ?? ""

    static let workshop = "Werkstatt"
    static let trains = "Züge"
    static let layouts = "Anlagen"
    private static let tabs = Fields.groups.map(\.title) + [workshop, trains, layouts]

    var body: some View {
        let workspace = app.workspace
        if let draft = workspace.draft, let detail = workspace.detail {
            VStack(spacing: 0) {
                tabBar(draft)
                Divider()
                ScrollViewReader { proxy in
                    ScrollView {
                        Group {
                            switch tab {
                            case Self.workshop: WorkshopTab(itemId: draft.itemId)
                            case Self.trains: TrainMembershipTab(itemId: draft.itemId)
                            case Self.layouts: LayoutMembershipTab(itemId: draft.itemId)
                            default:
                                if let group = Fields.groups.first(where: { $0.title == tab }) {
                                    FieldGrid(group: group, draft: draft)
                                }
                            }
                        }
                        .padding(Space.huge)
                    }
                    .onChange(of: draft.wantsFocus, initial: true) {
                        guard let field = draft.wantsFocus,
                            let group = Fields.groups.first(where: { $0.fields.contains { $0.name == field } })
                        else { return }
                        tab = group.title
                        Task { proxy.scrollTo(field) }
                    }
                }
                Divider()
                FormFooter(draft: draft, createdAt: detail.item.createdAt, updatedAt: detail.item.updatedAt) {
                    tab = $0
                }
            }
            .id(draft.itemId)
        } else if workspace.items.isEmpty, !workspace.query.isNarrowed {
            FirstSteps()
        } else if workspace.selectedId == nil {
            EmptyState(
                title: t("Kein Datensatz ausgewählt"),
                description: t("Wählen Sie links einen Datensatz aus oder legen Sie mit „Neu“ einen an."),
                symbol: "tram")
        }
    }

    private func tabBar(_ draft: RecordDraft) -> some View {
        let problems = draft.problemGroups
        // A second line rather than tabs out of sight.
        return WrappingRow(spacing: 2) {
            ForEach(Self.tabs, id: \.self) { title in
                Button { tab = title } label: {
                    HStack(spacing: Space.small) {
                        Text(t(title))
                        if problems.contains(title) {
                            Image(systemName: "exclamationmark.circle.fill").foregroundStyle(.red)
                                .accessibilityLabel(t("enthält einen Fehler"))
                        }
                    }
                    .text(tab == title ? .strong : .body)
                    .padding(.horizontal, 10).padding(.vertical, 7)
                    .contentShape(.rect)
                    .overlay(alignment: .bottom) {
                        if tab == title { Rectangle().fill(Color.accentColor).frame(height: 2) }
                    }
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(tab == title ? .isSelected : [])
            }
        }
        .padding(.horizontal, Space.medium)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(t("Bereiche des Datensatzes"))
    }
}

private struct FieldGrid: View {
    @Environment(AppModel.self) private var app
    @Environment(\.textScale) private var scale
    let group: FieldGroup
    let draft: RecordDraft

    var body: some View {
        let fields = group.fields.compactMap { draft.field($0.name) }
        VStack(alignment: .leading, spacing: Space.large) {
            LazyVGrid(
                columns: [GridItem(.adaptive(minimum: 230 * scale), spacing: Space.large, alignment: .top)],
                alignment: .leading, spacing: Space.large
            ) {
                ForEach(fields.filter { $0.spec.kind != .longText }) { RecordField(field: $0, draft: draft) }
            }
            ForEach(fields.filter { $0.spec.kind == .longText }) { RecordField(field: $0, draft: draft) }
        }
    }
}

private struct RecordField: View {
    @Environment(AppModel.self) private var app
    @Bindable var field: FieldDraft
    let draft: RecordDraft
    @FocusState private var isFocused: Bool

    var body: some View {
        let workspace = app.workspace
        let name = field.spec.name
        VStack(alignment: .leading, spacing: Space.small) {
            LabeledField(
                label: workspace.caption(name), help: app.showsFieldHelp ? t(field.spec.help) : nil,
                problem: field.problem
            ) {
                switch field.spec.kind {
                case .longText:
                    LongText(text: $field.text).carriesCaption()
                case .date:
                    DateEntry(text: $field.text)
                default:
                    if let catalog = workspace.catalogs[name] {
                        CatalogEntryField(
                            field: name, text: $field.text, entries: catalog.entries.map(\.value),
                            isBound: catalog.enabled)
                    } else {
                        TextField("", text: $field.text).textFieldStyle(.roundedBorder).carriesCaption()
                    }
                }
            }
            .text(.body)
            .focused($isFocused)
            .help(t(field.spec.help))
            if name == "digital_address", let conflict = workspace.addressConflict {
                Label(
                    t(
                        "Adresse {adresse} fährt auch: {andere}",
                        ["adresse": conflict.address, "andere": conflict.others.joined(separator: ", ")]),
                    systemImage: "exclamationmark.triangle"
                )
                .text(.caption).foregroundStyle(.orange)
            }
        }
        .onChange(of: isFocused) { if !isFocused { draft.endStep() } }
        .task(id: draft.wantsFocus) {
            // The whole text gets selected, so typing replaces what is there.
            guard draft.wantsFocus == name else { return }
            draft.wantsFocus = nil
            isFocused = true
        }
    }
}

/// An empty collection. Whoever comes from a table or from an earlier version
/// should not have to look for the way in the menus.
private struct FirstSteps: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        ContentUnavailableView {
            Label { Text(t("Hier beginnt Ihre Sammlung")).text(.headline) } icon: { Image(systemName: "tram") }
        } description: {
            Text(t("Erfassen Sie Ihr erstes Modell — oder übernehmen Sie, was Sie schon haben.")).text(.body)
        } actions: {
            VStack(spacing: Space.medium) {
                Button(t("Neuer Datensatz")) { app.workspace.createRecord() }.buttonStyle(.borderedProminent)
                Button(t("Aus einer Tabelle importieren …")) { app.sheet = .importTable }
                Button(t("Alte Sammlung übernehmen …")) { app.sheet = .importLegacy }
            }
        }
        .frame(maxWidth: .infinity)
    }
}

private struct LongText: View {
    @Environment(\.textScale) private var scale
    @Binding var text: String

    var body: some View {
        TextEditor(text: $text)
            .frame(minHeight: 110 * scale)
            .scrollContentBackground(.hidden)
            .padding(5)
            .background(.background, in: .rect(cornerRadius: 6))
            .overlay { RoundedRectangle(cornerRadius: 6).strokeBorder(.separator) }
    }
}

/// A date — or whatever the user knows about it. „Frühjahr 1998“ is allowed.
struct DateEntry: View {
    @Binding var text: String
    @State private var showsCalendar = false

    var body: some View {
        HStack(spacing: Space.small) {
            TextField("", text: $text, prompt: Text(t("TT.MM.JJJJ"))).textFieldStyle(.roundedBorder)
                .carriesCaption()
            Button { showsCalendar = true } label: { Image(systemName: "calendar") }
                .buttonStyle(.borderless)
                .help(t("Aus dem Kalender wählen"))
                .accessibilityLabel(t("Aus dem Kalender wählen"))
                .popover(isPresented: $showsCalendar) {
                    DatePicker(
                        "",
                        selection: Binding(
                            get: { Dates.isoFromInput(text).flatMap(Dates.parseISO) ?? Date() },
                            set: { text = Format.date(Dates.iso($0)) }),
                        displayedComponents: .date
                    )
                    .datePickerStyle(.graphical).labelsHidden().padding(Space.large)
                }
        }
    }
}

/// A field with a catalogue behind it.
///
/// Bound: the catalogue decides, and a foreign value is kept but marked.
/// Not bound: the entries are suggestions.
struct CatalogEntryField: View {
    @Environment(AppModel.self) private var app
    let field: String
    @Binding var text: String
    let entries: [String]
    let isBound: Bool
    @State private var showsList = false
    @State private var highlighted: String?
    @FocusState private var isFocused: Bool

    private var isForeign: Bool {
        isBound && !text.trimmed.isEmpty && !entries.contains { $0.folded == text.folded }
    }

    /// Everything when the field was just opened, matching ones while typing.
    private var offered: [String] {
        let needle = text.folded
        guard !needle.isEmpty, !entries.contains(where: { $0.folded == needle }) else { return entries }
        return entries.filter { $0.folded.contains(needle) }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.small) {
            HStack(spacing: Space.small) {
                TextField("", text: $text, prompt: isBound ? Text(t("Bitte wählen")) : nil)
                    .textFieldStyle(.roundedBorder)
                    .carriesCaption()
                    .focused($isFocused)
                    .onKeyPress(.downArrow) { move(1) }
                    .onKeyPress(.upArrow) { move(-1) }
                    .onKeyPress(.return) { accept() }
                    .onKeyPress(.escape) {
                        guard showsList else { return .ignored }
                        showsList = false
                        return .handled
                    }
                    .onChange(of: text) { if isFocused { showsList = !offered.isEmpty && !isExact } }
                    .onChange(of: isFocused) { if !isFocused { showsList = false } }
                if !entries.isEmpty {
                    Menu {
                        if !text.isEmpty { Button(t("— nichts eintragen —")) { text = "" } }
                        ForEach(entries, id: \.self) { entry in Button(entry) { text = entry } }
                    } label: {
                        Image(systemName: "chevron.up.chevron.down")
                    }
                    .menuStyle(.borderlessButton).menuIndicator(.hidden).fixedSize()
                    .help(t("Aus dem Katalog wählen"))
                    .accessibilityLabel(t("Aus dem Katalog wählen"))
                }
            }
            .popover(isPresented: $showsList, attachmentAnchor: .rect(.bounds), arrowEdge: .bottom) { list }
            if isForeign {
                HStack(spacing: Space.small) {
                    Text(t("Nicht im Katalog. Der Wert bleibt erhalten."))
                    Button(t("Übernehmen")) { Task { await app.workspace.adoptIntoCatalog(field, text.trimmed) } }
                        .buttonStyle(.link)
                        .help(t("In den Katalog übernehmen"))
                }
                .text(.caption).foregroundStyle(.orange)
            }
        }
    }

    private var isExact: Bool { entries.contains(text) }

    private var list: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                ForEach(offered, id: \.self) { entry in
                    Button { choose(entry) } label: {
                        Text(entry).frame(maxWidth: .infinity, alignment: .leading)
                            .padding(.horizontal, Space.large).padding(.vertical, 5)
                            .background(entry == highlighted ? Color.accentColor.opacity(0.25) : .clear)
                            .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.vertical, Space.small)
        }
        .frame(minWidth: 200, maxHeight: 220)
    }

    private func choose(_ entry: String) {
        text = entry
        showsList = false
        highlighted = nil
    }

    private func move(_ offset: Int) -> KeyPress.Result {
        guard !offered.isEmpty else { return .ignored }
        showsList = true
        let index = highlighted.flatMap(offered.firstIndex(of:)) ?? (offset > 0 ? -1 : offered.count)
        highlighted = offered[min(max(index + offset, 0), offered.count - 1)]
        return .handled
    }

    private func accept() -> KeyPress.Result {
        guard showsList, let highlighted else { return .ignored }
        choose(highlighted)
        return .handled
    }
}

private struct FormFooter: View {
    @Environment(AppModel.self) private var app
    let draft: RecordDraft
    let createdAt: String
    let updatedAt: String
    let showTab: (String) -> Void

    var body: some View {
        let problems = draft.problemGroups
        HStack(spacing: Space.medium) {
            Button(t("Speichern")) { Task { await app.workspace.save() } }
                .buttonStyle(.borderedProminent).disabled(!draft.isDirty)
            Button(t("Rückgängig")) { draft.undo() }.disabled(!draft.canUndo)
            Button(t("Wiederholen")) { draft.redo() }.disabled(!draft.canRedo)
            Spacer()
            if problems.isEmpty {
                Text(
                    t(
                        "Angelegt {angelegt}, geändert {geaendert}",
                        ["angelegt": Format.date(createdAt), "geaendert": Format.date(updatedAt)])
                )
                .text(.caption).foregroundStyle(.secondary).lineLimit(1)
            } else {
                Text(t("Bitte prüfen:")).foregroundStyle(.red)
                ForEach(problems, id: \.self) { title in
                    Button(t(title)) { showTab(title) }.buttonStyle(.link)
                }
            }
        }
        .padding(.horizontal, Space.huge)
        .padding(.vertical, Space.medium)
    }
}
