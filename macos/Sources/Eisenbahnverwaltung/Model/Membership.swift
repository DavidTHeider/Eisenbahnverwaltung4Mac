import Observation

/// In which trains a record runs.
@MainActor @Observable
final class TrainMembershipModel {
    let activity = Activity()
    private(set) var isLoaded = false
    private(set) var mine: [Train] = []
    private(set) var all: [Train] = []

    /// The trains it does not run in yet.
    var available: [Train] { all.filter { !mine.contains($0) } }

    /// Does not count as busy: it also runs by itself, and a click in that
    /// moment must not be lost.
    func load(_ item: Int, in workspace: WorkspaceModel) async {
        do {
            async let mine = workspace.kernel.trains(ofItem: item)
            async let all = workspace.kernel.trains(in: workspace.homeCollection)
            let loaded = try await (mine, all)
            (self.mine, self.all) = loaded
            isLoaded = true
        } catch {
            activity.error = .from(error)
        }
    }

    func join(_ train: Train, _ item: Int, in workspace: WorkspaceModel) async {
        await change(item, in: workspace) {
            try await workspace.kernel.attach(item: item, toTrain: train.id)
            return t("Der Datensatz fährt jetzt im Zug „{zug}“.", ["zug": train.name])
        }
    }

    func leave(_ train: Train, _ item: Int, in workspace: WorkspaceModel) async {
        await change(item, in: workspace) {
            try await workspace.kernel.detach(item: item, fromTrain: train.id)
            return t(
                "Der Datensatz fährt nicht mehr im Zug „{zug}“. Er bleibt unverändert in Ihrer Sammlung.",
                ["zug": train.name])
        }
    }

    /// A new train with this record in it.
    func create(name: String, description: String, for item: Int, in workspace: WorkspaceModel) async -> Bool {
        await change(item, in: workspace) {
            let train = try await workspace.kernel.createTrain(
                in: workspace.homeCollection, name: name.trimmed, description: description.nonBlank?.trimmed)
            // Shown even if joining fails: then it is offered, not created twice.
            all.append(train)
            try await workspace.kernel.attach(item: item, toTrain: train.id)
            return t("Der Datensatz fährt jetzt im Zug „{zug}“.", ["zug": train.name])
        }
    }

    func open(_ train: Train, in workspace: WorkspaceModel) {
        workspace.openTrain = train.id
        workspace.view = .trains
    }

    @discardableResult
    private func change(
        _ item: Int, in workspace: WorkspaceModel, _ work: @MainActor () async throws -> String
    ) async -> Bool {
        guard !activity.isBusy else { return false }
        var message = ""
        guard await activity.run({ message = try await work() }) else { return false }
        await load(item, in: workspace)
        await workspace.refreshDetail()
        workspace.message = message
        return true
    }
}

/// What is asked before a piece goes into a layout.
@MainActor
struct LayoutAssignmentDraft {
    enum Target: Hashable { case none, existing(Int), new }
    enum Field { case name, quantity }

    var target: Target
    var newName = ""
    var role = LayoutRole.installed
    var quantity = "1"
    var note = ""
    private(set) var problems: [Field: String] = [:]

    /// Only asks for a layout when there is a choice.
    init(layouts: [LayoutOverview]) {
        target =
            switch layouts.count {
            case 0: .new
            case 1: .existing(layouts[0].id)
            default: .none
            }
    }

    /// Nil when something is missing or unreadable; `problems` then says what.
    mutating func collect() -> LayoutAssignment? {
        problems = [:]
        if target == .new, newName.nonBlank == nil {
            problems[.name] = t("Bitte geben Sie einen Namen für die Anlage ein.")
        }
        guard let count = Numbers.count(quantity) else {
            problems[.quantity] = t("Bitte geben Sie eine ganze Zahl ab 1 ein.")
            return nil
        }
        guard problems.isEmpty, target != .none else { return nil }
        return LayoutAssignment(
            target: target, newName: newName.trimmed, role: role, quantity: count, note: note.nonBlank?.trimmed)
    }
}

/// The checked version of it.
struct LayoutAssignment: Sendable {
    let target: LayoutAssignmentDraft.Target
    let newName: String
    let role: LayoutRole
    let quantity: Int
    let note: String?
}

/// In which layouts a record is, and in which role.
@MainActor @Observable
final class LayoutMembershipModel {
    let activity = Activity()
    private(set) var isLoaded = false
    private(set) var mine: [LayoutMembership] = []
    private(set) var all: [LayoutOverview] = []
    /// A layout that was created although the piece did not get into it.
    /// Trying again must take this one and not create a second.
    private(set) var leftOver: Int?

    /// Does not count as busy: it also runs by itself, and a click in that
    /// moment must not be lost.
    func load(_ item: Int, in workspace: WorkspaceModel) async {
        do {
            async let mine = workspace.kernel.layouts(ofItem: item)
            async let all = workspace.kernel.layouts(in: workspace.homeCollection)
            let loaded = try await (mine, all)
            (self.mine, self.all) = loaded
            isLoaded = true
        } catch {
            activity.error = .from(error)
        }
    }

    /// How many the core will add the new ones to.
    func alreadyThere(_ draft: LayoutAssignmentDraft) -> Int? {
        guard case .existing(let id) = draft.target else { return nil }
        return mine.first { $0.layout.id == id && $0.role == draft.role }?.quantity
    }

    func assign(_ assignment: LayoutAssignment, _ item: Int, in workspace: WorkspaceModel) async -> Bool {
        // The core adds up, so a second click while the first one is on its
        // way would turn twelve into twenty-four.
        guard !activity.isBusy else { return false }
        var name = ""
        let worked = await activity.run {
            let id: Int
            switch assignment.target {
            case .none: throw CancellationError()
            case .existing(let known): id = known
            case .new:
                let layout = try await workspace.kernel.createLayout(
                    in: workspace.homeCollection, LayoutFields(name: assignment.newName))
                (id, leftOver) = (layout.id, layout.id)
                all = try await workspace.kernel.layouts(in: workspace.homeCollection)
            }
            try await workspace.kernel.add(
                item: item, toLayout: id, role: assignment.role, quantity: assignment.quantity,
                notes: assignment.note)
            name = all.first { $0.id == id }?.layout.name ?? assignment.newName
        }
        guard worked else { return false }
        leftOver = nil
        await finish(t("Der Anlage „{name}“ zugeordnet.", ["name": name]), item, in: workspace)
        return true
    }

    func release(_ membership: LayoutMembership, _ item: Int, in workspace: WorkspaceModel) async {
        guard !activity.isBusy else { return }
        let worked = await activity.run {
            try await workspace.kernel.remove(item: item, fromLayout: membership.layout.id, role: membership.role)
        }
        guard worked else { return }
        await finish(
            t("Die Zuordnung ist gelöst. Der Datensatz bleibt in Ihrer Sammlung."), item, in: workspace)
    }

    func open(_ layout: Layout, in workspace: WorkspaceModel) {
        workspace.openLayout = layout.id
        workspace.view = .layouts
    }

    private func finish(_ message: String, _ item: Int, in workspace: WorkspaceModel) async {
        await load(item, in: workspace)
        await workspace.refreshDetail()
        workspace.message = message
    }
}

extension WorkspaceModel {
    /// Trains and layouts never cross the border of a collection.
    fileprivate var homeCollection: Int { detail?.item.collectionId ?? collectionId }
}
