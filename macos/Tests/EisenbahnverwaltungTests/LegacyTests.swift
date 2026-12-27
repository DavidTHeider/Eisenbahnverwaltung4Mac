import Foundation
import SQLite3
import Testing

@testable import Eisenbahnverwaltung

/// The file of an earlier version, as small as it can be: one collection with
/// one record, a train, a value list and two pictures that are gone or
/// elsewhere.
@MainActor func oldCollection(named name: String) throws -> String {
    let texts = [
        "area", "name", "inventory_number", "catalog_name", "catalog_number", "article_number", "manufacturer",
        "category", "gattung", "railway_administration", "operating_number", "axle_arrangement", "year_built",
        "scale", "epoch", "series", "edition", "digital_address", "digital_system", "drive_type", "power_system",
        "interface", "coupling", "train_class", "storage_location", "condition", "color",
    ]
    let numbers = [
        "geared", "original_packaging", "limited_edition", "played", "spring_buffer", "traction_tires",
        "interior_lighting", "smoke_generator", "sound", "top_signal", "length_mm", "weight_g",
    ]
    let columns =
        texts.map { "\($0) TEXT" } + numbers.map { "\($0) INTEGER" }
        + ["model_description", "prototype_description", "notes"].map { "\($0) TEXT" }
        + ["purchase_price", "sale_price", "collector_value"].map { "\($0) REAL" }
    let path = try temporaryFile("alt.db")
    var database: OpaquePointer?
    try #require(sqlite3_open(path, &database) == SQLITE_OK)
    defer { sqlite3_close(database) }
    let script = """
        CREATE TABLE collections (id INTEGER PRIMARY KEY, name TEXT, description TEXT);
        CREATE TABLE items (id INTEGER PRIMARY KEY, collection_id INTEGER, \(columns.joined(separator: ", ")));
        CREATE TABLE trains (id INTEGER PRIMARY KEY, collection_id INTEGER, name TEXT);
        CREATE TABLE train_items (id INTEGER PRIMARY KEY, train_id INTEGER, item_id INTEGER);
        CREATE TABLE value_lists (id INTEGER PRIMARY KEY, list_name TEXT, value TEXT);
        CREATE TABLE item_images (id INTEGER PRIMARY KEY, item_id INTEGER, path TEXT);
        CREATE TABLE item_documents (id INTEGER PRIMARY KEY, item_id INTEGER, path TEXT);
        INSERT INTO collections VALUES (1, '\(name)', NULL);
        INSERT INTO items (id, collection_id, area, name, manufacturer) VALUES (1, 1, 'Sammlung', 'BR 01', 'Roco');
        INSERT INTO trains VALUES (1, 1, 'Rheingold');
        INSERT INTO train_items VALUES (1, 1, 1);
        INSERT INTO value_lists VALUES (1, 'manufacturers', '\(name) Werke');
        INSERT INTO item_images VALUES (1, 1, 'media/fort.jpg'), (2, 1, '/etc/hosts');
        """
    try #require(sqlite3_exec(database, script, nil, nil, nil) == SQLITE_OK)
    return path
}

@MainActor @Suite(.serialized) struct LegacyTests {
    @Test func lookTakeOverOpen() async throws {
        let workspace = try await freshWorkspace()
        let model = LegacyModel(workspace: workspace)
        let name = "Alt \(UUID().uuidString.prefix(8))"
        await model.open(try oldCollection(named: name))
        #expect(model.activity.error == nil)
        #expect(model.found?.items == 1)
        #expect(model.found?.trains == 1)
        #expect(model.found?.mediaReferences == 2)
        #expect(model.result == nil)

        #expect(await model.run())
        #expect(model.result?.items == 1)
        #expect(model.result?.valueListEntries == 1)
        // One lay outside the folder, one is gone: two sentences.
        #expect(LegacyModel.losses(try #require(model.result)).count == 2)
        let arrived = try #require(model.created.first { $0.name.contains(name) })

        workspace.requestCollection(arrived.id)
        #expect(await eventually { workspace.items.map(\.name) == ["BR 01"] })
    }

    @Test func anotherFileIsRefused() async throws {
        let workspace = try await freshWorkspace()
        let model = LegacyModel(workspace: workspace)
        let path = try temporaryFile("brief.db")
        try Data("Liebe Tante".utf8).write(to: URL(fileURLWithPath: path))
        await model.open(path)
        #expect(model.found == nil)
        #expect(model.activity.error != nil)
        #expect(await model.run() == false)
    }
}
