import SwiftUI

/// The track plan of a layout, to be built with the mouse or the keyboard.
struct PlanEditor: View {
    let layout: Layout

    @Environment(AppModel.self) private var app
    @State private var model: PlanModel?

    private struct Key: Equatable {
        let layout: Layout
        let session: Int
    }

    var body: some View {
        ZStack {
            if let model { PlanWorkbench(model: model).id(ObjectIdentifier(model)) } else { Color.clear }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        // Edited, or of another collection: then it is another plan.
        .task(id: Key(layout: layout, session: app.workspace.session)) {
            let model = PlanModel(kernel: app.kernel, layout: layout)
            let workspace = app.workspace
            model.say = { [weak workspace] text in
                workspace?.message = text
                AccessibilityNotification.Announcement(text).post()
            }
            self.model = model
            await model.start()
        }
    }
}

enum PlanSheet: String, Identifiable {
    case dimensions, gap, adopt, print
    var id: String { rawValue }
}

struct PlanWorkbench: View {
    let model: PlanModel

    @Environment(AppModel.self) private var app
    @AppStorage("planShowsPalette", store: Preferences.store) private var showsPalette = true
    @AppStorage("planShowsInspector", store: Preferences.store) private var showsInspector = true
    @AppStorage("planShowsNumbers", store: Preferences.store) private var showsNumbers = true
    @State private var sheet: PlanSheet?
    @State var tab = PlanInspector.Tab.selection
    @State private var importing: (path: String, preview: PlanFilePreview)?

    var body: some View {
        VStack(spacing: 0) {
            PlanToolbar(
                model: model, sheet: $sheet, showsPalette: $showsPalette, showsInspector: $showsInspector,
                showsNumbers: $showsNumbers, importPlan: { Task { await chooseImport() } })
            Divider()
            if let error = model.error {
                ErrorCard(error: error, dismiss: { model.error = nil }).padding(Space.medium)
            }
            HStack(spacing: 0) {
                if showsPalette {
                    PlanPalette(model: model) { sheet = .dimensions }
                    Divider()
                }
                PlanCanvas(model: model, showsNumbers: showsNumbers, menu: contextMenu)
                    .overlay { if model.plan?.isEmpty == true, model.drag == nil { PlanStart(model: model) } }
                if showsInspector {
                    Divider()
                    PlanInspector(model: model, tab: $tab)
                }
            }
            Divider()
            HStack(spacing: Space.medium) {
                Image(systemName: "lightbulb").foregroundStyle(.yellow).accessibilityHidden(true)
                Text(hint).lineLimit(1).truncationMode(.tail)
                Spacer()
                BusyMark(isBusy: model.isBusy)
            }
            .text(.label).foregroundStyle(.secondary)
            .padding(.horizontal, Space.large).padding(.vertical, 4)
        }
        .sheet(item: $sheet) { sheet in
            switch sheet {
            case .dimensions: PlanDimensionsSheet(model: model)
            case .gap: PlanGapSheet(model: model)
            case .adopt: PlanAdoptionSheet(model: model)
            case .print: PlanPrintSheet(model: model)
            }
        }
        .confirmationDialog(
            t("Diesen Gleisplan einlesen?"),
            isPresented: Binding(get: { importing != nil }, set: { if !$0 { importing = nil } }),
            presenting: importing
        ) { file in
            Button(t("Einlesen und ersetzen")) { model.importPlan(from: file.path) }
        } message: { file in
            Text(importSummary(file.preview))
        }
        .printable {
            sheet = .print
            return nil
        }
        .onAppear {
            app.planner = PlannerOnScreen(
                model: model, open: { sheet = $0 }, importPlan: { Task { await chooseImport() } })
            app.ownEditing = OwnEditing(
                owner: ObjectIdentifier(model), undo: { model.undo() }, redo: { model.redo() }, duplicate: { model.duplicateSelection() },
                delete: { model.deleteSelection() })
        }
        .onDisappear {
            guard app.ownEditing?.owner == ObjectIdentifier(model) else { return }
            app.ownEditing = nil
            app.planner = nil
        }
        .onChange(of: sheet) { app.hasOpenForm = sheet != nil }
        .onChange(of: model.selection) {
            Task { await model.refreshPath() }
            if !model.selection.isEmpty, tab == .parts { tab = .selection }
        }
    }

    /// One sentence about what to do next.
    private var hint: String {
        switch model.drag {
        case .carry(_, _, let snap), .move(_, _, let snap):
            if snap != nil { return t("Loslassen — das Gleis rastet hier ein.") }
            if case .move(let chosen, _, _) = model.drag, chosen.pieces.isEmpty {
                return t("Verschoben wird in ganzen Zentimetern; mit ⌘ stufenlos.")
            }
            return t("Nahe an ein offenes Ende ziehen, dann rastet es ein. Mit ⌘ bleibt es frei liegen.")
        case .frame: return t("Markiert wird, was im Rahmen liegt.")
        case .resize: return t("Größe ändern; die gegenüberliegende Ecke bleibt liegen.")
        case nil: break
        }
        guard let plan = model.plan else { return "" }
        if plan.pieces.isEmpty { return t("Links ein Gleis anklicken oder in den Plan ziehen.") }
        if !model.selection.pieces.isEmpty {
            return t("Ziehen verschiebt, R dreht, S spiegelt, ⌫ entfernt, Esc hebt die Markierung auf.")
        }
        if !model.selection.objects.isEmpty {
            return t("Ziehen verschiebt, an den Ecken ändert sich die Größe, R dreht.")
        }
        if model.target != nil {
            return t("Das nächste Gleis kommt an den orangen Punkt mit dem Plus. Ein Klick auf einen anderen Punkt setzt dort fort.")
        }
        return t("Alle Gleise schließen aneinander an. Ein Doppelklick markiert alles Verbundene.")
    }

    private func contextMenu() -> [PlanMenuItem] {
        guard !model.selection.isEmpty else {
            return [
                PlanMenuItem(title: t("Alles markieren"), action: { model.selectAll() }),
                PlanMenuItem(title: t("Ganzen Plan zeigen"), key: "0", action: { model.fit() }),
                .separator,
            ]
                + PlanObject.Kind.allCases.map { kind in
                    PlanMenuItem(title: t("{objekt} hinzufügen", ["objekt": kind.label]), action: { model.add(kind) })
                }
        }
        var items: [PlanMenuItem] = []
        if !model.selection.pieces.isEmpty {
            items.append(
                PlanMenuItem(title: t("Verbundenes markieren"), action: {
                    model.selection = PlanSelection(pieces: model.connected(to: model.selection.pieces))
                }))
            items.append(.separator)
        }
        items.append(PlanMenuItem(title: t("Drehen"), key: "r", action: { model.rotateSelection() }))
        if !model.selection.pieces.isEmpty {
            items.append(PlanMenuItem(title: t("Spiegeln"), key: "s", action: { model.mirrorSelection() }))
        }
        items.append(PlanMenuItem(title: t("Verdoppeln"), action: { model.duplicateSelection() }))
        items.append(.separator)
        items.append(PlanMenuItem(title: t("Entfernen"), key: "\u{8}", action: { model.deleteSelection() }))
        return items
    }

    // MARK: Reading a file

    private func chooseImport() async {
        guard let path = await FilePanels.open(t("Welchen Gleisplan möchten Sie einlesen?"), FilePanels.trackPlans)
        else { return }
        do {
            let preview = try await model.kernel.planPreviewImport(model.layout.id, from: path)
            // Nothing there that could be lost: no question.
            if model.plan?.isEmpty == true, preview.unknownShapes == 0 {
                model.importPlan(from: path)
            } else {
                importing = (path, preview)
            }
        } catch {
            model.error = .from(error)
        }
    }

    private func importSummary(_ preview: PlanFilePreview) -> String {
        var parts = [
            t("Die Datei enthält den Plan „{name}“ mit {n} Gleisen.",
                ["name": preview.name, "n": Format.decimal(preview.pieces)])
        ]
        if preview.unknownShapes > 0 {
            parts.append(
                t("{n} Stücke tragen eine Bauform, die es nicht gibt — sie werden zu Geraden.",
                    ["n": Format.decimal(preview.unknownShapes)]))
        }
        parts.append(t("Der bisherige Plan dieser Anlage wird ersetzt; „Rückgängig“ holt ihn zurück."))
        return parts.joined(separator: " ")
    }
}

private struct Spot: ViewModifier {
    let at: CGPoint
    func body(content: Content) -> some View { content.frame(width: 22, height: 22).position(at) }
}

/// The drawing itself.
struct PlanCanvas: View {
    let model: PlanModel
    let showsNumbers: Bool
    let menu: @MainActor () -> [PlanMenuItem]

    @Environment(\.textScale) private var scale
    @State private var isFocused = false

    var body: some View {
        // Read here and not in the drawing: only this way does the view notice
        // that something changed.
        let scene = PlanScene(
            pieces: model.shown, objects: model.plan?.objects ?? [], openEnds: model.plan?.openEnds ?? [],
            selection: model.selection, target: model.target?.id, hovered: model.hovered, drag: model.drag,
            path: model.path, findings: model.findings, gauge: PlanGauge(named: model.system?.gauge ?? model.layout.gauge),
            showsNumbers: showsNumbers)
        let viewport = model.viewport
        Canvas { context, size in
            PlanDrawing(scene: scene, viewport: viewport, size: size, textScale: scale).draw(context)
        }
        .background(Color(nsColor: .textBackgroundColor))
        .accessibilityElement(children: .contain)
        .accessibilityLabel(t("Zeichnung"))
        // Placed where they are drawn: VoiceOver and Voice Control point at them.
        .accessibilityChildren {
            ZStack {
                ForEach((model.plan?.objects ?? []).filter { $0.id != nil }, id: \.id) { object in
                    Button([object.kind.label, object.text].compactMap(\.self).joined(separator: ", ")) {
                        model.selection = PlanSelection(objects: [object.id ?? 0])
                    }
                    .accessibilityAddTraits(model.selection.objects.contains(object.id ?? 0) ? .isSelected : [])
                    .accessibilityAction(named: t("Entfernen")) {
                        model.selection = PlanSelection(objects: [object.id ?? 0])
                        model.deleteSelection()
                    }
                    .modifier(Spot(at: viewport.screen(CGPoint(x: object.x, y: object.y))))
                }
                ForEach(model.shown) { shown in
                    Button(description(shown.piece)) { model.selection = PlanSelection(pieces: [shown.id]) }
                        .accessibilityAddTraits(model.selection.pieces.contains(shown.id) ? .isSelected : [])
                        .accessibilityAction(named: t("Entfernen")) {
                            model.selection = PlanSelection(pieces: [shown.id])
                            model.deleteSelection()
                        }
                        .modifier(Spot(at: viewport.screen(CGPoint(x: shown.middle.x, y: shown.middle.y))))
                }
                ForEach(Array((model.plan?.openEnds ?? []).enumerated()), id: \.element.id) { index, end in
                    Button(t("Offenes Ende {n}", ["n": index + 1])) { model.chosenEnd = end.id }
                        .accessibilityAddTraits(model.target?.id == end.id ? .isSelected : [])
                        .modifier(Spot(at: viewport.screen(CGPoint(x: end.pose.x, y: end.pose.y))))
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .overlay {
            PlanInput(model: model, carried: carried, menu: menu, isFocused: $isFocused).accessibilityHidden(true)
        }
        .overlay {
            if isFocused {
                Rectangle().strokeBorder(Color.accentColor.opacity(0.6), lineWidth: 2).allowsHitTesting(false)
            }
        }
        .onGeometryChange(for: CGSize.self, of: \.size) { size in
            model.viewSize = size
            model.fitOnce()
        }
        .clipped()
        .frame(minWidth: 240, maxWidth: .infinity, minHeight: 0, maxHeight: .infinity)
    }

    private func description(_ piece: PlanPiece) -> String {
        [piece.label, piece.number, piece.name, piece.shape.described].compactMap(\.self).joined(separator: ", ")
    }

    private func carried(_ id: String) -> NewPiece? {
        let isRight = id.hasSuffix("/r")
        let plain = isRight ? String(id.dropLast(2)) : id
        let all = model.library.lazy.flatMap(\.pieces).map(NewPiece.init)
        let found = all.first { $0.id == plain } ?? model.ownTracks.lazy.map(NewPiece.init).first { $0.id == plain }
        return isRight ? found?.toTheRight : found
    }
}

/// The empty plan: how it begins.
private struct PlanStart: View {
    let model: PlanModel
    @Environment(\.textScale) private var scale

    var body: some View {
        VStack(spacing: Space.large) {
            Text(t("Womit soll es losgehen?")).text(.title)
            Text(t("Klicken Sie links ein Gleis an — jedes weitere schließt sich von selbst an. Oder beginnen Sie mit einer fertigen Figur:"))
                .text(.body).foregroundStyle(.secondary).multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true)
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 104 * scale), spacing: Space.medium)], spacing: Space.medium) {
                ForEach(PlanTemplate.allCases) { template in
                    Button { model.addTemplate(template, straights: 2) } label: {
                        VStack(spacing: Space.small) {
                            Image(systemName: template.symbol).font(.system(size: 22 * scale)).frame(height: 28 * scale)
                            Text(template.label).text(.label).multilineTextAlignment(.center)
                                .lineLimit(2, reservesSpace: true).fixedSize(horizontal: false, vertical: true)
                        }
                        .frame(maxWidth: .infinity).padding(Space.medium)
                        .background(.background.opacity(0.7), in: .rect(cornerRadius: 8))
                        .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .padding(Space.huge)
        .frame(maxWidth: 620)
        .background(.regularMaterial, in: .rect(cornerRadius: 12))
        .padding(Space.large)
        // Too small a window: rather scroll than cover the tools.
        .scrollsIfNeeded()
    }
}

extension View {
    fileprivate func scrollsIfNeeded() -> some View {
        ViewThatFits(in: .vertical) {
            self
            ScrollView { self }
        }
    }
}
