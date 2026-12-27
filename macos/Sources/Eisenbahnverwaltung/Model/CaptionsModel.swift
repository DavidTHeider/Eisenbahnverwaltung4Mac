import Observation

/// What the fields are called.
@MainActor @Observable
final class CaptionsModel {
    let workspace: WorkspaceModel
    let activity = Activity()
    /// The captions the application comes with, in the current language.
    private(set) var shipped: [String: String] = [:]

    init(workspace: WorkspaceModel) { self.workspace = workspace }

    func load() async {
        await activity.run { [self] in
            let pairs = try await workspace.kernel.exportFields(english: Language.shared.isEnglish)
            shipped = Dictionary(
                pairs.compactMap { $0.count == 2 ? ($0[0], $0[1]) : nil }, uniquingKeysWith: { first, _ in first })
        }
    }

    /// The user's own caption, empty where the shipped one applies.
    func own(_ field: String) -> String {
        guard let label = workspace.labels.first(where: { $0.field == field }), label.isCustom == true else { return "" }
        return label.label
    }

    func shippedCaption(_ field: String) -> String { shipped[field] ?? workspace.caption(field) }

    /// Empty brings the shipped caption back. So does typing the shipped one:
    /// kept as the user's own it would stay German in English.
    func set(_ field: String, to text: String) async {
        let wanted = text.trimmed == shippedCaption(field) ? "" : text.trimmed
        guard wanted != own(field) else { return }
        await activity.run { [self] in
            try await workspace.kernel.setLabel(field, wanted)
            await workspace.reloadLabels()
            workspace.message =
                wanted.isEmpty ? t("Wieder die vorgegebene Beschriftung") : t("Beschriftung geändert")
        }
    }
}
