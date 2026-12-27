import AppKit
import Foundation
import Testing

@testable import Eisenbahnverwaltung

/// Media, workshop, trains and layouts of one record, against the real core.
@MainActor @Suite(.serialized) struct RecordsTests {
    let app: AppModel
    let item: Int
    let folder: URL

    var kernel: Kernel { app.kernel }
    var workspace: WorkspaceModel { app.workspace }

    init() async throws {
        // The last run may have left English behind.
        if Language.shared.isEnglish { Language.shared.choice = .german }
        let kernel = try RealKernel.shared.get()
        app = AppModel(kernel: kernel)
        let fresh = try await kernel.createCollection(name: "Test \(UUID().uuidString.prefix(8))", description: nil)
        item = try await kernel.createItem(
            in: fresh.id, area: .collection, fields: ["name": "BR 01", "operating_hours": 34]
        ).id
        folder = FileManager.default.temporaryDirectory.appendingPathComponent("anhang-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let workspace = app.workspace
        let wanted = item
        await workspace.start()
        workspace.requestCollection(fresh.id)
        #expect(await eventually { workspace.detail?.item.id == wanted })
    }

    private func file(_ name: String) throws -> AttachmentSource {
        let url = folder.appendingPathComponent(name)
        try Self.png().write(to: url)
        return .file(url.path)
    }

    private static func png() throws -> Data { try #require(bitmap().representation(using: .png, properties: [:])) }
    private static func tiff() throws -> Data { try #require(bitmap().tiffRepresentation) }
    private static func bitmap() throws -> NSBitmapImageRep {
        try #require(
            NSBitmapImageRep(
                bitmapDataPlanes: nil, pixelsWide: 4, pixelsHigh: 3, bitsPerSample: 8, samplesPerPixel: 4,
                hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0))
    }

    /// `#require` cannot call something that changes what it is called on.
    private func filled<Value>(_ value: Value?) throws -> Value { try #require(value) }

    private var detail: ItemDetail { get throws { try #require(workspace.detail) } }

    // MARK: Start

    @Test func aLargeCollectionCanBeUsedAfterItsFirstPage() async throws {
        let large = try await kernel.createCollection(name: "Groß \(UUID().uuidString.prefix(8))", description: nil)
        let count = WorkspaceModel.firstPage + 20
        for number in 1...count {
            _ = try await kernel.createItem(in: large.id, area: .collection, fields: ["name": .string("Nr. \(number)")])
        }
        var usable: (ready: Bool, shown: Int, total: Int, opened: Bool)?
        await workspace.start(preferring: large.id) {
            usable = (workspace.isReady, workspace.items.count, workspace.total, workspace.draft != nil)
        }
        #expect(usable?.ready == true && usable?.opened == true)
        #expect(usable?.shown == WorkspaceModel.firstPage && usable?.total == count)
        #expect(workspace.isComplete && workspace.items.count == count)
    }

    // MARK: Media

    @Test func oneBadFileDoesNotStopTheOthersAndIsNamed() async throws {
        let media = MediaModel()
        let missing = AttachmentSource.file(folder.appendingPathComponent("weg.png").path)
        await media.add([try file("a.png"), try file("film.mov"), missing, try file("b.pdf")], in: app)
        #expect(try detail.images.map(\.originalFilename) == ["a.png"])
        #expect(try detail.documents.map(\.originalFilename) == ["b.pdf"])
        #expect(media.failures.map(\.name) == ["film.mov", "weg.png"])
        #expect(media.failures.allSatisfy { $0.error.code.hasPrefix("EBV-") && $0.error != .unexpected })
        #expect(workspace.message == "2 Anhänge hinzugefügt")
        #expect(!media.activity.isBusy)
    }

    @Test func aPastedPictureIsAttachedAndLeavesNoTemporaryFile() async throws {
        let media = MediaModel()
        let before = MediaModel.temporaryFolders()
        await media.add([.picture(try Self.tiff())], in: app)
        #expect(media.failures.isEmpty)
        let entry = try #require(try detail.images.first)
        #expect(entry.originalFilename == "Eingefügtes Bild.png")
        let path = try await kernel.mediaPath(.image, entry.id)
        let stored = try Data(contentsOf: URL(fileURLWithPath: path))
        #expect(stored.starts(with: [0x89, 0x50, 0x4E, 0x47]))
        #expect(MediaModel.temporaryFolders() == before)

        await media.add([.picture(Data("kein Bild".utf8))], in: app)
        #expect(media.failures.map(\.error.code) == ["EBV-MEDIA-0001"])
        #expect(MediaModel.temporaryFolders() == before)
    }

    @Test func thePasteboardGivesFilesBeforePictures() throws {
        let board = NSPasteboard(name: .init("test-\(UUID().uuidString)"))
        defer { board.releaseGlobally() }
        board.clearContents()
        board.setString("nur Text", forType: .string)
        #expect(AttachmentSource.read(from: board).isEmpty)

        let picture = try Self.png()
        board.clearContents()
        board.setData(picture, forType: .png)
        #expect(AttachmentSource.read(from: board) == [.picture(picture)])

        // What the Finder copies: the file, and its icon as a picture.
        board.clearContents()
        let one = folder.appendingPathComponent("ü 1.png")
        let two = folder.appendingPathComponent("2.pdf")
        board.writeObjects([one as NSURL, two as NSURL])
        #expect(AttachmentSource.read(from: board) == [.file(one.path), .file(two.path)])

        // An address on the web is no file.
        board.clearContents()
        board.writeObjects([try #require(NSURL(string: "https://example.org/a.png"))])
        #expect(AttachmentSource.read(from: board).isEmpty)
    }

    @Test func theMainPictureStandsFirstAndTheOthersCanBeMoved() async throws {
        let media = MediaModel()
        await media.add(try ["a.png", "b.png", "c.png", "d.png"].map(file), in: app)
        #expect(try detail.mainImage?.originalFilename == "a.png")
        #expect(try media.others(.image, in: detail).map(\.originalFilename) == ["b.png", "c.png", "d.png"])

        // By drag: d in front of b.
        await media.move(.image, from: [2], to: 0, in: app)
        #expect(try media.others(.image, in: detail).map(\.originalFilename) == ["d.png", "b.png", "c.png"])
        // By menu: b one down.
        let b = try #require(try detail.images.first { $0.originalFilename == "b.png" })
        await media.move(b, by: 1, in: app)
        #expect(try media.others(.image, in: detail).map(\.originalFilename) == ["d.png", "c.png", "b.png"])
        #expect(media.canMove(b, by: 1, in: try detail) == false)

        await media.makeMain(b, in: app)
        #expect(try detail.mainImage?.originalFilename == "b.png")
        #expect(try detail.images.filter(\.isPrimary).count == 1)
        #expect(workspace.primaryImages[item] == b.id)
        #expect(media.activity.error == nil)
    }

    @Test func renamingAndRemovingWorkForBothKinds() async throws {
        let media = MediaModel()
        await media.add([try file("a.png"), try file("b.pdf")], in: app)
        for entry in try detail.images + detail.documents {
            await media.rename(entry, to: "  Rechnung ", in: app)
        }
        #expect(try (detail.images + detail.documents).map(\.label) == ["Rechnung", "Rechnung"])
        await media.rename(try #require(try detail.images.first), to: " ", in: app)
        #expect(try detail.images.first?.label == "a.png")

        // Pictures and documents count for themselves: same number, two things.
        let image = try #require(try detail.images.first)
        let document = try #require(try detail.documents.first)
        #expect(image.key != MediaKey(kind: .document, id: image.id))
        let path = try await kernel.mediaPath(.image, image.id)
        await media.remove(image, in: app)
        #expect(try detail.images.isEmpty)
        #expect(!FileManager.default.fileExists(atPath: path))
        #expect(try detail.documents == [document])
    }

    @Test func aFileThatIsGoneIsMissingOnlyForItself() async throws {
        let media = MediaModel()
        await media.add([try file("a.png"), try file("b.pdf")], in: app)
        let image = try #require(try detail.images.first)
        try FileManager.default.removeItem(atPath: try await kernel.mediaPath(.image, image.id))
        await workspace.refreshDetail()
        #expect(try detail.isMissing(image))
        #expect(try detail.isMissing(try #require(try detail.documents.first)) == false)
        #expect(await media.url(of: image, in: app) == nil)
        #expect(media.activity.error?.code == "EBV-MEDIA-0003")
    }

    /// The view must not change behind the question whether to save.
    @Test func openingARecordElsewhereWaitsForTheAnswer() async throws {
        let other = try await kernel.createItem(in: workspace.collectionId, area: .collection, fields: ["name": "E 94"])
        await workspace.reload()
        workspace.view = .list
        workspace.draft?.field("name")?.text = "Halb getippt"

        workspace.open(other.id, in: .dataSheet)

        #expect(workspace.pending != nil)
        #expect(workspace.view == .list)
        let question = try #require(workspace.pending)
        await workspace.discard(andThen: question)
        #expect(workspace.selectedId == other.id)
        #expect(workspace.view == .dataSheet)
    }

    @Test func attachmentsStayWithTheRecordTheyWereDroppedOn() async throws {
        let other = try await kernel.createItem(in: workspace.collectionId, area: .collection, fields: ["name": "E 94"])
        await workspace.reload()
        let media = MediaModel()
        let things = try ["a.png", "b.png"].map(file)
        async let adding: Void = media.add(things, in: app)
        workspace.requestSelect(other.id)
        await adding
        let workspace = workspace
        #expect(await eventually { workspace.detail?.item.id == other.id })
        #expect(try await kernel.detail(item).images.count == 2)
        #expect(try await kernel.detail(other.id).images.isEmpty)
    }

    // MARK: Workshop

    @Test func theOfferedKindsAreThoseOfTheCore() async throws {
        #expect(try await kernel.maintenanceKinds() == MaintenanceDraft.usualKinds)
    }

    @Test func aSparePartComesBackAsItWasEntered() async throws {
        var draft = SparePartDraft()
        let refused = draft.collect()
        #expect(refused == nil)
        #expect(draft.problems.keys.sorted { "\($0)" < "\($1)" } == [.name])
        draft.name = " Haftreifen "
        draft.number = "7154"
        for wrong in ["", "0", "1,5", "zwei", "-3", "99999999999999999999999"] {
            draft.quantity = wrong
            let refused = draft.collect()
            #expect(refused == nil, "\(wrong)")
            #expect(draft.problems[.quantity] != nil)
        }
        draft.quantity = "8"
        try await draft.save(try filled(draft.collect()), to: item, in: workspace)
        let part = try #require(try detail.spareParts.first)
        #expect(part.name == "Haftreifen")
        #expect(part.partNumber == "7154")
        #expect(part.manufacturer == nil)
        #expect(part.quantity == 8)

        var change = SparePartDraft(part)
        #expect(change.quantity == "8")
        change.quantity = "6"
        change.notes = "Schublade 3"
        try await change.save(try filled(change.collect()), to: item, in: workspace)
        #expect(try detail.spareParts.map(\.quantity) == [6])
        #expect(try detail.spareParts.first?.notes == "Schublade 3")

        try await SparePartDraft.remove(part, in: workspace)
        #expect(try detail.spareParts.isEmpty)
    }

    @Test func maintenanceIsAddedUpAndCountsTheHours() async throws {
        var draft = MaintenanceDraft()
        #expect(draft.date == Format.date(Dates.today))
        draft.title = "Getriebe geölt"
        draft.date = "1.3.2024"
        draft.cost = "12,40"
        draft.hours = "30"
        try await draft.save(try filled(draft.collect()), to: item, in: workspace)
        var own = MaintenanceDraft()
        own.kind = MaintenanceDraft.ownKind
        own.title = "Neu lackiert"
        own.date = ""
        own.cost = "24.50"
        let refused = own.collect()
        #expect(refused == nil)
        #expect(own.problems[.kind] != nil)
        own.customKind = "Lackierung"
        try await own.save(try filled(own.collect()), to: item, in: workspace)

        let events = try detail.maintenance
        #expect(events.map(\.eventType) == ["Wartung", "Lackierung"])
        #expect(events.map(\.eventDate) == ["2024-03-01", nil])
        #expect(events.map(\.operatingHours) == [30, nil])
        #expect(try abs(detail.maintenanceCost - 36.9) < 0.001)
        let intervals = try await kernel.maintenanceIntervals(of: item)
        #expect(intervals == [ServiceInterval(eventType: "Wartung", hours: 4, since: "2024-03-01")])

        // A kind of one's own comes back into its own field.
        let again = MaintenanceDraft(events[1])
        #expect(again.kind == MaintenanceDraft.ownKind)
        #expect(again.customKind == "Lackierung")
        var first = MaintenanceDraft(events[0])
        #expect(first.cost == "12,40")
        first.cost = ""
        try await first.save(try filled(first.collect()), to: item, in: workspace)
        #expect(try detail.maintenanceCost == 24.5)

        try await MaintenanceDraft.remove(events[0], in: workspace)
        #expect(try detail.maintenance.map(\.title) == ["Neu lackiert"])
    }

    @Test func whatIsNotReadableIsNamedAndNotGuessed() async throws {
        var draft = MaintenanceDraft()
        draft.date = "31.2.2024"
        draft.cost = "viel"
        draft.hours = "-1"
        let refused = draft.collect()
        #expect(refused == nil)
        #expect(Set(draft.problems.keys) == [.title, .date, .cost, .hours])
        draft.cost = "-5"
        _ = draft.collect()
        #expect(draft.problems[.cost] == t("Ein Betrag unter null ergibt keine Kosten."))
    }

    /// Entries from the old application carry whatever was written there.
    @Test func anOldWordingOfTheDateSurvivesAChangeElsewhere() async throws {
        try await kernel.addMaintenance(
            to: item, MaintenanceFields(title: "Umbau", eventDate: "Frühjahr 1998"))
        await workspace.refreshDetail()
        var draft = MaintenanceDraft(try #require(try detail.maintenance.first))
        draft.notes = "neu"
        let fields = try filled(draft.collect())
        #expect(fields.eventDate == "Frühjahr 1998")
    }

    // MARK: Trains and layouts

    @Test func aTrainCanBeCreatedJoinedAndLeft() async throws {
        let model = TrainMembershipModel()
        await model.load(item, in: workspace)
        #expect(model.isLoaded && model.mine.isEmpty && model.available.isEmpty)
        #expect(await model.create(name: "Rheingold", description: "1962", for: item, in: workspace))
        #expect(model.mine.map(\.name) == ["Rheingold"])
        let train = try #require(model.mine.first)
        #expect(try await kernel.trainItems(train.id).map(\.id) == [item])

        await model.leave(train, item, in: workspace)
        #expect(model.mine.isEmpty)
        #expect(model.available == [train])
        await model.join(train, item, in: workspace)
        #expect(model.mine == [train])
        #expect(model.available.isEmpty)

        model.open(train, in: workspace)
        #expect(workspace.view == .trains)
        #expect(workspace.openTrain == train.id)
        #expect(await model.create(name: " ", description: "", for: item, in: workspace) == false)
        #expect(model.activity.error?.code.hasPrefix("EBV-TRAIN") == true)
    }

    @Test func aPieceIsAssignedToALayoutWithRoleAndQuantity() async throws {
        let model = LayoutMembershipModel()
        await model.load(item, in: workspace)
        var draft = LayoutAssignmentDraft(layouts: model.all)
        #expect(draft.target == .new)
        draft.quantity = "12x"
        let refused = draft.collect()
        #expect(refused == nil)
        #expect(Set(draft.problems.keys) == [.name, .quantity])

        draft.newName = "Kellerbahn"
        draft.quantity = "12"
        draft.note = "aus der blauen Kiste"
        #expect(await model.assign(try filled(draft.collect()), item, in: workspace))
        let layout = try #require(model.mine.first?.layout)
        let contents = try await kernel.layoutContents(layout.id)
        #expect(contents.map(\.quantity) == [12])
        #expect(contents.map(\.notes) == ["aus der blauen Kiste"])

        // The only layout there is needs no choosing; the same role adds up.
        var more = LayoutAssignmentDraft(layouts: model.all)
        #expect(more.target == .existing(layout.id))
        more.quantity = "4"
        #expect(model.alreadyThere(more) == 12)
        #expect(await model.assign(try filled(more.collect()), item, in: workspace))
        #expect(model.mine.map(\.quantity) == [16])
        for role in [LayoutRole.planned, .missing] {
            var next = LayoutAssignmentDraft(layouts: model.all)
            next.role = role
            #expect(await model.assign(try filled(next.collect()), item, in: workspace))
        }
        #expect(Set(model.mine.map(\.role)) == Set(LayoutRole.allCases))

        await model.release(try #require(model.mine.first { $0.role == .installed }), item, in: workspace)
        #expect(Set(model.mine.map(\.role)) == [.planned, .missing])
        model.open(layout, in: workspace)
        #expect(workspace.view == .layouts)
        #expect(workspace.openLayout == layout.id)
    }

    /// The core adds up when asked twice, so a double click must not ask twice.
    @Test func aDoubleClickAssignsOnce() async throws {
        let model = LayoutMembershipModel()
        let layout = try await kernel.createLayout(in: workspace.collectionId, LayoutFields(name: "Anlage"))
        await model.load(item, in: workspace)
        var draft = LayoutAssignmentDraft(layouts: model.all)
        let assignment = try filled(draft.collect())
        let first = Task { await model.assign(assignment, item, in: workspace) }
        let second = Task { await model.assign(assignment, item, in: workspace) }
        _ = await (first.value, second.value)
        #expect(try await kernel.layoutContents(layout.id).map(\.quantity) == [1])
    }
}
