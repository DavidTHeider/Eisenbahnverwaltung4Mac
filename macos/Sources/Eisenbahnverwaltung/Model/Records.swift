import Foundation

/// The three intentions a record can have, spelled as the core spells them.
enum Area: String, Codable, CaseIterable, Identifiable, Sendable {
    case collection = "Sammlung"
    case wanted = "Suchliste"
    case sales = "Verkäufe"

    var id: String { rawValue }

    @MainActor var label: String {
        switch self {
        case .collection: t("Sammlung")
        case .wanted: t("Suchliste")
        case .sales: t("Verkäufe")
        }
    }
}

extension Area: JSONConvertible { var json: JSONValue { .string(rawValue) } }

struct Collection: Codable, Identifiable, Equatable, Sendable {
    let id: Int
    var name: String
    var description: String?
    var isDefault: Bool
    var sortOrder: Int
}

struct CollectionContents: Decodable, Equatable, Sendable {
    let items: Int
    let trains: Int
    let trashed: Int
    let layouts: Int

    var isEmpty: Bool { items + trains + trashed + layouts == 0 }
}

struct CollectionSummary: Decodable, Equatable, Sendable {
    let schemaVersion: Int
    let collections: Int
    let items: Int
    let trains: Int
}

struct FieldLabel: Decodable, Equatable, Sendable {
    let field: String
    let label: String
    let labelEn: String
    var isCustom: Bool?
}

/// One line of a hit list. Everything a list shows, nothing more.
struct ItemSummary: Decodable, Identifiable, Equatable, Hashable, Sendable {
    let id: Int
    let collectionId: Int
    let area: Area
    let name: String
    let updatedAt: String
    var inventoryNumber: String?
    var manufacturer: String?
    var category: String?
    var scale: String?
    var epoch: String?
    var storageLocation: String?
    var condition: String?
    var purchasePrice: Double?
    var salePrice: Double?
    var collectorValue: Double?

    var subline: String { [manufacturer, category].compactMap { $0?.nonBlank }.joined(separator: " · ") }
}

/// A whole record. The descriptive fields stay in a dictionary under their
/// database names — see `JSONValue`.
struct Item: Decodable, Identifiable, Equatable, Sendable {
    let id: Int
    let collectionId: Int
    let area: Area
    let name: String
    let deletedAt: String?
    let createdAt: String
    let updatedAt: String
    let fields: [String: JSONValue]

    init(from decoder: any Decoder) throws {
        let all = try decoder.singleValueContainer().decode([String: JSONValue].self)
        guard let id = all["id"]?.number, let collection = all["collection_id"]?.number,
            let area = all["area"]?.string.flatMap(Area.init), let name = all["name"]?.string
        else {
            throw DecodingError.dataCorrupted(
                .init(codingPath: decoder.codingPath, debugDescription: "record without id, area or name"))
        }
        self.id = Int(id)
        self.collectionId = Int(collection)
        self.area = area
        self.name = name
        deletedAt = all["deleted_at"]?.string
        createdAt = all["created_at"]?.string ?? ""
        updatedAt = all["updated_at"]?.string ?? ""
        let known = Set(Fields.all.map(\.name))
        fields = all.filter { known.contains($0.key) }
    }

    func text(_ field: String) -> String? { fields[field]?.string?.nonBlank }
    func number(_ field: String) -> Double? { fields[field]?.number }
}

/// What copying a record reports beside the new record.
struct CopyOutcome: Decodable, Sendable {
    let id: Int
    var missingAttachments: Int?
}

struct CollectionMove: Decodable, Sendable {
    let id: Int
    let detachedFromTrains: Int
    let detachedFromLayouts: Int
}

enum MediaKind: String, Codable, Sendable {
    case image = "Image"
    case document = "Document"
}

extension MediaKind: JSONConvertible {
    var json: JSONValue { self == .image ? "image" : "document" }
}

struct MediaEntry: Decodable, Identifiable, Equatable, Sendable {
    let id: Int
    let itemId: Int
    let kind: MediaKind
    let path: String
    let originalFilename: String
    let title: String?
    let sortOrder: Int
    let isPrimary: Bool
    let mimeType: String?

    var label: String { title ?? originalFilename }
}

struct SparePart: Decodable, Identifiable, Equatable, Sendable {
    let id: Int
    let itemId: Int
    let name: String
    let partNumber: String?
    let manufacturer: String?
    let quantity: Int
    let notes: String?
    let createdAt: String
}

struct SparePartFields: Equatable, Sendable, JSONConvertible {
    var name = ""
    var partNumber: String?
    var manufacturer: String?
    var quantity = 1
    var notes: String?

    var json: JSONValue {
        [
            "name": name.json, "part_number": partNumber.json, "manufacturer": manufacturer.json,
            "quantity": quantity.json, "notes": notes.json,
        ]
    }
}

struct MaintenanceEvent: Decodable, Identifiable, Equatable, Sendable {
    let id: Int
    let itemId: Int
    let eventType: String
    let title: String
    let eventDate: String?
    let cost: Double?
    let notes: String?
    let operatingHours: Double?
    let createdAt: String
}

struct MaintenanceFields: Equatable, Sendable, JSONConvertible {
    var eventType = "Wartung"
    var title = ""
    var eventDate: String?
    var cost: Double?
    var notes: String?
    var operatingHours: Double?

    var json: JSONValue {
        [
            "event_type": eventType.json, "title": title.json, "event_date": eventDate.json,
            "cost": cost.json, "notes": notes.json, "operating_hours": operatingHours.json,
        ]
    }
}

struct ServiceInterval: Decodable, Equatable, Sendable {
    let eventType: String
    let hours: Double
    let since: String
}

struct ItemDetail: Decodable, Equatable, Sendable {
    let item: Item
    let images: [MediaEntry]
    let documents: [MediaEntry]
    let spareParts: [SparePart]
    let maintenance: [MaintenanceEvent]
    let maintenanceCost: Double
    let missingFiles: [MediaEntry]
}

struct Workspace: Decodable, Sendable {
    let collections: [Collection]
    let activeCollection: Int
    let labels: [FieldLabel]
}

// MARK: - Searching

struct Sorting: Equatable, Sendable, JSONConvertible {
    var field = "name"
    var descending = false

    var json: JSONValue {
        ["field": field.json, "direction": descending ? "Descending" : "Ascending"]
    }
}

struct FieldFilter: Equatable, Sendable, JSONConvertible {
    let field: String
    /// Empty: the records that hold nothing in this field.
    let value: String

    @MainActor var shown: String { value.isEmpty ? t("ohne Angabe") : value }

    var json: JSONValue { ["field": field.json, "value": value.json] }
}

struct SearchQuery: Equatable, Sendable, JSONConvertible {
    var collectionId: Int
    var area: Area?
    var text: String?
    var filters: [FieldFilter] = []
    var sort: [Sorting] = []

    /// Whether anything narrows the result down.
    var isNarrowed: Bool { text != nil || area != nil || !filters.isEmpty }

    var json: JSONValue {
        [
            "collection_id": collectionId.json, "area": area.json, "text": text.json,
            "filters": filters.json, "sort": sort.json,
        ]
    }
}

struct SearchResult: Decodable, Sendable {
    let items: [ItemSummary]
    let total: Int
}

struct StatisticsGroup: Decodable, Equatable, Sendable, Identifiable {
    let value: String
    let count: Int
    let collectorValue: Double

    var id: String { value }
}

struct StatisticsField: Decodable, Equatable, Sendable, Identifiable {
    let field: String
    let groups: [StatisticsGroup]

    var id: String { field }
}

struct StockUse: Decodable, Equatable, Sendable, Identifiable {
    let itemId: Int
    let name: String
    let quantity: Int

    var id: Int { itemId }
}

struct StockEntry: Decodable, Equatable, Sendable {
    let name: String
    let partNumber: String?
    let manufacturer: String?
    let quantity: Int
    let items: [StockUse]
}

struct DuplicateGroup: Decodable, Equatable, Sendable {
    enum Kind: String, Decodable, Sendable {
        case inventoryNumber = "InventoryNumber"
        case articleNumber = "ArticleNumber"
    }
    struct Member: Decodable, Equatable, Sendable, Identifiable {
        let id: Int
        let name: String
        let written: String
    }

    let kind: Kind
    let value: String
    let items: [Member]
}

struct AddressConflict: Decodable, Equatable, Sendable {
    let itemId: Int
    let address: String
    let others: [String]
}

// MARK: - Trains and layouts

struct Train: Decodable, Identifiable, Equatable, Hashable, Sendable {
    let id: Int
    let collectionId: Int
    let name: String
    let description: String?
}

struct TrainOverview: Decodable, Equatable, Sendable {
    let train: Train
    let itemCount: Int
    let totalLengthMm: Double?
    let totalValue: Double?
}

/// What a piece does on a layout. Raw values as in the core.
enum LayoutRole: String, Codable, CaseIterable, Identifiable, Sendable {
    case installed = "Verbaut"
    case planned = "Vorgesehen"
    case missing = "Fehlt"

    var id: String { rawValue }

    @MainActor var label: String {
        switch self {
        case .installed: t("verbaut")
        case .planned: t("vorgesehen")
        case .missing: t("fehlt noch")
        }
    }
}

extension LayoutRole: JSONConvertible { var json: JSONValue { .string(rawValue) } }

struct Layout: Decodable, Identifiable, Equatable, Hashable, Sendable {
    let id: Int
    let collectionId: Int
    let name: String
    let description: String?
    let gauge: String?
    let trackSystem: String?
}

struct LayoutFields: Equatable, Sendable, JSONConvertible {
    var name = ""
    var description: String?
    var gauge: String?
    var trackSystem: String?

    var json: JSONValue {
        [
            "name": name.json, "description": description.json, "gauge": gauge.json,
            "track_system": trackSystem.json,
        ]
    }
}

struct LayoutItem: Decodable, Equatable, Sendable, Identifiable {
    let item: Item
    let role: LayoutRole
    let quantity: Int
    let notes: String?

    var id: String { "\(item.id)-\(role.rawValue)" }
}

struct LayoutOverview: Decodable, Equatable, Sendable, Identifiable {
    let layout: Layout
    let verbaut: Int
    let vorgesehen: Int
    let fehlt: Int

    var id: Int { layout.id }
}

/// A line of the parts list by kind of construction.
struct PartsLine: Decodable, Equatable, Sendable, Identifiable {
    let gattung: String
    let verbaut: Int
    let vorgesehen: Int
    let fehlt: Int

    var id: String { gattung }
}

struct LayoutMembership: Decodable, Equatable, Sendable, Identifiable {
    let layout: Layout
    let role: LayoutRole
    let quantity: Int

    var id: String { "\(layout.id)-\(role.rawValue)" }
}
