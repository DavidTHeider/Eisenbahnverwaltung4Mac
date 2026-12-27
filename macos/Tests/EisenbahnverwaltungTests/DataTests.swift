import Foundation
import Testing

@testable import Eisenbahnverwaltung

/// A collection of its own for one test, with the shared state open on it.
@MainActor
func freshWorkspace() async throws -> WorkspaceModel {
    let kernel = try RealKernel.shared.get()
    let workspace = WorkspaceModel(kernel: kernel)
    let fresh = try await kernel.createCollection(name: "Test \(UUID().uuidString.prefix(8))", description: nil)
    await workspace.start()
    await workspace.openCollection(fresh.id)
    #expect(workspace.collectionId == fresh.id && workspace.items.isEmpty)
    return workspace
}

func temporaryFile(_ name: String) throws -> String {
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent("ebv-datei-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    return folder.appendingPathComponent(name).path
}

@MainActor @Suite(.serialized) struct CollectionsTests {
    let workspace: WorkspaceModel
    let model: CollectionsModel

    init() async throws {
        workspace = try await freshWorkspace()
        model = CollectionsModel(workspace: workspace)
    }

    private func add(_ name: String = "Zweite \(UUID().uuidString.prefix(6))") async throws -> Collection {
        #expect(await model.create(name: name))
        return try #require(workspace.collections.first { $0.name == name })
    }

    @Test func creatingRenamingAndDescribingShowsEverywhere() async throws {
        let new = try await add()
        #expect(await model.save(new, name: new.name + " neu", description: "Nachlass Onkel Karl"))
        let changed = try #require(workspace.collections.first { $0.id == new.id })
        #expect(changed.name == new.name + " neu")
        #expect(changed.description == "Nachlass Onkel Karl")
        #expect(await model.save(changed, name: changed.name, description: "  "))
        #expect(workspace.collections.first { $0.id == new.id }?.description == nil)
    }

    @Test func aBlankNameCreatesNothing() async {
        let before = workspace.collections.count
        #expect(await model.create(name: "  ") == false)
        #expect(workspace.collections.count == before)
    }

    @Test func movingSendsTheWholeOrder() async throws {
        _ = try await add()
        let second = try await add()
        // Whoever stands above it: other tests add collections of their own.
        let before = workspace.collections.map(\.id)
        let above = before[try #require(before.firstIndex(of: second.id)) - 1]
        await model.move(second, by: -1)
        let order = workspace.collections.map(\.id)
        let here = try #require(order.firstIndex(of: second.id))
        let there = try #require(order.firstIndex(of: above))
        #expect(here + 1 == there)
        #expect(model.activity.error == nil)
    }

    @Test func deletingSaysWhatIsLostAndCountsTheTrash() async throws {
        let doomed = try await add()
        let item = try await workspace.kernel.createItem(in: doomed.id, area: .collection, fields: ["name": "Weg"])
        try await workspace.kernel.deleteItem(item.id)
        await model.askDelete(doomed)
        let deletion = try #require(model.deletion)
        #expect(deletion.contents.trashed == 1)
        #expect(!deletion.contents.isEmpty)
        #expect(await model.delete(deletion))
        // By its name: another test may get the free id at once.
        #expect(!workspace.collections.contains { $0.name == doomed.name })
    }

    @Test func deletingTheOpenCollectionOpensAnotherOne() async throws {
        let open = try #require(workspace.collection)
        await model.askDelete(open)
        #expect(await model.delete(try #require(model.deletion)))
        #expect(workspace.collectionId != open.id)
        #expect(workspace.collection != nil)
        #expect(workspace.error == nil)
    }
}

@MainActor @Suite(.serialized) struct TrashTests {
    @Test func restoringAndPurging() async throws {
        let workspace = try await freshWorkspace()
        var ids: [Int] = []
        for name in ["A", "B", "C"] {
            ids.append(
                try await workspace.kernel.createItem(
                    in: workspace.collectionId, area: .collection, fields: ["name": .string(name)]
                ).id)
        }
        for id in ids { try await workspace.kernel.deleteItem(id) }
        let model = TrashModel(workspace: workspace)
        await model.load()
        #expect(model.items.count == 3)
        #expect(model.items.compactMap { TrashModel.remainingDays($0.deletedAt) } == [30, 30, 30])
        await model.restore([ids[0], ids[1]])
        #expect(model.items.map(\.name) == ["C"])
        #expect(workspace.items.map(\.name).sorted() == ["A", "B"])
        await model.purge([ids[2]])
        #expect(model.items.isEmpty)
        #expect(model.activity.error == nil)
    }

    /// The core writes UTC. Read as local time, a day appears or disappears.
    @Test func theRemainingDaysCountFromTheMomentInUTC() throws {
        let deleted = try #require(ISO8601DateFormatter().date(from: "2026-12-01T10:00:00Z"))
        let text = "2026-12-01 10:00:00"
        #expect(TrashModel.remainingDays(text, now: deleted) == 30)
        #expect(TrashModel.remainingDays(text, now: deleted.addingTimeInterval(86_399)) == 30)
        #expect(TrashModel.remainingDays(text, now: deleted.addingTimeInterval(86_400)) == 29)
        #expect(TrashModel.remainingDays(text, now: deleted.addingTimeInterval(86_400 * 90)) == 0)
        #expect(TrashModel.remainingDays(nil) == nil)
        #expect(TrashModel.remainingDays("neulich") == nil)
    }
}

@MainActor @Suite(.serialized) struct ExchangeTests {
    let workspace: WorkspaceModel

    init() async throws { workspace = try await freshWorkspace() }

    private func create(_ fields: [String: JSONValue]) async throws {
        _ = try await workspace.kernel.createItem(in: workspace.collectionId, area: .sales, fields: fields)
    }

    private func write(_ text: String, _ name: String = "tabelle.csv") throws -> String {
        let path = try temporaryFile(name)
        try text.write(toFile: path, atomically: true, encoding: .utf8)
        return path
    }

    /// What goes out comes back in — in both formats and with headings in both
    /// languages.
    @Test(arguments: [("a.csv", false), ("a.xlsx", false), ("a.csv", true), ("a.xlsx", true)])
    func exportAndImportGiveTheSameRecordsBack(name: String, english: Bool) async throws {
        try await create([
            "name": "BR 01; „Öl“", "inventory_number": "L-1", "purchase_price": 1249.9, "year_built": 1937,
            "purchase_date": "2024-03-01", "notes": "zwei\nZeilen",
        ])
        await workspace.reload()
        let export = ExportModel(workspace: workspace)
        await export.load(english: english)
        #expect(export.chosen.contains("name"))
        export.chosen = Set(export.groups.flatMap(\.fields).map(\.name))
        let path = try temporaryFile(name)
        #expect(await export.run(to: path, english: english))

        let target = try await freshWorkspace()
        let importer = ImportModel(workspace: target)
        await importer.open(path)
        #expect(importer.activity.error == nil)
        #expect(importer.unmapped == [])
        #expect(importer.blocker == nil)
        importer.area = .sales
        #expect(await importer.run())
        #expect(importer.report?.imported == 1)
        #expect(importer.report?.problems == [])

        let before = try await workspace.kernel.detail(try #require(workspace.items.first?.id)).item
        let after = try await target.kernel.detail(try #require(target.items.first?.id)).item
        #expect(after.fields == before.fields)
        #expect(after.area == .sales)
    }

    @Test func onlyTheHitsAndOnlyTheChosenFieldsAreExported() async throws {
        try await create(["name": "Roco 1", "manufacturer": "Roco"])
        try await create(["name": "Piko 1", "manufacturer": "Piko"])
        await workspace.setFilter("manufacturer", "Roco")
        let export = ExportModel(workspace: workspace)
        await export.load(english: false)
        export.chosen = ["name", "manufacturer"]
        let path = try temporaryFile("teil.csv")
        #expect(await export.run(to: path, english: false))
        let text = try String(contentsOfFile: path, encoding: .utf8)
        #expect(text.split(whereSeparator: \.isNewline).count == 2)
        #expect(text.contains("Roco 1") && !text.contains("Piko 1"))
    }

    @Test func withoutFieldsThereIsNoExport() async throws {
        let export = ExportModel(workspace: workspace)
        await export.load(english: false)
        export.chosen = []
        #expect(!export.canRun)
    }

    @Test func anUnknownColumnIsShownAndNotGuessed() async throws {
        let importer = ImportModel(workspace: workspace)
        await importer.open(try write("Bezeichnung;Farbton\nBR 01;grün\nV 200;\n"))
        #expect(importer.mapping == ["Bezeichnung": "name"])
        #expect(importer.unmapped == ["Farbton"])
        #expect(importer.examples(for: "Farbton") == ["grün"])
        importer.assign("color", to: "Farbton")
        #expect(await importer.run())
        #expect(workspace.items.count == 2)
        #expect(importer.report?.imported == 2)
    }

    /// The core refuses two columns for one field, so the later choice wins
    /// and the earlier column is free again.
    @Test func aFieldBelongsToOneColumnOnly() async throws {
        let importer = ImportModel(workspace: workspace)
        await importer.open(try write("Name;Titel\nA;B\n"))
        #expect(importer.mapping["Name"] == nil || importer.mapping["Name"] == "name")
        importer.assign("name", to: "Name")
        importer.assign("name", to: "Titel")
        #expect(importer.mapping == ["Titel": "name"])
        importer.assign(nil, to: "Titel")
        #expect(importer.blocker != nil)
    }

    /// „name“ and „Bezeichnung“ both mean the name.
    @Test func twoColumnsForTheSameFieldAreNotBothSuggested() async throws {
        let importer = ImportModel(workspace: workspace)
        await importer.open(try write("name;Bezeichnung\nA;B\n"))
        #expect(importer.mapping == ["name": "name"])
        #expect(await importer.run())
        #expect(workspace.items.map(\.name) == ["A"])
    }

    @Test func theNameMustBeAmongTheColumns() async throws {
        let importer = ImportModel(workspace: workspace)
        await importer.open(try write("Hersteller\nRoco\n"))
        #expect(importer.mapping == ["Hersteller": "manufacturer"])
        #expect(importer.blocker != nil)
    }

    @Test func whatDoesNotFitIsNamedAndTheRecordArrivesAllTheSame() async throws {
        let importer = ImportModel(workspace: workspace)
        await importer.open(try write("Bezeichnung;Kaufpreis\nGut;12,50\nSchlecht;viel\n;5\n"))
        #expect(await importer.run())
        #expect(importer.report?.imported == 2)
        #expect(importer.report?.skipped == 1)
        #expect(importer.report?.problems.count == 2)
        #expect(importer.report?.problemsEn.count == 2)
    }

    /// Otherwise one imports three hundred records and sees none of them.
    @Test func whatWasImportedIsVisibleAlthoughASearchWasOpen() async throws {
        await workspace.setText("Krokodil")
        await workspace.setArea(.wanted)
        let importer = ImportModel(workspace: workspace)
        #expect(importer.area == .wanted)
        importer.area = .collection
        await importer.open(try write("Bezeichnung\nBR 01\n"))
        #expect(await importer.run())
        #expect(workspace.items.map(\.name) == ["BR 01"])
    }

    @Test func anUnreadableFileIsAnErrorAndNoPreview() async throws {
        let importer = ImportModel(workspace: workspace)
        await importer.open(try write("x", "bild.png"))
        #expect(importer.activity.error?.code.hasPrefix("EBV-") == true)
        #expect(importer.preview == nil)
    }
}
