import CoreImage
import Foundation
import PDFKit
import SwiftUI
import Testing

@testable import Eisenbahnverwaltung

/// Prices, statistics, data sheet, stock, duplicates and labels against the
/// real core.
@MainActor @Suite(.serialized) struct OverviewsTests {
    let kernel: Kernel
    let workspace: WorkspaceModel

    init() async throws {
        // The stored choice may be a leftover of an English snapshot run.
        Language.shared.choice = .german
        kernel = try RealKernel.shared.get()
        workspace = WorkspaceModel(kernel: kernel)
        let fresh = try await kernel.createCollection(name: "Test \(UUID().uuidString.prefix(8))", description: nil)
        await workspace.start()
        await workspace.openCollection(fresh.id)
        #expect(workspace.collectionId == fresh.id && workspace.items.isEmpty)
    }

    @discardableResult
    private func create(_ name: String, _ fields: [String: JSONValue] = [:]) async throws -> Int {
        try await kernel.createItem(
            in: workspace.collectionId, area: .collection, fields: fields.merging(["name": .string(name)]) { $1 }
        ).id
    }

    // MARK: Prices

    @Test func sumsAreExactAndNameTheirGaps() async throws {
        try await create("A", ["purchase_price": 0.1, "collector_value": 10])
        try await create("B", ["purchase_price": 0.2])
        try await create("C")
        await workspace.reload()
        let paid = PriceSum(workspace.items.map(\.purchasePrice))
        #expect(paid == PriceSum(total: 0.3, missing: 1))
        #expect(PriceSum(workspace.items.map(\.collectorValue)) == PriceSum(total: 10, missing: 2))
        #expect(PriceSum(workspace.items.map(\.salePrice)) == PriceSum(total: 0, missing: 3))
    }

    @Test func sortingByPriceIsKnownToTheCore() async throws {
        try await create("Teuer", ["purchase_price": 100])
        try await create("Billig", ["purchase_price": 9])
        for field in PriceColumn.allCases.map(\.rawValue) {
            await workspace.setSort([Sorting(field: field, descending: false)])
            #expect(workspace.error == nil)
        }
        await workspace.setSort([Sorting(field: "purchase_price", descending: false)])
        #expect(workspace.items.map(\.name) == ["Billig", "Teuer"])
    }

    // MARK: Statistics

    @Test func theDistributionAddsUpAndFilters() async throws {
        try await create("A", ["manufacturer": "Roco", "collector_value": 100])
        try await create("B", ["manufacturer": " Roco ", "collector_value": 50])
        try await create("C", ["manufacturer": "Piko"])
        try await create("D")
        await workspace.reload()
        let fields = try await kernel.statistics(workspace.query).map(Distribution.init)
        let makers = try #require(fields.first { $0.field == "manufacturer" })
        #expect(makers.groups.map(\.value) == ["Roco", "", "Piko"])
        #expect(makers.groups.map(\.count) == [2, 1, 1])
        #expect(makers.share(of: makers.groups[0]) == 0.5)
        #expect(makers.groups[0].collectorValue == 150)

        await workspace.toggleFilter("manufacturer", "Roco")
        #expect(workspace.items.map(\.name) == ["A", "B"])
        #expect(workspace.isFiltered("manufacturer", "Roco"))
        await workspace.toggleFilter("manufacturer", "Roco")
        #expect(workspace.total == 4)
    }

    @Test func whatIsMissingCanBeFilteredFor() async throws {
        try await create("Ohne")
        try await create("Mit", ["manufacturer": "Roco"])
        await workspace.reload()
        await workspace.toggleFilter("manufacturer", "")
        #expect(workspace.items.map(\.name) == ["Ohne"])
        #expect(workspace.query.filters.map(\.shown) == [t("ohne Angabe")])
        await workspace.toggleFilter("manufacturer", "")
        #expect(workspace.total == 2)
    }

    // MARK: Data sheet

    private func sheet(_ id: Int, prices: Bool = true) async throws -> DataSheet {
        DataSheet(
            detail: try await kernel.detail(id), trains: try await kernel.trains(ofItem: id), showsPrices: prices,
            caption: workspace.caption)
    }

    private func fullRecord() async throws -> Int {
        let id = try await create(
            "BR 01 1102",
            [
                "inventory_number": "L-001", "year_built": 1940, "length_mm": 1280.5, "purchase_price": 1429,
                "seller": "Börse", "purchase_date": "2019-11-23", "decoder_cvs": "CV1 = 12\nCV3 = 18",
                "notes": "Eine Notiz",
            ])
        try await kernel.addSparePart(
            to: id, SparePartFields(name: "Haftreifen", partNumber: "7153", manufacturer: nil, quantity: 4))
        try await kernel.addMaintenance(
            to: id, MaintenanceFields(title: "Geölt", eventDate: "2026-09-12", cost: 12.4))
        let train = try await kernel.createTrain(in: workspace.collectionId, name: "D 142", description: "um 1960")
        try await kernel.attach(item: id, toTrain: train.id)
        return id
    }

    @Test func theSheetHoldsEveryFilledFieldAndNoEmptyOne() async throws {
        let sheet = try await sheet(fullRecord())
        let rows = sheet.sections.flatMap(\.rows)
        #expect(sheet.title == "BR 01 1102")
        #expect(rows.first { $0.label == workspace.caption("year_built") }?.value == "1940")
        #expect(rows.first { $0.label == workspace.caption("length_mm") }?.value == "1.280,5")
        #expect(rows.first { $0.label == workspace.caption("purchase_date") }?.value == "23.11.2019")
        #expect(rows.first { $0.label == "Haftreifen (7153)" }?.value == "4 Stück")
        #expect(rows.first { $0.label == "Wartung: Geölt" }?.value == "12.09.2026 · 12,40\u{a0}€")
        #expect(rows.first { $0.label == "D 142" }?.value == "um 1960")
        #expect(sheet.sections.first { $0.title == workspace.caption("decoder_cvs") }?.text == "CV1 = 12\nCV3 = 18")
        #expect(sheet.sections.first { $0.title == workspace.caption("notes") }?.text == "Eine Notiz")
        #expect(!rows.contains { $0.label == workspace.caption("manufacturer") })
    }

    @Test func withoutPricesTheSheetHoldsNoAmountAtAll() async throws {
        let sheet = try await sheet(fullRecord(), prices: false)
        let rows = sheet.sections.flatMap(\.rows)
        #expect(!rows.contains { $0.value.contains("€") })
        #expect(!rows.contains { $0.label == workspace.caption("seller") })
        #expect(rows.contains { $0.label == "Wartung: Geölt" && $0.value == "12.09.2026" })
    }

    @Test(arguments: [false, true]) func aLongSheetTakesSeveralPagesAndLosesNothing(landscape: Bool) async throws {
        let words = (1...1500).map { "Wort\($0)" }
        let id = try await create(
            String(repeating: "Langer Name ", count: 12).trimmed,
            [
                "notes": .string(words.joined(separator: " ")), "model_description": "Absatz eins\n\nAbsatz zwei",
                "seller": .string((1...120).map { "Haendler\($0)" }.joined(separator: " ")),
            ])
        let document = DataSheetPaper.document(try await sheet(id), picture: nil, landscape: landscape)
        #expect(document.pages.count > 1)
        let text = try #require(PDFDocument(data: Printing.pdf(document))?.string)
        let found = Set(text.split { !$0.isLetter && !$0.isNumber }.map(String.init))
        #expect(words.filter { !found.contains($0) } == [])
        #expect((1...120).filter { !found.contains("Haendler\($0)") } == [])
        #expect(found.contains("zwei"))
    }

    // MARK: Paper

    @Test func aTableOfTenThousandRowsIsLaidOutWithoutAWait() {
        let rows = (0..<10_000).map { ["Schnellzugwagen Nr. \($0)", "M-\($0)", "Fleischmann", "Personenwagen", "Sammlung"] }
        let time = ContinuousClock().measure {
            _ = PrintTable.document(title: "Liste", subtitle: "", headings: ["A", "B", "C", "D", "E"], rows: rows)
        }
        #expect(time < .seconds(2))
    }

    @Test(arguments: [4, 9]) func aPrintedTableLosesNothing(columns: Int) throws {
        func word(_ row: Int, _ column: Int, _ part: Int) -> String { "z\(row)s\(column)w\(part)" }
        let rows = (0..<70).map { row in
            (0..<columns).map { column in
                column == columns - 1 ? "1.234,56 €" : (0..<(row % 9 + 1)).map { word(row, column, $0) }.joined(separator: " ")
            }
        }
        let document = PrintTable.document(
            title: "Tabelle", subtitle: "", headings: (0..<columns).map { "Kopf\($0)" }, rows: rows,
            trailing: [columns - 1], footer: ["Summe"] + Array(repeating: "", count: columns - 2) + ["86.419,20 €"])
        let pdf = try #require(PDFDocument(data: Printing.pdf(document)))
        let text = try #require(pdf.string)
        let found = Set(text.split(whereSeparator: \.isWhitespace).map(String.init))
        let wanted = rows.flatMap { $0.dropLast().flatMap { $0.split(separator: " ").map(String.init) } }
        #expect(wanted.filter { !found.contains($0) } == [])
        #expect(found.contains("86.419,20"))
        for index in 0..<pdf.pageCount { #expect(pdf.page(at: index)?.string?.contains("Kopf0") == true) }
    }

    @Test func manyPagesLeaveTheWindowAliveAndCanBeStopped() async throws {
        let document = PrintDocument(title: "Lang", pages: (1...60).map { AnyView(Text(verbatim: "Blatt \($0)")) })
        let preparation = PrintPreparation()
        let whole = try #require(await preparation.pdf(document))
        #expect(PDFDocument(data: whole)?.pageCount == 60)
        #expect(!preparation.isRunning)

        let stopped = Task { await preparation.pdf(document) }
        // Only gets its turn if the pages let go of the main thread.
        while !preparation.isRunning || preparation.page < 5 { await Task.yield() }
        #expect(preparation.isRunning && preparation.count == 60 && preparation.page < 60)
        preparation.cancel()
        #expect(await stopped.value == nil)
        #expect(!preparation.isRunning)
    }

    @Test func headingsStayWithWhatFollows() {
        func block(_ height: CGFloat, heading: Bool = false, gap: Bool = false) -> PaperBlock {
            PaperBlock(height: height, keepsWithNext: heading, isGap: gap, view: AnyView(EmptyView()))
        }
        let pages = Paper.pages(
            [block(80), block(15, heading: true), block(10), block(90), block(15, gap: true), block(5)], height: 100)
        #expect(pages.map { $0.map(\.height) } == [[80], [15, 10], [90], [5]])
    }

    @Test func linesFitTheirWidthAndKeepEveryCharacter() {
        let long = String(repeating: "x", count: 400)
        #expect(Paper.lines(long, width: 100, size: 9).joined() == long)
        #expect(Paper.lines("a\n\nb", width: 100, size: 9) == ["a", "", "b"])
        #expect(Paper.lines("eins zwei", width: 1000, size: 9) == ["eins zwei"])
    }

    // MARK: Stock, duplicates, jumping

    @Test func stockCountsAPartOncePerModelAndFindsNameAndNumber() async throws {
        let first = try await create("BR 01")
        let second = try await create("BR 44")
        for (item, quantity) in [(first, 4), (first, 2), (second, 3)] {
            try await kernel.addSparePart(
                to: item, SparePartFields(name: "Haftreifen", partNumber: "7153", manufacturer: "Märklin", quantity: quantity))
        }
        try await kernel.addSparePart(to: second, SparePartFields(name: "Kurzkupplung", quantity: 2))
        let stock = try await kernel.sparePartStock(in: workspace.collectionId).map(StockRow.init)
        #expect(stock.map(\.quantity) == [9, 2])
        #expect(stock[0].uses.map(\.quantity) == [6, 3])
        #expect(Set(stock.map(\.id)).count == 2)
        #expect(stock.filter { $0.matches("715") }.map(\.name) == ["Haftreifen"])
        #expect(stock.filter { $0.matches("KUPPLUNG") }.map(\.name) == ["Kurzkupplung"])
        #expect(stock.filter { $0.matches(" ") }.count == 2)
        // Whatever stands in the row can be looked for, in any order.
        #expect(stock.filter { $0.matches("märklin haft") }.map(\.name) == ["Haftreifen"])
        #expect(stock.filter { $0.matches("br 44") }.count == 2)
        #expect(stock.filter { $0.matches("br 01") }.map(\.name) == ["Haftreifen"])
    }

    @Test func bothKindsOfDuplicatesArrive() async throws {
        try await create("A", ["inventory_number": "A-100", "manufacturer": "Roco", "article_number": "72"])
        try await create("B", ["inventory_number": "a-100", "manufacturer": "ROCO", "article_number": "72"])
        let groups = try await kernel.duplicates(in: workspace.collectionId)
        #expect(Set(groups.map(\.kind)) == [.inventoryNumber, .articleNumber])
        #expect(groups.first { $0.kind == .inventoryNumber }?.items.map(\.written) == ["A-100", "a-100"])
    }

    /// Stock and duplicates look at the whole collection, the hits may be
    /// narrower: the record must not be opened where nobody sees it.
    @Test func jumpingToAHiddenRecordShowsItAmongTheHits() async throws {
        try await create("Krokodil")
        let hidden = try await create("Zeppelin")
        await workspace.setText("Krokodil")
        #expect(workspace.items.map(\.name) == ["Krokodil"])
        workspace.view = .statistics
        workspace.jump(to: hidden)
        #expect(await eventually { workspace.detail?.item.id == hidden })
        #expect(workspace.items.contains { $0.id == hidden })
        #expect(workspace.view == .record)
    }

    // MARK: Labels

    @Test func theCodeHoldsTheTrimmedInventoryNumberAndNothingElse() {
        #expect(LabelCode.content(for: " L-001 ") == "L-001")
        #expect(LabelCode.content(for: nil) == nil)
        #expect(LabelCode.content(for: "   ") == nil)
        // The old labels had none here either: readers guess the encoding.
        #expect(LabelCode.content(for: "Ä-1") == nil)
        #expect(LabelCode.content(for: String(repeating: "9", count: 106)) != nil)
        #expect(LabelCode.content(for: String(repeating: "9", count: 107)) == nil)
    }

    @Test(arguments: LabelFormat.all) func thePrintedCodeCanBeReadBack(format: LabelFormat) async throws {
        try await create("BR 01 1102", ["inventory_number": "L-001", "storage_location": "Vitrine 1"])
        try await create("Ohne Nummer")
        await workspace.reload()
        let sheet = LabelSheet(items: workspace.items, format: format, skipped: 1)
        #expect(sheet.withCode == 1)
        let page = try #require(PDFDocument(data: Printing.pdf(sheet.document))?.page(at: 0))
        let image = try #require(
            page.thumbnail(of: CGSize(width: 1785, height: 2526), for: .mediaBox)
                .cgImage(forProposedRect: nil, context: nil, hints: nil))
        let detector = CIDetector(ofType: CIDetectorTypeQRCode, context: nil, options: nil)
        let found = detector?.features(in: CIImage(cgImage: image)).compactMap { ($0 as? CIQRCodeFeature)?.messageString }
        #expect(found == ["L-001"])
    }

    @Test func usedLabelsOnTheFirstSheetAreLeftOut() async throws {
        for number in 1...3 { try await create("Wagen \(number)") }
        await workspace.reload()
        let format = try #require(LabelFormat.all.last)
        let sheet = LabelSheet(items: workspace.items, format: format, skipped: format.perPage - 1)
        #expect(sheet.pages.count == 2)
        #expect(sheet.pages[0].compactMap(\.self).count == 1)
        #expect(sheet.pages[0].count == format.perPage)
        #expect(sheet.pages[1].compactMap(\.self).count == 2)
    }

    @Test func everyLabelFormatFitsOnThePaper() {
        for format in LabelFormat.all {
            let last = format.frame(at: format.perPage - 1)
            #expect(last.maxX <= PrintDocument.portrait.width + 1, "\(format.id)")
            #expect(last.maxY <= PrintDocument.portrait.height + 1, "\(format.id)")
        }
    }
}
