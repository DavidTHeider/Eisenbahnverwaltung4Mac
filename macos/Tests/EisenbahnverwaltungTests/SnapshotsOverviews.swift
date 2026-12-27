import SwiftUI

@testable import Eisenbahnverwaltung

extension Snapshots {
    static let overviews: [Picture] = [
        ("preise", CGSize(width: 760, height: 560), AnyView(PriceTableView())),
        ("katalog", CGSize(width: 760, height: 700), AnyView(CatalogueView())),
        ("datenblatt", CGSize(width: 760, height: 1300), AnyView(DataSheetView())),
        ("auswertung", CGSize(width: 900, height: 900), AnyView(StatisticsView())),
        ("auswertung-gefiltert", CGSize(width: 900, height: 700), AnyView(filtered)),
        ("datenblatt-voll", CGSize(width: 760, height: 2000), AnyView(fullRecord)),
        ("papier-datenblatt-quer", CGSize(width: 760, height: 560), AnyView(landscape)),
        ("bestand", CGSize(width: 1040, height: 780), AnyView(StockSheet())),
        ("doppelt", CGSize(width: 920, height: 780), AnyView(DuplicatesSheet())),
        ("etiketten", CGSize(width: 1120, height: 780), AnyView(LabelsSheet())),
        ("papier-preise", CGSize(width: 760, height: 560), AnyView(OnPaper(view: PriceTableView(), name: "preise"))),
        ("papier-katalog", CGSize(width: 760, height: 560), AnyView(OnPaper(view: CatalogueView(), name: "katalog"))),
        ("papier-datenblatt", CGSize(width: 760, height: 560), AnyView(OnPaper(view: DataSheetView(), name: "datenblatt"))),
        ("papier-auswertung", CGSize(width: 760, height: 560), AnyView(OnPaper(view: StatisticsView(), name: "auswertung"))),
        ("papier-etiketten", CGSize(width: 760, height: 560), AnyView(LabelsOnPaper())),
    ]
}

@MainActor private var filtered: some View {
    Prepared(view: StatisticsView()) { app in
        await app.workspace.toggleFilter("manufacturer", "Märklin")
        await app.workspace.toggleFilter("epoch", "III")
    }
}

/// The sample record with texts, parts, maintenance and a train.
@MainActor private var fullRecord: some View {
    Prepared(view: DataSheetView()) { app in
        await app.workspace.showAll()
        app.workspace.requestSelect(app.workspace.items.first { $0.name == "BR 01 1102" }?.id)
    }
}

@MainActor private var landscape: some View {
    Prepared(view: OnPaper(view: DataSheetView(), name: "datenblatt-quer")) { _ in
        OverviewOptions.shared.sheetIsLandscape = true
        try? await Task.sleep(for: .milliseconds(600))
        OverviewOptions.shared.sheetIsLandscape = false
    }
}

/// Brings the app into the state the picture is about.
private struct Prepared<Content: View>: View {
    @Environment(AppModel.self) private var app
    let view: Content
    let prepare: @MainActor (AppModel) async -> Void

    init(view: Content, _ prepare: @escaping @MainActor (AppModel) async -> Void) {
        self.view = view
        self.prepare = prepare
    }

    var body: some View { view.task { await prepare(app) } }
}

/// Prints the view into `papier-<name>.pdf` beside the pictures.
struct OnPaper<Content: View>: View {
    @Environment(AppModel.self) private var app
    let view: Content
    let name: String

    var body: some View {
        view.task {
            try? await Task.sleep(for: .milliseconds(150))
            guard let document = await app.printable?() else { return }
            writePaper(document, name)
        }
    }
}

private struct LabelsOnPaper: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        Color.clear.onAppear {
            for format in LabelFormat.all {
                writePaper(LabelSheet(items: app.workspace.items, format: format).document, "etiketten-\(format.id)")
            }
        }
    }
}

@MainActor
private func writePaper(_ document: PrintDocument, _ name: String) {
    let folder = URL(fileURLWithPath: ProcessInfo.processInfo.environment["EBV_SNAPSHOTS"] ?? ".")
    try? Printing.pdf(document).write(to: folder.appendingPathComponent("papier-\(name).pdf"))
}
