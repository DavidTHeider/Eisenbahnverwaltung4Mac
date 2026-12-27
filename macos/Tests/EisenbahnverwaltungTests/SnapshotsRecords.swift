import SwiftUI

@testable import Eisenbahnverwaltung

extension Snapshots {
    /// Record 1 of the sample.
    static let records: [Picture] = [
        ("medien", CGSize(width: 260, height: 760), AnyView(Selecting { MediaPanel() })),
        ("medien-schmal", CGSize(width: 200, height: 560), AnyView(Selecting { MediaPanel() })),
        ("medien-fehler", CGSize(width: 260, height: 700), AnyView(MediaPanel(model: failed))),
        ("medien-leer", CGSize(width: 260, height: 560), AnyView(Selecting(id: 2) { MediaPanel() })),
        ("werkstatt-leer", CGSize(width: 700, height: 620), AnyView(Selecting(id: 6) { Page { WorkshopTab(itemId: 6) } })),
        ("werkstatt", CGSize(width: 700, height: 620), AnyView(Selecting { Page { WorkshopTab(itemId: 1) } })),
        ("werkstatt-schmal", CGSize(width: 460, height: 700), AnyView(Selecting { Page { WorkshopTab(itemId: 1) } })),
        ("zuege", CGSize(width: 700, height: 320), AnyView(Selecting { Page { TrainMembershipTab(itemId: 1) } })),
        ("zuege-leer", CGSize(width: 700, height: 320), AnyView(Selecting(id: 21) { Page { TrainMembershipTab(itemId: 21) } })),
        ("anlagen", CGSize(width: 700, height: 320), AnyView(Selecting(id: 21) { Page { LayoutMembershipTab(itemId: 21) } })),
        ("anlagen-leer", CGSize(width: 460, height: 320), AnyView(Selecting { Page { LayoutMembershipTab(itemId: 1) } })),
        ("ersatzteil", CGSize(width: 740, height: 700), AnyView(Selecting { SparePartSheet(itemId: 1, part: nil) })),
        (
            "wartung", CGSize(width: 800, height: 780),
            AnyView(Selecting { MaintenanceSheet(itemId: 1, event: nil, kinds: MaintenanceDraft.usualKinds) })
        ),
        ("neuer-zug", CGSize(width: 680, height: 500), AnyView(Selecting { NewTrainSheet(itemId: 1, model: .init()) })),
        (
            "zuordnen", CGSize(width: 700, height: 660),
            AnyView(Selecting { LayoutAssignmentSheet(itemId: 1, model: .init()) })
        ),
        ("zugliste", CGSize(width: 760, height: 600), AnyView(TrainsView())),
        ("zugliste-schmal", CGSize(width: 460, height: 560), AnyView(TrainsView())),
        ("anlage-plan", CGSize(width: 760, height: 400), AnyView(Stocked(isOn: false))),
        ("anlage-bestand", CGSize(width: 860, height: 640), AnyView(Stocked())),
        ("anlage-bestand-schmal", CGSize(width: 460, height: 640), AnyView(Stocked())),
        ("neue-anlage", CGSize(width: 740, height: 620), AnyView(Modelled { LayoutSheet(model: $0, layout: nil) })),
        (
            "stuecke", CGSize(width: 960, height: 760),
            AnyView(Modelled { model in if let layout = model.selected { PiecePicker(model: model, layout: layout) } })
        ),
        (
            "zuordnung", CGSize(width: 680, height: 560),
            AnyView(Modelled { model in if let entry = model.contents.first { LayoutEntrySheet(model: model, entry: entry) } })
        ),
        ("papier-zug", CGSize(width: 760, height: 560), AnyView(OnPaper(view: TrainsView(), name: "zug"))),
        ("papier-bestand", CGSize(width: 860, height: 640), AnyView(OnPaper(view: Stocked(), name: "bestand"))),
    ]

    private static var failed: MediaModel {
        let model = MediaModel()
        let error = UserError(
            code: "EBV-MEDIA-0001", message: "Diese Datei kann nicht übernommen werden.",
            reason: "Dateien vom Typ „mov“ werden nicht unterstützt.",
            remedy: "Bitte wählen Sie ein Bild (JPEG, PNG, GIF, WebP, HEIC) oder ein Dokument (PDF, Text, Word, Excel) aus.")
        model.failures = [.init(name: "Führerstandsmitfahrt.mov", error: error)]
        return model
    }
}

/// Opens the record with the attachments and the workshop entries first.
private struct Selecting<Content: View>: View {
    @Environment(AppModel.self) private var app
    var id = 1
    @ViewBuilder let content: Content

    var body: some View { content.task { app.workspace.requestSelect(id) } }
}

/// Stands in for the scrolling form around a tab.
private struct Page<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View { ScrollView { content.padding(Space.huge) } }
}

/// The layouts with their stock, as if chosen before.
private struct Stocked: View {
    @Environment(AppModel.self) private var app
    var isOn = true

    var body: some View {
        LayoutsView().onAppear {
            AssemblyMemory.shared.showsStock = isOn
            app.workspace.openLayout = 1
        }
    }
}

/// A sheet over the first layout of the sample.
private struct Modelled<Content: View>: View {
    @Environment(AppModel.self) private var app
    @State private var model: LayoutsModel?
    @ViewBuilder let content: (LayoutsModel) -> Content

    var body: some View {
        ZStack { if let model { content(model) } else { Color.clear } }
            .task {
                let loaded = LayoutsModel(workspace: app.workspace, memory: AssemblyMemory())
                app.workspace.openLayout = 1
                await loaded.load()
                model = loaded
            }
    }
}
