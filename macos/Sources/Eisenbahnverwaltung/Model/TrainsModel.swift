import Foundation
import Observation

/// What was open last in the trains and the layouts. The shared one also knows
/// it after the next start.
@MainActor @Observable
final class AssemblyMemory {
    static let shared = AssemblyMemory(store: Preferences.store)

    @ObservationIgnored var train: Int? { didSet { store?.set(train, forKey: "openTrain") } }
    @ObservationIgnored var layout: Int? { didSet { store?.set(layout, forKey: "openLayout") } }
    @ObservationIgnored private let store: UserDefaults?
    /// The drawing comes first; whoever counts pieces stays with the stock.
    var showsStock = false

    init(store: UserDefaults? = nil) {
        self.store = store
        train = store?.object(forKey: "openTrain") as? Int
        layout = store?.object(forKey: "openLayout") as? Int
    }
}

/// The trains of the collection and what runs in the chosen one.
@MainActor @Observable
final class TrainsModel {
    let workspace: WorkspaceModel
    let memory: AssemblyMemory
    let activity = Activity()

    private(set) var isLoaded = false
    private(set) var trains: [Train] = []
    private(set) var selectedId: Int?
    private(set) var parts: [Item] = []
    private(set) var overview: TrainOverview?
    /// An order is on its way to the core.
    private(set) var isOrdering = false

    /// The newest order of a train the core has not heard of yet.
    @ObservationIgnored private var orders: [Int: [Int]] = [:]

    init(workspace: WorkspaceModel, memory: AssemblyMemory = .shared) {
        self.workspace = workspace
        self.memory = memory
    }

    private var kernel: Kernel { workspace.kernel }

    var selected: Train? { trains.first { $0.id == selectedId } }
    /// The vehicles on screen belong to the chosen train.
    var isShown: Bool { overview != nil && overview?.train.id == selectedId }

    /// How many vehicles say nothing about a field a sum is made of.
    func missing(_ field: String) -> Int { parts.count { $0.number(field) == nil } }

    // MARK: Loading

    /// Does not count as busy: it also runs by itself, and a click in that
    /// moment must not be lost.
    func load() async {
        let collection = workspace.collectionId
        do {
            let loaded = try await kernel.trains(in: collection)
            guard collection == workspace.collectionId else { return }
            trains = loaded
            let wanted = workspace.openTrain ?? selectedId ?? memory.train
            workspace.openTrain = nil
            await show(loaded.first { $0.id == wanted }?.id ?? loaded.first?.id)
            isLoaded = true
        } catch {
            activity.error = .from(error)
        }
    }

    func show(_ id: Int?) async {
        if id != selectedId {
            parts = []
            overview = nil
        }
        selectedId = id
        memory.train = id
        guard let id else { return }
        do {
            async let items = kernel.trainItems(id)
            async let sums = kernel.trainOverview(id)
            let loaded = try await (items, sums)
            // A fast hand overtakes a slow answer, and a move not yet written
            // is newer than what was read.
            guard selectedId == id, !isOrdering else { return }
            (parts, overview) = loaded
        } catch {
            guard selectedId == id else { return }
            activity.error = .from(error)
        }
    }

    // MARK: Trains

    /// Creates a train, or changes `train`.
    func save(name: String, description: String, to train: Train?) async -> Bool {
        guard !activity.isBusy else { return false }
        let name = name.trimmed
        let description = description.nonBlank?.trimmed
        let worked = await activity.run {
            if let train {
                if name != train.name { try await kernel.renameTrain(train.id, name: name) }
                if description != train.description { try await kernel.describeTrain(train.id, description) }
            } else {
                selectedId = try await kernel.createTrain(
                    in: workspace.collectionId, name: name, description: description
                ).id
            }
        }
        // Also after a failure: the new name may be stored and the description not.
        await finish(
            worked
                ? train == nil ? t("Der Zug „{zug}“ ist angelegt.", ["zug": name]) : t("Der Zug „{zug}“ ist geändert.", ["zug": name])
                : nil)
        return worked
    }

    func delete(_ train: Train) async {
        guard !activity.isBusy else { return }
        let worked = await activity.run { try await kernel.deleteTrain(train.id) }
        await finish(
            worked ? t("Der Zug wurde gelöscht. Die zugeordneten Datensätze sind erhalten geblieben.") : nil)
    }

    /// Everything again, here and wherever else it is shown.
    private func finish(_ message: String?) async {
        await load()
        await workspace.refreshDetail()
        if let message { workspace.message = message }
    }

    // MARK: Vehicles

    /// Puts records at the end of the train, one after the other. Returns those
    /// it did not get to.
    func add(_ items: [Int]) async -> [Int] {
        guard let train = selected, !activity.isBusy else { return items }
        var rest = items
        await activity.run {
            while let item = rest.first {
                try await kernel.attach(item: item, toTrain: train.id)
                rest.removeFirst()
            }
        }
        let count = items.count - rest.count
        guard count > 0 else { return rest }
        await finish(t("{anzahl} hinzugefügt", ["anzahl": Format.plural(count, t("Datensatz"), t("Datensätze"))]))
        return rest
    }

    func remove(_ items: Set<Int>) async {
        guard let train = selected, !activity.isBusy else { return }
        let leaving = parts.filter { items.contains($0.id) }
        guard let first = leaving.first else { return }
        let worked = await activity.run {
            for part in leaving { try await kernel.detach(item: part.id, fromTrain: train.id) }
        }
        await finish(
            !worked
                ? nil
                : leaving.count == 1
                    ? t(
                        "„{name}“ fährt nicht mehr in diesem Zug. Der Datensatz ist erhalten geblieben.",
                        ["name": first.name])
                    : t(
                        "{n} Datensätze fahren nicht mehr in diesem Zug. Sie sind erhalten geblieben.",
                        ["n": leaving.count]))
    }

    // MARK: Order

    func canMove(_ item: Int, by offset: Int) -> Bool {
        parts.firstIndex { $0.id == item }.map { parts.indices.contains($0 + offset) } ?? false
    }

    func move(_ item: Int, by offset: Int) async {
        guard canMove(item, by: offset), let index = parts.firstIndex(where: { $0.id == item }) else { return }
        await move(from: [index], to: offset > 0 ? index + offset + 1 : index + offset)
    }

    /// On screen at once, or every step would feel sticky.
    func move(from: IndexSet, to: Int) async {
        guard let id = selectedId, let first = from.first, parts.indices.contains(first) else { return }
        let moved = parts[first]
        parts.move(fromOffsets: from, toOffset: to)
        workspace.message = t(
            "„{name}“ steht jetzt an Position {platz} von {gesamt}.",
            ["name": moved.name, "platz": (parts.firstIndex(of: moved) ?? 0) + 1, "gesamt": parts.count])
        orders[id] = parts.map(\.id)
        await writeOrders()
    }

    /// One at a time and always the newest: the core answers side by side, and
    /// of two orders sent together either could win.
    private func writeOrders() async {
        guard !isOrdering else { return }
        isOrdering = true
        var failed: Int?
        while let (train, order) = orders.first {
            orders[train] = nil
            if await !activity.run({ try await kernel.reorderTrain(train, items: order) }) { failed = train }
        }
        isOrdering = false
        // Never leave an order on screen that is not stored.
        if let failed, failed == selectedId { await show(failed) }
    }
}
