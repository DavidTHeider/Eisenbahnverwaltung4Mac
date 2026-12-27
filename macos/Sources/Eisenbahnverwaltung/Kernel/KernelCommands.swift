import Foundation

/// Every command of the core, by name, once.
///
/// `CommandNameTests` compares the names below with those the core knows: a
/// typo, a forgotten command and a removed one all turn red.
extension Kernel {
    // MARK: Collections

    func workspace() async throws -> Workspace { try await call("workspace") }
    func collections() async throws -> [Collection] { try await call("collection_list") }
    func summary() async throws -> CollectionSummary { try await call("collection_summary") }

    func createCollection(name: String, description: String?) async throws -> Collection {
        try await call("collection_create", ["name": name, "description": description])
    }
    func renameCollection(_ id: Int, name: String) async throws {
        try await run("collection_rename", ["id": id, "name": name])
    }
    func describeCollection(_ id: Int, _ description: String?) async throws {
        try await run("collection_set_description", ["id": id, "description": description])
    }
    func contents(ofCollection id: Int) async throws -> CollectionContents {
        try await call("collection_contents", ["id": id])
    }
    func deleteCollection(_ id: Int, includingContents: Bool) async throws {
        try await run("collection_delete", ["id": id, "includingContents": includingContents])
    }
    func reorderCollections(_ ids: [Int]) async throws { try await run("collection_reorder", ["ids": ids]) }

    // MARK: Records

    /// `limit` 0 means everything.
    func search(_ query: SearchQuery, offset: Int = 0, limit: Int = 0) async throws -> SearchResult {
        try await call("item_search", ["query": query, "offset": offset, "limit": limit])
    }
    func detail(_ id: Int) async throws -> ItemDetail { try await call("item_detail", ["id": id]) }
    func createItem(in collection: Int, area: Area, fields: [String: JSONValue]) async throws -> Item {
        try await call("item_create", ["collectionId": collection, "area": area, "fields": fields])
    }
    @discardableResult
    func updateItem(_ id: Int, fields: [String: JSONValue]) async throws -> Item {
        try await call("item_update", ["id": id, "fields": fields])
    }
    func deleteItem(_ id: Int) async throws { try await run("item_delete", ["id": id]) }
    func restoreItem(_ id: Int) async throws { try await run("item_restore", ["id": id]) }
    func trash(of collection: Int) async throws -> [Item] {
        try await call("item_trash", ["collectionId": collection])
    }
    func purgeItem(_ id: Int) async throws { try await run("item_purge", ["id": id]) }
    func duplicateItem(_ id: Int) async throws -> CopyOutcome { try await call("item_duplicate", ["id": id]) }
    func changeArea(of id: Int, to area: Area, copy: Bool) async throws -> CopyOutcome {
        try await call("item_change_area", ["id": id, "change": ["area": area.json, "copy": copy.json]])
    }
    func moveItem(_ id: Int, toCollection collection: Int) async throws -> CollectionMove {
        try await call("item_change_collection", ["id": id, "collectionId": collection])
    }
    func addressConflicts(in collection: Int) async throws -> [AddressConflict] {
        try await call("item_address_conflicts", ["collectionId": collection])
    }
    func duplicates(in collection: Int) async throws -> [DuplicateGroup] {
        try await call("item_duplicates", ["collectionId": collection])
    }
    func values(of field: String, in collection: Int) async throws -> [String] {
        try await call("search_values", ["collectionId": collection, "field": field])
    }
    func statistics(_ query: SearchQuery) async throws -> [StatisticsField] {
        try await call("search_statistics", ["query": query])
    }

    // MARK: Media

    func attachMedia(to item: Int, path: String) async throws -> MediaEntry {
        try await call("media_attach", ["itemId": item, "path": path])
    }
    func removeMedia(_ kind: MediaKind, _ id: Int) async throws {
        try await run("media_remove", ["kind": kind, "id": id])
    }
    func setPrimaryImage(_ id: Int) async throws { try await run("media_set_primary", ["id": id]) }
    func setMediaTitle(_ kind: MediaKind, _ id: Int, _ title: String?) async throws {
        try await run("media_set_title", ["kind": kind, "id": id, "title": title])
    }
    func reorderMedia(_ kind: MediaKind, _ ids: [Int]) async throws {
        try await run("media_reorder", ["kind": kind, "ids": ids])
    }
    func mediaPath(_ kind: MediaKind, _ id: Int) async throws -> String {
        try await call("media_path", ["kind": kind, "id": id])
    }
    /// Record id to image id.
    func primaryImages(in collection: Int) async throws -> [Int: Int] {
        let pairs: [[Int]] = try await call("media_primary_images", ["collectionId": collection])
        return Dictionary(
            pairs.compactMap { $0.count == 2 ? ($0[0], $0[1]) : nil }, uniquingKeysWith: { first, _ in first })
    }

    // MARK: Spare parts and maintenance

    func addSparePart(to item: Int, _ fields: SparePartFields) async throws {
        try await run("spare_part_add", ["itemId": item, "fields": fields])
    }
    func updateSparePart(of item: Int, _ id: Int, _ fields: SparePartFields) async throws {
        try await run("spare_part_update", ["itemId": item, "id": id, "fields": fields])
    }
    func removeSparePart(of item: Int, _ id: Int) async throws {
        try await run("spare_part_remove", ["itemId": item, "id": id])
    }
    func sparePartStock(in collection: Int) async throws -> [StockEntry] {
        try await call("spare_part_stock", ["collectionId": collection])
    }
    func addMaintenance(to item: Int, _ fields: MaintenanceFields) async throws {
        try await run("maintenance_add", ["itemId": item, "fields": fields])
    }
    func updateMaintenance(of item: Int, _ id: Int, _ fields: MaintenanceFields) async throws {
        try await run("maintenance_update", ["itemId": item, "id": id, "fields": fields])
    }
    func removeMaintenance(of item: Int, _ id: Int) async throws {
        try await run("maintenance_remove", ["itemId": item, "id": id])
    }
    func maintenanceKinds() async throws -> [String] { try await call("maintenance_kinds") }
    func maintenanceIntervals(of item: Int) async throws -> [ServiceInterval] {
        try await call("maintenance_intervals", ["itemId": item])
    }

    // MARK: Trains

    func trains(in collection: Int) async throws -> [Train] {
        try await call("train_list", ["collectionId": collection])
    }
    func trainOverview(_ id: Int) async throws -> TrainOverview { try await call("train_overview", ["id": id]) }
    func trainItems(_ id: Int) async throws -> [Item] { try await call("train_items", ["id": id]) }
    func trains(ofItem id: Int) async throws -> [Train] { try await call("trains_of_item", ["itemId": id]) }
    func createTrain(in collection: Int, name: String, description: String?) async throws -> Train {
        try await call("train_create", ["collectionId": collection, "name": name, "description": description])
    }
    func renameTrain(_ id: Int, name: String) async throws {
        try await run("train_rename", ["id": id, "name": name])
    }
    func describeTrain(_ id: Int, _ description: String?) async throws {
        try await run("train_set_description", ["id": id, "description": description])
    }
    func deleteTrain(_ id: Int) async throws { try await run("train_delete", ["id": id]) }
    func attach(item: Int, toTrain train: Int) async throws {
        try await run("train_attach", ["trainId": train, "itemId": item])
    }
    func detach(item: Int, fromTrain train: Int) async throws {
        try await run("train_detach", ["trainId": train, "itemId": item])
    }
    func reorderTrain(_ train: Int, items: [Int]) async throws {
        try await run("train_reorder", ["trainId": train, "itemIds": items])
    }

    // MARK: Layouts

    func layouts(in collection: Int) async throws -> [LayoutOverview] {
        try await call("layout_list", ["collectionId": collection])
    }
    func layoutContents(_ id: Int) async throws -> [LayoutItem] { try await call("layout_contents", ["id": id]) }
    func layoutParts(_ id: Int) async throws -> [PartsLine] { try await call("layout_parts", ["id": id]) }
    func layouts(ofItem id: Int) async throws -> [LayoutMembership] {
        try await call("layouts_of_item", ["itemId": id])
    }
    func createLayout(in collection: Int, _ fields: LayoutFields) async throws -> Layout {
        try await call("layout_create", ["collectionId": collection, "fields": fields])
    }
    func updateLayout(_ id: Int, _ fields: LayoutFields) async throws {
        try await run("layout_update", ["id": id, "fields": fields])
    }
    func deleteLayout(_ id: Int) async throws { try await run("layout_delete", ["id": id]) }
    /// Adds to what is already there.
    func add(item: Int, toLayout layout: Int, role: LayoutRole, quantity: Int, notes: String? = nil) async throws {
        try await run(
            "layout_add",
            ["layoutId": layout, "itemId": item, "role": role, "quantity": quantity, "notes": notes])
    }
    /// Replaces what is there.
    func setEntry(item: Int, inLayout layout: Int, role: LayoutRole, quantity: Int, notes: String?) async throws {
        try await run(
            "layout_set_entry",
            ["layoutId": layout, "itemId": item, "role": role, "quantity": quantity, "notes": notes])
    }
    func remove(item: Int, fromLayout layout: Int, role: LayoutRole) async throws {
        try await run("layout_remove", ["layoutId": layout, "itemId": item, "role": role])
    }

    // MARK: Catalogues and captions

    func catalogFields() async throws -> [String] { try await call("catalog_fields") }
    func catalogOverview(in collection: Int) async throws -> [CatalogForField] {
        try await call("catalog_overview", ["collectionId": collection])
    }
    func catalogSetting(_ field: String, in collection: Int) async throws -> CatalogSetting {
        try await call("catalog_setting", ["field": field, "collectionId": collection])
    }
    func catalogEntries(_ field: String, in collection: Int) async throws -> [CatalogEntry] {
        try await call("catalog_all_entries", ["field": field, "collectionId": collection])
    }
    /// Without a collection the value is offered everywhere.
    func addCatalogEntry(_ field: String, in collection: Int?, value: String) async throws {
        try await run("catalog_add", ["field": field, "collectionId": collection, "value": value])
    }
    /// Returns how many records were changed along.
    func renameCatalogEntry(_ id: Int, value: String) async throws -> Int {
        try await call("catalog_rename", ["entryId": id, "value": value])
    }
    func reorderCatalog(_ field: String, in collection: Int, ids: [Int]) async throws {
        try await run("catalog_reorder", ["field": field, "collectionId": collection, "entryIds": ids])
    }
    func catalogUsage(_ id: Int) async throws -> CatalogUsage { try await call("catalog_usage", ["entryId": id]) }
    /// Returns how many records got the replacement.
    func deleteCatalogEntry(_ id: Int, replacement: String?) async throws -> Int {
        try await call("catalog_delete", ["entryId": id, "replacement": replacement])
    }
    func setCatalogEntry(_ id: Int, active: Bool) async throws {
        try await run("catalog_set_active", ["entryId": id, "active": active])
    }
    func setCatalogEntry(_ id: Int, hidden: Bool, in collection: Int) async throws {
        try await run("catalog_set_hidden", ["entryId": id, "collectionId": collection, "hidden": hidden])
    }
    func setCatalogSetting(_ field: String, in collection: Int?, enabled: Bool, scope: CatalogScope) async throws {
        try await run(
            "catalog_set_setting",
            ["field": field, "collectionId": collection, "enabled": enabled, "scope": scope])
    }
    func clearCatalogSetting(_ field: String, in collection: Int) async throws {
        try await run("catalog_clear_setting", ["field": field, "collectionId": collection])
    }
    func existingValues(_ field: String, in collection: Int) async throws -> [ValueProposal] {
        try await call("catalog_existing_values", ["field": field, "collectionId": collection])
    }
    func adoptValues(_ field: String, in collection: Int?, _ values: [String]) async throws -> Int {
        try await call("catalog_adopt", ["field": field, "collectionId": collection, "values": values])
    }
    func foreignValues(_ field: String, in collection: Int) async throws -> [ForeignValue] {
        try await call("catalog_foreign_values", ["field": field, "collectionId": collection])
    }
    func mapValue(_ field: String, in collection: Int, from old: String, to new: String) async throws -> Int {
        try await call(
            "catalog_map_value", ["field": field, "collectionId": collection, "from": old, "to": new])
    }
    func exportCatalogs(of collection: Int, to path: String) async throws -> Int {
        try await call("catalog_export", ["path": path, "collectionId": collection])
    }
    func previewCatalogImport(into collection: Int, from path: String) async throws -> ImportReport {
        try await call("catalog_import_preview", ["path": path, "collectionId": collection])
    }
    func importCatalogs(into collection: Int, from path: String) async throws -> ImportReport {
        try await call("catalog_import", ["path": path, "collectionId": collection])
    }
    func labels() async throws -> [FieldLabel] { try await call("settings_labels") }
    /// An empty label brings the original one back.
    func setLabel(_ field: String, _ label: String) async throws {
        try await run("settings_set_label", ["field": field, "label": label])
    }

    // MARK: Import and export

    func previewImport(_ path: String) async throws -> ImportPreview {
        try await call("import_preview", ["path": path])
    }
    func importTable(
        _ path: String, into collection: Int, area: Area, mapping: [String: String]
    ) async throws -> ImportReport {
        try await call(
            "import_run", ["path": path, "collectionId": collection, "area": area, "mapping": mapping])
    }
    func exportTable(_ path: String, query: SearchQuery, fields: [String], english: Bool) async throws -> Int {
        try await call("export_run", ["path": path, "query": query, "fields": fields, "english": english])
    }
    /// Pairs of field name and column heading.
    func exportFields(english: Bool) async throws -> [[String]] {
        try await call("export_fields", ["english": english])
    }
    func inspectLegacy(_ path: String) async throws -> LegacyReport {
        try await call("legacy_inspect", ["path": path])
    }
    func importLegacy(_ path: String) async throws -> LegacyReport {
        try await call("legacy_import", ["path": path])
    }

    // MARK: Backups

    func createBackup(password: String? = nil) async throws -> BackupFile {
        try await call("backup_create", ["password": password])
    }
    func backups() async throws -> [BackupFile] { try await call("backup_list") }
    func inspectBackup(_ filename: String) async throws -> BackupContents {
        try await call("backup_inspect", ["filename": filename])
    }
    /// Takes a backup from outside into the backup folder.
    func bringInBackup(_ path: String) async throws -> BackupFile {
        try await call("backup_bring_in", ["path": path])
    }

    func copyBackup(_ filename: String, to target: String) async throws {
        try await run("backup_copy_to", ["filename": filename, "target": target])
    }
    /// Replaces the open collection; `replacements` fires.
    func restoreBackup(_ filename: String, password: String? = nil) async throws {
        try await run("backup_restore", ["filename": filename, "password": password])
    }

    // MARK: Lock

    func lockState() async throws -> LockState { try await call("collection_lock_state") }
    /// Replaces the open collection; `replacements` fires.
    func unlockCollection(password: String?, recoveryCode: String?) async throws {
        try await run("collection_unlock", ["password": password, "recoveryCode": recoveryCode])
    }
    /// Returns the recovery codes, for the only time.
    func lockCollection(password: String) async throws -> [String] {
        try await call("collection_lock", ["password": password])
    }
    func removeLock(password: String) async throws {
        try await run("collection_unlock_permanently", ["password": password])
    }

    // MARK: Profiles

    func profileState() async throws -> ProfileState { try await call("profile_state") }
    func createProfile(name: String) async throws -> Profile { try await call("profile_create", ["name": name]) }
    func renameProfile(_ slug: String, name: String) async throws {
        try await run("profile_rename", ["slug": slug, "name": name])
    }
    func removeProfile(_ slug: String) async throws { try await run("profile_remove", ["slug": slug]) }
    func profileFolder(_ slug: String) async throws -> String { try await call("profile_folder", ["slug": slug]) }
    /// Replaces the open collection; `replacements` fires.
    func openProfile(_ slug: String) async throws { try await run("profile_open", ["slug": slug]) }
    /// Replaces the open collection; `replacements` fires.
    func leaveProfile() async throws { try await run("profile_leave") }
    /// Replaces the open collection; `replacements` fires.
    func unlockProfile(_ slug: String, code: String) async throws {
        try await run("profile_unlock", ["slug": slug, "code": code])
    }
    func prepareSecondFactor(_ slug: String) async throws -> SecondFactorProposal {
        try await call("profile_mfa_prepare", ["slug": slug])
    }
    /// Returns the recovery codes, for the only time.
    func enableSecondFactor(_ slug: String, secret: String, code: String) async throws -> [String] {
        try await call("profile_mfa_enable", ["slug": slug, "secret": secret, "code": code])
    }
    func disableSecondFactor(_ slug: String, code: String) async throws {
        try await run("profile_mfa_disable", ["slug": slug, "code": code])
    }

    // MARK: Local interface

    func interfaceState() async throws -> InterfaceState { try await call("api_state") }
    func enableInterface(writing: Bool) async throws -> InterfaceKey {
        try await call("api_enable", ["scope": writing ? "schreiben" : "lesen"])
    }
    func disableInterface() async throws -> InterfaceState { try await call("api_disable") }
    func renewInterfaceKey() async throws -> InterfaceKey { try await call("api_new_key") }
    func setInterfaceScope(writing: Bool) async throws -> InterfaceState {
        try await call("api_set_scope", ["scope": writing ? "schreiben" : "lesen"])
    }
    func setInterfacePort(_ port: Int) async throws -> InterfaceState {
        try await call("api_set_port", ["port": port])
    }
    func interfaceCommands() async throws -> InterfaceCommands { try await call("api_commands") }

    // MARK: Application

    func appInfo() async throws -> AppInfo { try await call("app_info") }
    func exportDiagnostics() async throws -> String { try await call("export_diagnostics") }
    /// The first screen stands. The core logs how long that took.
    func reportReady() async throws { try await run("app_ready") }
    /// Lets a running backup finish.
    func prepareToQuit() { runBlocking("app_quit") }
}
