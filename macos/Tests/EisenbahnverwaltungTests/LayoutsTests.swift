import AppKit
import Foundation
import SwiftUI
import Testing

@testable import Eisenbahnverwaltung

/// What is in a layout, against the real core.
@MainActor @Suite(.serialized) struct LayoutsTests {
    let kernel: Kernel
    let workspace: WorkspaceModel
    let model: LayoutsModel

    init() async throws {
        if Language.shared.isEnglish { Language.shared.choice = .german }
        kernel = try RealKernel.shared.get()
        workspace = WorkspaceModel(kernel: kernel)
        let fresh = try await kernel.createCollection(name: "Test \(UUID().uuidString.prefix(8))", description: nil)
        await workspace.start()
        let workspace = workspace
        await workspace.openCollection(fresh.id)
        #expect(workspace.collectionId == fresh.id && workspace.items.isEmpty)
        model = LayoutsModel(workspace: workspace, memory: AssemblyMemory())
    }

    private func record(_ name: String, _ fields: [String: JSONValue] = [:]) async throws -> Int {
        try await kernel.createItem(
            in: workspace.collectionId, area: .collection,
            fields: fields.merging(["name": .string(name)], uniquingKeysWith: { first, _ in first })
        ).id
    }

    private func entry(_ item: Int, _ role: LayoutRole) throws -> LayoutItem {
        try #require(model.contents.first { $0.item.id == item && $0.role == role })
    }

    @Test func aLayoutIsCreatedChangedAndEmptyFieldsAreNothing() async throws {
        await model.load()
        #expect(model.isLoaded && model.layouts.isEmpty && model.selected == nil)
        var draft = LayoutDraft()
        #expect(draft.fields == nil)
        draft.name = " Kellerbahn "
        draft.gauge = "H0"
        draft.trackSystem = " "
        #expect(await model.save(try #require(draft.fields), to: nil))
        let layout = try #require(model.selected)
        #expect(layout.name == "Kellerbahn")
        #expect(layout.gauge == "H0")
        #expect(layout.trackSystem == nil)

        var change = LayoutDraft(layout)
        #expect(change.gauge == "H0")
        change.description = "2,40 × 1,20 m"
        change.gauge = ""
        change.trackSystem = "Eigenbau"
        #expect(await model.save(try #require(change.fields), to: layout))
        #expect(model.selected?.description == "2,40 × 1,20 m")
        #expect(model.selected?.gauge == nil)
        #expect(model.selected?.trackSystem == "Eigenbau")
        #expect(workspace.message == "Die Anlage „Kellerbahn“ ist geändert.")
    }

    @Test func theLibraryOffersItsNamesAndBringsTheGauge() async throws {
        await model.loadTrackSystems()
        #expect(model.trackSystems.count > 1)
        let system = try #require(model.trackSystems.first)
        #expect(!system.name.isEmpty && !system.gauge.isEmpty)
        var draft = LayoutDraft()
        draft.choose(system)
        #expect(draft.trackSystem == system.name)
        #expect(draft.gauge == system.gauge)
        // What was typed stays.
        draft.gauge = "H0m"
        draft.choose(system)
        #expect(draft.gauge == "H0m")
    }

    @Test func piecesAreAddedPerRoleAndCountedByKind() async throws {
        let curve = try await record("Bogen R1", ["category": "Gleis"])
        let engine = try await record("BR 80")
        #expect(await model.save(LayoutFields(name: "Anlage"), to: nil))
        #expect(await model.add([curve, engine], role: .installed, quantity: 12) == [])
        #expect(await model.add([curve], role: .missing, quantity: 3) == [])
        #expect(model.sum(.installed) == 24 && model.sum(.planned) == 0 && model.sum(.missing) == 3)
        // Installed, planned, missing — and not by the alphabet.
        #expect(model.contents.map(\.role) == [.installed, .installed, .missing])
        #expect(model.kinds.reduce(0) { $0 + $1.verbaut } == 24)
        #expect(model.kinds.reduce(0) { $0 + $1.fehlt } == 3)
        #expect(model.layouts.first?.verbaut == 24)
        #expect(model.note(for: curve) == "12 verbaut · 3 fehlen")
        #expect(model.note(for: -1) == nil)
    }

    @Test func aCorrectionReplacesAndDoesNotAdd() async throws {
        let curve = try await record("Bogen R1")
        #expect(await model.save(LayoutFields(name: "Anlage"), to: nil))
        #expect(await model.add([curve], role: .installed, quantity: 12) == [])
        #expect(await model.change(try entry(curve, .installed), role: .installed, quantity: 10, note: " Kiste 3 "))
        #expect(try entry(curve, .installed).quantity == 10)
        #expect(try entry(curve, .installed).notes == "Kiste 3")
        #expect(workspace.message == "Die Anzahl steht jetzt auf 10.")
        // An emptied note is gone, and stepping leaves the note alone.
        await model.step(try entry(curve, .installed), by: 1)
        #expect(try entry(curve, .installed).notes == "Kiste 3")
        #expect(await model.change(try entry(curve, .installed), role: .installed, quantity: 11, note: ""))
        #expect(try entry(curve, .installed).notes == nil)
    }

    @Test func anotherRoleTakesQuantityAndNoteAlong() async throws {
        let curve = try await record("Bogen R1")
        #expect(await model.save(LayoutFields(name: "Anlage"), to: nil))
        #expect(await model.add([curve], role: .missing, quantity: 4) == [])
        #expect(await model.change(try entry(curve, .missing), role: .planned, quantity: 4, note: "bestellt"))
        #expect(model.contents.map(\.role) == [.planned])
        #expect(try entry(curve, .planned).notes == "bestellt")
        // Where the role is taken already they come together.
        #expect(await model.add([curve], role: .installed, quantity: 12) == [])
        await model.setRole(.installed, of: [try entry(curve, .planned)])
        #expect(model.contents.map(\.role) == [.installed])
        #expect(try entry(curve, .installed).quantity == 16)
        #expect(try entry(curve, .installed).notes == "bestellt")
    }

    /// The core answers side by side: the last number must win.
    @Test func fastSteppingEndsUpAtTheNumberOnScreen() async throws {
        let curve = try await record("Bogen R1")
        #expect(await model.save(LayoutFields(name: "Anlage"), to: nil))
        #expect(await model.add([curve], role: .installed, quantity: 1) == [])
        let model = model
        let key = try entry(curve, .installed).id
        for offset in [1, 1, 1, 1, -1] {
            Task { if let entry = model.contents.first(where: { $0.id == key }) { await model.step(entry, by: offset) } }
        }
        #expect(await eventually { !model.isStepping && model.layouts.first?.verbaut == 4 })
        #expect(try await kernel.layoutContents(try #require(model.selected).id).map(\.quantity) == [4])
        // Never below one: that would be removing it.
        for _ in 0..<5 { await model.step(try entry(curve, .installed), by: -1) }
        #expect(try entry(curve, .installed).quantity == 1)
        #expect(model.activity.error == nil)
    }

    @Test func whatIsReleasedStaysInTheCollection() async throws {
        let curve = try await record("Bogen R1")
        #expect(await model.save(LayoutFields(name: "Anlage"), to: nil))
        #expect(await model.add([curve], role: .installed, quantity: 1) == [])
        #expect(await model.add([curve], role: .planned, quantity: 1) == [])
        await model.release([try entry(curve, .planned)])
        #expect(model.contents.map(\.role) == [.installed])
        await model.release(model.contents)
        #expect(model.contents.isEmpty && model.kinds.isEmpty)
        #expect(try await kernel.detail(curve).item.name == "Bogen R1")
    }

    @Test func aFailureInTheMiddleLeavesTheRestChosen() async throws {
        let curve = try await record("Bogen R1")
        let gone = try await record("Verschwindet")
        #expect(await model.save(LayoutFields(name: "Anlage"), to: nil))
        try await kernel.deleteItem(gone)
        #expect(await model.add([curve, gone], role: .installed, quantity: 2) == [gone])
        #expect(model.activity.error?.code.hasPrefix("EBV-") == true)
        #expect(model.sum(.installed) == 2)
    }

    /// The question before removing names what is lost — of this layout and not
    /// of the one looked at before.
    @Test func theQuestionNamesTheAssignmentsOfTheRightLayout() async throws {
        let curve = try await record("Bogen R1")
        #expect(await model.save(LayoutFields(name: "Voll"), to: nil))
        #expect(await model.add([curve], role: .installed, quantity: 9) == [])
        let full = try #require(model.selected)
        #expect(await model.save(LayoutFields(name: "Leer"), to: nil))
        let empty = try #require(model.selected)
        await model.askRemoval(of: full)
        #expect(model.removal == .init(layout: full, assignments: 1))
        #expect(model.selected == empty)
        await model.remove(full)
        #expect(model.removal == nil)
        #expect(model.layouts.map(\.layout) == [empty])
        #expect(model.selected == empty)
        #expect(try await kernel.detail(curve).item.name == "Bogen R1")
    }

    @Test func theLayoutAskedForIsShownAndTheChoiceIsRemembered() async throws {
        #expect(await model.save(LayoutFields(name: "A"), to: nil))
        let first = try #require(model.selected)
        #expect(await model.save(LayoutFields(name: "B"), to: nil))
        let second = try #require(model.selected)
        let later = LayoutsModel(workspace: workspace, memory: model.memory)
        await later.load()
        #expect(later.selected == second)
        workspace.openLayout = first.id
        await later.load()
        #expect(later.selected == first)
        #expect(workspace.openLayout == nil)
    }

    /// The core puts the kind together in German: „Bogen, R 437,5 mm, 24,3°“.
    /// Set and read without a pause in between, so no other test sees English.
    @Test func theKindIsReadableInEnglish() {
        func label(_ kind: String) -> String {
            PartsLine(gattung: kind, verbaut: 0, vorgesehen: 0, fehlt: 0).label
        }
        #expect(label("Bogen, R 437,5 mm, 24,3°") == "Bogen, R 437,5 mm, 24,3°")
        Language.shared.choice = .english
        defer { Language.shared.choice = .german }
        #expect(label("Bogen, R 437,5 mm, 24,3°") == "Curve, R 437.5 mm, 24.3°")
        #expect(label("Prellbock") == "Buffer stop")
        #expect(label("Eigenbau 3,5") == "Eigenbau 3,5")
    }

    /// Changing from one printable view to another must not leave „Drucken“
    /// without anything to print, whichever of the two reports first.
    @Test func printingSurvivesTheChangeOfTheView() async throws {
        let app = AppModel(kernel: kernel)
        let stage = Stage()
        let window = NSWindow(
            contentRect: CGRect(x: -4000, y: 0, width: 200, height: 200), styleMask: .titled, backing: .buffered,
            defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(rootView: StageView(stage: stage).environment(app))
        window.orderFrontRegardless()
        defer { window.close() }
        for name in ["A", "B", "A"] {
            stage.name = name
            #expect(await eventually { stage.shown == name })
            try await Task.sleep(for: .milliseconds(100))
            #expect(await app.printable?()?.title == name)
        }
        stage.name = ""
        #expect(await eventually { app.printable == nil })
    }
}

@MainActor @Observable
private final class Stage {
    var name = ""
    @ObservationIgnored var shown = ""
}

private struct StageView: View {
    let stage: Stage

    var body: some View {
        switch stage.name {
        case "A": page("A")
        case "B": page("B")
        default: Color.clear
        }
    }

    private func page(_ name: String) -> some View {
        Text(name).onAppear { stage.shown = name }.printable { PrintDocument(title: name, pages: []) }
    }
}

@MainActor struct AssemblyMemoryTests {
    @Test func theLastLayoutIsOpenAgainAfterAStart() throws {
        let name = "ebv-memory-\(UUID().uuidString)"
        let store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        AssemblyMemory(store: store).layout = 7
        #expect(AssemblyMemory(store: store).layout == 7)
        #expect(AssemblyMemory(store: store).train == nil)
    }
}
