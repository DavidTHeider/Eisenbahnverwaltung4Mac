import Foundation
import Observation

/// The fields of a table, in the groups of the form. More than sixty of them
/// in one row are not to be found in.
struct FieldChoices: Identifiable {
    struct Choice: Identifiable, Equatable {
        let name: String
        let label: String
        var id: String { name }
    }

    let title: String
    let fields: [Choice]
    var id: String { title }

    @MainActor
    static func groups(_ names: [String], label: (String) -> String) -> [FieldChoices] {
        let known = Set(names)
        var groups = Fields.groups.map { group in (t(group.title), group.fields.map(\.name).filter(known.contains)) }
        let placed = Set(groups.flatMap(\.1))
        groups.append((t("Weitere Felder"), names.filter { !placed.contains($0) }))
        return groups.filter { !$0.1.isEmpty }.map { title, names in
            FieldChoices(title: title, fields: names.map { Choice(name: $0, label: label($0)) })
        }
    }
}

/// Writes the current hits into a table.
@MainActor @Observable
final class ExportModel {
    enum FileType: String, CaseIterable, Identifiable {
        case excel = "xlsx"
        case csv
        var id: String { rawValue }
    }

    /// What the predecessor wrote, as a start.
    private static let usual: Set<String> = [
        "name", "manufacturer", "article_number", "category", "purchase_price", "collector_value",
    ]

    let workspace: WorkspaceModel
    let activity = Activity()
    private(set) var groups: [FieldChoices] = []
    private var order: [String] = []
    var chosen: Set<String> = []
    var fileType = FileType.excel

    init(workspace: WorkspaceModel) { self.workspace = workspace }

    var canRun: Bool { !chosen.isEmpty && !activity.isBusy }

    var suggestedName: String {
        let name = (workspace.collection?.name ?? t("Sammlung"))
            .components(separatedBy: CharacterSet(charactersIn: "/:\\")).joined(separator: "-")
        return "\(name).\(fileType.rawValue)"
    }

    func load(english: Bool) async {
        await activity.run {
            let pairs = try await workspace.kernel.exportFields(english: english).filter { $0.count == 2 }
            order = pairs.map { $0[0] }
            // The headings as they will stand in the file.
            let labels = Dictionary(pairs.map { ($0[0], $0[1]) }, uniquingKeysWith: { first, _ in first })
            groups = FieldChoices.groups(order) { labels[$0] ?? $0 }
            if chosen.isEmpty { chosen = Self.usual.intersection(order) }
        }
    }

    func run(to path: String, english: Bool) async -> Bool {
        await activity.run {
            let count = try await workspace.kernel.exportTable(
                path, query: workspace.query, fields: order.filter(chosen.contains), english: english)
            workspace.message = t(
                "{anzahl} exportiert: {ziel}",
                ["anzahl": Format.plural(count, t("Datensatz"), t("Datensätze")), "ziel": Format.place(path)])
        }
    }
}

/// Takes a table in: choose, agree on the columns, run.
@MainActor @Observable
final class ImportModel {
    let workspace: WorkspaceModel
    let activity = Activity()
    private(set) var path: String?
    private(set) var preview: ImportPreview?
    private(set) var report: ImportReport?
    /// Column heading to field name. A column that stays out is missing here.
    private(set) var mapping: [String: String] = [:]
    private(set) var groups: [FieldChoices] = []
    var area: Area

    init(workspace: WorkspaceModel) {
        self.workspace = workspace
        area = workspace.query.area ?? .collection
    }

    /// Every heading once: the core knows columns by their heading.
    var columns: [String] {
        var seen: Set<String> = []
        return (preview?.columns ?? []).filter { seen.insert($0).inserted }
    }
    var unmapped: [String] { columns.filter { mapping[$0] == nil } }

    /// Why the import cannot run yet.
    var blocker: String? {
        if mapping.isEmpty {
            return t("Noch geht keine Spalte in ein Feld — bis dahin bleibt „Importieren“ gesperrt.")
        }
        guard mapping.values.contains("name") else {
            return t(
                "Es fehlt noch „{feld}“: Bitte wählen Sie, in welcher Spalte steht, wie das Modell heißt.",
                ["feld": workspace.caption("name")])
        }
        return nil
    }

    func open(_ path: String) async {
        report = nil
        preview = nil
        await activity.run {
            let kernel = workspace.kernel
            let loaded = try await kernel.previewImport(path)
            let fields = try await kernel.exportFields(english: true).filter { $0.count == 2 }
            self.path = path
            preview = loaded
            groups = FieldChoices.groups(fields.map { $0[0] }, label: workspace.caption)
            suggest(loaded, english: fields)
        }
    }

    /// The core recognises its German headings. A file exported in English and
    /// captions of the user's own are just as unmistakable.
    private func suggest(_ preview: ImportPreview, english: [[String]]) {
        var known = Dictionary(english.map { ($0[1].folded, $0[0]) }, uniquingKeysWith: { first, _ in first })
        for field in english.map({ $0[0] }) { known[workspace.caption(field).folded] = field }
        mapping = [:]
        for column in columns {
            guard let field = preview.suggestedMapping[column] ?? known[column.folded] else { continue }
            // One field, one column. The second one is for the user to decide.
            if !mapping.values.contains(field) { mapping[column] = field }
        }
    }

    func assign(_ field: String?, to column: String) {
        if let field { mapping = mapping.filter { $0.value != field } }
        mapping[column] = field
    }

    /// What stands in the column, from the first rows.
    func examples(for column: String) -> [String] {
        guard let preview, let index = preview.columns.firstIndex(of: column) else { return [] }
        return Array(
            preview.rows.compactMap { $0.indices.contains(index) ? $0[index].nonBlank?.trimmed : nil }.prefix(3))
    }

    func run() async -> Bool {
        guard let path, blocker == nil else { return false }
        let worked = await activity.run {
            let done = try await workspace.kernel.importTable(
                path, into: workspace.collectionId, area: area, mapping: mapping)
            report = done
            workspace.message =
                t(
                    "{anzahl} importiert",
                    ["anzahl": Format.plural(done.imported, t("Datensatz"), t("Datensätze"))])
                + (done.skipped > 0 ? t(", {anzahl} übersprungen", ["anzahl": done.skipped]) : "")
        }
        // An aborted import may have brought some of the rows as well.
        if workspace.query.isNarrowed { await workspace.showAll() } else { await workspace.reload() }
        return worked
    }
}

/// Takes over the file of an earlier version.
@MainActor @Observable
final class LegacyModel {
    let workspace: WorkspaceModel
    let activity = Activity()
    private(set) var path: String?
    /// What stands in the file.
    private(set) var found: LegacyReport?
    /// What arrived.
    private(set) var result: LegacyReport?
    private(set) var created: [Collection] = []

    init(workspace: WorkspaceModel) { self.workspace = workspace }

    func open(_ path: String) async {
        found = nil
        result = nil
        self.path = nil
        await activity.run {
            found = try await workspace.kernel.inspectLegacy(path)
            self.path = path
        }
    }

    func run() async -> Bool {
        guard let path else { return false }
        let before = Set(workspace.collections.map(\.id))
        let worked = await activity.run {
            let done = try await workspace.kernel.importLegacy(path)
            result = done
            workspace.message = t(
                "Alte Sammlung übernommen: {datensaetze}",
                ["datensaetze": Format.plural(done.items, t("Datensatz"), t("Datensätze"))])
        }
        await workspace.reloadCollections()
        await workspace.loadCatalogs()
        created = workspace.collections.filter { !before.contains($0.id) }
        return worked
    }

    /// What did not arrive. Kept apart by cause: a picture that was deleted
    /// long ago is not one that lay outside the folder.
    static func losses(_ report: LegacyReport) -> [String] {
        var lines: [String] = []
        if let count = report.skippedAttachments, count > 0 {
            lines.append(
                t(
                    "{anhaenge} nicht übernommen, weil außerhalb des Ordners der alten Datei",
                    ["anhaenge": Format.plural(count, t("Anhang"), t("Anhänge"))]))
        }
        if let count = report.missingAttachments, count > 0 {
            lines.append(
                t(
                    "{anhaenge} nicht gefunden oder nicht lesbar",
                    ["anhaenge": Format.plural(count, t("Anhang"), t("Anhänge"))]))
        }
        if let count = report.skippedTrains, count > 0 {
            lines.append(
                t("{zuege} nicht angelegt", ["zuege": Format.plural(count, t("Zug"), t("Züge"))]))
        }
        if let count = report.skippedTrainItems, count > 0 {
            lines.append(
                t(
                    "{wagen} ohne Zug — die Züge sind leerer als in der alten Datei",
                    ["wagen": Format.plural(count, t("Wagen"), t("Wagen"))]))
        }
        if let count = report.skippedValueListEntries, count > 0 {
            lines.append(
                t(
                    "{werte} aus den Wertelisten nicht übernommen, meist weil schon vorhanden",
                    ["werte": Format.plural(count, t("Eintrag"), t("Einträge"))]))
        }
        return lines
    }
}
