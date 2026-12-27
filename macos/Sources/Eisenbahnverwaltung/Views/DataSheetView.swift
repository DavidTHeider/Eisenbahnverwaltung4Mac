import SwiftUI

/// One record on a page, to read and to print.
struct DataSheetView: View {
    @Environment(AppModel.self) private var app
    @State private var trains: [Train] = []
    @State private var activity = Activity()

    private struct Key: Equatable {
        let id: Int?
        let revision: Int
    }

    var body: some View {
        let workspace = app.workspace
        VStack(spacing: 0) {
            if let detail = workspace.detail {
                SheetControls()
                if let error = activity.error { ErrorCard(error: error).padding(Space.large) }
                ScrollView {
                    DataSheetPage(
                        sheet: DataSheet(
                            detail: detail, trains: trains, showsPrices: OverviewOptions.shared.sheetShowsPrices,
                            caption: workspace.caption)
                    )
                    .id(detail.item.id)
                    .frame(maxWidth: .infinity)
                }
            } else if workspace.selectedId == nil {
                EmptyState(
                    title: t("Kein Datensatz ausgewählt"),
                    description: t("Wählen Sie links einen Datensatz aus oder legen Sie mit „Neu“ einen an."),
                    symbol: "doc.text"
                )
                .frame(maxHeight: .infinity)
            }
        }
        .task(id: Key(id: workspace.detail?.item.id, revision: workspace.revision)) { await loadTrains() }
        .printable { await document() }
    }

    private func loadTrains() async {
        guard let id = app.workspace.detail?.item.id else { return }
        await activity.run {
            let loaded = try await app.kernel.trains(ofItem: id)
            guard !Task.isCancelled else { return }
            trains = loaded
        }
    }

    /// Asks the core anew instead of taking what is on screen: while the next
    /// record is loading, that is still the previous one.
    private func document() async -> PrintDocument? {
        guard let id = app.workspace.selectedId else {
            app.workspace.message = t("Kein Datensatz ausgewählt")
            return nil
        }
        let options = OverviewOptions.shared
        var document: PrintDocument?
        await activity.run {
            let detail = try await app.kernel.detail(id)
            let sheet = DataSheet(
                detail: detail, trains: try await app.kernel.trains(ofItem: id), showsPrices: options.sheetShowsPrices,
                caption: app.workspace.caption)
            let picture =
                if let entry = sheet.picture {
                    await PrintPictures.load([entry.id], kernel: app.kernel, pixels: 1600)[entry.id]
                } else { CGImage?.none }
            document = DataSheetPaper.document(sheet, picture: picture, landscape: options.sheetIsLandscape)
        }
        return document
    }
}

private struct SheetControls: View {
    var body: some View {
        @Bindable var options = OverviewOptions.shared
        OverviewBar {
            Picker(t("Ausrichtung"), selection: $options.sheetIsLandscape) {
                Text(t("Hochformat")).tag(false)
                Text(t("Querformat")).tag(true)
            }
            .fixedSize()
            Toggle(t("Preise drucken"), isOn: $options.sheetShowsPrices)
                .help(t("Ohne Haken enthält das Datenblatt keine Beträge."))
                .fixedSize()
            Spacer(minLength: 0)
        }
    }
}

private struct DataSheetPage: View {
    @Environment(\.textScale) private var scale
    let sheet: DataSheet

    var body: some View {
        VStack(alignment: .leading, spacing: Space.huge) {
            VStack(alignment: .leading, spacing: Space.medium) {
                Text(sheet.title).font(.system(size: 22 * scale, weight: .semibold))
                    .textSelection(.enabled).accessibilityAddTraits(.isHeader)
                WrappingRow {
                    ForEach(sheet.badges) { badge in
                        Badge(text: badge.value, tone: badge.id == 0 ? .accent : .neutral)
                            .help(badge.label).accessibilityLabel("\(badge.label): \(badge.value)")
                    }
                }
            }
            MainPicture(entry: sheet.picture)
            ForEach(sheet.sections) { SheetSection(section: $0) }
        }
        .padding(Space.huge)
        .frame(maxWidth: (OverviewOptions.shared.sheetIsLandscape ? 1040 : 740) * scale)
    }
}

private struct MainPicture: View {
    let entry: MediaEntry?
    @State private var failed = false

    var body: some View {
        if let entry, !failed {
            MediaImage(id: entry.id, points: 900) { failed = true }
                .frame(maxWidth: .infinity).frame(height: 320)
                .background(.background.secondary, in: .rect(cornerRadius: 8))
                .clipShape(.rect(cornerRadius: 8))
        } else {
            Label(entry == nil ? t("Kein Hauptbild vorhanden") : t("Hauptbild nicht verfügbar"), systemImage: "photo")
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity).padding(Space.huge)
                .background { RoundedRectangle(cornerRadius: 8).strokeBorder(.separator, style: .init(dash: [4])) }
        }
    }
}

private struct SheetSection: View {
    @Environment(\.textScale) private var scale
    let section: DataSheet.Section

    var body: some View {
        VStack(alignment: .leading, spacing: Space.medium) {
            SectionHeading(title: section.title)
            if let text = section.text {
                Text(text).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
            }
            if !section.rows.isEmpty {
                LazyVGrid(
                    columns: [GridItem(.adaptive(minimum: 270 * scale), spacing: Space.huge, alignment: .top)],
                    spacing: Space.medium
                ) {
                    ForEach(section.rows) { SheetRow(row: $0) }
                }
            }
        }
    }
}

private struct SheetRow: View {
    let row: DataSheet.Row

    var body: some View {
        VStack(spacing: Space.small) {
            HStack(alignment: .firstTextBaseline, spacing: Space.large) {
                Text(row.label).foregroundStyle(row.isTotal ? .primary : .secondary)
                Spacer(minLength: 0)
                Text(row.value).multilineTextAlignment(.trailing).monospacedDigit().textSelection(.enabled)
            }
            .text(row.isTotal ? .strong : .body)
            Divider()
        }
        .accessibilityElement(children: .combine)
    }
}
