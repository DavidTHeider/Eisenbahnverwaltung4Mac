import Foundation
import Testing

@testable import Eisenbahnverwaltung

/// Putting trains together, against the real core.
@MainActor @Suite(.serialized) struct TrainsTests {
    let kernel: Kernel
    let workspace: WorkspaceModel
    let model: TrainsModel

    init() async throws {
        if Language.shared.isEnglish { Language.shared.choice = .german }
        kernel = try RealKernel.shared.get()
        workspace = WorkspaceModel(kernel: kernel)
        let fresh = try await kernel.createCollection(name: "Test \(UUID().uuidString.prefix(8))", description: nil)
        await workspace.start()
        let workspace = workspace
        await workspace.openCollection(fresh.id)
        #expect(workspace.collectionId == fresh.id && workspace.items.isEmpty)
        model = TrainsModel(workspace: workspace, memory: AssemblyMemory())
    }

    private func record(_ name: String, _ fields: [String: JSONValue] = [:]) async throws -> Int {
        try await kernel.createItem(
            in: workspace.collectionId, area: .collection,
            fields: fields.merging(["name": .string(name)], uniquingKeysWith: { first, _ in first })
        ).id
    }

    /// A train with these vehicles, chosen and loaded.
    private func train(_ name: String, _ vehicles: [Int]) async throws -> Train {
        #expect(await model.save(name: name, description: "", to: nil))
        #expect(await model.add(vehicles) == [])
        return try #require(model.selected)
    }

    @Test func aTrainIsCreatedChosenAndDescribed() async throws {
        await model.load()
        #expect(model.isLoaded && model.trains.isEmpty && model.selected == nil)
        #expect(await model.save(name: " Rheingold ", description: " 1962 ", to: nil))
        let train = try #require(model.selected)
        #expect(train.name == "Rheingold")
        #expect(train.description == "1962")
        #expect(model.isShown && model.parts.isEmpty)
        #expect(workspace.message == "Der Zug „Rheingold“ ist angelegt.")

        #expect(await model.save(name: "Rheingold 1962", description: " ", to: train))
        #expect(model.selected?.name == "Rheingold 1962")
        #expect(model.selected?.description == nil)
        #expect(await model.save(name: "", description: "", to: nil) == false)
        #expect(model.activity.error?.code.hasPrefix("EBV-TRAIN") == true)
        #expect(model.trains.count == 1)
    }

    @Test func vehiclesComeInTheOrderTheyWereChosenAndAddUp() async throws {
        let engine = try await record("103 113", ["length_mm": 219, "collector_value": 450])
        let coach = try await record("Abteilwagen", ["length_mm": 282])
        let train = try await train("TEE", [coach, engine])
        #expect(model.parts.map(\.id) == [coach, engine])
        #expect(model.overview?.itemCount == 2)
        #expect(model.overview?.totalLengthMm == 501)
        #expect(model.overview?.totalValue == 450)
        #expect(model.missing("collector_value") == 1)
        #expect(model.missing("length_mm") == 0)
        #expect(workspace.message == "2 Datensätze hinzugefügt")

        await model.remove([coach])
        #expect(model.parts.map(\.id) == [engine])
        #expect(try await kernel.detail(coach).item.deletedAt == nil)
        #expect(try await kernel.trainItems(train.id).map(\.id) == [engine])
    }

    @Test func whatCouldNotBeAddedStaysChosen() async throws {
        let engine = try await record("E 10")
        let gone = try await record("Verschwindet")
        let after = try await record("Danach")
        _ = try await train("Zug", [])
        try await kernel.deleteItem(gone)
        #expect(await model.add([engine, gone, after]) == [gone, after])
        #expect(model.activity.error != nil)
        #expect(model.parts.map(\.id) == [engine])
    }

    @Test func theOrderChangesAtOnceAndIsKept() async throws {
        var ids: [Int] = []
        for name in ["A", "B", "C", "D"] { ids.append(try await record(name)) }
        let train = try await train("Zug", ids)
        // By drag: D in front of A.
        await model.move(from: [3], to: 0)
        #expect(model.parts.map(\.name) == ["D", "A", "B", "C"])
        #expect(workspace.message == "„D“ steht jetzt an Position 1 von 4.")
        // By key, and never beyond the ends.
        await model.move(ids[0], by: 1)
        #expect(model.parts.map(\.name) == ["D", "B", "A", "C"])
        #expect(!model.canMove(ids[3], by: -1) && model.canMove(ids[3], by: 1))
        #expect(!model.canMove(ids[2], by: 1))
        await model.move(ids[2], by: 1)
        #expect(try await kernel.trainItems(train.id).map(\.name) == ["D", "B", "A", "C"])
    }

    /// The core answers side by side: the last order must win, not the last answer.
    @Test func fastMovesEndUpInTheOrderOnScreen() async throws {
        var ids: [Int] = []
        for name in ["A", "B", "C", "D", "E", "F"] { ids.append(try await record(name)) }
        let train = try await train("Zug", ids)
        let model = model
        let first = ids[0]
        let moves = (0..<5).map { _ in Task { await model.move(first, by: 1) } }
        for move in moves { await move.value }
        #expect(await eventually { !model.isOrdering })
        #expect(model.parts.map(\.name) == ["B", "C", "D", "E", "F", "A"])
        #expect(try await kernel.trainItems(train.id).map(\.name) == ["B", "C", "D", "E", "F", "A"])
    }

    @Test func theTrainAskedForIsShownAndTheChoiceIsRemembered() async throws {
        let engine = try await record("E 10")
        let first = try await train("A", [engine])
        let second = try await train("B", [])
        let later = TrainsModel(workspace: workspace, memory: model.memory)
        await later.load()
        #expect(later.selected == second)
        workspace.openTrain = first.id
        await later.load()
        #expect(later.selected == first)
        #expect(later.parts.map(\.id) == [engine])
        #expect(workspace.openTrain == nil)
    }

    @Test func fastSwitchingShowsTheTrainChosenLast() async throws {
        let engine = try await record("E 10")
        let coach = try await record("Wagen")
        let one = try await train("A", [engine])
        let two = try await train("B", [coach])
        async let slow: Void = model.show(one.id)
        async let fast: Void = model.show(two.id)
        _ = await (slow, fast)
        #expect(model.parts.map(\.id) == [model.selected == one ? engine : coach])
        #expect(model.overview?.train == model.selected)
    }

    @Test func deletingATrainKeepsItsVehicles() async throws {
        let engine = try await record("E 10")
        let train = try await train("A", [engine])
        await model.delete(train)
        #expect(model.trains.isEmpty && model.selected == nil && model.parts.isEmpty)
        #expect(try await kernel.detail(engine).item.name == "E 10")
        #expect(workspace.message == "Der Zug wurde gelöscht. Die zugeordneten Datensätze sind erhalten geblieben.")
    }
}
