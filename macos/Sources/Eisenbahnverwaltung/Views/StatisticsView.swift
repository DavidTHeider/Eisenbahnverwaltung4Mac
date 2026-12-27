import SwiftUI

/// How the hits spread — over the same query as every other view.
struct StatisticsView: View {
    @Environment(AppModel.self) private var app
    @Environment(\.textScale) private var scale
    @State private var fields: [Distribution]?
    @State private var activity = Activity()

    private struct Key: Equatable {
        let query: SearchQuery
        let revision: Int
    }

    var body: some View {
        let workspace = app.workspace
        VStack(spacing: 0) {
            OverviewBar {
                Text(Format.plural(workspace.total, t("Datensatz ausgewertet"), t("Datensätze ausgewertet")))
                    .foregroundStyle(.secondary).fixedSize()
                Spacer()
            }
            if !workspace.query.filters.isEmpty {
                ActiveFilters()
                Divider()
            }
            if let error = activity.error { ErrorCard(error: error).padding(Space.large) }
            if workspace.total == 0, workspace.isReady {
                NoHits(
                    title: t("Nichts auszuwerten"),
                    description: t("Sobald die Trefferliste etwas enthält, steht hier die Verteilung."),
                    symbol: "chart.bar"
                )
                .frame(maxHeight: .infinity)
            } else if let fields {
                ScrollView {
                    LazyVGrid(
                        columns: [GridItem(.adaptive(minimum: 380 * scale), spacing: Space.large, alignment: .top)],
                        spacing: Space.large
                    ) {
                        ForEach(fields.filter { !$0.groups.isEmpty }) { DistributionCard(distribution: $0) }
                    }
                    .padding(Space.large)
                }
                .accessibilityLabel(t("Auswertung der Treffermenge"))
            } else if activity.error == nil {
                ProgressView(t("Die Auswertung wird gerechnet …")).frame(maxHeight: .infinity)
            } else {
                Spacer()
            }
        }
        .task(id: Key(query: workspace.query, revision: workspace.revision)) { await load() }
        .printable { await document() }
    }

    private func load() async {
        await activity.run {
            let loaded = try await app.kernel.statistics(app.workspace.query)
            guard !Task.isCancelled else { return }
            fields = loaded.map(Distribution.init)
        }
    }

    private func document() async -> PrintDocument? {
        await load()
        guard activity.error == nil, let fields else { return nil }
        let workspace = app.workspace
        let filters = workspace.query.filters.map { "\(workspace.caption($0.field)): \($0.shown)" }
        let count = Format.plural(workspace.total, t("Datensatz ausgewertet"), t("Datensätze ausgewertet"))
        return StatisticsPaper.document(
            fields, subtitle: ([count] + filters).joined(separator: " · "), caption: workspace.caption)
    }
}

/// What the hits are narrowed down to, each to be taken away again.
private struct ActiveFilters: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        let workspace = app.workspace
        WrappingRow {
            ForEach(workspace.query.filters, id: \.field) { filter in
                Button {
                    Task { await workspace.setFilter(filter.field, nil) }
                } label: {
                    Label("\(workspace.caption(filter.field)): \(filter.shown)", systemImage: "xmark.circle.fill")
                }
                .help(t("Filter aufheben"))
                .accessibilityHint(t("Filter aufheben"))
            }
            if workspace.query.filters.count > 1 {
                Button(t("Filter zurücksetzen")) { Task { await workspace.clearFilters() } }.buttonStyle(.link)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, Space.large)
        .padding(.vertical, Space.medium)
    }
}

private struct DistributionCard: View {
    @Environment(AppModel.self) private var app
    @Environment(\.textScale) private var scale
    let distribution: Distribution
    @State private var showsAll = false

    /// Enough for a glance; a storage location may have hundreds of values.
    private static let glance = 8

    var body: some View {
        let groups = showsAll ? distribution.groups : Array(distribution.groups.prefix(Self.glance))
        Card {
            HStack(alignment: .firstTextBaseline, spacing: 0) {
                Text(app.workspace.caption(distribution.field)).text(.headline).accessibilityAddTraits(.isHeader)
                Spacer()
                Group {
                    Text(t("Anzahl")).frame(width: 56 * scale, alignment: .trailing)
                    Text(t("Anteil")).frame(width: 54 * scale, alignment: .trailing)
                    Text(t("Sammlerwert")).frame(width: 100 * scale, alignment: .trailing)
                }
                .text(.caption).foregroundStyle(.secondary)
            }
            .padding(.horizontal, Space.small)
            VStack(spacing: 0) {
                ForEach(groups) { group in
                    DistributionRow(field: distribution.field, group: group, distribution: distribution)
                }
            }
            if distribution.groups.count > Self.glance {
                Button(
                    showsAll
                        ? t("Weniger anzeigen") : t("Alle {anzahl} anzeigen", ["anzahl": distribution.groups.count])
                ) { showsAll.toggle() }
                .buttonStyle(.link)
                .padding(.horizontal, Space.small)
            }
        }
    }
}

private struct DistributionRow: View {
    @Environment(AppModel.self) private var app
    @Environment(\.textScale) private var scale
    let field: String
    let group: StatisticsGroup
    let distribution: Distribution
    @State private var isHovered = false

    var body: some View {
        let workspace = app.workspace
        let isOn = workspace.isFiltered(field, group.value)
        Button {
            Task { await workspace.toggleFilter(field, group.value) }
        } label: {
            HStack(spacing: 0) {
                Text(group.value.isEmpty ? t("ohne Angabe") : group.value)
                    .foregroundStyle(group.value.isEmpty ? .secondary : .primary).lineLimit(1)
                if isOn { Image(systemName: "checkmark").foregroundStyle(.tint).padding(.leading, Space.small) }
                Spacer(minLength: Space.small)
                Text(Format.decimal(group.count)).frame(width: 56 * scale, alignment: .trailing)
                Text(StatisticsPaper.percent(distribution.share(of: group)))
                    .foregroundStyle(.secondary).frame(width: 54 * scale, alignment: .trailing)
                Text(Format.euro(group.collectorValue)).lineLimit(1).fixedSize()
                    .frame(width: 100 * scale, alignment: .trailing)
            }
            .monospacedDigit()
            .padding(.horizontal, Space.small).padding(.vertical, 5)
            .background(alignment: .bottomLeading) { bar }
            .background(isHovered ? Color.primary.opacity(0.06) : .clear, in: .rect(cornerRadius: 4))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help(help(isOn: isOn))
        .accessibilityHint(help(isOn: isOn))
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }

    private var bar: some View {
        GeometryReader { place in
            RoundedRectangle(cornerRadius: 1.5)
                .fill(group.value.isEmpty ? AnyShapeStyle(.quaternary) : AnyShapeStyle(.tint.opacity(0.75)))
                .frame(width: max(2, place.size.width * share), height: 3)
                .frame(maxHeight: .infinity, alignment: .bottom)
        }
        .accessibilityHidden(true)
    }

    /// Against the largest group, so the differences use the whole width.
    private var share: Double {
        distribution.largest == 0 ? 0 : Double(group.count) / Double(distribution.largest)
    }

    private func help(isOn: Bool) -> String {
        isOn ? t("Filter aufheben") : t("Nur diese Datensätze zeigen")
    }
}

/// The distribution on paper.
@MainActor
enum StatisticsPaper {
    /// „0 %“ for something that is there would be wrong.
    static func percent(_ share: Double) -> String {
        let text = max(share, share > 0 ? 0.01 : 0)
            .formatted(.percent.precision(.fractionLength(0)).rounded(rule: .toNearestOrAwayFromZero).locale(Language.shared.locale))
        return share > 0 && share < 0.005 ? "< " + text : text
    }

    static func document(_ fields: [Distribution], subtitle: String, caption: (String) -> String) -> PrintDocument {
        let width = Paper.contentWidth(landscape: false)
        let blocks = fields.filter { !$0.groups.isEmpty }.flatMap { field -> [PaperBlock] in
            let heading = PaperBlock(
                height: 20, keepsWithNext: true,
                view: AnyView(
                    Columns(first: caption(field.field), rest: [t("Anzahl"), t("Anteil"), t("Sammlerwert")])
                        .font(.system(size: 9, weight: .semibold))
                        .overlay(alignment: .bottom) { Rectangle().fill(.black).frame(height: 0.5) }))
            return [.gap(14), heading] + field.groups.map { row($0, of: field, width: width) }
        }
        return Paper.document(title: t("Auswertung"), subtitle: subtitle, blocks: blocks)
    }

    private static func row(_ group: StatisticsGroup, of field: Distribution, width: CGFloat) -> PaperBlock {
        let name = group.value.isEmpty ? t("ohne Angabe") : group.value
        let lines = Paper.lines(name, width: width * 0.45, size: 9)
        return PaperBlock(
            height: CGFloat(lines.count) * Paper.lineHeight(9) + 5,
            view: AnyView(
                HStack(alignment: .top, spacing: 0) {
                    PaperLines(lines: lines, size: 9)
                    Spacer(minLength: 0)
                    Columns.figures([
                        Format.decimal(group.count), percent(field.share(of: group)),
                        Format.euro(group.collectorValue),
                    ])
                    .frame(height: Paper.lineHeight(9))
                }
                .font(.system(size: 9))
                .frame(maxHeight: .infinity, alignment: .top)
                .overlay(alignment: .bottom) { Rectangle().fill(.black.opacity(0.15)).frame(height: 0.5) }
                .padding(.top, 2)))
    }

    private struct Columns: View {
        let first: String
        let rest: [String]

        var body: some View {
            HStack(spacing: 0) {
                Text(first)
                Spacer(minLength: 0)
                Self.figures(rest)
            }
            .frame(maxHeight: .infinity)
        }

        static func figures(_ texts: [String]) -> some View {
            HStack(spacing: 0) {
                ForEach(texts.indices, id: \.self) { index in
                    Text(texts[index]).lineLimit(1).monospacedDigit()
                        .frame(width: index == texts.count - 1 ? 110 : 70, alignment: .trailing)
                }
            }
        }
    }
}
