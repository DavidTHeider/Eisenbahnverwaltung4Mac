import Foundation

// MARK: - Catalogues

enum CatalogScope: String, Codable, CaseIterable, Identifiable, Sendable {
    case global, collection, combined

    var id: String { rawValue }
}

extension CatalogScope: JSONConvertible { var json: JSONValue { .string(rawValue) } }

struct CatalogSetting: Decodable, Equatable, Sendable {
    let fieldName: String
    let enabled: Bool
    let scope: CatalogScope
    let collectionSpecific: Bool
}

struct CatalogEntry: Decodable, Equatable, Identifiable, Sendable {
    enum Origin: String, Decodable, Sendable {
        case global = "Global"
        case collection = "Collection"
    }

    let id: Int
    let value: String
    let sortOrder: Int
    let active: Bool
    let isSystem: Bool
    let origin: Origin
    let hidden: Bool
}

struct CatalogUsage: Decodable, Equatable, Sendable {
    let inTrash: Int
    let total: Int
    /// Pairs of collection id and count.
    let perCollection: [[Int]]
}

struct ValueProposal: Decodable, Equatable, Identifiable, Sendable {
    let value: String
    let normalized: String
    let count: Int
    let spellings: [String]

    var id: String { normalized }
}

struct CatalogForField: Decodable, Equatable, Sendable {
    let fieldName: String
    let enabled: Bool
    let entries: [CatalogEntry]
}

struct ForeignValue: Decodable, Equatable, Identifiable, Sendable {
    let value: String
    let count: Int

    var id: String { value }
}

// MARK: - Import and export

struct ImportPreview: Decodable, Equatable, Sendable {
    let columns: [String]
    let rows: [[String]]
    let totalRows: Int
    let suggestedMapping: [String: String]
    let unmatchedColumns: [String]
}

struct ImportReport: Decodable, Equatable, Sendable {
    let imported: Int
    let skipped: Int
    let problems: [String]
    let problemsEn: [String]

    @MainActor var shownProblems: [String] { Language.shared.isEnglish ? problemsEn : problems }
}

struct LegacyReport: Decodable, Equatable, Sendable {
    let collections: Int
    let items: Int
    let trains: Int
    let valueListEntries: Int
    let mediaReferences: Int
    var skippedTrains: Int?
    var skippedTrainItems: Int?
    var skippedValueListEntries: Int?
    var skippedAttachments: Int?
    var missingAttachments: Int?
}

// MARK: - Backups

enum BackupKind: String, Decodable, Sendable {
    case manual = "Manual"
    case automatic = "Automatic"
    case migration = "Migration"
}

struct BackupFile: Decodable, Equatable, Identifiable, Sendable {
    let filename: String
    let bytes: Int
    let kind: BackupKind
    var verschluesselt: Bool?

    var id: String { filename }
    var isEncrypted: Bool { verschluesselt ?? false }
}

struct BackupContents: Decodable, Equatable, Sendable {
    let filename: String
    let bytes: Int
    let kind: BackupKind
    let hasDatabase: Bool
    let images: Int
    let documents: Int
    let items: Int?
    let collections: Int?
    let verschlosseneSammlung: Bool
    /// The collection alone: pictures and documents stay as they are.
    let nurSammlung: Bool
}

// MARK: - Profiles, lock and local interface

struct Profile: Decodable, Equatable, Identifiable, Sendable {
    let slug: String
    let name: String

    var id: String { slug }
}

struct ProfileState: Decodable, Equatable, Sendable {
    let profiles: [Profile]
    /// Slugs of the profiles that ask for a second factor.
    let mfa: [String]
    /// The start wants the user to choose.
    let choose: Bool
    let last: String?
    let active: String?
    /// Why the last profile could not be opened.
    var befund: UserError?

    var mustChoose: Bool {
        let lastIsLocked = last.map(mfa.contains) ?? false
        return active == nil && (choose || lastIsLocked || befund != nil)
    }
}

struct SecondFactorProposal: Decodable, Equatable, Sendable {
    let base32: String
    /// The `otpauth://` address for the QR code.
    let adresse: String
}

struct LockState: Decodable, Equatable, Sendable {
    let verschlossen: Bool
    /// Whether recovery codes exist.
    let hatAusweg: Bool
}

struct InterfaceState: Decodable, Equatable, Sendable {
    let eingeschaltet: Bool
    /// `NurLesen` or `LesenUndSchreiben`.
    let umfang: String
    let port: Int
    let adresse: String
    let hatKennwort: Bool

    var mayWrite: Bool { umfang == "LesenUndSchreiben" }
}

struct InterfaceKey: Decodable, Equatable, Sendable {
    let zustand: InterfaceState
    /// Shown once and never again.
    let kennwort: String
}

struct InterfaceCommands: Decodable, Equatable, Sendable {
    let lesend: [String]
    let schreibend: [String]
}

struct AppInfo: Decodable, Equatable, Sendable {
    let name: String
    let identifier: String
    let version: String
    let os: String
    let arch: String
}
