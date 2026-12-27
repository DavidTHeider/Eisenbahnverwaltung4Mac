import Foundation
import Observation

@MainActor @Observable
final class TrashModel {
    static let daysKept = 30

    let workspace: WorkspaceModel
    let activity = Activity()
    private(set) var items: [Item] = []
    private(set) var message = ""
    var selection: Set<Int> = []

    init(workspace: WorkspaceModel) { self.workspace = workspace }

    var selected: [Item] { items.filter { selection.contains($0.id) } }

    func load() async {
        await activity.run { try await reload() }
    }

    private func reload() async throws {
        items = try await workspace.kernel.trash(of: workspace.collectionId)
        selection.formIntersection(items.map(\.id))
        // So the buttons do something right away.
        if selection.isEmpty, let first = items.first { selection = [first.id] }
    }

    func restore(_ ids: Set<Int>) async {
        await change(ids, one: { t("„{name}“ wiederhergestellt", ["name": $0]) }, many: { t("{anzahl} wiederhergestellt", ["anzahl": $0]) }) {
            try await $0.restoreItem($1)
        }
    }

    func purge(_ ids: Set<Int>) async {
        await change(ids, one: { t("„{name}“ endgültig gelöscht", ["name": $0]) }, many: { t("{anzahl} endgültig gelöscht", ["anzahl": $0]) }) {
            try await $0.purgeItem($1)
        }
    }

    private func change(
        _ ids: Set<Int>, one: (String) -> String, many: (String) -> String, _ work: (Kernel, Int) async throws -> Void
    ) async {
        let affected = items.filter { ids.contains($0.id) }
        guard let first = affected.first else { return }
        let worked = await activity.run {
            for item in affected { try await work(workspace.kernel, item.id) }
        }
        let failure = activity.error
        // Some of them may be done although a later one failed.
        await load()
        await workspace.reload()
        if worked {
            message =
                affected.count == 1
                ? one(first.name) : many(Format.plural(affected.count, t("Datensatz"), t("Datensätze")))
            workspace.message = message
        } else {
            activity.error = failure
        }
    }

    /// Whole days that are left. Nil when the moment is not readable. The core
    /// writes it in UTC.
    static func remainingDays(_ deletedAt: String?, now: Date = Date()) -> Int? {
        guard let deletedAt,
            let deleted = ISO8601DateFormatter().date(from: deletedAt.replacingOccurrences(of: " ", with: "T") + "Z")
        else { return nil }
        // Rounded down: whoever deletes late in the evening has not lost a day
        // by the next morning.
        return max(0, daysKept - Int(now.timeIntervalSince(deleted) / 86_400))
    }
}
