import SwiftUI

/// The hits of the current search, always in sight.
struct ResultList: View {
    @Environment(AppModel.self) private var app
    @State private var marked: Int?

    var body: some View {
        let workspace = app.workspace
        ScrollViewReader { proxy in
            List(selection: $marked) {
                ForEach(workspace.items) { item in
                    ResultRow(name: item.name, subline: item.subline, area: shown(item.area)).tag(item.id)
                }
            }
            .modifier(OpenRecordMenu())
            .modifier(RecordMark(marked: $marked))
            .onChange(of: [workspace.selectedId, workspace.selectedPosition]) {
                if let id = workspace.selectedId { proxy.scrollTo(id) }
            }
        }
        .accessibilityLabel(t("Trefferliste"))
        .overlay {
            if workspace.isReady, workspace.items.isEmpty { empty }
        }
    }

    /// Only what stands out: a piece that is not in the collection, in a list
    /// of all areas.
    private func shown(_ area: Area) -> String? {
        app.workspace.query.area == nil && area != .collection ? area.label : nil
    }

    @ViewBuilder
    private var empty: some View {
        let workspace = app.workspace
        if workspace.query.isNarrowed {
            EmptyState(
                title: t("Keine Treffer"),
                description: t(
                    "Zu dieser Suche gibt es keinen Datensatz. Versuchen Sie ein anderes Wort oder wählen Sie „Alle anzeigen“."
                ),
                symbol: "magnifyingglass", actionLabel: t("Alle anzeigen"),
                action: { Task { await workspace.showAll() } })
        } else {
            EmptyState(
                title: t("Noch keine Datensätze"),
                description: t("Was Sie erfassen, erscheint hier."), symbol: "list.bullet")
        }
    }
}

private struct ResultRow: View {
    let name: String
    let subline: String
    let area: String?

    var body: some View {
        HStack(spacing: Space.small) {
            VStack(alignment: .leading, spacing: 1) {
                Text(name).text(.body).lineLimit(1)
                if !subline.isEmpty { Text(subline).text(.caption).foregroundStyle(.secondary).lineLimit(1) }
            }
            if let area {
                Spacer(minLength: 0)
                Badge(text: area, tone: .accent).fixedSize()
            }
        }
        .padding(.vertical, 1)
        .accessibilityElement(children: .combine)
    }
}
