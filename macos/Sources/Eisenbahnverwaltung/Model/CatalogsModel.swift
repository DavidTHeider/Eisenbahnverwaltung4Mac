import Foundation
import Observation

/// Looking after the catalogues: one field at a time, its entries and how they
/// are used when a record is entered.
@MainActor @Observable
final class CatalogsModel {
    struct Group: Identifiable {
        let title: String
        let fields: [String]
        var id: String { title }
    }

    /// Values from the records, offered for the catalogue.
    struct Adoption: Identifiable {
        let field: String
        let proposals: [ValueProposal]
        /// The field gets bound to its catalogue afterwards.
        let binds: Bool
        var id: String { field }
    }

    /// An entry that is in use, and by how many.
    struct Deletion: Identifiable {
        let entry: CatalogEntry
        let usage: CatalogUsage
        var id: Int { entry.id }
    }

    struct FileImport: Identifiable {
        let path: String
        let report: ImportReport
        var id: String { path }
    }

    let workspace: WorkspaceModel
    let activity = Activity()
    private(set) var groups: [Group] = []
    private(set) var field: String?
    private(set) var setting: CatalogSetting?
    private(set) var entries: [CatalogEntry] = []
    private(set) var foreign: [ForeignValue] = []
    private(set) var message = ""
    /// Where the switch stands. Not the same as `setting.enabled` while the
    /// question about existing values is open.
    private(set) var isBound = false

    var filter = ""
    var adoption: Adoption?
    var deletion: Deletion?
    var fileImport: FileImport?

    init(workspace: WorkspaceModel) { self.workspace = workspace }

    private var kernel: Kernel { workspace.kernel }
    private var collectionId: Int { workspace.collectionId }

    var shown: [CatalogEntry] {
        let needle = filter.folded
        return needle.isEmpty ? entries : entries.filter { $0.value.folded.contains(needle) }
    }
    var offered: [CatalogEntry] { entries.filter { $0.active && !$0.hidden } }

    /// With one collection there is nothing to tell apart — unless somebody
    /// already did.
    var showsScopes: Bool {
        workspace.collections.count > 1 || setting?.collectionSpecific == true
            || (setting.map { $0.scope != .combined } ?? false) || entries.contains { $0.hidden || $0.origin == .collection }
    }

    // MARK: Loading

    func start() async {
        await activity.run {
            let known = try await kernel.catalogFields()
            let placed = Set(Fields.all.map(\.name))
            let all = Fields.groups.map { group in
                Group(title: t(group.title), fields: group.fields.map(\.name).filter(known.contains))
            }
            groups = (all + [Group(title: t("Weitere Felder"), fields: known.filter { !placed.contains($0) })])
                .filter { !$0.fields.isEmpty }
        }
        let fields = groups.flatMap(\.fields)
        // Where there is something to see, rather than an empty first field.
        if let first = fields.first(where: { !(workspace.catalogs[$0]?.entries ?? []).isEmpty }) ?? fields.first {
            await select(first)
        }
    }

    func select(_ field: String) async {
        guard field != self.field else { return }
        self.field = field
        setting = nil
        entries = []
        foreign = []
        filter = ""
        message = ""
        adoption = nil
        deletion = nil
        await activity.run { try await load(field) }
    }

    private func load(_ field: String) async throws {
        async let setting = kernel.catalogSetting(field, in: collectionId)
        async let entries = kernel.catalogEntries(field, in: collectionId)
        async let foreign = kernel.foreignValues(field, in: collectionId)
        let loaded = try await (setting, entries, foreign)
        // Another field may have been chosen meanwhile. Its entries must never
        // stand under this one: the next deletion would hit the wrong list.
        guard self.field == field else { return }
        self.setting = loaded.0
        self.entries = loaded.1
        self.foreign = loaded.2
        isBound = loaded.0.enabled
    }

    /// Does something to `field` and shows the result everywhere. `work`
    /// returns what to say about it.
    @discardableResult
    private func change(
        records: Bool = false, _ work: (_ kernel: Kernel, _ field: String) async throws -> String
    ) async -> Bool {
        guard let field else { return false }
        let worked = await activity.run {
            let done = try await work(kernel, field)
            message = done
            workspace.message = done
            try await load(field)
        }
        if !worked { isBound = setting?.enabled ?? false }
        if records { await workspace.recordsChanged() } else { await workspace.loadCatalogs() }
        return worked
    }

    // MARK: Entries

    /// `everywhere` gives way to the scope: an entry the list does not show
    /// would look like one that was lost.
    private func target(everywhere: Bool) -> Int? {
        switch setting?.scope {
        case .global: nil
        case .collection: collectionId
        default: everywhere ? nil : collectionId
        }
    }

    func add(_ value: String, everywhere: Bool) async -> Bool {
        guard let value = value.nonBlank?.trimmed else { return false }
        let target = target(everywhere: everywhere)
        return await change {
            try await $0.addCatalogEntry($1, in: target, value: value)
            return t("„{wert}“ ergänzt", ["wert": value])
        }
    }

    func rename(_ entry: CatalogEntry, to value: String) async -> Bool {
        guard let value = value.nonBlank?.trimmed, value != entry.value else { return true }
        return await change(records: true) { kernel, _ in
            let count = try await kernel.renameCatalogEntry(entry.id, value: value)
            return count == 0
                ? t("Umbenannt")
                : t(
                    "Umbenannt — {anzahl} nachgezogen",
                    ["anzahl": Format.plural(count, t("Datensatz"), t("Datensätze"))])
        }
    }

    func move(_ entry: CatalogEntry, by offset: Int) async {
        var order = entries.map(\.id)
        guard let index = order.firstIndex(of: entry.id), order.indices.contains(index + offset) else { return }
        order.insert(order.remove(at: index), at: index + offset)
        await reorder(order)
    }

    func canMove(_ entry: CatalogEntry, by offset: Int) -> Bool {
        entries.firstIndex { $0.id == entry.id }.map { entries.indices.contains($0 + offset) } ?? false
    }

    func sortByName() async {
        await reorder(entries.sorted { $0.value.localizedStandardCompare($1.value) == .orderedAscending }.map(\.id))
    }

    func reorder(_ ids: [Int]) async {
        // At once, or a dragged row jumps back until the core has answered.
        let byId = Dictionary(entries.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        entries = ids.compactMap { byId[$0] }
        await change {
            try await $0.reorderCatalog($1, in: collectionId, ids: ids)
            return t("Reihenfolge geändert")
        }
    }

    /// Deletes what nobody uses and asks for a replacement otherwise. Records
    /// in the trash count: they can come back.
    func askDelete(_ entry: CatalogEntry) async {
        guard !entry.isSystem else { return }
        var usage: CatalogUsage?
        guard await activity.run({ usage = try await kernel.catalogUsage(entry.id) }), let usage else { return }
        let deletion = Deletion(entry: entry, usage: usage)
        if usage.total + usage.inTrash == 0 {
            await delete(deletion, replacement: nil)
        } else {
            self.deletion = deletion
        }
    }

    @discardableResult
    func delete(_ deletion: Deletion, replacement: String?) async -> Bool {
        self.deletion = nil
        return await change(records: replacement != nil) { kernel, _ in
            _ = try await kernel.deleteCatalogEntry(deletion.entry.id, replacement: replacement)
            return t("„{wert}“ gelöscht", ["wert": deletion.entry.value])
        }
    }

    func setOffered(_ entry: CatalogEntry, _ offered: Bool) async {
        deletion = nil
        await change { kernel, _ in
            try await kernel.setCatalogEntry(entry.id, active: offered)
            return offered
                ? t("„{wert}“ wird wieder angeboten", ["wert": entry.value])
                : t("„{wert}“ wird nicht mehr angeboten", ["wert": entry.value])
        }
    }

    func setHidden(_ entry: CatalogEntry, _ hidden: Bool) async {
        await change { kernel, _ in
            try await kernel.setCatalogEntry(entry.id, hidden: hidden, in: collectionId)
            return hidden ? t("In dieser Sammlung ausgeblendet") : t("Wieder eingeblendet")
        }
    }

    // MARK: Setting

    /// Writes the setting that is shown: the collection's own if there is one.
    private var settingTarget: Int? { setting?.collectionSpecific == true ? collectionId : nil }

    /// Binding asks first what to do with the values that are already there.
    /// Without that, every one of them would stand there as „not in the
    /// catalogue“.
    func setBound(_ bound: Bool) async {
        isBound = bound
        guard bound else { return await writeSetting(enabled: false, message: t("Alle Eingaben sind wieder erlaubt")) }
        await proposeExisting(binds: true)
        if adoption == nil, activity.error == nil {
            await writeSetting(enabled: true, message: t("Es gelten nur noch die Einträge der Liste"))
        }
    }

    func setScope(_ scope: CatalogScope) async {
        await writeSetting(scope: scope, message: t("Geltungsbereich geändert"))
    }

    private func writeSetting(enabled: Bool? = nil, scope: CatalogScope? = nil, message: String) async {
        guard let setting else { return }
        let target = settingTarget
        await change {
            try await $0.setCatalogSetting(
                $1, in: target, enabled: enabled ?? setting.enabled, scope: scope ?? setting.scope)
            return message
        }
    }

    /// A setting for this collection alone — or the common one again.
    func setOwnSetting(_ own: Bool) async {
        guard let setting, setting.collectionSpecific != own else { return }
        await change {
            if own {
                try await $0.setCatalogSetting($1, in: collectionId, enabled: setting.enabled, scope: setting.scope)
                return t("Diese Sammlung hat jetzt eine eigene Einstellung")
            }
            try await $0.clearCatalogSetting($1, in: collectionId)
            return t("Einstellung zurückgenommen — es gilt wieder die allgemeine")
        }
    }

    // MARK: Values from the records

    func offerExisting() async {
        await proposeExisting(binds: false)
        if adoption == nil, activity.error == nil {
            message = t("In Ihren Datensätzen steht nichts, was hier noch fehlt.")
        }
    }

    private func proposeExisting(binds: Bool) async {
        guard let field else { return }
        let worked = await activity.run {
            let known = Set(entries.map(\.value.folded))
            let new = try await kernel.existingValues(field, in: collectionId)
                .filter { !known.contains($0.value.folded) }
            guard self.field == field, !new.isEmpty else { return }
            adoption = Adoption(field: field, proposals: new, binds: binds)
        }
        if !worked { isBound = setting?.enabled ?? false }
    }

    func cancelAdoption() {
        adoption = nil
        isBound = setting?.enabled ?? false
    }

    func adopt(_ adoption: Adoption, values: Set<String>) async -> Bool {
        self.adoption = nil
        // Never into the field that happens to be open now.
        guard adoption.field == field, let setting else { return false }
        let chosen = adoption.proposals.map(\.value).filter(values.contains)
        let target = target(everywhere: true)
        let own = settingTarget
        return await change {
            if !chosen.isEmpty { _ = try await $0.adoptValues($1, in: target, chosen) }
            if adoption.binds { try await $0.setCatalogSetting($1, in: own, enabled: true, scope: setting.scope) }
            return adoption.binds
                ? t("Es gelten nur noch die Einträge der Liste")
                : t("{anzahl} übernommen", ["anzahl": Format.plural(chosen.count, t("Eintrag"), t("Einträge"))])
        }
    }

    func adoptForeign(_ values: [String]) async -> Bool {
        let target = target(everywhere: true)
        return await change {
            let count = try await $0.adoptValues($1, in: target, values)
            return values.count == 1
                ? t("„{wert}“ in den Katalog übernommen", ["wert": values[0]])
                : t("{anzahl} übernommen", ["anzahl": Format.plural(count, t("Eintrag"), t("Einträge"))])
        }
    }

    func replace(_ foreign: ForeignValue, by value: String) async -> Bool {
        await change(records: true) {
            _ = try await $0.mapValue($1, in: collectionId, from: foreign.value, to: value)
            return t("„{alt}“ durch „{neu}“ ersetzt", ["alt": foreign.value, "neu": value])
        }
    }

    // MARK: Files

    func export(to path: String) async -> Bool {
        await change { kernel, _ in
            t("{anzahl} Einträge gesichert", ["anzahl": try await kernel.exportCatalogs(of: collectionId, to: path)])
        }
    }

    /// Says what a file would do. Nothing is written yet.
    func preview(_ path: String) async {
        await activity.run {
            fileImport = FileImport(
                path: path, report: try await kernel.previewCatalogImport(into: collectionId, from: path))
        }
    }

    func importFile(_ file: FileImport) async -> Bool {
        fileImport = nil
        return await change { kernel, _ in
            let done = try await kernel.importCatalogs(into: collectionId, from: file.path)
            return t(
                "{neu} übernommen, {uebersprungen} übersprungen",
                ["neu": done.imported, "uebersprungen": done.skipped])
        }
    }
}
