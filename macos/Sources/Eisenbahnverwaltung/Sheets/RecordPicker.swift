import SwiftUI

/// Chooses records of the collection, several at once. What was ticked stays
/// ticked while something else is searched for, and goes in in that order.
struct RecordPicker<Options: View>: View {
    let title: String
    var subtitle: String?
    /// Left out: those that cannot be added again.
    var excluded: Set<Int> = []
    /// Said beside a record, for example how many are there already.
    var note: @MainActor (Int) -> String? = { _ in nil }
    let activity: Activity
    /// Adds the records and returns those it did not get to.
    let add: @MainActor ([Int]) async -> [Int]
    /// What else is asked, below the list. It also decides whether adding makes
    /// sense.
    var isReady = true
    @ViewBuilder let options: Options

    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @State private var text = ""
    @State private var found: [ItemSummary]?
    @State private var chosen: [Int] = []
    @State private var cursor: Int?
    @State private var failed: UserError?
    @FocusState private var focus: Focus?

    private enum Focus { case search, list }

    var body: some View {
        SheetFrame(
            title: title, subtitle: subtitle, width: 620, height: 640, error: activity.error ?? failed, scrolls: false
        ) {
            TextField("", text: $text, prompt: Text(t("Name, Hersteller, Nummer …")))
                .textFieldStyle(.roundedBorder).focused($focus, equals: .search)
                .accessibilityLabel(t("Suchen"))
                .onKeyPress(.downArrow) {
                    cursor = cursor ?? shown.first?.id
                    focus = .list
                    return .handled
                }
            list
            options
        } footer: {
            SheetMessage(
                text: chosen.isEmpty ? "" : t("{n} ausgewählt", ["n": Format.decimal(chosen.count)]),
                busy: activity.isBusy ? t("Wird hinzugefügt …") : nil)
            CloseButton(label: t("Abbrechen"))
            Button(t("Hinzufügen"), action: confirm)
                .keyboardShortcut(.defaultAction).disabled(chosen.isEmpty || !isReady || activity.isBusy)
        }
        .onAppear {
            activity.error = nil
            focus = .search
        }
        .task(id: text) {
            // Long enough for the next letter, too short to be noticed.
            if found != nil { try? await Task.sleep(for: .milliseconds(80)) }
            guard !Task.isCancelled else { return }
            await search()
        }
    }

    private var shown: [ItemSummary] { (found ?? []).filter { !excluded.contains($0.id) } }

    private var list: some View {
        List(selection: $cursor) {
            ForEach(shown) { item in
                PickerRow(
                    item: item, imageId: app.workspace.primaryImages[item.id], note: note(item.id),
                    isChosen: Binding(get: { chosen.contains(item.id) }, set: { _ in toggle(item.id) }))
            }
        }
        .listStyle(.bordered(alternatesRowBackgrounds: false))
        .focused($focus, equals: .list)
        .onKeyPress(.space) {
            guard let cursor else { return .ignored }
            toggle(cursor)
            return .handled
        }
        .overlay { if found != nil, shown.isEmpty { empty } }
        .accessibilityLabel(t("Datensätze der Sammlung"))
    }

    @ViewBuilder
    private var empty: some View {
        if text.nonBlank != nil {
            EmptyState(
                title: t("Nichts gefunden"),
                description: t("Zu diesem Suchtext gibt es nichts, was sich hinzufügen lässt."), symbol: "magnifyingglass")
        } else if excluded.isEmpty {
            EmptyState(
                title: t("Noch keine Datensätze"),
                description: t("Legen Sie mit „Neu“ Ihren ersten Datensatz an."), symbol: "tram")
        } else {
            EmptyState(title: t("Alle Datensätze dieser Sammlung sind schon dabei."), symbol: "checkmark.circle")
        }
    }

    private func toggle(_ id: Int) {
        if let index = chosen.firstIndex(of: id) { chosen.remove(at: index) } else { chosen.append(id) }
    }

    /// The search of the main window, so it finds the same by the same words.
    private func search() async {
        let query = SearchQuery(collectionId: app.workspace.collectionId, text: text.nonBlank?.trimmed)
        do {
            let result = try await app.kernel.search(query)
            guard !Task.isCancelled else { return }
            (found, failed) = (result.items, nil)
        } catch {
            failed = .from(error)
        }
    }

    private func confirm() {
        Task {
            chosen = await add(chosen)
            if chosen.isEmpty { dismiss() }
        }
    }
}

private struct PickerRow: View {
    let item: ItemSummary
    let imageId: Int?
    let note: String?
    @Binding var isChosen: Bool

    var body: some View {
        HStack(spacing: Space.medium) {
            Toggle(item.name, isOn: $isChosen).toggleStyle(.checkbox).labelsHidden()
                .accessibilityHint([facts, note].compactMap { $0 }.joined(separator: ", "))
            HStack(spacing: Space.medium) {
                Thumbnail(imageId: imageId)
                VStack(alignment: .leading, spacing: 1) {
                    Text(item.name).text(.body).lineLimit(1)
                    Text(facts).text(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: Space.medium)
                if let note { Text(note).text(.caption).foregroundStyle(.secondary).lineLimit(1) }
                if item.area != .collection { Badge(text: item.area.label, tone: .accent).fixedSize() }
            }
            .contentShape(.rect)
            .simultaneousGesture(TapGesture().onEnded { isChosen.toggle() })
            .accessibilityHidden(true)
        }
        .padding(.vertical, 2)
    }

    private var facts: String {
        [item.manufacturer, item.category, item.inventoryNumber].compactMap { $0?.nonBlank }.joined(separator: " · ")
    }
}

/// The small picture in a row.
struct Thumbnail: View {
    let imageId: Int?
    @Environment(\.textScale) private var scale

    var body: some View {
        MediaImage(id: imageId, points: 90, fit: .fill)
            .frame(width: 48 * scale, height: 30 * scale)
            .clipShape(.rect(cornerRadius: 4))
    }
}

extension View {
    /// What every sheet a view opens by itself needs from the window.
    func inSheet(of app: AppModel) -> some View {
        environment(app)
            .environment(\.textScale, app.textSize.factor)
            .environment(\.locale, Language.shared.locale)
    }
}
