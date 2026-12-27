import SwiftUI

@testable import Eisenbahnverwaltung

extension Snapshots {
    static let plan: [Picture] = [
        ("plan", CGSize(width: 1180, height: 720), AnyView(SamplePlan { PlanWorkbench(model: $0) })),
        ("plan-leer", CGSize(width: 1180, height: 720), AnyView(SamplePlan(layout: "Dachboden") { PlanWorkbench(model: $0) })),
        ("plan-schmal", CGSize(width: 760, height: 560), AnyView(SamplePlan(layout: "Dachboden") { PlanWorkbench(model: $0) })),
        (
            "plan-auswahl", CGSize(width: 1180, height: 720),
            AnyView(
                SamplePlan(prepare: { model in
                    let turnout = model.shown.first { $0.piece.shape.kind == .turnout }
                    model.selection = PlanSelection(pieces: Set([turnout?.id].compactMap(\.self)))
                    await model.refreshPath()
                }) { PlanWorkbench(model: $0) })
        ),
        ("plan-pruefung", CGSize(width: 1180, height: 720), AnyView(SamplePlan { PlanWorkbench(model: $0, tab: .check) })),
        ("plan-teile", CGSize(width: 1180, height: 720), AnyView(SamplePlan { PlanWorkbench(model: $0, tab: .parts) })),
        ("plan-masse", CGSize(width: 480, height: 420), AnyView(SamplePlan { PlanDimensionsSheet(model: $0) })),
        ("plan-luecke", CGSize(width: 540, height: 500), AnyView(
                SamplePlan(layout: "Dachboden", prepare: { model in
                    model.addTemplate(.oval, straights: 2)
                    await model.settle()
                    model.selection = PlanSelection(pieces: Set(model.shown.prefix(2).map(\.id)))
                    model.deleteSelection()
                    await model.settle()
                }) { PlanGapSheet(model: $0) })),
        ("plan-uebernehmen", CGSize(width: 560, height: 560), AnyView(SamplePlan { PlanAdoptionSheet(model: $0) })),
        ("plan-drucken", CGSize(width: 500, height: 420), AnyView(SamplePlan { PlanPrintSheet(model: $0) })),
        ("plan-papier", CGSize(width: 842, height: 595), AnyView(SamplePlan { PlanOnPaper(model: $0, page: 0) })),
        ("plan-papier-teile", CGSize(width: 842, height: 595), AnyView(SamplePlan { PlanOnPaper(model: $0, page: 1) })),
    ]
}

/// The plan of a layout of the sample, read before it is shown.
private struct SamplePlan<Content: View>: View {
    var layout = "Kellerbahn"
    var prepare: @MainActor (PlanModel) async -> Void = { _ in }
    @ViewBuilder let content: (PlanModel) -> Content

    @Environment(AppModel.self) private var app
    @State private var model: PlanModel?

    var body: some View {
        ZStack { if let model { content(model) } }
            .task {
                let all = (try? await app.kernel.layouts(in: app.workspace.collectionId)) ?? []
                guard let found = all.first(where: { $0.layout.name.hasPrefix(layout) }) else { return }
                let model = PlanModel(kernel: app.kernel, layout: found.layout)
                await model.start()
                await prepare(model)
                self.model = model
            }
    }
}

private struct PlanOnPaper: View {
    let model: PlanModel
    let page: Int

    var body: some View {
        let pages = PlanPaper.document(model, scale: nil, withParts: true)?.pages ?? []
        if pages.indices.contains(page) { pages[page].background(.white) }
    }
}
