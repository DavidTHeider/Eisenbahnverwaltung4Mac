import SwiftUI

/// Choices of these views that outlive the view but not the session: prices
/// left out today must not be missing without a word next month.
@MainActor @Observable
final class OverviewOptions {
    static let shared = OverviewOptions()

    var sheetIsLandscape = false
    var sheetShowsPrices = true
    var catalogueShowsPrices = true
}

/// The bar above a view with what can be done there.
struct OverviewBar<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        VStack(spacing: 0) {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: Space.large) {
                    content
                    PrintViewButton()
                }
                VStack(alignment: .trailing, spacing: Space.medium) {
                    content
                    PrintViewButton()
                }
            }
            .padding(.horizontal, Space.large)
            .padding(.vertical, Space.medium)
            Divider()
        }
    }
}

/// Prints what is on screen, the same as ⌘P.
struct PrintViewButton: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        Button(t("Drucken …"), systemImage: "printer") { Task { await app.printCurrentView() } }
            .help(t("Drucken …") + " (⌘P)")
            .fixedSize()
    }
}

/// Ties the mark of a list to the open record.
///
/// A list keeps showing what was clicked even when the question about unsaved
/// changes was answered with „back“. So the mark is its own state and is put
/// back once the question is settled.
struct RecordMark: ViewModifier {
    @Environment(AppModel.self) private var app
    @Binding var marked: Int?

    func body(content: Content) -> some View {
        let workspace = app.workspace
        content
            .onChange(of: workspace.selectedId, initial: true) { marked = workspace.selectedId }
            .onChange(of: workspace.pending == nil) { marked = workspace.selectedId }
            .onChange(of: marked) {
                guard marked != workspace.selectedId else { return }
                // Clicking the empty space below the rows closes nothing.
                if let marked { workspace.requestSelect(marked) } else { marked = workspace.selectedId }
            }
    }
}

/// What a double click and a right click on a record offer.
struct OpenRecordMenu: ViewModifier {
    @Environment(AppModel.self) private var app

    func body(content: Content) -> some View {
        content.contextMenu(forSelectionType: Int.self) { ids in
            if let id = ids.first { RecordMenuItems(id: id) }
        } primaryAction: { ids in
            app.workspace.open(ids.first, in: .record)
        }
    }
}

struct OpenRecordButtons: View {
    @Environment(AppModel.self) private var app
    let id: Int

    var body: some View {
        Button(t("Datensatz öffnen")) { app.workspace.open(id, in: .record) }
        Button(t("Datenblatt anzeigen")) { app.workspace.open(id, in: .dataSheet) }
    }
}

/// Everything a right click on a record offers.
struct RecordMenuItems: View {
    @Environment(AppModel.self) private var app
    let id: Int

    var body: some View {
        OpenRecordButtons(id: id)
        Divider()
        ForEach(["record.duplicate", "record.area", "record.collection", "record.seen"], id: \.self, content: item)
        Divider()
        item("record.delete")
    }

    @ViewBuilder
    private func item(_ command: String) -> some View {
        if let command = AppCommand.command(command) {
            Button(t(command.title)) { app.workspace.withRecord(id) { command.run(app) } }
        }
    }
}

/// „Nothing found“ and „nothing there yet“ are two states: whoever only forgot
/// a filter must not start entering everything again.
struct NoHits: View {
    @Environment(AppModel.self) private var app
    let title: String
    let description: String
    let symbol: String

    var body: some View {
        if app.workspace.query.isNarrowed {
            EmptyState(
                title: t("Keine Treffer"),
                description: t(
                    "Zu dieser Suche gibt es keinen Datensatz. Versuchen Sie ein anderes Wort oder wählen Sie „Alle anzeigen“."
                ),
                symbol: "magnifyingglass", actionLabel: t("Alle anzeigen"),
                action: { Task { await app.workspace.showAll() } })
        } else {
            EmptyState(title: title, description: description, symbol: symbol)
        }
    }
}

/// Buttons side by side, wrapping like words.
struct WrappingRow: SwiftUI.Layout {
    var spacing: CGFloat = Space.medium

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let frames = frames(width: proposal.width ?? .infinity, subviews)
        return CGSize(width: frames.map(\.maxX).max() ?? 0, height: frames.map(\.maxY).max() ?? 0)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for (subview, frame) in zip(subviews, frames(width: bounds.width, subviews)) {
            subview.place(
                at: CGPoint(x: bounds.minX + frame.minX, y: bounds.minY + frame.minY),
                proposal: ProposedViewSize(frame.size))
        }
    }

    private func frames(width: CGFloat, _ subviews: Subviews) -> [CGRect] {
        var frames: [CGRect] = []
        var row: [CGRect] = []
        var x: CGFloat = 0
        var y: CGFloat = 0
        func finishRow() {
            // Different heights in one row stand on one middle line.
            let height = row.map(\.height).max() ?? 0
            frames += row.map { $0.offsetBy(dx: 0, dy: (height - $0.height) / 2) }
            row = []
            x = 0
            y += height + Space.small
        }
        for subview in subviews {
            var size = subview.sizeThatFits(.unspecified)
            size.width = min(size.width, width)
            if x > 0, x + size.width > width { finishRow() }
            row.append(CGRect(origin: CGPoint(x: x, y: y), size: size))
            x += size.width + spacing
        }
        finishRow()
        return frames
    }
}
