import AppKit
import CoreGraphics
import Foundation
import SwiftUI
import Synchronization
import Testing

@testable import Eisenbahnverwaltung

/// What happens when things overlap, fail or arrive late. The core is the real
/// one; single commands are slowed down, refused or answered differently.
@MainActor @Suite(.serialized) struct StabilityTests {
    /// Answers itself, or nil: then the real core does.
    private typealias Intercept = @Sendable (_ command: String, _ arguments: Data) -> Kernel.Reply?

    private func kernel(_ intercept: @escaping Intercept) throws -> Kernel {
        let real = try RealKernel.shared.get().transport
        return Kernel { intercept($0, $1) ?? real($0, $1) }
    }

    private nonisolated static let refusal = Kernel.Reply(
        status: 1, data: Data(#"{"code":"EBV-DB-0001","message":"Nein.","remedy":"Warten."}"#.utf8))

    /// A flag other threads may look at.
    private final class Switch: Sendable {
        private let state = Mutex(false)
        var isOn: Bool {
            get { state.withLock { $0 } }
            set { state.withLock { $0 = newValue } }
        }
        /// True only for the first who asks once it is on.
        func takeOnce() -> Bool {
            state.withLock { on in
                defer { on = false }
                return on
            }
        }
    }

    private func fresh(_ workspace: WorkspaceModel) async throws {
        let collection = try await workspace.kernel.createCollection(
            name: "Stabil \(UUID().uuidString.prefix(8))", description: nil)
        await workspace.start(preferring: collection.id)
        _ = try await workspace.kernel.createItem(in: collection.id, area: .collection, fields: ["name": "BR 01"])
        await workspace.reload()
        #expect(workspace.error == nil && workspace.draft != nil)
    }

    // MARK: The window comes and goes

    @Test func aWindowThatOpensAgainLosesNothing() async throws {
        let app = AppModel(kernel: try kernel { _, _ in nil })
        await app.start()
        app.sheet = nil
        try await fresh(app.workspace)
        app.workspace.draft?.field("seller")?.text = "Flohmarkt"
        await app.start()
        #expect(app.workspace.draft?.field("seller")?.text == "Flohmarkt")
        #expect(app.workspace.isDirty)
    }

    @Test func everyListenerHearsOfAReplacement() async throws {
        let kernel = Kernel { command, _ in Kernel.Reply(status: command == "swap" ? 2 : 0, data: Data("null".utf8)) }
        let first = kernel.replacements()
        let second = kernel.replacements()
        // One that stops listening must not take the news from the others.
        let gone = Task { for await _ in kernel.replacements() {} }
        gone.cancel()
        await gone.value
        try await kernel.run("swap")
        var one = first.makeAsyncIterator()
        var other = second.makeAsyncIterator()
        #expect(await one.next() != nil)
        #expect(await other.next() != nil)
    }

    /// Another profile was chosen and cannot be opened: the records of the
    /// previous one must not stay on screen.
    @Test func afterAFailedChangeNothingOldIsShown() async throws {
        let refuses = Switch()
        let workspace = WorkspaceModel(
            kernel: try kernel { command, _ in command == "workspace" && refuses.isOn ? Self.refusal : nil })
        try await fresh(workspace)
        refuses.isOn = true
        await workspace.start()
        #expect(workspace.error != nil && !workspace.isReady)
        #expect(workspace.items.isEmpty && workspace.total == 0)
        #expect(workspace.collections.isEmpty && workspace.collectionId == 0)
        #expect(workspace.primaryImages.isEmpty && workspace.catalogs.isEmpty)
    }

    // MARK: Work that outlives its collection

    @Test func workForTheOldCollectionDoesNotReachTheNewOne() async throws {
        let reached = Switch()
        let kernel = Kernel { command, _ in
            if command == "write" { reached.isOn = true }
            return Kernel.Reply(status: command == "swap" ? 2 : 0, data: Data("null".utf8))
        }
        let bound = kernel.boundToCollection()
        try await bound.run("write")
        #expect(reached.takeOnce())
        try await kernel.run("swap")
        await #expect(throws: CancellationError.self) { try await bound.run("write") }
        #expect(!reached.isOn)
        // Whoever binds now means the new one.
        try await kernel.boundToCollection().run("write")
        #expect(reached.isOn)
    }

    // MARK: Typing on while something runs

    @Test func whatIsTypedWhileSavingIsAskedAboutAgain() async throws {
        let isSaving = Switch()
        let workspace = WorkspaceModel(
            kernel: try kernel { command, _ in
                if command == "item_update" {
                    isSaving.isOn = true
                    Thread.sleep(forTimeInterval: 0.2)
                }
                return nil
            })
        try await fresh(workspace)
        let draft = try #require(workspace.draft)
        draft.field("seller")?.text = "Floh"
        var left = 0
        workspace.whenSaved { left += 1 }
        let action = try #require(workspace.pending)
        async let saving: Void = workspace.save(andThen: action)
        #expect(await eventually { isSaving.isOn })
        draft.field("seller")?.text = "Flohmarkt"
        await saving
        #expect(await eventually { workspace.pending != nil })
        #expect(left == 0)
        #expect(workspace.draft?.field("seller")?.text == "Flohmarkt")

        await workspace.save(andThen: try #require(workspace.pending))
        #expect(await eventually { left == 1 })
    }

    @Test func aPrintoutWaitsForAllRecords() async throws {
        let isSearching = Switch()
        let workspace = WorkspaceModel(
            kernel: try kernel { command, arguments in
                guard command == "item_search" else { return nil }
                let isFirstPage = String(decoding: arguments, as: UTF8.self).contains("\"limit\":\(200)")
                if isFirstPage {
                    // One more than there are: a second search has to follow.
                    let reply = try? RealKernel.shared.get().transport(command, arguments)
                    guard let reply, var answer = try? JSONSerialization.jsonObject(with: reply.data) as? [String: Any],
                        let total = answer["total"] as? Int
                    else { return Self.refusal }
                    answer["total"] = total + 1
                    return Kernel.Reply(status: 0, data: (try? JSONSerialization.data(withJSONObject: answer)) ?? Data())
                }
                isSearching.isOn = true
                Thread.sleep(forTimeInterval: 0.15)
                return nil
            })
        try await fresh(workspace)
        isSearching.isOn = false
        async let before: Void = workspace.reload()
        #expect(await eventually { isSearching.takeOnce() })
        async let printing = workspace.loadCompletely()
        async let after: Void = workspace.reload()
        #expect(await printing)
        #expect(workspace.isComplete)
        _ = await (before, after)
    }

    @Test func aSecondPrintoutWaitsForItsTurn() async throws {
        func pages() -> PrintDocument { PrintDocument(title: "Probe", pages: (0..<4).map { AnyView(Text("Seite \($0)")) }) }
        let first = Task { await PrintPreparation.shared.pdf(pages()) != nil }
        let second = Task { await PrintPreparation.shared.pdf(pages()) != nil }
        #expect(await first.value)
        #expect(await second.value)
    }

    @Test func aPictureThatArrivesLateIsNotKept() async throws {
        let bitmap = try #require(
            NSBitmapImageRep(
                bitmapDataPlanes: nil, pixelsWide: 8, pixelsHigh: 8, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true,
                isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0))
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("ebv-\(UUID().uuidString).png")
        try #require(bitmap.representation(using: .png, properties: [:])).write(to: file)
        defer { try? FileManager.default.removeItem(at: file) }
        let path = try JSONEncoder().encode(file.path)
        let asked = Switch()
        let store = ImageStore(
            kernel: Kernel { _, _ in
                asked.isOn = true
                Thread.sleep(forTimeInterval: 0.1)
                return Kernel.Reply(status: 0, data: path)
            })
        async let late = store.image(1, points: 40)
        #expect(await eventually { asked.isOn })
        store.clear()
        _ = await late
        #expect(store.cached(1, points: 40) == nil)
        #expect(await store.image(1, points: 40) != nil)
        #expect(store.cached(1, points: 40) != nil)
    }

    // MARK: The track plan

    private func plan(_ kernel: Kernel) async throws -> PlanModel {
        let collection = try await kernel.createCollection(name: "Plan \(UUID().uuidString.prefix(8))", description: nil)
        let layout = try await kernel.createLayout(
            in: collection.id, LayoutFields(name: "Kellerbahn", gauge: "H0", trackSystem: "C-Gleis"))
        let model = PlanModel(kernel: kernel, layout: layout)
        await model.start()
        return model
    }

    @Test func theHeightsBelongToWhatIsMarked() async throws {
        let isSlow = Switch()
        let model = try await plan(
            kernel { command, _ in
                if command == "plan_path", isSlow.takeOnce() { Thread.sleep(forTimeInterval: 0.2) }
                return nil
            })
        model.attach(.own(TrackShape(kind: .straight, length: 100)))
        model.attach(.own(TrackShape(kind: .straight, length: 200)))
        await model.settle()
        let ids = try #require(model.plan?.pieces.map(\.id))
        #expect(ids.count == 2)
        model.selection = PlanSelection(pieces: [ids[0]])
        isSlow.isOn = true
        async let slow: Void = model.refreshPath()
        #expect(await eventually { !isSlow.isOn })
        model.selection = PlanSelection(pieces: [ids[1]])
        await model.refreshPath()
        await slow
        #expect(model.path?.length == 200)
    }

    /// The inspector hands over what was typed when it goes away. By then the
    /// piece may be gone, or have the caption already.
    @Test func aCaptionHandedOverTwiceIsOneStep() async throws {
        let model = try await plan(kernel { _, _ in nil })
        model.attach(.own(TrackShape(kind: .straight, length: 100)))
        await model.settle()
        let id = try #require(model.plan?.pieces.first?.id)
        let before = try #require(model.plan?.history.back)
        model.setLabel(id, "Bahnhof")
        model.setLabel(id, "Bahnhof")
        await model.settle()
        #expect(model.plan?.pieces.first?.label == "Bahnhof")
        #expect(model.plan?.history.back == before + 1)

        model.selection = PlanSelection(pieces: [id])
        model.deleteSelection()
        model.setLabel(id, "Zu spät")
        await model.settle()
        model.setLabel(id, "Viel zu spät")
        await model.settle()
        #expect(model.error == nil)
        #expect(model.plan?.pieces.isEmpty == true)
    }

    /// From a file of an older version, or by hand: nothing may stop the window.
    @Test func impossibleDimensionsDoNotStopTheDrawing() {
        let line = TrackLine(start: Pose(x: 0, y: 0), length: 0, radius: 400, angle: 1e18)
        #expect(line.points.count < 200)
        #expect(PlanGeometry.cell(1e300) == PlanGeometry.cell(2e300))
        #expect(PlanGeometry.cell(-.infinity) < 0)
        #expect(PlanGeometry.cell(.nan) == PlanGeometry.cell(.nan))
        #expect(PlanGeometry.cell(9) == 2)
    }

    @Test func ownDimensionsHaveLimits() {
        #expect(PlanLimits.length("188,3").value == 188.3)
        #expect(PlanLimits.length("0").problem != nil)
        #expect(PlanLimits.length("50001").problem != nil)
        #expect(PlanLimits.length("").value == nil && PlanLimits.length("").problem == nil)
        #expect(PlanLimits.angle("30").value == 30)
        #expect(PlanLimits.angle("360").problem != nil)
    }

    // MARK: Who is meant by a command

    @Test func undoMeansTheTextWhereTextIsEdited() {
        func isText(
            typing: Bool = true, main: Bool = true, sheet: Bool = false, own: Bool = false, search: Bool = false
        ) -> Bool {
            FirstResponder.undoMeansText(
                isTyping: typing, inMainWindow: main, inSheet: sheet, ownEditing: own, inSearchField: search)
        }
        // The form of a record has its own steps.
        #expect(!isText())
        #expect(isText(sheet: true))
        #expect(isText(search: true))
        // A field in the settings, a field beside the track plan.
        #expect(isText(main: false))
        #expect(isText(own: true))
        #expect(!isText(typing: false, own: true))
    }

    @Test func behindTheGateNoCommandWorks() async throws {
        let app = AppModel(
            kernel: try kernel { command, _ in
                guard command == "profile_state" else { return nil }
                return Kernel.Reply(
                    status: 0,
                    data: Data(
                        #"{"profiles":[{"slug":"a","name":"A"}],"mfa":[],"choose":true,"last":null,"active":null,"befund":null}"#
                            .utf8))
            })
        try await fresh(app.workspace)
        let new = try #require(AppCommand.command("record.new"))
        #expect(new.isEnabled(in: app))
        await app.refreshProfiles()
        #expect(app.mustChooseProfile, "\(String(describing: app.profilesFailed))")
        #expect(!new.isEnabled(in: app))
        #expect(AppCommand.all.filter { $0.isEnabled(in: app) }.isEmpty)
    }
}
