import Foundation

/// The three amounts of a record, in the order the users know.
enum PriceColumn: String, CaseIterable, Identifiable {
    case purchase = "purchase_price"
    case sale = "sale_price"
    case collector = "collector_value"

    var id: String { rawValue }

    var value: KeyPath<ItemSummary, Double?> {
        switch self {
        case .purchase: \.purchasePrice
        case .sale: \.salePrice
        case .collector: \.collectorValue
        }
    }
}

/// A sum that says how much is missing from it. A total that swallows gaps
/// reads like a complete valuation and is worse than none.
struct PriceSum: Equatable {
    let total: Double
    let missing: Int

    init(total: Double, missing: Int) {
        self.total = total
        self.missing = missing
    }

    init(_ values: [Double?]) {
        let known = values.compactMap(\.self)
        // Binary fractions leave remainders: 0.1 + 0.2 is not 0.3.
        total = (known.reduce(0, +) * 100).rounded() / 100
        missing = values.count - known.count
    }
}

/// How the hits spread over the values of one field.
struct Distribution: Identifiable, Equatable {
    let field: String
    let groups: [StatisticsGroup]
    let total: Int
    let largest: Int

    var id: String { field }

    init(_ field: StatisticsField) {
        self.field = field.field
        groups = field.groups
        total = field.groups.reduce(0) { $0 + $1.count }
        largest = field.groups.map(\.count).max() ?? 0
    }

    /// Of these groups, not of the hit list: the two arrive one after the
    /// other, and shares of two different sets would not add up.
    func share(of group: StatisticsGroup) -> Double { total == 0 ? 0 : Double(group.count) / Double(total) }
}

/// A spare part over the whole collection.
struct StockRow: Identifiable, Equatable {
    let id: String
    let name: String
    let partNumber: String?
    let manufacturer: String?
    let quantity: Int
    /// Every model once, also when the part was entered there twice.
    let uses: [StockUse]

    init(_ entry: StockEntry) {
        id = "\(entry.partNumber ?? "")|\(entry.name)"
        name = entry.name
        partNumber = entry.partNumber?.nonBlank
        manufacturer = entry.manufacturer?.nonBlank
        quantity = entry.quantity
        var uses: [StockUse] = []
        for use in entry.items {
            if let index = uses.firstIndex(where: { $0.itemId == use.itemId }) {
                uses[index] = StockUse(itemId: use.itemId, name: use.name, quantity: uses[index].quantity + use.quantity)
            } else {
                uses.append(use)
            }
        }
        self.uses = uses
    }

    /// One field for everything that stands in the row: „7153“, „Haftreifen“
    /// and „Fleischmann BR 64“ are the same question.
    func matches(_ text: String) -> Bool {
        let row = ([name, partNumber, manufacturer].compactMap(\.self) + uses.map(\.name)).joined(separator: " ").folded
        return text.folded.split(whereSeparator: \.isWhitespace).allSatisfy { row.contains($0) }
    }
}

extension WorkspaceModel {
    func isFiltered(_ field: String, _ value: String) -> Bool {
        query.filters.contains(FieldFilter(field: field, value: value))
    }

    func toggleFilter(_ field: String, _ value: String) async {
        await setFilter(field, isFiltered(field, value) ? nil : value)
    }

    /// Shows a record of the hits in another view.
    func open(_ id: Int?, in view: ViewName) {
        guard let id else { return }
        withRecord(id) { [self] in self.view = view }
    }

    /// Opens a record from anywhere in the collection. Lifts the search when it
    /// would hide the record: opened but in no list, it would look lost.
    func jump(to id: Int) {
        whenSaved { [self] in
            await loadEverything()
            if !items.contains(where: { $0.id == id }) { await showAll() }
            requestSelect(id)
            view = .record
        }
    }
}
