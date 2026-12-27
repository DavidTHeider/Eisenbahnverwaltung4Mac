import SwiftUI

/// Narrow down by what is really there: a field without values offers no
/// filter.
struct FilterPanel: View {
    @Environment(AppModel.self) private var app
    @Environment(\.textScale) private var scale
    @State private var values: [String: [String]] = [:]
    @State private var activity = Activity()

    var body: some View {
        let workspace = app.workspace
        let fields = Fields.filterable.filter { !(values[$0] ?? []).isEmpty }
        VStack(alignment: .leading, spacing: Space.medium) {
            sorting
            if let error = activity.error { ErrorCard(error: error) }
            ScrollView {
                LazyVGrid(
                    columns: [GridItem(.adaptive(minimum: 170 * scale), spacing: Space.large, alignment: .top)],
                    alignment: .leading, spacing: Space.medium
                ) {
                    ForEach(fields, id: \.self) { field in
                        FilterMenu(field: field, values: values[field] ?? [])
                    }
                }
            }
            // Ends in the middle of a row at every text size: one sees that there is more.
            .frame(maxHeight: 215)
            .scrollIndicatorsFlash(onAppear: true)
            .fixedSize(horizontal: false, vertical: true)
        }
        .padding(Space.large)
        .task(id: [workspace.collectionId, workspace.revision]) { await load() }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(t("Filter und Sortierung"))
    }

    private var sorting: some View {
        let workspace = app.workspace
        let first = workspace.query.sort.first ?? Sorting()
        let second = workspace.query.sort.dropFirst().first
        return WrappingRow(spacing: Space.large) {
            HStack(spacing: Space.medium) {
                Text(t("Sortieren nach")).accessibilityHidden(true)
                SortPicker(label: t("Sortieren nach"), sorting: first, excluded: nil) { sorting in
                    guard let sorting else { return }
                    set([sorting] + (second.map { $0.field == sorting.field ? [] : [$0] } ?? []))
                }
            }
            HStack(spacing: Space.medium) {
                Text(t("Dann nach")).accessibilityHidden(true)
                SortPicker(label: t("Dann nach"), sorting: second, excluded: first.field) { sorting in
                    set([first] + (sorting.map { [$0] } ?? []))
                }
            }
            if !workspace.query.filters.isEmpty {
                HStack(spacing: Space.medium) {
                    Text(Format.plural(workspace.query.filters.count, t("Feld gefiltert"), t("Felder gefiltert")))
                        .foregroundStyle(.secondary)
                    Button(t("Filter zurücksetzen")) { Task { await workspace.clearFilters() } }
                }
            }
        }
    }

    private func set(_ sort: [Sorting]) { Task { await app.workspace.setSort(sort) } }

    private func load() async {
        let collection = app.workspace.collectionId
        await activity.run {
            var found: [String: [String]] = [:]
            for field in Fields.filterable {
                found[field] = try await app.kernel.values(of: field, in: collection)
            }
            guard !Task.isCancelled else { return }
            values = found
        }
    }
}

private struct SortPicker: View {
    @Environment(AppModel.self) private var app
    let label: String
    /// Nil: no second order.
    let sorting: Sorting?
    let excluded: String?
    let onChange: (Sorting?) -> Void

    var body: some View {
        Picker(
            label,
            selection: Binding(
                get: { sorting?.field ?? "" },
                set: { field in
                    onChange(field.isEmpty ? nil : Sorting(field: field, descending: sorting?.descending ?? false))
                })
        ) {
            if excluded != nil { Text(t("— keine zweite Ordnung —")).tag("") }
            ForEach(Fields.sortable.filter { $0 != excluded }, id: \.self) {
                Text(app.workspace.caption($0)).tag($0)
            }
        }
        .labelsHidden().fixedSize()
        if let sorting {
            Button {
                onChange(Sorting(field: sorting.field, descending: !sorting.descending))
            } label: {
                Image(systemName: sorting.descending ? "arrow.down" : "arrow.up")
            }
            .help(sorting.descending ? t("Absteigend — aufsteigend sortieren") : t("Aufsteigend — absteigend sortieren"))
            .accessibilityLabel(
                sorting.descending ? t("Absteigend — aufsteigend sortieren") : t("Aufsteigend — absteigend sortieren"))
        }
    }
}

private struct FilterMenu: View {
    @Environment(AppModel.self) private var app
    let field: String
    let values: [String]

    var body: some View {
        let workspace = app.workspace
        let chosen = workspace.query.filters.first { $0.field == field }?.value
        LabeledField(label: workspace.caption(field)) {
            Picker(
                workspace.caption(field),
                selection: Binding(
                    get: { chosen }, set: { value in Task { await workspace.setFilter(field, value) } })
            ) {
                Text(t("(alle)")).tag(String?.none)
                Text(t("ohne Angabe")).tag(String?.some(""))
                Divider()
                ForEach(values, id: \.self) { Text($0).tag(String?.some($0)) }
                // Still chosen although the last record with it is gone.
                if let chosen, !chosen.isEmpty, !values.contains(chosen) { Text(chosen).tag(String?.some(chosen)) }
            }
            .labelsHidden().carriesCaption()
        }
    }
}
