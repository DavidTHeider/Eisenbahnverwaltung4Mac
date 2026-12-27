import Foundation
import Testing

@testable import Eisenbahnverwaltung

@MainActor @Suite(.serialized) struct CatalogsTests {
    let workspace: WorkspaceModel
    let model: CatalogsModel
    /// Global entries stay behind for the other tests, so every test uses
    /// values nobody else has.
    let mark = String(UUID().uuidString.prefix(6))

    init() async throws {
        workspace = try await freshWorkspace()
        model = CatalogsModel(workspace: workspace)
        await model.start()
    }

    private func record(_ field: String, _ value: String) async throws -> Int {
        let id = try await workspace.kernel.createItem(
            in: workspace.collectionId, area: .collection, fields: ["name": "X", field: .string(value)]
        ).id
        await workspace.reload()
        return id
    }

    private func entry(_ value: String) throws -> CatalogEntry {
        try #require(model.entries.first { $0.value == value })
    }

    @Test func everyFieldHasItsPlaceInTheList() async throws {
        let known = Set(try await workspace.kernel.catalogFields())
        #expect(Set(model.groups.flatMap(\.fields)) == known)
        #expect(model.groups.allSatisfy { !$0.title.isEmpty })
        #expect(model.field != nil)
        #expect(model.setting != nil)
    }

    @Test func addingRenamingAndDeletingCarriesTheRecordsAlong() async throws {
        await model.select("storage_location")
        #expect(await model.add("Vitrine \(mark)", everywhere: true))
        #expect(await model.add("Keller \(mark)", everywhere: false))
        #expect(try entry("Vitrine \(mark)").origin == .global)
        #expect(try entry("Keller \(mark)").origin == .collection)
        let id = try await record("storage_location", "Vitrine \(mark)")

        #expect(await model.rename(try entry("Vitrine \(mark)"), to: "Regal \(mark)"))
        #expect(try await workspace.kernel.detail(id).item.text("storage_location") == "Regal \(mark)")

        await model.askDelete(try entry("Regal \(mark)"))
        let deletion = try #require(model.deletion)
        #expect(deletion.usage.total == 1)
        #expect(deletion.usage.perCollection == [[workspace.collectionId, 1]])
        #expect(await model.delete(deletion, replacement: "Keller \(mark)"))
        #expect(try await workspace.kernel.detail(id).item.text("storage_location") == "Keller \(mark)")
        #expect(!model.entries.contains { $0.value == "Regal \(mark)" })
    }

    /// The form showed the old value, and the next save wrote it back.
    @Test func theOpenFormFollowsARenamedEntryAndKeepsWhatWasTyped() async throws {
        await model.select("storage_location")
        #expect(await model.add("Fach \(mark)", everywhere: true))
        let id = try await record("storage_location", "Fach \(mark)")
        #expect(await eventually { workspace.draft?.itemId == id })
        workspace.draft?.field("notes")?.text = "getippt"
        #expect(await model.rename(try entry("Fach \(mark)"), to: "Lade \(mark)"))
        #expect(workspace.draft?.field("storage_location")?.text == "Lade \(mark)")
        #expect(workspace.draft?.field("notes")?.text == "getippt")
        #expect(workspace.isDirty)
        #expect(await workspace.save())
        #expect(try await workspace.kernel.detail(id).item.text("storage_location") == "Lade \(mark)")
    }

    @Test func anUnusedEntryGoesWithoutAQuestion() async throws {
        await model.select("color")
        #expect(await model.add("oliv \(mark)", everywhere: true))
        await model.askDelete(try entry("oliv \(mark)"))
        #expect(model.deletion == nil)
        #expect(!model.entries.contains { $0.value == "oliv \(mark)" })
    }

    /// Whoever filters and moves means the entry they see (#241).
    @Test func movingWorksInTheWholeListAlsoWhileFiltering() async throws {
        await model.select("edition")
        for name in ["A", "B", "C"] { #expect(await model.add("\(name) \(mark)", everywhere: false)) }
        model.filter = "c \(mark.lowercased())"
        #expect(model.shown.map(\.value) == ["C \(mark)"])
        await model.move(try entry("C \(mark)"), by: -1)
        #expect(model.entries.map(\.value).suffix(3) == ["A \(mark)", "C \(mark)", "B \(mark)"])
        await model.sortByName()
        #expect(model.entries.map(\.value).suffix(3) == ["A \(mark)", "B \(mark)", "C \(mark)"])
    }

    @Test func retiringAndHidingAreReversible() async throws {
        await model.select("coupling")
        #expect(await model.add("Klaue \(mark)", everywhere: true))
        await model.setOffered(try entry("Klaue \(mark)"), false)
        #expect(try entry("Klaue \(mark)").active == false)
        await model.setOffered(try entry("Klaue \(mark)"), true)
        await model.setHidden(try entry("Klaue \(mark)"), true)
        #expect(try entry("Klaue \(mark)").hidden)
        await model.setHidden(try entry("Klaue \(mark)"), false)
        #expect(try entry("Klaue \(mark)").hidden == false)
        #expect(model.activity.error == nil)
    }

    @Test func bindingAFieldFirstOffersWhatTheRecordsHold() async throws {
        await model.select("seller")
        _ = try await record("seller", "Börse \(mark)")
        await model.setOwnSetting(true)
        #expect(model.setting?.collectionSpecific == true)
        await model.setBound(true)
        let adoption = try #require(model.adoption)
        #expect(adoption.proposals.map(\.value) == ["Börse \(mark)"])
        #expect(model.setting?.enabled == false)

        // Cancelled: the switch stands where the setting stands.
        model.cancelAdoption()
        #expect(!model.isBound)

        await model.setBound(true)
        #expect(await model.adopt(try #require(model.adoption), values: []))
        #expect(model.isBound)
        #expect(model.setting?.enabled == true)
        #expect(model.foreign.map(\.value) == ["Börse \(mark)"])
        #expect(workspace.catalogs["seller"]?.enabled == true)

        #expect(await model.adoptForeign(["Börse \(mark)"]))
        #expect(model.foreign.isEmpty)

        await model.setBound(false)
        #expect(model.setting?.enabled == false)
        await model.setOwnSetting(false)
        #expect(model.setting?.collectionSpecific == false)
    }

    @Test func aForeignValueCanBeReplaced() async throws {
        await model.select("buyer")
        await model.setOwnSetting(true)
        #expect(await model.add("Märklin \(mark)", everywhere: false))
        let id = try await record("buyer", "Märklín-\(mark)")
        await model.setBound(true)
        #expect(await model.adopt(try #require(model.adoption), values: []))
        let foreign = try #require(model.foreign.first)
        #expect(await model.replace(foreign, by: "Märklin \(mark)"))
        #expect(try await workspace.kernel.detail(id).item.text("buyer") == "Märklin \(mark)")
        #expect(model.foreign.isEmpty)
    }

    /// An entry „for everywhere“ would be added and stay invisible.
    @Test(arguments: CatalogScope.allCases)
    func whatIsAddedIsVisibleInEveryScope(scope: CatalogScope) async throws {
        await model.select("sale_status")
        await model.setOwnSetting(true)
        await model.setScope(scope)
        #expect(model.setting?.scope == scope)
        #expect(await model.add("Neu \(mark)", everywhere: scope != .collection))
        #expect(try entry("Neu \(mark)").origin == (scope == .collection ? .collection : .global))
        _ = try await record("sale_status", "Alt \(mark)")
        await model.offerExisting()
        #expect(await model.adopt(try #require(model.adoption), values: ["Alt \(mark)"]))
        #expect(model.entries.contains { $0.value == "Alt \(mark)" })
        await model.setOwnSetting(false)
    }

    @Test func aFileShowsWhatItWouldDoBeforeItDoesIt() async throws {
        await model.select("decoder_type")
        #expect(await model.add("LokPilot \(mark)", everywhere: true))
        let path = try temporaryFile("kataloge.csv")
        #expect(await model.export(to: path))
        await model.askDelete(try entry("LokPilot \(mark)"))
        #expect(!model.entries.contains { $0.value == "LokPilot \(mark)" })

        await model.preview(path)
        let file = try #require(model.fileImport)
        #expect(file.report.imported >= 1)
        #expect(!model.entries.contains { $0.value == "LokPilot \(mark)" })
        #expect(await model.importFile(file))
        #expect(model.fileImport == nil)
        #expect(model.entries.contains { $0.value == "LokPilot \(mark)" })
    }

    @Test func aDuplicateIsAnErrorOfTheCore() async throws {
        await model.select("interface")
        #expect(await model.add("NEM \(mark)", everywhere: true))
        #expect(await model.add("nem \(mark)", everywhere: true) == false)
        #expect(model.activity.error?.code.hasPrefix("EBV-") == true)
    }
}
