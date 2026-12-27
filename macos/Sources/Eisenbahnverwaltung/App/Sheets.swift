import SwiftUI

/// Hangs every sheet and question on the main window, in one place.
struct Sheets: ViewModifier {
    @Environment(AppModel.self) private var app

    func body(content: Content) -> some View {
        @Bindable var app = app
        let workspace = app.workspace
        content
            .sheet(item: $app.sheet.unlessDelete) { sheet in
                view(for: sheet)
                    .environment(app)
                    .environment(\.textScale, app.textSize.factor)
                    .environment(\.locale, Language.shared.locale)
            }
            .confirmationDialog(
                t("„{name}“ in den Papierkorb legen?", ["name": workspace.detail?.item.name ?? ""]),
                isPresented: $app.sheet.isDelete
            ) {
                Button(t("In den Papierkorb legen"), role: .destructive) {
                    Task { await workspace.deleteSelected() }
                }
                Button(t("Abbrechen"), role: .cancel) {}
            } message: {
                Text(t("Der Datensatz bleibt 30 Tage im Papierkorb und lässt sich von dort zurückholen."))
            }
            .confirmationDialog(
                t("Ungespeicherte Änderungen"),
                isPresented: Binding(
                    get: { workspace.pending != nil }, set: { if !$0 { workspace.cancelPending() } }),
                presenting: workspace.pending
            ) { question in
                Button(t("Speichern")) { Task { await workspace.save(andThen: question) } }
                Button(t("Verwerfen"), role: .destructive) { Task { await workspace.discard(andThen: question) } }
                Button(t("Zurück zum Datensatz"), role: .cancel) { workspace.cancelPending() }
            } message: { _ in
                Text(
                    t(
                        "Der Datensatz „{name}“ hat Änderungen, die noch nicht gespeichert sind.",
                        ["name": workspace.detail?.item.name ?? ""]))
            }
    }

    @ViewBuilder
    private func view(for sheet: Sheet) -> some View {
        switch sheet {
        case .introduction: IntroductionSheet()
        case .help: HelpSheet()
        case .palette: CommandPalette()
        case .about: AboutSheet()
        case .area: AreaSheet()
        case .moveToCollection: MoveToCollectionSheet()
        case .collections: CollectionsSheet()
        case .profiles: ProfilesSheet(mustChoose: false)
        case .catalogs: CatalogsSheet()
        case .backups: BackupsSheet()
        case .trash: TrashSheet()
        case .importTable: ImportSheet()
        case .importLegacy: LegacyImportSheet()
        case .export: ExportSheet()
        case .stock: StockSheet()
        case .duplicates: DuplicatesSheet()
        case .labels: LabelsSheet()
        case .delete: EmptyView()
        }
    }
}

extension Optional where Wrapped == Sheet {
    /// Deleting asks with a dialog of the system, everything else is a sheet.
    fileprivate var unlessDelete: Sheet? {
        get { self == .delete ? nil : self }
        set { self = newValue }
    }
    fileprivate var isDelete: Bool {
        get { self == .delete }
        set { if !newValue, self == .delete { self = nil } }
    }
}
