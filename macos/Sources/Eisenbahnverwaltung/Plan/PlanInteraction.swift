import SwiftUI

/// An own end that is about to meet an open one.
struct PlanSnap: Equatable {
    let own: EndRef
    let target: EndRef
    let movement: Movement
}

/// What the mouse is doing at the moment.
enum PlanDrag: Equatable {
    case frame(from: CGPoint, to: CGPoint, before: PlanSelection)
    case move(PlanSelection, Movement, PlanSnap?)
    case carry(NewPiece, Movement, PlanSnap?)
    case resize(PlanObject)
}

/// What the button went down on.
struct PlanPress {
    enum Subject: Equatable {
        case nothing
        case piece(Int)
        case object(Int)
        case handle(PlanObject, corner: Int)
    }

    let subject: Subject
    let screen: CGPoint
    let extending: Bool
    /// It was not chosen before: then a drag takes along what it is joined to.
    let isFresh: Bool
    let before: PlanSelection
}

/// What mouse and trackpad mean. Everything comes in screen coordinates and
/// without a view, so that the tests can use the planner like a hand does.
extension PlanModel {
    var snap: PlanSnap? {
        switch drag {
        case .move(_, _, let snap), .carry(_, _, let snap): snap
        default: nil
        }
    }

    // MARK: Hitting

    func openEnd(at spot: CGPoint) -> TrackEnd? {
        plan?.openEnds
            .map { ($0, distance(viewport.screen($0.pose.point), spot)) }
            .filter { $0.1 < 11 }.min { $0.1 < $1.1 }?.0
    }

    func piece(at spot: CGPoint) -> Int? {
        let point = viewport.plan(spot)
        // The width of the track, but never narrower than a hand is steady.
        let reach = max(16, 7 / viewport.scale)
        // The one on top first: it was drawn last.
        return shown.sorted { $0.piece.height.start > $1.piece.height.start }
            .map { ($0.id, $0.distance(to: point)) }.filter { $0.1 <= reach }.min { $0.1 < $1.1 }?.0
    }

    func object(at spot: CGPoint) -> Int? {
        let point = viewport.plan(spot)
        let border = 7 / viewport.scale
        return (plan?.objects ?? []).reversed().first { object in
            guard object.contains(point, tolerance: border) else { return false }
            guard object.kind == .plate else { return true }
            // Only its edge: whoever starts inside wants to draw a frame.
            let corners = object.corners
            return PlanGeometry.distance(point, corners + corners.prefix(1)) <= border
        }?.id
    }

    /// The object whose corners can be pulled.
    var resizable: PlanObject? {
        guard selection.pieces.isEmpty, selection.objects.count == 1 else { return nil }
        return plan?.objects.first { $0.id == selection.objects.first }
    }

    private func distance(_ a: CGPoint, _ b: CGPoint) -> Double { hypot(a.x - b.x, a.y - b.y) }

    func hover(_ spot: CGPoint?) {
        let found = spot.flatMap(piece)
        if found != hovered { hovered = found }
    }

    func scroll(_ x: Double, _ y: Double) { viewport.pan(x, y) }

    // MARK: Pressing, moving, letting go

    func press(_ spot: CGPoint, extending: Bool = false, clicks: Int = 1) {
        let before = selection
        func pressed(_ subject: PlanPress.Subject, isFresh: Bool = false) -> PlanPress {
            PlanPress(subject: subject, screen: spot, extending: extending, isFresh: isFresh, before: before)
        }

        if let object = resizable,
            let corner = object.corners.firstIndex(where: { distance(viewport.screen($0), spot) < 9 })
        {
            press = pressed(.handle(object, corner: corner))
            return
        }
        if !extending, let end = openEnd(at: spot) {
            chosenEnd = end.id
            press = pressed(.piece(end.segment), isFresh: !before.pieces.contains(end.segment))
            if before.pieces.contains(end.segment) == false { selection = PlanSelection() }
            return
        }
        if let id = piece(at: spot) {
            if extending {
                selection.pieces.formSymmetricDifference([id])
            } else if clicks > 1 {
                selection = PlanSelection(pieces: connected(to: [id]))
            } else if !selection.pieces.contains(id) {
                selection = PlanSelection(pieces: [id])
            }
            press = pressed(.piece(id), isFresh: !before.pieces.contains(id))
            return
        }
        if let id = object(at: spot) {
            if extending {
                selection.objects.formSymmetricDifference([id])
            } else if !selection.objects.contains(id) {
                selection = PlanSelection(objects: [id])
            }
            press = pressed(.object(id))
            return
        }
        press = pressed(.nothing)
    }

    /// `freely`: nothing snaps, for as long as ⌘ is held.
    func move(_ spot: CGPoint, freely: Bool = false) {
        guard let press else { return }
        // A click with a trembling hand is still a click.
        guard drag != nil || distance(press.screen, spot) > 3 else { return }
        let from = viewport.plan(press.screen)
        let to = viewport.plan(spot)

        switch press.subject {
        case .nothing:
            let before = press.extending ? press.before : PlanSelection()
            drag = .frame(from: from, to: to, before: before)
            let frame = CGRect(
                x: min(from.x, to.x), y: min(from.y, to.y), width: abs(from.x - to.x), height: abs(from.y - to.y))
            selection.pieces = before.pieces.union(
                shown.filter { frame.contains($0.middle.point) }.map(\.id))
            selection.objects = before.objects.union(
                (plan?.objects ?? []).filter { $0.corners.allSatisfy(frame.contains) }.compactMap(\.id))
        case .piece(let id):
            if drag == nil, press.isFresh, !press.extending {
                selection = PlanSelection(pieces: connected(to: [id]))
            }
            let free = Movement.shift(to.x - from.x, to.y - from.y)
            let snap = freely ? nil : snap(moving: selection, by: free)
            drag = .move(selection, snap?.movement ?? free, snap)
        case .object:
            let movement = Movement.shift(Self.whole(to.x - from.x), Self.whole(to.y - from.y))
            drag = .move(selection, freely ? .shift(to.x - from.x, to.y - from.y) : movement, nil)
        case .handle(let object, let corner):
            drag = .resize(resized(object, corner: corner, to: to, freely: freely))
        }
    }

    func release() {
        defer {
            press = nil
            drag = nil
        }
        guard let press else { return }
        switch drag {
        case nil:
            guard !press.extending else { return }
            switch press.subject {
            case .nothing: selection = PlanSelection()
            // One of several was clicked: now it is about this one.
            case .piece(let id) where press.before.pieces.contains(id): selection = PlanSelection(pieces: [id])
            case .object(let id) where press.before.objects.contains(id): selection = PlanSelection(objects: [id])
            default: break
            }
        case .move(let chosen, let movement, let snap):
            if snap != nil || !movement.isNothing { shift(chosen, by: movement, snap: snap) }
        case .resize(let object): save(object)
        case .frame, .carry: break
        }
    }

    func cancelDrag() -> Bool {
        guard drag != nil else { return false }
        if case .frame(_, _, let before) = drag { selection = before }
        drag = nil
        press = nil
        return true
    }

    /// The opposite corner stays where it is.
    private func resized(_ object: PlanObject, corner: Int, to point: CGPoint, freely: Bool) -> PlanObject {
        let fixed = object.corners[(corner + 2) % 4]
        let turn = CGAffineTransform(rotationAngle: object.degrees * .pi / 180)
        let across = CGPoint(x: point.x - fixed.x, y: point.y - fixed.y).applying(turn.inverted())
        let side = CGPoint(x: corner == 1 || corner == 2 ? 1 : -1, y: corner >= 2 ? 1 : -1)
        func size(_ value: Double) -> Double { max(freely ? value : Self.whole(value), 10) }
        let (width, depth) = (size(across.x * side.x), size(across.y * side.y))
        let half = CGPoint(x: width / 2 * side.x, y: depth / 2 * side.y).applying(turn)
        var copy = object
        copy.width = width
        copy.depth = depth
        copy.x = fixed.x + half.x
        copy.y = fixed.y + half.y
        return copy
    }

    // MARK: From the palette

    func carry(_ piece: NewPiece, to spot: CGPoint, freely: Bool = false) {
        let point = viewport.plan(spot)
        let free = Movement.shift(point.x - piece.centre.x, point.y - piece.centre.y)
        let own = piece.ends.map { TrackEnd(segment: 0, number: $0.number, pose: free.apply($0.pose), height: 0) }
        let snap = freely ? nil : snap(own, onto: plan?.openEnds ?? [])
        // The snap is worked out from the piece at the origin.
        let movement = snap.flatMap { snap in
            piece.ends.first { $0.number == snap.own.number }.map { Movement(from: $0.pose, to: snap.movement.to) }
        }
        drag = .carry(piece, movement ?? free, snap)
    }

    func drop() {
        if case .carry(let piece, let movement, let snap) = drag { place(piece, by: movement, snap: snap) }
        drag = nil
    }

    // MARK: Snapping

    private func snap(moving chosen: PlanSelection, by movement: Movement) -> PlanSnap? {
        let moving = shown.filter { chosen.pieces.contains($0.id) }.flatMap(\.piece.ends)
        let staying = shown.filter { !chosen.pieces.contains($0.id) }.flatMap(\.piece.ends)
        let own = free(moving).map {
            TrackEnd(segment: $0.segment, number: $0.number, pose: movement.apply($0.pose), height: $0.height)
        }
        guard let found = snap(own, onto: free(staying)),
            let original = moving.first(where: { $0.id == found.own })
        else { return nil }
        return PlanSnap(
            own: found.own, target: found.target, movement: Movement(from: original.pose, to: found.movement.to))
    }

    /// Ends nothing of the same group is joined to. A buffer stop has none.
    private func free(_ ends: [TrackEnd]) -> [TrackEnd] {
        ends.filter { end in !ends.contains { $0.meets(end) } }
    }

    private func snap(_ own: [TrackEnd], onto targets: [TrackEnd]) -> PlanSnap? {
        let reach = min(max(18 / viewport.scale, 12), 120)
        var best: (Double, PlanSnap)?
        for end in own {
            for target in targets {
                let distance = end.pose.distance(to: target.pose)
                guard distance <= reach else { continue }
                // Of two equally near ends the one that needs less turning.
                let turn = abs((end.pose.degrees - target.pose.degrees - 180).remainder(dividingBy: 360))
                let cost = distance + turn / 180 * reach
                if cost < best?.0 ?? .infinity {
                    let movement = Movement(from: end.pose, to: target.pose.reversed)
                    best = (cost, PlanSnap(own: end.id, target: target.id, movement: movement))
                }
            }
        }
        return best?.1
    }
}
