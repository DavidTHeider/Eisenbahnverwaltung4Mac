import Foundation
import Observation

/// What can be entered about a layout.
struct LayoutDraft: Equatable {
    var name = ""
    var description = ""
    var gauge = ""
    var trackSystem = ""

    init() {}

    init(_ layout: Layout) {
        name = layout.name
        description = layout.description ?? ""
        gauge = layout.gauge ?? ""
        trackSystem = layout.trackSystem ?? ""
    }

    /// A system comes in one gauge. What was typed there stays.
    mutating func choose(_ system: TrackSystem) {
        trackSystem = system.name
        if gauge.nonBlank == nil { gauge = system.gauge }
    }

    /// Nil without a name.
    var fields: LayoutFields? {
        guard let name = name.nonBlank?.trimmed else { return nil }
        return LayoutFields(
            name: name, description: description.nonBlank?.trimmed, gauge: gauge.nonBlank?.trimmed,
            trackSystem: trackSystem.nonBlank?.trimmed)
    }
}

/// The layouts of the collection and what is in the chosen one.
@MainActor @Observable
final class LayoutsModel {
    /// Asked before a layout goes, together with what would be lost.
    struct Removal: Identifiable, Equatable {
        let layout: Layout
        let assignments: Int
        var id: Int { layout.id }
    }

    let workspace: WorkspaceModel
    let memory: AssemblyMemory
    let activity = Activity()

    private(set) var isLoaded = false
    private(set) var layouts: [LayoutOverview] = []
    private(set) var selectedId: Int?
    private(set) var contents: [LayoutItem] = []
    /// The same pieces, counted by kind of construction.
    private(set) var kinds: [PartsLine] = []
    private(set) var trackSystems: [TrackSystem] = []
    var removal: Removal?
    /// A number from the arrows is on its way to the core.
    private(set) var isStepping = false

    /// Whose contents are on screen. Not `selectedId` while they load.
    private var contentsOf: Int?
    @ObservationIgnored private var steps: [Step: Int] = [:]

    private struct Step: Hashable {
        let layout: Int
        let item: Int
        let role: LayoutRole
    }

    init(workspace: WorkspaceModel, memory: AssemblyMemory = .shared) {
        self.workspace = workspace
        self.memory = memory
    }

    private var kernel: Kernel { workspace.kernel }

    var selected: Layout? { layouts.first { $0.id == selectedId }?.layout }
    var isShown: Bool { selectedId != nil && contentsOf == selectedId }

    func sum(_ role: LayoutRole) -> Int { contents.reduce(0) { $0 + ($1.role == role ? $1.quantity : 0) } }

    /// What of a record is in this layout already, for choosing more.
    func note(for item: Int) -> String? {
        let mine = contents.filter { $0.item.id == item }
        return mine.isEmpty ? nil : mine.map { $0.role.counted($0.quantity) }.joined(separator: " · ")
    }

    // MARK: Loading

    /// Does not count as busy: it also runs by itself, and a click in that
    /// moment must not be lost.
    func load() async {
        let collection = workspace.collectionId
        do {
            let loaded = try await kernel.layouts(in: collection)
            guard collection == workspace.collectionId else { return }
            layouts = loaded
            let wanted = workspace.openLayout ?? selectedId ?? memory.layout
            workspace.openLayout = nil
            await show(loaded.first { $0.id == wanted }?.id ?? loaded.first?.id)
            isLoaded = true
        } catch {
            activity.error = .from(error)
        }
    }

    func show(_ id: Int?) async {
        if id != selectedId {
            contents = []
            kinds = []
            contentsOf = nil
        }
        selectedId = id
        memory.layout = id
        guard let id else { return }
        do {
            async let pieces = kernel.layoutContents(id)
            async let counted = kernel.layoutParts(id)
            let loaded = try await (pieces, counted)
            // A fast hand overtakes a slow answer, and a number not yet written
            // is newer than what was read.
            guard selectedId == id, !isStepping else { return }
            let order = LayoutRole.allCases
            contents = order.flatMap { role in loaded.0.filter { $0.role == role } }
            kinds = loaded.1
            contentsOf = id
        } catch {
            guard selectedId == id else { return }
            activity.error = .from(error)
        }
    }

    /// Suggestions only: without them the field is an ordinary text field.
    func loadTrackSystems() async {
        guard trackSystems.isEmpty else { return }
        trackSystems = (try? await kernel.trackLibrary()) ?? []
    }

    // MARK: Layouts

    /// Creates a layout, or changes `layout`.
    func save(_ fields: LayoutFields, to layout: Layout?) async -> Bool {
        guard !activity.isBusy else { return false }
        let worked = await activity.run {
            if let layout {
                try await kernel.updateLayout(layout.id, fields)
            } else {
                selectedId = try await kernel.createLayout(in: workspace.collectionId, fields).id
            }
        }
        guard worked else { return false }
        await finish(
            layout == nil
                ? t("Die Anlage „{name}“ ist angelegt.", ["name": fields.name])
                : t("Die Anlage „{name}“ ist geändert.", ["name": fields.name]))
        return true
    }

    /// Counts first: a warning with the number of another layout is worse than
    /// none.
    func askRemoval(of layout: Layout) async {
        var count = 0
        guard await activity.run({ count = try await kernel.layoutContents(layout.id).count }) else { return }
        removal = Removal(layout: layout, assignments: count)
    }

    func remove(_ layout: Layout) async {
        removal = nil
        guard !activity.isBusy else { return }
        let worked = await activity.run { try await kernel.deleteLayout(layout.id) }
        await finish(
            worked
                ? t("Die Anlage „{name}“ ist entfernt. Die Modelle sind erhalten geblieben.", ["name": layout.name])
                : nil)
    }

    /// Everything again, here and wherever else it is shown.
    private func finish(_ message: String?) async {
        await load()
        await workspace.refreshDetail()
        if let message { workspace.message = message }
    }

    // MARK: Contents

    /// Adds records in one role, one after the other. Returns those it did not
    /// get to: the core adds up, so nothing may be sent twice.
    func add(_ items: [Int], role: LayoutRole, quantity: Int) async -> [Int] {
        guard let layout = selected, !activity.isBusy else { return items }
        var rest = items
        await activity.run {
            while let item = rest.first {
                try await kernel.add(item: item, toLayout: layout.id, role: role, quantity: quantity)
                rest.removeFirst()
            }
        }
        guard rest.count < items.count else { return rest }
        await finish(
            t(
                "{anzahl} hinzugefügt",
                ["anzahl": Format.plural(items.count - rest.count, t("Datensatz"), t("Datensätze"))]))
        return rest
    }

    func change(_ entry: LayoutItem, role: LayoutRole, quantity: Int, note: String) async -> Bool {
        guard let layout = selected, !activity.isBusy else { return false }
        let worked = await activity.run {
            if role == entry.role {
                // An empty note is deleted; none at all would be left as it is.
                try await kernel.setEntry(
                    item: entry.item.id, inLayout: layout.id, role: role, quantity: quantity, notes: note.trimmed)
            } else {
                try await transfer(entry, in: layout, to: role, quantity: quantity, note: note)
            }
        }
        await finish(
            !worked
                ? nil
                : role == entry.role
                    ? t("Die Anzahl steht jetzt auf {n}.", ["n": quantity])
                    : t("„{name}“ steht jetzt unter „{rolle}“.", ["name": entry.item.name, "rolle": role.label]))
        return worked
    }

    func setRole(_ role: LayoutRole, of entries: [LayoutItem]) async {
        guard let layout = selected, !activity.isBusy else { return }
        let changed = entries.filter { $0.role != role }
        guard let first = changed.first else { return }
        let worked = await activity.run {
            for entry in changed {
                try await transfer(entry, in: layout, to: role, quantity: entry.quantity, note: entry.notes ?? "")
            }
        }
        await finish(
            !worked
                ? nil
                : changed.count == 1
                    ? t("„{name}“ steht jetzt unter „{rolle}“.", ["name": first.item.name, "rolle": role.label])
                    : t("{n} Stücke stehen jetzt unter „{rolle}“.", ["n": changed.count, "rolle": role.label]))
    }

    /// Adds before it removes: if it breaks off in between, there is one too
    /// many rather than one lost.
    private func transfer(
        _ entry: LayoutItem, in layout: Layout, to role: LayoutRole, quantity: Int, note: String
    ) async throws {
        try await kernel.add(
            item: entry.item.id, toLayout: layout.id, role: role, quantity: quantity, notes: note.nonBlank?.trimmed)
        try await kernel.remove(item: entry.item.id, fromLayout: layout.id, role: entry.role)
    }

    func release(_ entries: [LayoutItem]) async {
        guard let layout = selected, !entries.isEmpty, !activity.isBusy else { return }
        let worked = await activity.run {
            for entry in entries {
                try await kernel.remove(item: entry.item.id, fromLayout: layout.id, role: entry.role)
            }
        }
        await finish(worked ? t("Die Zuordnung ist gelöst. Der Datensatz bleibt in Ihrer Sammlung.") : nil)
    }

    /// One more or one less, on screen at once.
    func step(_ entry: LayoutItem, by offset: Int) async {
        guard let layout = selectedId, let index = contents.firstIndex(where: { $0.id == entry.id }) else { return }
        let quantity = max(1, contents[index].quantity + offset)
        guard quantity != contents[index].quantity else { return }
        contents[index] = LayoutItem(item: entry.item, role: entry.role, quantity: quantity, notes: entry.notes)
        steps[Step(layout: layout, item: entry.item.id, role: entry.role)] = quantity
        await writeSteps()
    }

    /// One at a time and always the newest: the core answers side by side, and
    /// of two numbers sent together either could win.
    private func writeSteps() async {
        guard !isStepping else { return }
        isStepping = true
        var last = 0
        while let (step, quantity) = steps.first {
            steps[step] = nil
            last = quantity
            await activity.run {
                try await kernel.setEntry(
                    item: step.item, inLayout: step.layout, role: step.role, quantity: quantity, notes: nil)
            }
        }
        isStepping = false
        await finish(activity.error == nil ? t("Die Anzahl steht jetzt auf {n}.", ["n": last]) : nil)
    }
}

extension LayoutRole {
    /// „12 verbaut“.
    @MainActor func counted(_ count: Int) -> String {
        let n = Format.decimal(count)
        return switch self {
        case .installed: t("{n} verbaut", ["n": n])
        case .planned: t("{n} vorgesehen", ["n": n])
        case .missing: count == 1 ? t("{n} fehlt", ["n": n]) : t("{n} fehlen", ["n": n])
        }
    }
}
