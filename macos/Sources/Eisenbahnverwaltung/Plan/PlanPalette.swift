import SwiftUI

/// The track pieces on offer: one click lays one at the marked end, dragging
/// lays it anywhere.
struct PlanPalette: View {
    let model: PlanModel
    let enterOwnDimensions: () -> Void

    @Environment(\.textScale) private var scale

    var body: some View {
        VStack(spacing: 0) {
            Picker(t("Gleissystem"), selection: Binding(get: { model.systemId }, set: { model.systemId = $0 })) {
                ForEach(model.library) { system in
                    Text("\(system.name) · \(system.gauge)").tag(system.id)
                }
                Divider()
                Text(t("Aus meiner Sammlung")).tag(PlanModel.ownTracksId)
            }
            .labelsHidden()
            .help(t("Gleissystem"))
            .padding(Space.medium)
            Divider()
            ScrollView {
                VStack(alignment: .leading, spacing: Space.large) {
                    if groups.isEmpty { explanation }
                    ForEach(groups) { group in
                        VStack(alignment: .leading, spacing: Space.small) {
                            Text(group.title).text(.label).foregroundStyle(.secondary)
                                .accessibilityAddTraits(.isHeader)
                            LazyVGrid(
                                columns: [GridItem(.flexible(), spacing: 6), GridItem(.flexible(), spacing: 6)], spacing: 6
                            ) {
                                ForEach(group.pieces) { PaletteTile(piece: $0, model: model) }
                            }
                        }
                    }
                }
                .padding(Space.medium)
            }
            Divider()
            Button(t("Eigene Maße …"), systemImage: "ruler", action: enterOwnDimensions)
                .buttonStyle(.borderless)
                .help(t("Ein Gleis mit eigenen Maßen ansetzen"))
                .padding(Space.medium)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .frame(width: 176 * min(scale, 1.4))
        .background(.background.secondary)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(t("Gleise zum Verlegen"))
    }

    private var explanation: some View {
        Text(
            t("Hier erscheinen Gleise Ihrer Sammlung, sobald am Datensatz unter „Technik“ Bauform und Maße eingetragen sind.")
        )
        .text(.label).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }

    private struct Group: Identifiable {
        let title: String
        let pieces: [NewPiece]
        var id: String { title }
    }

    private var groups: [Group] {
        let all =
            model.systemId == PlanModel.ownTracksId
            ? model.ownTracks.map(NewPiece.init) : (model.system?.pieces ?? []).map(NewPiece.init)
        func group(_ title: String, _ kinds: Set<ShapeKind>) -> Group? {
            let found = all.filter { kinds.contains($0.shape.kind) }
            guard !found.isEmpty else { return nil }
            // Curves lie either way round; turnouts are two different articles.
            return Group(title: title, pieces: found.flatMap { $0.shape.kind == .curve ? [$0, $0.toTheRight] : [$0] })
        }
        return [
            group(t("Geraden"), [.straight]),
            group(t("Bögen"), [.curve]),
            group(t("Weichen"), [.turnout, .curvedTurnout, .threeWay, .doubleSlip]),
            group(t("Kreuzungen"), [.crossing]),
            group(t("Weiteres"), [.flex, .bufferStop]),
        ].compactMap(\.self)
    }
}

private struct PaletteTile: View {
    let piece: NewPiece
    let model: PlanModel

    @State private var isHovered = false
    @FocusState private var isFocused: Bool
    @Environment(\.textScale) private var scale

    var body: some View {
        VStack(spacing: 2) {
            PieceSketch(piece: piece).frame(height: 34 * scale)
            Text(piece.caption).text(.label).lineLimit(1).minimumScaleFactor(0.8)
            if !piece.number.isEmpty {
                Text(piece.number).text(.caption).foregroundStyle(.secondary).lineLimit(1)
            }
        }
        .frame(maxWidth: .infinity)
        .padding(5)
        .background(
            isHovered ? Color.accentColor.opacity(0.16) : Color.primary.opacity(0.04), in: .rect(cornerRadius: 6))
        .overlay {
            RoundedRectangle(cornerRadius: 6).strokeBorder(isFocused ? Color.accentColor : .clear, lineWidth: 2)
        }
        .contentShape(.rect)
        .onHover { isHovered = $0 }
        // No button: on macOS a button keeps the mouse to itself, and the
        // piece could not be dragged out.
        .onTapGesture { model.attach(piece) }
        .onDrag { NSItemProvider(object: piece.id as NSString) } preview: {
            PieceSketch(piece: piece).frame(width: 70, height: 40)
        }
        .focusable(interactions: .activate)
        .focused($isFocused)
        .focusEffectDisabled()
        .onKeyPress(keys: [.return, .space]) { _ in
            model.attach(piece)
            return .handled
        }
        .help("\(piece.described)\n\(t("Klicken setzt an, Ziehen legt an eine beliebige Stelle."))")
        .contextMenu {
            Button(t("Am markierten Ende ansetzen")) { model.attach(piece) }
            Button(t("Als neuen Strang ablegen")) { model.attachFreely(piece) }
            if let id = single {
                Divider()
                Button(t("Gegen das markierte Gleis tauschen")) { model.exchange(id, for: piece) }
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(piece.described)
        .accessibilityAddTraits(.isButton)
        .accessibilityAction { model.attach(piece) }
        .accessibilityAction(named: t("Als neuen Strang ablegen")) { model.attachFreely(piece) }
    }

    private var single: Int? { model.selection.pieces.count == 1 ? model.selection.pieces.first : nil }
}

extension NewPiece {
    /// What tells it apart from its neighbours at a glance.
    @MainActor var caption: String {
        switch shape.kind {
        case .straight, .flex: "\(Format.decimal(shape.length)) mm"
        case .curve:
            short.isEmpty
                ? "R \(Format.decimal(shape.radius)) · \(Format.decimal(abs(shape.angle)))°"
                : "\(short) · \(Format.decimal(abs(shape.angle)))°"
        default: short.isEmpty ? name : short
        }
    }

    @MainActor var described: String {
        [number, shape.described].filter { !$0.isEmpty }.joined(separator: " · ")
    }
}

/// A piece in small.
struct PieceSketch: View {
    let piece: NewPiece

    var body: some View {
        Canvas { context, size in
            guard let box = PlanGeometry.bounds(piece.lines.flatMap(\.points)) else { return }
            // Short pieces look short, up to a point.
            let view = Viewport.fitting(box.insetBy(dx: -4, dy: -4), in: size, margin: 5, largest: 0.28)
            if piece.shape.kind == .bufferStop {
                let spot = CGPoint(x: size.width / 2, y: size.height / 2)
                let bar = Path(CGRect(x: spot.x - 2, y: spot.y - 9, width: 4, height: 18))
                let rail = Path(CGRect(x: spot.x - 22, y: spot.y - 1.5, width: 20, height: 3))
                context.fill(rail, with: .color(.primary.opacity(0.7)))
                context.fill(bar, with: .color(.red))
                return
            }
            var path = Path()
            piece.lines.forEach { $0.add(to: &path) }
            context.stroke(
                path.applying(view.transform), with: .color(.primary.opacity(0.7)),
                style: .init(lineWidth: 3, lineCap: .butt))
        }
        .accessibilityHidden(true)
    }
}
