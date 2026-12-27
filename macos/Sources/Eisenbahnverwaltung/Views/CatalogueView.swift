import SwiftUI

/// The hits as a picture gallery: same records, same order as everywhere.
struct CatalogueView: View {
    @Environment(AppModel.self) private var app
    @State private var tile = Self.storedTile()

    static let sizes = 140.0...320.0
    private static let key = "catalogueTile"

    var body: some View {
        let workspace = app.workspace
        VStack(spacing: 0) {
            controls
            if workspace.items.isEmpty {
                NoHits(
                    title: t("Noch keine Katalogeinträge"),
                    description: t(
                        "Sobald die aktuelle Auswahl Datensätze enthält, erscheinen hier die Kacheln mit Bild."),
                    symbol: "square.grid.2x2"
                )
                .frame(maxHeight: .infinity)
            } else {
                Gallery(items: workspace.items, tile: tile)
            }
        }
        .onChange(of: tile) { Preferences.store.set(tile, forKey: Self.key) }
        .printable { await document() }
    }

    private var controls: some View {
        @Bindable var options = OverviewOptions.shared
        return OverviewBar {
            Slider(value: $tile, in: Self.sizes) {
                Text(t("Bildgröße"))
            } minimumValueLabel: {
                Image(systemName: "photo").imageScale(.small).accessibilityHidden(true)
            } maximumValueLabel: {
                Image(systemName: "photo").imageScale(.large).accessibilityHidden(true)
            }
            .frame(width: 240)
            .help(t("Bildgröße"))
            Spacer(minLength: 0)
            Toggle(t("Preise drucken"), isOn: $options.catalogueShowsPrices)
                .help(t("Ohne Haken enthält der Ausdruck keine Beträge und keine Summe."))
                .fixedSize()
        }
    }

    private static func storedTile() -> Double {
        let stored = Preferences.store.double(forKey: key)
        return sizes.contains(stored) ? stored : 200
    }

    private func document() async -> PrintDocument? {
        let workspace = app.workspace
        let items = workspace.items
        workspace.message = t("Der Ausdruck wird vorbereitet …")
        defer { workspace.message = "" }
        let images = workspace.primaryImages
        let pictures = await PrintPictures.load(
            items.compactMap { images[$0.id] }, kernel: app.kernel, pixels: 420)
        return CataloguePaper.document(
            items, pictures: images.compactMapValues { pictures[$0] },
            showsPrices: OverviewOptions.shared.catalogueShowsPrices, caption: workspace.caption)
    }
}

private struct Gallery: View {
    @Environment(AppModel.self) private var app
    let items: [ItemSummary]
    let tile: Double
    @State private var width: CGFloat = 0
    @FocusState private var isFocused: Bool

    private var columns: Int {
        max(1, Int((width - 2 * Space.large + Space.large) / (CGFloat(tile) + Space.large)))
    }

    var body: some View {
        let workspace = app.workspace
        let images = workspace.primaryImages
        let selected = workspace.selectedId
        ScrollViewReader { proxy in
            ScrollView {
                LazyVGrid(
                    columns: Array(repeating: GridItem(.flexible(), spacing: Space.large), count: columns),
                    spacing: Space.large
                ) {
                    ForEach(items) { item in
                        Tile(item: item, imageId: images[item.id], size: tile, isSelected: item.id == selected) {
                            isFocused = true
                        }
                    }
                }
                .padding(Space.large)
            }
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
            .focusable()
            .focused($isFocused)
            .focusEffectDisabled()
            .onKeyPress(keys: [.leftArrow, .rightArrow, .upArrow, .downArrow, .home, .end], phases: [.down, .repeat]) {
                // ⌥↑ and ⌥↓ belong to the menu.
                guard $0.modifiers.isDisjoint(with: [.command, .option, .control]) else { return .ignored }
                return move($0.key)
            }
            .onKeyPress(.return) {
                workspace.open(workspace.selectedId, in: .record)
                return .handled
            }
            .onChange(of: selected) { if let selected { proxy.scrollTo(selected) } }
            .onAppear {
                if let selected { proxy.scrollTo(selected, anchor: .center) }
                isFocused = true
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(t("Katalog"))
    }

    private func move(_ key: KeyEquivalent) -> KeyPress.Result {
        let workspace = app.workspace
        switch key {
        case .leftArrow: workspace.requestStep(-1)
        case .rightArrow: workspace.requestStep(1)
        case .upArrow: step(-columns)
        case .downArrow: step(columns)
        case .home: workspace.requestSelect(items.first?.id)
        case .end: workspace.requestSelect(items.last?.id)
        default: return .ignored
        }
        return .handled
    }

    /// A row further — but never sideways to the first or last one.
    private func step(_ offset: Int) {
        guard let index = items.firstIndex(where: { $0.id == app.workspace.selectedId }) else {
            return app.workspace.requestStep(1)
        }
        if items.indices.contains(index + offset) {
            app.workspace.requestStep(offset)
        } else if offset > 0, index / columns < (items.count - 1) / columns {
            app.workspace.requestSelect(items.last?.id)
        }
    }
}

private struct Tile: View {
    @Environment(AppModel.self) private var app
    let item: ItemSummary
    let imageId: Int?
    let size: Double
    let isSelected: Bool
    let onClick: () -> Void
    @State private var isHovered = false

    /// Two sizes are enough and spare loading anew at every step of the slider.
    private var points: CGFloat { size > 200 ? 340 : 200 }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.small) {
            picture
            Text(item.name).text(.strong).lineLimit(2, reservesSpace: true)
            HStack(spacing: Space.small) {
                Text(item.category?.nonBlank ?? t("Ohne Kategorie"))
                    .text(.caption).foregroundStyle(.secondary).lineLimit(1)
                Spacer(minLength: 0)
                Badge(text: item.area.label, tone: item.area == .collection ? .neutral : .accent).fixedSize()
            }
        }
        .padding(Space.medium)
        .background(background, in: .rect(cornerRadius: 8))
        .overlay {
            RoundedRectangle(cornerRadius: 8)
                .strokeBorder(isSelected ? AnyShapeStyle(.tint) : AnyShapeStyle(.separator), lineWidth: isSelected ? 2.5 : 1)
        }
        .contentShape(.rect(cornerRadius: 8))
        .onHover { isHovered = $0 }
        .help(item.name)
        // Side by side: the first click must not wait for a second one.
        .simultaneousGesture(TapGesture(count: 2).onEnded { app.workspace.open(item.id, in: .record) })
        .simultaneousGesture(TapGesture().onEnded { select() })
        .contextMenu { RecordMenuItems(id: item.id) }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(isSelected ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction { select() }
        .accessibilityAction(named: t("Datensatz öffnen")) { app.workspace.open(item.id, in: .record) }
    }

    private var background: AnyShapeStyle {
        if isSelected { return AnyShapeStyle(.tint.opacity(0.14)) }
        return isHovered ? AnyShapeStyle(Color.primary.opacity(0.06)) : AnyShapeStyle(.background.secondary)
    }

    private var picture: some View {
        Group {
            if let imageId {
                MediaImage(id: imageId, points: points).id("\(imageId)-\(points)")
            } else {
                VStack(spacing: Space.small) {
                    Image(systemName: "photo").imageScale(.large).accessibilityHidden(true)
                    Text(t("Kein Bild")).text(.caption)
                }
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(.quaternary.opacity(0.5))
            }
        }
        .frame(maxWidth: .infinity)
        .frame(height: size * 0.7)
        .clipShape(.rect(cornerRadius: 5))
    }

    private func select() {
        onClick()
        app.workspace.requestSelect(item.id)
    }
}
