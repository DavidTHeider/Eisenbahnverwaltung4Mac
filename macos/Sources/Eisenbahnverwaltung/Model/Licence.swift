import Foundation

/// The licence as it lies in the application.
struct Licence: Equatable, Sendable {
    let name: String
    let text: String

    static let holder = "Eisenbahnverwaltung4Mac contributors"

    /// Nil when the file is not there, as in a build without a bundle.
    init?(in folder: URL?) {
        guard let file = folder?.appendingPathComponent("LICENSE"),
            let text = try? String(contentsOf: file, encoding: .utf8)
        else { return nil }
        self.init(text: text)
    }

    init(text: String) {
        name = text.hasPrefix("MIT License") ? "MIT" : ""
        self.text = text.trimmingCharacters(in: .whitespacesAndNewlines)
    }
}

/// Something by others that is part of the application.
struct Component: Identifiable, Equatable, Sendable {
    let name: String
    let version: String
    let licence: String

    var id: String { "\(name) \(version)" }

    static let file = "eisenbahnverwaltung.cdx.json"

    /// Reads a CycloneDX bill of materials. Nil when there is none.
    static func load(in folder: URL?) -> [Component]? {
        guard let file = folder?.appendingPathComponent(file), let data = try? Data(contentsOf: file) else {
            return nil
        }
        return parse(data)
    }

    static func parse(_ data: Data) -> [Component]? {
        guard let list = try? JSONDecoder().decode(BillOfMaterials.self, from: data) else { return nil }
        var seen: Set<String> = []
        return (list.components ?? [])
            .map { Component(name: $0.name, version: $0.version ?? "", licence: $0.licence) }
            // Our own parts are not somebody else's.
            .filter { !$0.name.hasPrefix("eisenbahn") && seen.insert($0.id).inserted }
            .sorted { $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedAscending }
    }
}

/// The few parts of CycloneDX that are shown.
private struct BillOfMaterials: Decodable {
    struct Entry: Decodable {
        struct Choice: Decodable {
            struct Named: Decodable {
                let id: String?
                let name: String?
            }
            let expression: String?
            let license: Named?
        }
        let name: String
        let version: String?
        let licenses: [Choice]?

        var licence: String {
            (licenses ?? []).compactMap { $0.expression ?? $0.license?.id ?? $0.license?.name }
                .joined(separator: ", ")
        }
    }
    let components: [Entry]?
}
