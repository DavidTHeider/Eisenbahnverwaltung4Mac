import AppKit
import Foundation
import Testing

@testable import Eisenbahnverwaltung

/// ⌘⌫ in a text field deletes text. A click on the bin never does.
@MainActor @Suite struct DeleteKeyTests {
    private func key(_ code: UInt16, _ flags: NSEvent.ModifierFlags) -> NSEvent? {
        .keyEvent(
            with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: 0, context: nil,
            characters: "", charactersIgnoringModifiers: "", isARepeat: false, keyCode: code)
    }

    @Test func onlyTheShortcutMeansText() {
        #expect(FirstResponder.isDeleteShortcut(key(51, .command)))
        #expect(!FirstResponder.isDeleteShortcut(key(51, [])))
        // Return on the menu item, a click on the button.
        #expect(!FirstResponder.isDeleteShortcut(key(36, .command)))
        #expect(!FirstResponder.isDeleteShortcut(nil))
        #expect(
            !FirstResponder.isDeleteShortcut(
                .mouseEvent(
                    with: .leftMouseUp, location: .zero, modifierFlags: .command, timestamp: 0, windowNumber: 0,
                    context: nil, eventNumber: 0, clickCount: 1, pressure: 0)))
    }
}

/// The shared state against the real core.
@MainActor @Suite(.serialized) struct WorkspaceTests {
    let kernel: Kernel
    let workspace: WorkspaceModel

    init() async throws {
        kernel = try RealKernel.shared.get()
        workspace = WorkspaceModel(kernel: kernel)
        let fresh = try await kernel.createCollection(name: "Test \(UUID().uuidString.prefix(8))", description: nil)
        await workspace.start()
        #expect(workspace.error == nil)
        #expect(workspace.isReady)
        await workspace.openCollection(fresh.id)
        #expect(workspace.collectionId == fresh.id && workspace.items.isEmpty)
    }

    private func create(_ name: String) async throws {
        let before = workspace.total
        workspace.createRecord()
        #expect(await eventually { workspace.total == before + 1 && workspace.draft != nil })
        workspace.draft?.field("name")?.text = name
        #expect(await workspace.save())
    }

    @Test func aNewRecordSurvivesSavingAndReading() async throws {
        try await create("BR 01 1102")
        let draft = try #require(workspace.draft)
        draft.field("purchase_price")?.text = "1.249,90"
        draft.field("purchase_date")?.text = "1.3.2024"
        draft.field("inventory_number")?.text = "L-001"
        #expect(workspace.isDirty)
        #expect(await workspace.save())
        #expect(!workspace.isDirty)
        #expect(workspace.status.hasSuffix(t("Gespeichert")))
        // „Saved“ next to „unsaved changes“ would be a contradiction.
        draft.field("seller")?.text = "Flohmarkt"
        #expect(!workspace.status.contains(t("Gespeichert")))
        draft.undo()

        let item = try await kernel.detail(draft.itemId).item
        #expect(item.name == "BR 01 1102")
        #expect(item.number("purchase_price") == 1249.9)
        #expect(item.text("purchase_date") == "2024-03-01")
        // Dictionary keys must not be converted on their way in.
        #expect(item.text("inventory_number") == "L-001")
        #expect(draft.field("purchase_price")?.text == "1249,90")
        #expect(draft.field("purchase_date")?.text == "01.03.2024")
    }

    @Test func anUnreadableNumberIsNotSavedAndNamesItsTab() async throws {
        try await create("V 200")
        let draft = try #require(workspace.draft)
        draft.field("purchase_price")?.text = "viel"
        #expect(await workspace.save() == false)
        #expect(draft.field("purchase_price")?.problem != nil)
        #expect(draft.problemGroups.count == 1)
        draft.field("purchase_price")?.text = "12"
        #expect(draft.field("purchase_price")?.problem == nil)
    }

    @Test func theCursorGoesWhereItIsNeeded() async throws {
        workspace.createRecord()
        #expect(await eventually { workspace.draft?.wantsFocus == "name" })
        let draft = try #require(workspace.draft)
        draft.wantsFocus = nil
        draft.field("sale_date")?.text = "31.02.2026"
        draft.field("purchase_price")?.text = "viel"
        #expect(await workspace.save() == false)
        // The first one in the order of the form.
        #expect(draft.wantsFocus == "purchase_price")
        draft.field("purchase_price")?.text = "12"
        #expect(draft.wantsFocus == nil)
    }

    /// From the wish list to a purchase to a sale: the price is what is missing.
    @Test func changingTheAreaLeadsToThePrice() async throws {
        let id = try await workspace.kernel.createItem(
            in: workspace.collectionId, area: .wanted, fields: ["name": "Drehscheibe"]
        ).id
        await workspace.reload()
        workspace.requestSelect(id)
        #expect(await eventually { workspace.draft?.itemId == id })
        workspace.changeArea(.collection, copy: false)
        #expect(await eventually { workspace.draft?.wantsFocus == "purchase_price" })
        #expect(workspace.message.contains("Drehscheibe"))
        workspace.draft?.field("purchase_price")?.text = "80"
        #expect(await workspace.save())
        workspace.changeArea(.sales, copy: false)
        #expect(await eventually { workspace.draft?.wantsFocus == "sale_price" })
        // Back again: the purchase price is there already.
        workspace.changeArea(.collection, copy: false)
        #expect(await eventually { workspace.detail?.item.area == .collection })
        #expect(await eventually { workspace.message.contains(Area.collection.label) })
        #expect(workspace.draft?.wantsFocus == nil)
    }

    /// With several collections, the one last worked with opens again.
    @Test func theLastOpenCollectionComesBack() async throws {
        var opened: [Int] = []
        workspace.collectionOpened = { opened.append($0) }
        let other = try await kernel.createCollection(name: "Zuletzt", description: nil)
        await workspace.openCollection(other.id)
        #expect(opened == [other.id])

        let next = WorkspaceModel(kernel: kernel)
        await next.start(preferring: other.id)
        #expect(next.collectionId == other.id)
        #expect(next.query.collectionId == other.id)
        // One that is gone: back to the usual one.
        await next.start(preferring: -1)
        #expect(next.isReady)
        #expect(next.collection != nil)
    }

    /// A right click means the record under the pointer, not the marked one.
    @Test func anActionReachesTheRecordItWasChosenFor() async throws {
        try await create("A")
        let first = try #require(workspace.selectedId)
        try await create("B")
        var reached: [Int?] = []
        workspace.withRecord(first) { reached.append(workspace.selectedId) }
        #expect(await eventually { reached == [first] })

        workspace.draft?.field("series")?.text = "ungespeichert"
        workspace.withRecord(first) { reached.append(workspace.selectedId) }
        #expect(reached == [first, first], "the marked record needs no question")
    }

    @Test func aSearchDoesNotKeepOldNews() async throws {
        try await create("BR 01")
        #expect(!workspace.message.isEmpty)
        await workspace.setText("br")
        #expect(workspace.message.isEmpty)
    }

    @Test func aRenamedRecordHasANewPlaceInTheList() async throws {
        try await create("A")
        try await create("B")
        #expect(workspace.selectedPosition == 1)
        workspace.draft?.field("name")?.text = "0"
        #expect(await workspace.save())
        #expect(workspace.selectedPosition == 0)
    }

    @Test func undoGoesBackInStretchesOfWorkAndAcrossSaving() async throws {
        try await create("E 94")
        let draft = try #require(workspace.draft)
        let maker = try #require(draft.field("manufacturer"))
        maker.text = "M"
        maker.text = "Mä"
        draft.endStep()
        maker.text = "Roco"
        #expect(await workspace.save())
        draft.undo()
        #expect(maker.text == "Mä")
        #expect(workspace.isDirty)
        draft.undo()
        #expect(maker.text == "")
        draft.redo()
        draft.redo()
        #expect(maker.text == "Roco")
        #expect(!workspace.isDirty)
    }

    @Test func leavingWithUnsavedChangesAsksFirst() async throws {
        try await create("Eins")
        try await create("Zwei")
        let second = try #require(workspace.selectedId)
        let first = try #require(workspace.items.first { $0.id != second }?.id)
        workspace.draft?.field("name")?.text = "Zwei geändert"
        workspace.requestSelect(first)
        #expect(workspace.pending != nil)
        #expect(workspace.selectedId == second)
        workspace.cancelPending()
        #expect(workspace.draft?.field("name")?.text == "Zwei geändert")

        workspace.requestSelect(first)
        // The dialog is gone, and has said so, before its button gets going.
        let question = try #require(workspace.pending)
        workspace.cancelPending()
        await workspace.save(andThen: question)
        #expect(await eventually { workspace.selectedId == first && !workspace.isBusy })
        #expect(workspace.items.contains { $0.name == "Zwei geändert" })
    }

    @Test func afterDeletingTheNeighbourIsSelected() async throws {
        for name in ["A", "B", "C"] { try await create(name) }
        let middle = try #require(workspace.items.first { $0.name == "B" })
        workspace.requestSelect(middle.id)
        #expect(await eventually { workspace.detail?.item.id == middle.id })
        await workspace.deleteSelected()
        #expect(workspace.detail?.item.name == "C")
        #expect(workspace.total == 2)
        #expect(try await kernel.trash(of: workspace.collectionId).map(\.name) == ["B"])
    }

    /// The form must never show one record while the list marks another: the
    /// next click on „Löschen“ would hit the wrong one.
    @Test func aRecordThatCannotBeReadLeavesNoOtherOneInTheForm() async throws {
        // In this order: the highest id would be given out again as soon as it
        // is free, possibly to a test running at the same time.
        try await create("Verschwindet")
        let gone = try #require(workspace.selectedId)
        try await create("Bleibt")
        let stays = try #require(workspace.items.first { $0.id != gone }?.id)
        workspace.requestSelect(stays)
        #expect(await eventually { workspace.detail?.item.id == stays })
        try await kernel.deleteItem(gone)
        try await kernel.purgeItem(gone)
        workspace.requestSelect(gone)
        #expect(await eventually { workspace.error != nil })
        #expect(workspace.detail == nil)
        #expect(workspace.draft == nil)
        workspace.requestSelect(stays)
        #expect(await eventually { workspace.detail?.item.id == stays })
        #expect(workspace.error == nil)
    }

    @Test func aNewRecordIsVisibleAlthoughTheSearchWouldHideIt() async throws {
        try await create("Krokodil")
        await workspace.setText("Krokodil")
        try await create("Schienenzeppelin")
        #expect(workspace.query.text == nil)
        #expect(workspace.items.count == 2)
    }

    @Test func searchAndFilterNarrowDown() async throws {
        try await create("BR 44")
        workspace.draft?.field("manufacturer")?.text = "Roco"
        #expect(await workspace.save())
        try await create("BR 50")
        await workspace.setFilter("manufacturer", "Roco")
        #expect(workspace.items.map(\.name) == ["BR 44"])
        await workspace.showAll()
        #expect(workspace.total == 2)
        await workspace.setText("br 5")
        #expect(workspace.items.map(\.name) == ["BR 50"])
    }

    @Test(arguments: Area.allCases) func everyAreaComesBackAsItWasSent(area: Area) async throws {
        let created = try await kernel.createItem(in: workspace.collectionId, area: area, fields: ["name": "X"])
        #expect(created.area == area)
        await workspace.setArea(area)
        #expect(workspace.items.map(\.area) == [area])
        #expect(workspace.error == nil)
    }

    /// „Übernehmen“ below a field: a value nobody is offered afterwards would
    /// leave the field as foreign as before.
    @Test(arguments: CatalogScope.allCases)
    func anAdoptedValueIsOfferedInEveryScope(scope: CatalogScope) async throws {
        let value = "Wert \(UUID().uuidString.prefix(8))"
        try await kernel.setCatalogSetting("seller", in: workspace.collectionId, enabled: true, scope: scope)
        await workspace.adoptIntoCatalog("seller", value)
        #expect(workspace.error == nil)
        let entry = try #require(workspace.catalogs["seller"]?.entries.first { $0.value == value })
        #expect(entry.origin == (scope == .collection ? .collection : .global))
    }

    @Test func anErrorOfTheCoreArrivesInBothLanguages() async throws {
        do {
            _ = try await kernel.detail(-1)
            Issue.record("a record that does not exist was found")
        } catch let error as UserError {
            #expect(error.code.hasPrefix("EBV-"))
            #expect(!error.remedy.isEmpty)
            #expect(error.messageEn != nil)
        }
    }
}
