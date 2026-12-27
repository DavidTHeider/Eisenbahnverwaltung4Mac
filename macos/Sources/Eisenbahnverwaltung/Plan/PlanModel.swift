import Observation
import SwiftUI

struct PlanSelection: Equatable, Sendable {
    var pieces: Set<Int> = []
    var objects: Set<Int> = []

    var isEmpty: Bool { pieces.isEmpty && objects.isEmpty }
    var count: Int { pieces.count + objects.count }
}

/// A piece with what drawing and hitting it need, worked out once.
struct ShownPiece: Identifiable, Equatable {
    let piece: PlanPiece
    let path: Path
    let points: [[CGPoint]]
    let middle: Pose

    var id: Int { piece.id }

    init(_ piece: PlanPiece) {
        self.piece = piece
        path = Path { path in piece.lines.forEach { $0.add(to: &path) } }
        points = piece.lines.map(\.points)
        middle = piece.lines.first?.pose(at: 0.5) ?? piece.pose
    }

    func distance(to point: CGPoint) -> Double {
        points.map { PlanGeometry.distance(point, $0) }.min() ?? .infinity
    }

    static func == (a: Self, b: Self) -> Bool { a.piece == b.piece }
}

/// The track plan of one layout: what lies there, what is chosen, and
/// everything one can do with it.
///
/// Whatever changes the plan goes through `enqueue`, one after the other: three
/// quick clicks on a straight are three straights in a row, not three attempts
/// at the same end.
@MainActor @Observable
final class PlanModel {
    let kernel: Kernel
    let layout: Layout

    private(set) var plan: TrackPlan?
    private(set) var shown: [ShownPiece] = []
    private(set) var library: [TrackSystem] = []
    private(set) var ownTracks: [CollectionTrack] = []
    private(set) var parts: [PlanPart] = []
    private(set) var findings: [PlanFinding] = []
    private(set) var path: PlanPath?
    private(set) var isBusy = false
    var error: UserError?

    /// The system on offer, or `PlanModel.ownTracksId`.
    var systemId = "" {
        didSet { if !systemId.isEmpty { Preferences.store.set(systemId, forKey: "planSystem") } }
    }
    static let ownTracksId = "eigene"

    var selection = PlanSelection()
    /// The open end the user chose to go on from.
    var chosenEnd: EndRef?

    var viewport = Viewport()
    var viewSize = CGSize.zero
    @ObservationIgnored private var hasFitted = false

    var drag: PlanDrag?
    var hovered: Int?
    @ObservationIgnored var press: PlanPress?

    /// Where messages go: into the status bar, and to VoiceOver.
    @ObservationIgnored var say: (String) -> Void = { _ in }
    @ObservationIgnored private var queue: Task<Void, Never>?
    @ObservationIgnored private var waiting = 0

    init(kernel: Kernel, layout: Layout) {
        // What still waits must not land in the plan of another collection.
        self.kernel = kernel.boundToCollection()
        self.layout = layout
    }

    // MARK: Loading

    func start() async {
        do {
            if library.isEmpty {
                library = try await kernel.trackLibrary()
                systemId = usualSystem
            }
            ownTracks = try await kernel.planCollectionTracks(layout.id)
        } catch {
            show(error)
        }
        await reload()
        await refreshAdvice()
    }

    func reload() async {
        do {
            let plan = try await kernel.plan(layout.id)
            self.plan = plan
            let old = Dictionary(shown.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
            shown = plan.pieces.map { piece in
                if let known = old[piece.id], known.piece == piece { known } else { ShownPiece(piece) }
            }
            selection.pieces.formIntersection(plan.pieces.map(\.id))
            selection.objects.formIntersection(plan.objects.compactMap(\.id))
            if let chosenEnd, !plan.openEnds.contains(where: { $0.id == chosenEnd }) { self.chosenEnd = nil }
            fitOnce()
        } catch {
            show(error)
        }
    }

    /// Check and parts list. Apart from the drawing, which must not wait.
    func refreshAdvice() async {
        do {
            async let findings = kernel.planFindings(layout.id)
            async let parts = kernel.planParts(layout.id)
            (self.findings, self.parts) = try await (findings, parts)
        } catch {
            show(error)
        }
    }

    func refreshPath() async {
        let ids = selection.pieces.sorted()
        let found = ids.isEmpty ? nil : try? await kernel.planPath(layout.id, ids)
        // Something else may be marked by now, and its own answer is there.
        if ids == selection.pieces.sorted() { path = found }
    }

    /// The system named with the layout, then one of its gauge, then the one
    /// used last.
    private var usualSystem: String {
        let named = (layout.trackSystem ?? "").folded
        let gauge = (layout.gauge ?? "").folded
        let last = Preferences.store.string(forKey: "planSystem") ?? ""
        let byName = library.first { !named.isEmpty && ($0.name.folded.contains(named) || named.contains($0.name.folded)) }
        if let byName { return byName.id }
        let fitting = library.filter { gauge.isEmpty || $0.gauge.folded == gauge }
        return fitting.first { $0.id == last }?.id ?? fitting.first?.id ?? library.first?.id ?? ""
    }

    var system: TrackSystem? { library.first { $0.id == systemId } }

    // MARK: Changing

    /// One change after the other; the drawing follows each of them.
    func enqueue(_ work: @escaping @MainActor () async throws -> Void) {
        let before = queue
        waiting += 1
        isBusy = true
        error = nil
        queue = Task {
            await before?.value
            do {
                try await work()
            } catch {
                show(error)
            }
            await reload()
            waiting -= 1
            guard waiting == 0 else { return }
            isBusy = false
            await refreshPath()
            await refreshAdvice()
        }
    }

    /// The collection was replaced: this plan is about to leave the screen, and
    /// that is no error.
    private func show(_ error: any Error) {
        if !(error is CancellationError) { self.error = .from(error) }
    }

    /// Waits until everything asked for is done.
    func settle() async { await queue?.value }

    /// Where the next piece goes.
    var target: TrackEnd? {
        guard let ends = plan?.openEnds else { return nil }
        return ends.first { $0.id == chosenEnd } ?? ends.last { $0.number == 1 } ?? ends.last
    }

    /// Lays a piece at the marked end and moves the mark on.
    func attach(_ piece: NewPiece) {
        enqueue { [self] in
            try await lay([piece.json], at: target?.id)
            say(t("{stueck} angesetzt", ["stueck": piece.name]))
        }
    }

    /// Lays a piece apart from everything else: the start of another line.
    func attachFreely(_ piece: NewPiece) {
        enqueue { [self] in try await lay([piece.json], at: nil) }
    }

    private func lay(_ pieces: [JSONValue], at end: EndRef?, pose: Pose? = nil, ownEnd: Int = 0) async throws {
        let ids = try await kernel.planPlace(layout.id, pieces, at: end, pose: pose, ownEnd: ownEnd)
        await reload()
        selection = PlanSelection()
        goOn(from: ids)
        reveal(ids)
    }

    /// The far end of what was just laid is where it goes on.
    private func goOn(from ids: [Int]) {
        guard let last = ids.last, let ends = plan?.openEnds.filter({ $0.segment == last }) else { return }
        chosenEnd = (ends.first { $0.number == 1 } ?? ends.first)?.id
    }

    func place(_ piece: NewPiece, by movement: Movement, snap: PlanSnap?) {
        enqueue { [self] in
            if let snap {
                try await lay([piece.json], at: snap.target, ownEnd: snap.own.number)
                say(t("{stueck} angesetzt", ["stueck": piece.name]))
            } else {
                try await lay([piece.json], at: nil, pose: movement.apply(Pose(x: 0, y: 0)))
                say("")
            }
        }
    }

    func shift(_ chosen: PlanSelection, by movement: Movement, snap: PlanSnap?) {
        enqueue { [self] in
            try await kernel.planShift(
                layout.id, ids: chosen.pieces.sorted(), objects: chosen.objects.sorted(), movement,
                snap: snap.map { ($0.own, $0.target) })
        }
    }

    func deleteSelection() {
        let chosen = selection
        guard !chosen.isEmpty else { return }
        enqueue { [self] in
            try await kernel.planDelete(layout.id, ids: chosen.pieces.sorted(), objects: chosen.objects.sorted())
            say(t("{n} entfernt — ⌘Z holt es zurück", ["n": Format.plural(chosen.count, t("Stück"), t("Stücke"))]))
        }
    }

    func duplicateSelection() {
        let chosen = selection
        guard !chosen.isEmpty else { return }
        enqueue { [self] in
            let copy = try await kernel.planDuplicate(
                layout.id, ids: chosen.pieces.sorted(), objects: chosen.objects.sorted())
            await reload()
            selection = PlanSelection(pieces: Set(copy.ids), objects: Set(copy.objectIds))
            reveal(copy.ids)
        }
    }

    func mirrorSelection() {
        let ids = selection.pieces.sorted()
        guard !ids.isEmpty else { return }
        enqueue { [self] in try await kernel.planMirror(layout.id, ids: ids) }
    }

    /// A piece that is joined goes on to its next end; what lies loose turns by
    /// 15 degrees.
    func rotateSelection(clockwise: Bool = false) {
        let chosen = selection
        guard !chosen.isEmpty else { return }
        enqueue { [self] in
            if chosen.objects.isEmpty, chosen.pieces.count == 1, let id = chosen.pieces.first, isJoined(chosen.pieces) {
                try await kernel.planTurn(layout.id, id)
            } else if let box = bounds(of: chosen) {
                try await kernel.planShift(
                    layout.id, ids: chosen.pieces.sorted(), objects: chosen.objects.sorted(),
                    .rotation(clockwise ? -15 : 15, around: CGPoint(x: box.midX, y: box.midY)), snap: nil)
            }
        }
    }

    /// Arrow keys: a centimetre, or a millimetre.
    func nudgeSelection(_ x: Double, _ y: Double) {
        guard !selection.isEmpty else { return }
        shift(selection, by: .shift(x, y), snap: nil)
    }

    func exchange(_ id: Int, for piece: NewPiece) {
        enqueue { [self] in
            let moved = try await kernel.planExchange(layout.id, id, for: piece)
            if moved > 0 {
                say(t("Ausgetauscht; {n} rückten nach", ["n": Format.plural(moved, t("Stück"), t("Stücke"))]))
            }
        }
    }

    func setLabel(_ id: Int, _ label: String) {
        func isNew() -> Bool {
            guard let piece = shown.first(where: { $0.id == id })?.piece else { return false }
            return (piece.label ?? "") != label.trimmed
        }
        guard isNew() else { return }
        // Asked again when it is its turn: the piece may be gone, or have it.
        enqueue { [self] in if isNew() { try await kernel.planSetLabel(layout.id, id, label.nonBlank) } }
    }

    func setHeights(from: Double, to: Double) {
        let ids = selection.pieces.sorted()
        enqueue { [self] in try await kernel.planSetHeights(layout.id, ids: ids, from: from, to: to) }
    }

    func add(_ kind: PlanObject.Kind) {
        let centre = viewport.plan(CGPoint(x: viewSize.width / 2, y: viewSize.height / 2))
        var object = PlanObject.new(kind, at: CGPoint(x: Self.whole(centre.x), y: Self.whole(centre.y)))
        // A plate belongs under what is already there.
        if kind == .plate, let box = bounds(of: PlanSelection(pieces: Set(shown.map(\.id)))) {
            object.x = box.midX.rounded()
            object.y = box.midY.rounded()
            object.width = max(object.width, ((box.width + 100) / 100).rounded(.up) * 100)
            object.depth = max(object.depth, ((box.height + 100) / 100).rounded(.up) * 100)
        }
        if kind == .text { object.text = t("Beschriftung") }
        save(object, choosing: true)
    }

    func object(_ id: Int) -> PlanObject? { plan?.objects.first { $0.id == id } }

    func save(_ object: PlanObject, choosing: Bool = false) {
        enqueue { [self] in
            // Nothing to do, and no step to undo.
            if let id = object.id, self.object(id) == nil || self.object(id) == object { return }
            let saved = try await kernel.planSave(layout.id, object)
            guard choosing, let id = saved.id else { return }
            await reload()
            selection = PlanSelection(objects: [id])
            if kindNeedsRoom(object) { fit() }
        }
    }

    private func kindNeedsRoom(_ object: PlanObject) -> Bool {
        !object.corners.allSatisfy { CGRect(origin: .zero, size: viewSize).contains(viewport.screen($0)) }
    }

    func addTemplate(_ template: PlanTemplate, straights: Int) {
        guard let system = system ?? library.first else { return }
        enqueue { [self] in
            _ = try await kernel.planAdd(layout.id, template, system: system.id, straights: straights)
            await reload()
            fit()
        }
    }

    func fill(_ filling: GapFilling, from: EndRef, to: EndRef) {
        enqueue { [self] in
            _ = try await kernel.planPlace(layout.id, filling.pieces.map(\.json), at: from)
        }
    }

    func fillWithFlex(from: EndRef, to: EndRef) {
        enqueue { [self] in try await kernel.planCloseWithFlex(layout.id, from: from, to: to) }
    }

    func setStock(_ part: PlanPart, quantity: Int) {
        guard quantity != part.owned else { return }
        enqueue { [self] in try await kernel.planSetStock(layout.id, part, quantity: quantity) }
    }

    func clear() {
        enqueue { [self] in try await kernel.planClear(layout.id) }
    }

    func importPlan(from path: String) {
        enqueue { [self] in
            try await kernel.planImport(layout.id, from: path)
            await reload()
            fit()
        }
    }

    func undo() {
        guard plan?.history.back ?? 0 > 0 || isBusy else { return }
        enqueue { [self] in
            let report = try await kernel.planUndo(layout.id)
            say(t("Zurückgenommen: {schritt}", ["schritt": PlanStep.label(report.step)]))
        }
    }

    func redo() {
        guard plan?.history.forward ?? 0 > 0 || isBusy else { return }
        enqueue { [self] in
            let report = try await kernel.planRedo(layout.id)
            say(t("Wiederholt: {schritt}", ["schritt": PlanStep.label(report.step)]))
        }
    }

    // MARK: Choosing

    func selectAll() {
        guard let plan else { return }
        selection = PlanSelection(
            pieces: Set(plan.pieces.map(\.id)), objects: Set(plan.objects.filter { $0.kind != .plate }.compactMap(\.id)))
    }

    /// The next piece in the order they were laid.
    func selectNeighbour(_ step: Int) {
        guard !shown.isEmpty else { return }
        let position = shown.firstIndex { selection.pieces.contains($0.id) }
        let next = position.map { ($0 + step + shown.count) % shown.count } ?? (step > 0 ? 0 : shown.count - 1)
        selection = PlanSelection(pieces: [shown[next].id])
        reveal([shown[next].id])
        say(shown[next].piece.title)
    }

    func chooseNextEnd() {
        guard let ends = plan?.openEnds, !ends.isEmpty else { return }
        let position = ends.firstIndex { $0.id == target?.id } ?? -1
        chosenEnd = ends[(position + 1) % ends.count].id
        reveal([ends[(position + 1) % ends.count].segment])
    }

    /// Everything that hangs together with these pieces.
    func connected(to ids: Set<Int>) -> Set<Int> {
        var neighbours: [Int: Set<Int>] = [:]
        for (a, b) in joints() {
            neighbours[a, default: []].insert(b)
            neighbours[b, default: []].insert(a)
        }
        var found = ids
        var open = Array(ids)
        while let id = open.popLast() {
            for next in neighbours[id] ?? [] where found.insert(next).inserted { open.append(next) }
        }
        return found
    }

    func isJoined(_ ids: Set<Int>) -> Bool { joints().contains { ids.contains($0.0) != ids.contains($0.1) } }

    private func joints() -> [(Int, Int)] {
        // By place first: comparing every end with every other would be felt
        // on a large plan.
        struct Cell: Hashable { let x, y: Int }
        var cells: [Cell: [TrackEnd]] = [:]
        var pairs: [(Int, Int)] = []
        for end in shown.flatMap(\.piece.ends) {
            let (x, y) = (PlanGeometry.cell(end.pose.x), PlanGeometry.cell(end.pose.y))
            for dx in -1...1 {
                for dy in -1...1 {
                    for other in cells[Cell(x: x + dx, y: y + dy)] ?? [] where end.meets(other) {
                        pairs.append((end.segment, other.segment))
                    }
                }
            }
            cells[Cell(x: x, y: y), default: []].append(end)
        }
        return pairs
    }

    // MARK: The part on screen

    func bounds(of chosen: PlanSelection) -> CGRect? {
        let pieces = shown.lazy.filter { chosen.pieces.contains($0.id) }.flatMap { $0.points.joined() }
        let objects = (plan?.objects ?? []).lazy
            .filter { $0.id.map(chosen.objects.contains) ?? false }.flatMap(\.corners)
        return PlanGeometry.bounds(Array(pieces) + Array(objects))
    }

    private var everything: CGRect? {
        bounds(
            of: PlanSelection(
                pieces: Set(shown.map(\.id)), objects: Set((plan?.objects ?? []).compactMap(\.id))))
    }

    func fit() {
        guard let box = everything, viewSize.width > 0 else { return }
        viewport = .fitting(box, in: viewSize)
    }

    func fitOnce() {
        guard !hasFitted, viewSize.width > 0, plan != nil else { return }
        hasFitted = true
        if everything != nil {
            fit()
        } else {
            viewport = Viewport(scale: 0.4, origin: CGPoint(x: viewSize.width / 3, y: viewSize.height / 2))
        }
    }

    func zoom(by factor: Double) {
        viewport.zoom(by: factor, around: CGPoint(x: viewSize.width / 2, y: viewSize.height / 2))
    }

    /// Brings pieces into sight, with as little movement as possible.
    func reveal(_ ids: [Int]) {
        guard viewSize.width > 0, let box = bounds(of: PlanSelection(pieces: Set(ids))) else { return }
        let a = viewport.screen(CGPoint(x: box.minX, y: box.maxY))
        let b = viewport.screen(CGPoint(x: box.maxX, y: box.minY))
        let room = CGRect(origin: .zero, size: viewSize).insetBy(dx: 40, dy: 40)
        guard a.x < room.minX || a.y < room.minY || b.x > room.maxX || b.y > room.maxY else { return }
        viewport.pan(room.midX - (a.x + b.x) / 2, room.midY - (a.y + b.y) / 2)
    }

    func show(_ finding: PlanFinding) {
        selection = PlanSelection(pieces: Set(finding.segments))
        if finding.kind == .openEnd, let segment = finding.segments.first {
            let place = Pose(x: finding.x, y: finding.y)
            chosenEnd = plan?.openEnds.first { $0.segment == segment && $0.pose.distance(to: place) < 1 }?.id
        }
        let spot = viewport.screen(CGPoint(x: finding.x, y: finding.y))
        viewport.pan(viewSize.width / 2 - spot.x, viewSize.height / 2 - spot.y)
    }

    /// Objects keep to whole centimetres.
    static func whole(_ value: Double) -> Double { (value / 10).rounded() * 10 }
}

extension NewPiece {
    /// A piece with dimensions the user entered.
    static func own(_ shape: TrackShape) -> NewPiece {
        NewPiece(id: "own", number: "", short: "", name: shape.kind.rawValue, shape: shape)
    }
}

/// The steps of the memory, for people.
@MainActor
enum PlanStep {
    static func label(_ step: String?) -> String {
        switch step {
        case "Ansetzen": t("Gleis ansetzen")
        case "Entfernen": t("Entfernen")
        case "Leeren": t("Plan leeren")
        case "Einlesen": t("Plan einlesen")
        case "Verschieben": t("Verschieben")
        case "Umbauen": t("Austauschen")
        case "Beschriften": t("Beschriften")
        case "Drehen": t("Drehen")
        case "Verdoppeln": t("Verdoppeln")
        case "Spiegeln": t("Spiegeln")
        case "Hoehe": t("Höhe ändern")
        case "Objekt": t("Objekt ändern")
        default: ""
        }
    }
}
