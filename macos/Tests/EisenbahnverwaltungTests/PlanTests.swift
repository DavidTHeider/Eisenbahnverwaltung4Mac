import CoreGraphics
import Foundation
import Testing

@testable import Eisenbahnverwaltung

/// The planner against the real core.
@MainActor @Suite(.serialized) struct PlanTests {
    private static let straight = "maerklin-c/24188"
    private static let curve = "maerklin-c/24130"
    private static let turnout = "maerklin-c/24611"

    private func model() async throws -> PlanModel {
        let kernel = try RealKernel.shared.get()
        _ = try await kernel.workspace()
        let collection = try await kernel.createCollection(name: "Plan \(UUID().uuidString.prefix(8))", description: nil)
        let layout = try await kernel.createLayout(
            in: collection.id, LayoutFields(name: "Kellerbahn", gauge: "H0", trackSystem: "C-Gleis"))
        let model = PlanModel(kernel: kernel, layout: layout)
        await model.start()
        model.viewSize = CGSize(width: 1000, height: 700)
        model.fitOnce()
        return model
    }

    private func piece(_ article: String, in model: PlanModel) throws -> NewPiece {
        let found = try #require(model.library.flatMap(\.pieces).first { $0.article == article })
        return NewPiece(found)
    }

    private func close(_ a: Pose, _ b: Pose, within: Double = 0.01) -> Bool {
        a.distance(to: b) < within && abs((a.degrees - b.degrees).remainder(dividingBy: 360)) < within
    }

    @Test func theSystemFollowsTheLayout() async throws {
        let model = try await model()
        #expect(model.library.count == 5)
        #expect(model.system?.id == "maerklin-c")
        #expect(model.plan?.isEmpty == true)
    }

    @Test func clickingPiecesOneAfterTheOtherBuildsALine() async throws {
        let model = try await model()
        let straight = try piece(Self.straight, in: model)
        // As fast as a finger: nobody waits for the core in between.
        model.attach(straight)
        model.attach(try piece(Self.curve, in: model).toTheRight)
        model.attach(straight)
        await model.settle()
        #expect(model.error == nil)
        #expect(model.plan?.pieces.count == 3)
        #expect(model.plan?.openEnds.count == 2)
        #expect(model.target?.segment == model.plan?.pieces.last?.id)
        #expect(model.target?.number == 1)
        #expect(model.plan?.pieces[1].shape.angle == -30)
    }

    /// What the drawing shows while dragging has to be what the core lays.
    @Test func thePreviewLiesWhereThePieceWillLie() async throws {
        let model = try await model()
        for article in [Self.curve, Self.turnout, "piko-a/55225", "maerklin-c/24640", "maerklin-c/24671"] {
            for candidate in [try piece(article, in: model), try piece(article, in: model).toTheRight] {
                if candidate.isRight, candidate.shape.kind != .curve { continue }
                let pose = Pose(x: 120, y: 80, degrees: 40)
                let ids = try await model.kernel.planPlace(model.layout.id, [candidate.json], pose: pose)
                await model.reload()
                let laid = try #require(model.plan?.pieces.first { $0.id == ids[0] })
                let movement = Movement(from: Pose(x: 0, y: 0), to: pose)
                #expect(laid.ends.count == candidate.ends.count)
                for (end, expected) in zip(laid.ends, candidate.ends) {
                    #expect(close(end.pose, movement.apply(expected.pose)), "\(article) \(end.number)")
                }
                #expect(close(laid.lines[0].pose(at: 1), laid.ends[1].pose), "\(article)")
            }
        }
    }

    @Test func aDraggedPieceSnapsToTheNearestOpenEnd() async throws {
        let model = try await model()
        model.attach(try piece(Self.straight, in: model))
        await model.settle()
        let end = try #require(model.plan?.openEnds.first { $0.number == 1 })
        let curve = try piece(Self.curve, in: model)
        model.viewport = Viewport(scale: 1, origin: CGPoint(x: 300, y: 300))
        // The start of the curve near the end of the straight.
        let start = model.viewport.screen(CGPoint(x: end.pose.x + 8, y: end.pose.y - 6))
        let centre = curve.centre
        model.carry(curve, to: CGPoint(x: start.x + centre.x, y: start.y - centre.y))
        #expect(model.snap?.target == end.id)
        model.drop()
        await model.settle()
        #expect(model.plan?.openEnds.count == 2)
        #expect(model.drag == nil)
    }

    @Test func draggingTakesWhatIsJoinedAlongAndTheSelectionAlone() async throws {
        let model = try await model()
        let straight = try piece(Self.straight, in: model)
        for _ in 0..<3 { model.attach(straight) }
        await model.settle()
        let ids = model.plan?.pieces.map(\.id) ?? []
        model.viewport = Viewport(scale: 1, origin: CGPoint(x: 300, y: 300))
        let middle = try #require(model.shown.first { $0.id == ids[1] }?.middle)
        let start = model.viewport.screen(middle.point)

        // Straight away: the whole line.
        model.press(start)
        model.move(CGPoint(x: start.x, y: start.y + 200))
        model.release()
        await model.settle()
        #expect(model.selection.pieces == Set(ids))
        #expect(model.plan?.openEnds.count == 2)
        #expect(abs((model.plan?.pieces[1].pose.y ?? 0) - middle.y + 200) < 0.01)

        // Chosen first: only this piece, and it comes loose.
        let now = CGPoint(x: start.x, y: start.y + 200)
        model.press(now)
        model.release()
        #expect(model.selection.pieces == [ids[1]])
        model.press(now)
        model.move(CGPoint(x: now.x, y: now.y - 150))
        model.release()
        await model.settle()
        #expect(model.plan?.openEnds.count == 6)

        // Back between the others: it snaps.
        model.press(CGPoint(x: now.x, y: now.y - 150))
        model.move(CGPoint(x: now.x + 5, y: now.y + 4))
        #expect(model.snap != nil)
        model.release()
        await model.settle()
        #expect(model.plan?.openEnds.count == 2)
        #expect(model.error == nil)
    }

    @Test func clicksChooseAndTheFrameCatches() async throws {
        let model = try await model()
        let straight = try piece(Self.straight, in: model)
        for _ in 0..<3 { model.attach(straight) }
        await model.settle()
        let ids = model.plan?.pieces.map(\.id) ?? []
        model.viewport = Viewport(scale: 1, origin: CGPoint(x: 100, y: 300))
        let spots = model.shown.map { model.viewport.screen($0.middle.point) }
        model.press(spots[0])
        model.release()
        model.press(spots[2], extending: true)
        model.release()
        #expect(model.selection.pieces == [ids[0], ids[2]])
        model.press(spots[1], clicks: 2)
        model.release()
        #expect(model.selection.pieces == Set(ids))
        let empty = CGPoint(x: spots[0].x - 60, y: spots[0].y + 90)
        model.press(empty)
        model.release()
        #expect(model.selection.isEmpty)
        model.press(empty)
        model.move(CGPoint(x: spots[1].x + 10, y: spots[1].y - 90))
        model.release()
        #expect(model.selection.pieces == [ids[0], ids[1]])

        model.deleteSelection()
        await model.settle()
        #expect(model.plan?.pieces.map(\.id) == [ids[2]])
        #expect(model.selection.isEmpty)
        model.undo()
        await model.settle()
        #expect(model.plan?.pieces.count == 3)
        #expect(model.plan?.history.nextForward == "Entfernen")
        model.redo()
        await model.settle()
        #expect(model.plan?.pieces.count == 1)
    }

    @Test func aTurnoutTurnsAndLooseThingsRotate() async throws {
        let model = try await model()
        model.attach(try piece(Self.straight, in: model))
        model.attach(try piece(Self.turnout, in: model))
        await model.settle()
        let turnout = try #require(model.plan?.pieces.last)
        model.selection = PlanSelection(pieces: [turnout.id])
        model.rotateSelection()
        await model.settle()
        let turned = try #require(model.plan?.pieces.last)
        #expect(!close(turned.pose, turnout.pose, within: 1))
        #expect(model.plan?.openEnds.count == 3)

        model.selectAll()
        model.rotateSelection()
        await model.settle()
        let rotated = try #require(model.plan?.pieces.last)
        #expect(abs((rotated.pose.degrees - turned.pose.degrees).remainder(dividingBy: 360) - 15) < 0.01)
        #expect(model.plan?.openEnds.count == 3)
        #expect(model.error == nil)
    }

    @Test func objectsAreAddedMovedAndResized() async throws {
        let model = try await model()
        model.viewport = Viewport(scale: 0.2, origin: CGPoint(x: 500, y: 350))
        model.add(.building)
        await model.settle()
        let house = try #require(model.plan?.objects.first)
        #expect(model.selection.objects == [try #require(house.id)])
        let centre = model.viewport.screen(CGPoint(x: house.x, y: house.y))
        model.press(centre)
        model.move(CGPoint(x: centre.x + 22, y: centre.y))
        model.release()
        await model.settle()
        // Objects keep to whole centimetres.
        #expect(abs((model.plan?.objects.first?.x ?? 0) - house.x - 110) < 0.01)

        let moved = try #require(model.plan?.objects.first)
        let corner = model.viewport.screen(moved.corners[2])
        model.press(corner)
        model.move(CGPoint(x: corner.x + 20, y: corner.y))
        model.release()
        await model.settle()
        let resized = try #require(model.plan?.objects.first)
        #expect(abs(resized.width - moved.width - 100) < 0.01)
        #expect(abs(resized.corners[0].x - moved.corners[0].x) < 0.01)
        #expect(model.error == nil)
    }

    /// Every other answer is read at least once.
    @Test func checkPartsGapsAndHeightsAreUnderstood() async throws {
        let model = try await model()
        model.addTemplate(.passingLoop, straights: 2)
        await model.settle()
        #expect(model.plan?.isClosed == true)
        #expect(model.plan?.openEnds.isEmpty == true)
        let first = try #require(model.plan?.pieces.first { $0.shape.kind == .straight })
        model.selection = PlanSelection(pieces: [first.id])
        model.deleteSelection()
        await model.settle()
        await model.refreshAdvice()
        #expect(model.findings.map(\.kind) == [.openEnd, .openEnd])
        let ends = try #require(model.plan?.openEnds)
        let fillings = try await model.kernel.planFillings(
            model.layout.id, system: "maerklin-c", from: ends[0].id, to: ends[1].id)
        #expect(fillings.first?.pieces.count == 1)
        model.fill(try #require(fillings.first), from: ends[0].id, to: ends[1].id)
        await model.settle()
        #expect(model.plan?.isClosed == true)

        let part = try #require(model.parts.first)
        model.setStock(part, quantity: 100)
        await model.settle()
        await model.refreshAdvice()
        #expect(model.parts.first { $0.id == part.id }?.missing == 0)
        let preview = try await model.kernel.planAdoptionPreview(model.layout.id)
        #expect(preview.lines.count == model.parts.count)
        let missing = model.parts.reduce(0) { $0 + $1.missing }
        #expect(preview.lines.reduce(0) { $0 + $1.missing } == missing)
        try await model.kernel.planAdopt(model.layout.id, installed: false)
        await model.refreshAdvice()
        #expect(model.parts.reduce(0) { $0 + $1.missing } == missing)
        let outcome = try await model.kernel.planWish(model.layout.id)
        #expect(outcome.added + outcome.alreadyThere == model.parts.count(where: { $0.missing > 0 }))

        let line = Array(model.plan?.pieces.filter { $0.shape.kind == .curve }.suffix(2) ?? [])
        model.selection = PlanSelection(pieces: Set(line.map(\.id)))
        await model.refreshPath()
        #expect(model.path?.order.count == 2)
        model.setHeights(from: 0, to: 12)
        await model.settle()
        #expect(model.plan?.pieces.contains { abs(max($0.height.start, $0.height.end) - 12) < 0.01 } == true)
        #expect(model.error == nil)
    }

    @Test func exchangingALabelAndTheFlexibleTrack() async throws {
        let model = try await model()
        let straight = try piece(Self.straight, in: model)
        model.attach(straight)
        model.attach(straight)
        await model.settle()
        let ids = model.plan?.pieces.map(\.id) ?? []
        model.exchange(ids[0], for: try piece(Self.curve, in: model).toTheRight)
        model.setLabel(ids[1], "Bahnhof Nord")
        await model.settle()
        #expect(model.plan?.pieces[0].shape.angle == -30)
        #expect(model.plan?.openEnds.count == 2)
        #expect(model.plan?.pieces[1].label == "Bahnhof Nord")
        let own = NewPiece.own(TrackShape(kind: .turnout, length: 200, radius: 600, angle: 20))
        model.attach(own.toTheRight)
        model.attach(NewPiece.own(TrackShape(kind: .bufferStop)))
        await model.settle()
        #expect(model.plan?.pieces[2].shape.angle == -20)
        #expect(model.plan?.pieces[3].shape.kind == .bufferStop)
        #expect(model.error == nil)
    }

    @Test func aPlanGoesToAFileAndBack() async throws {
        let model = try await model()
        model.addTemplate(.oval, straights: 1)
        await model.settle()
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("\(UUID().uuidString).ebvgleis").path
        try await model.kernel.planExport(model.layout.id, to: file)
        let other = try await self.model()
        let preview = try await other.kernel.planPreviewImport(other.layout.id, from: file)
        #expect(preview.pieces == model.plan?.pieces.count)
        #expect(preview.unknownShapes == 0)
        other.importPlan(from: file)
        await other.settle()
        #expect(other.plan?.isClosed == true)
        #expect(other.error == nil)
    }
}

@Suite struct PlanGeometryTests {
    /// Two strands with a piece missing in between: that gap is meant, not the
    /// two ends of the shorter strand, which lie closer together.
    @Test func theGapIsWhereTwoEndsFaceEachOther() throws {
        func end(_ segment: Int, _ number: Int, _ x: Double, _ y: Double, _ degrees: Double) -> TrackEnd {
            TrackEnd(segment: segment, number: number, pose: Pose(x: x, y: y, degrees: degrees), height: 0)
        }
        let ends = [end(1, 0, 0, 0, 180), end(3, 1, 736, 0, 0), end(5, 0, 916, 48, 210), end(6, 1, 1000, 120, 90)]
        let gap = try #require(PlanGeometry.likelyGap(ends))
        #expect(Set([gap.0.segment, gap.1.segment]) == [3, 5])
        #expect(PlanGeometry.likelyGap([ends[0]]) == nil)
        // Nothing faces anything: still a proposal to start from.
        #expect(PlanGeometry.likelyGap([end(1, 0, 0, 0, 180), end(2, 1, 100, 0, 0)]) != nil)
    }

    @Test func zoomingKeepsWhatIsUnderThePointer() {
        var view = Viewport(scale: 0.5, origin: CGPoint(x: 40, y: 200))
        let spot = CGPoint(x: 321, y: 77)
        let before = view.plan(spot)
        view.zoom(by: 1.7, around: spot)
        #expect(abs(view.plan(spot).x - before.x) < 1e-9 && abs(view.plan(spot).y - before.y) < 1e-9)
        for _ in 0..<50 { view.zoom(by: 3, around: spot) }
        #expect(view.scale == Viewport.range.upperBound)
    }

    @Test func everythingFitsOnTheScreen() {
        let box = CGRect(x: -100, y: 50, width: 3000, height: 1200)
        let view = Viewport.fitting(box, in: CGSize(width: 800, height: 600))
        for corner in [CGPoint(x: box.minX, y: box.minY), CGPoint(x: box.maxX, y: box.maxY)] {
            let spot = view.screen(corner)
            #expect((40...760).contains(spot.x) && (40...560).contains(spot.y))
        }
    }

    @Test func aRotationTurnsAroundItsCentre() {
        let turn = Movement.rotation(90, around: CGPoint(x: 10, y: 10))
        let moved = turn.apply(Pose(x: 20, y: 10, degrees: 0))
        #expect(abs(moved.x - 10) < 1e-9 && abs(moved.y - 20) < 1e-9 && moved.degrees == 90)
    }
}
