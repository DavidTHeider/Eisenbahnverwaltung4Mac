import SwiftUI

/// Hit list on the left, the chosen view in the middle, media on the right,
/// status below — the layout the users know.
struct MainWindow: View {
    static let id = "main"

    @Environment(AppModel.self) private var app
    @Environment(\.openSettings) private var openSettings
    @State private var columns = NavigationSplitViewVisibility.all
    @State private var before: NavigationSplitViewVisibility?

    /// Whoever edits prices still sees whose prices they are.
    private var subtitle: String {
        let name = app.workspace.view == .record ? app.workspace.detail?.item.name : nil
        return [name ?? "", app.profileCaption].filter { !$0.isEmpty }.joined(separator: " · ")
    }

    var body: some View {
        @Bindable var app = app
        VStack(spacing: 0) {
            NavigationSplitView(columnVisibility: $columns) {
                ResultList()
                    .fillsColumn()
                    .navigationSplitViewColumnWidth(min: 200, ideal: 260, max: 420)
            } detail: {
                CenterArea()
                    .fillsColumn()
                    .navigationSplitViewColumnWidth(min: 460, ideal: 700)
                    .inspector(isPresented: $app.presentsMedia) {
                        MediaPanel().fillsColumn().inspectorColumnWidth(min: 200, ideal: 260, max: 420)
                    }
            }
            StatusBar()
        }
        // Behind the gate nothing may take the keyboard.
        .disabled(app.isBehindGate)
        // A track plan needs the width. What was open before opens again.
        .onChange(of: app.workspace.view, initial: true) { old, new in
            if new == .layouts {
                before = columns
                columns = .detailOnly
            } else if old == .layouts, let before {
                columns = before
            }
        }
        .onChange(of: app.settingsRequests) { openSettings() }
        .toolbar { MainToolbar(app: app) }
        .navigationTitle(app.workspace.collection?.name ?? "Eisenbahnverwaltung")
        .navigationSubtitle(subtitle)
        .modifier(SearchField())
        .modifier(Sheets())
        .overlay { Gatekeeper() }
        .text(.body)
        .controlSize(app.textSize == .normal ? .regular : .large)
        .task { await app.start() }
        .onChange(of: Language.shared.choice) { app.workspace.languageChanged() }
    }
}

extension View {
    /// A column takes the height there is and never demands more. Wrapped text
    /// asks for an enormous height when it is measured very narrow, and the
    /// split view would pass that on to the window: everything slides out of
    /// sight.
    fileprivate func fillsColumn() -> some View {
        frame(minHeight: 0, maxHeight: .infinity, alignment: .top)
    }
}

/// Covers the window while there is no collection to show.
private struct Gatekeeper: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        if app.mustChooseProfile {
            ProfilesSheet(mustChoose: true)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(.background)
        } else if app.isLocked {
            UnlockView()
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(.background)
        }
    }
}

private struct SearchField: ViewModifier {
    @Environment(AppModel.self) private var app
    @FocusState private var isFocused: Bool

    func body(content: Content) -> some View {
        @Bindable var workspace = app.workspace
        content
            .searchable(text: $workspace.searchText, placement: .toolbar, prompt: Text(t("Suchen …")))
            .searchFocused($isFocused)
            .onChange(of: app.searchFocusRequests) { isFocused = true }
            .task(id: workspace.searchText) {
                // Long enough for the next letter, too short to be noticed.
                try? await Task.sleep(for: .milliseconds(80))
                guard !Task.isCancelled else { return }
                await workspace.setText(workspace.searchText)
            }
    }
}

private struct MainToolbar: ToolbarContent {
    let app: AppModel

    var body: some ToolbarContent {
        @Bindable var app = app
        let workspace = app.workspace
        ToolbarItemGroup(placement: .navigation) {
            Group {
                Button(t("Neu"), systemImage: "plus") { workspace.createRecord() }
                    .help(t("Neuer Datensatz") + " (⌘N)")
                Button(t("Speichern"), systemImage: "square.and.arrow.down") { Task { await workspace.save() } }
                    .disabled(!workspace.isDirty)
                    .help(t("Speichern") + " (⌘S)")
                Button(t("Löschen"), systemImage: "trash") { app.requestDelete() }
                    .disabled(workspace.selectedId == nil && app.ownEditing == nil)
                    .help(app.ownEditing == nil ? t("In den Papierkorb legen") : t("Markiertes aus dem Plan entfernen"))
                Menu(t("Weitere Aktionen"), systemImage: "ellipsis.circle") {
                    ForEach(["record.duplicate", "record.area", "record.collection", "record.seen"], id: \.self) { id in
                        if let command = AppCommand.command(id) { Button(t(command.title)) { command.run(app) } }
                    }
                }
                .disabled(workspace.selectedId == nil)
                .help(t("Weitere Aktionen für diesen Datensatz"))
            }
            .disabled(app.isBehindGate)
        }
        ToolbarItemGroup(placement: .primaryAction) {
            Group {
                Picker(
                    t("Bereich"),
                    selection: Binding(
                        get: { workspace.query.area }, set: { area in Task { await workspace.setArea(area) } })
                ) {
                    Text(t("Alle Bereiche")).tag(Area?.none)
                    ForEach(Area.allCases) { Text($0.label).tag(Area?.some($0)) }
                }
                .help(t("Bereich"))
                Toggle(isOn: $app.showsFilter) {
                    Label(t("Filter und Sortierung"), systemImage: "line.3.horizontal.decrease.circle")
                        .symbolVariant(workspace.query.filters.isEmpty ? .none : .fill)
                }
                .help(t("Filter und Sortierung"))
                Picker(
                    t("Sammlung"),
                    selection: Binding(
                        get: { workspace.collectionId },
                        set: { $0 == -1 ? app.sheet = .collections : workspace.requestCollection($0) })
                ) {
                    ForEach(workspace.collections) { Text($0.name).tag($0.id) }
                    Divider()
                    Text(t("Sammlungen verwalten …")).tag(-1)
                }
                .help(t("Sammlung"))
                Toggle(isOn: $app.presentsMedia) { Label(t("Medien"), systemImage: "sidebar.trailing") }
                    .disabled(!workspace.view.isAboutRecord)
                    .help(t("Medien ein- oder ausblenden"))
            }
            .disabled(app.isBehindGate)
        }
    }
}

private struct StatusBar: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        HStack(spacing: Space.medium) {
            Text(app.workspace.status).lineLimit(1).truncationMode(.middle)
                .accessibilityAddTraits(.updatesFrequently)
            if app.workspace.isDirty {
                Text("·")
                Label(t("Ungespeicherte Änderungen"), systemImage: "pencil.circle.fill").foregroundStyle(.orange)
            }
            Spacer()
            PrintProgress()
            if case .available(let version, let page) = app.updates.state {
                Link(t("Fassung {fassung} ist verfügbar", ["fassung": version]), destination: page)
            }
            BusyMark(isBusy: !app.workspace.isComplete)
        }
        .text(.label)
        .foregroundStyle(.secondary)
        .padding(.horizontal, Space.large)
        .padding(.vertical, 5)
        .background(.bar)
        .overlay(alignment: .top) { Divider() }
        .accessibilityElement(children: .contain)
    }
}

/// Only for print jobs long enough to wonder about.
private struct PrintProgress: View {
    var body: some View {
        let preparation = PrintPreparation.shared
        if preparation.isRunning, preparation.count > 10 {
            ProgressView(value: Double(preparation.page), total: Double(preparation.count)) {
                Text(t("Druck wird vorbereitet"))
            }
            .progressViewStyle(.linear).labelsHidden().frame(width: 120)
            Text(t("Druck wird vorbereitet: Seite {seite} von {anzahl}", [
                "seite": preparation.page, "anzahl": preparation.count,
            ]))
            .monospacedDigit()
            Button(t("Abbrechen")) { preparation.cancel() }.controlSize(.small)
        }
    }
}

private struct CenterArea: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        let workspace = app.workspace
        VStack(spacing: 0) {
            ViewSwitcher()
            Divider()
            if app.showsFilter {
                FilterPanel()
                Divider()
            }
            if let error = workspace.error {
                ErrorCard(
                    error: error,
                    actionLabel: workspace.isReady ? nil : t("Sicherungen …"),
                    action: { app.sheet = .backups },
                    dismiss: workspace.isReady ? { workspace.error = nil } : nil
                )
                .padding(Space.large)
            }
            if workspace.isReady {
                content.frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                Spacer(minLength: 0)
            }
        }
    }

    @ViewBuilder
    private var content: some View {
        switch app.workspace.view {
        case .record: RecordView()
        case .list: ItemTable()
        case .prices: PriceTableView()
        case .catalogue: CatalogueView()
        case .dataSheet: DataSheetView()
        case .trains: TrainsView()
        case .layouts: LayoutsView()
        case .statistics: StatisticsView()
        }
    }
}

/// The eight views, by name also where they need a second line: a symbol alone
/// has to be learned, a word does not.
private struct ViewSwitcher: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        WrappingRow(spacing: 2) {
            ForEach(Array(ViewName.allCases.enumerated()), id: \.element) { index, view in
                Switch(view: view, number: index + 1, isOn: app.workspace.view == view) {
                    app.workspace.view = view
                }
            }
        }
        .padding(.horizontal, Space.medium)
        .padding(.vertical, 5)
        // Not centred: the bar would move under the pointer whenever the media
        // column comes or goes.
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(t("Ansicht"))
    }

    private struct Switch: View {
        let view: ViewName
        let number: Int
        let isOn: Bool
        let action: () -> Void
        @State private var isHovered = false

        var body: some View {
            Button(action: action) {
                Text(t(view.rawValue)).text(.body)
                .padding(.horizontal, 9).padding(.vertical, 4)
                .foregroundStyle(isOn ? AnyShapeStyle(.white) : AnyShapeStyle(.primary))
                .background(
                    isOn ? Color.accentColor : isHovered ? Color.primary.opacity(0.08) : .clear,
                    in: .rect(cornerRadius: 6))
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .onHover { isHovered = $0 }
            .help("\(t(view.rawValue)) (⌘\(number))")
            .accessibilityLabel(t(view.rawValue))
            .accessibilityAddTraits(isOn ? .isSelected : [])
        }
    }
}
