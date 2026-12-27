import Observation

/// Creating, ordering and deleting whole collections.
@MainActor @Observable
final class CollectionsModel {
    struct Deletion {
        let collection: Collection
        let contents: CollectionContents
    }

    let workspace: WorkspaceModel
    let activity = Activity()
    private(set) var message = ""
    /// Waits for the answer to „really delete?“.
    var deletion: Deletion?

    init(workspace: WorkspaceModel) { self.workspace = workspace }

    @discardableResult
    func create(name: String) async -> Bool {
        guard let name = name.nonBlank?.trimmed else { return false }
        return await change(t("Sammlung „{name}“ angelegt", ["name": name])) { kernel in
            _ = try await kernel.createCollection(name: name, description: nil)
        }
    }

    @discardableResult
    func save(_ collection: Collection, name: String, description: String) async -> Bool {
        await change(t("Sammlung geändert")) { kernel in
            if let name = name.nonBlank?.trimmed, name != collection.name {
                try await kernel.renameCollection(collection.id, name: name)
            }
            if description.nonBlank?.trimmed != collection.description?.nonBlank {
                try await kernel.describeCollection(collection.id, description.nonBlank?.trimmed)
            }
        }
    }

    func move(_ collection: Collection, by offset: Int) async {
        var order = workspace.collections.map(\.id)
        guard let index = order.firstIndex(of: collection.id), order.indices.contains(index + offset) else { return }
        order.insert(order.remove(at: index), at: index + offset)
        await reorder(order)
    }

    /// Always the whole order: single positions could collide.
    func reorder(_ ids: [Int]) async {
        await change(t("Reihenfolge geändert")) { try await $0.reorderCollections(ids) }
    }

    func askDelete(_ collection: Collection) async {
        await activity.run {
            deletion = Deletion(
                collection: collection, contents: try await workspace.kernel.contents(ofCollection: collection.id))
        }
    }

    @discardableResult
    func delete(_ deletion: Deletion) async -> Bool {
        self.deletion = nil
        return await change(t("Sammlung „{name}“ gelöscht", ["name": deletion.collection.name])) {
            try await $0.deleteCollection(
                deletion.collection.id, includingContents: !deletion.contents.isEmpty)
        }
    }

    @discardableResult
    private func change(_ message: String, _ work: (Kernel) async throws -> Void) async -> Bool {
        let worked = await activity.run { try await work(workspace.kernel) }
        // Also after a failure: a rename may have worked and the description not.
        await workspace.reloadCollections()
        if worked {
            self.message = message
            workspace.message = message
        }
        return worked
    }
}

extension CollectionsModel.Deletion {
    /// Everything that goes with it. The trash is named separately, because
    /// „3 Datensätze“ has to mean the three one can see; layouts, because for
    /// them there is not even a trash.
    @MainActor var explanation: String {
        guard !contents.isEmpty else { return t("Die Sammlung ist leer und lässt sich gefahrlos löschen.") }
        var parts = [
            t(
                "„{name}“ enthält {datensaetze} und {zuege}.",
                [
                    "name": collection.name,
                    "datensaetze": Format.plural(contents.items, t("Datensatz"), t("Datensätze")),
                    "zuege": Format.plural(contents.trains, t("Zug"), t("Züge")),
                ])
        ]
        if contents.trashed > 0 {
            parts.append(
                t(
                    "Dazu {anzahl} im Papierkorb, die noch wiederherstellbar wären.",
                    ["anzahl": Format.plural(contents.trashed, t("Datensatz"), t("Datensätze"))]))
        }
        if contents.layouts > 0 {
            parts.append(
                t(
                    "Dazu {anzahl} — für Anlagen gibt es keinen Papierkorb.",
                    ["anzahl": Format.plural(contents.layouts, t("Anlage"), t("Anlagen"))]))
        }
        parts.append(
            t(
                "Der Inhalt wird mitgelöscht — endgültig, nicht in den Papierkorb. Auch was dort schon liegt, ist danach fort."
            ))
        return parts.joined(separator: " ")
    }
}
