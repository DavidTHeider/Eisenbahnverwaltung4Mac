import Foundation
import Observation

enum ViewName: String, CaseIterable, Identifiable, Sendable {
    case record = "Hauptfenster"
    case list = "Liste"
    case prices = "Preistabelle"
    case catalogue = "Katalog"
    case dataSheet = "Datenblatt"
    case trains = "Zugliste"
    case layouts = "Anlagen"
    case statistics = "Auswertung"

    var id: String { rawValue }

    /// The others show trains, layouts or numbers. The pictures of a record
    /// next to them would only take room.
    var isAboutRecord: Bool { ![.trains, .layouts, .statistics].contains(self) }

    var symbol: String {
        switch self {
        case .record: "rectangle.split.3x1"
        case .list: "list.bullet"
        case .prices: "eurosign.circle"
        case .catalogue: "square.grid.2x2"
        case .dataSheet: "doc.text"
        case .trains: "tram"
        case .layouts: "point.topleft.down.to.point.bottomright.curvepath"
        case .statistics: "chart.bar"
        }
    }
}

/// The state all views share: which collection, which search, which record.
@MainActor @Observable
final class WorkspaceModel {
    static let firstPage = 200

    let kernel: Kernel

    private(set) var isReady = false
    private(set) var isBusy = false
    var error: UserError?
    /// The last thing that happened, for the status bar.
    var message = ""

    private(set) var collections: [Collection] = []
    private(set) var collectionId = 0
    private(set) var captions: [String: String] = [:]
    private(set) var labels: [FieldLabel] = []
    private(set) var catalogs: [String: CatalogForField] = [:]

    var view: ViewName = .record
    /// The train or layout to show next. Its view takes it from here and
    /// clears it.
    var openTrain: Int?
    var openLayout: Int?
    private(set) var query = SearchQuery(collectionId: 0)
    /// What stands in the search field, also before it was searched for.
    var searchText = ""

    private(set) var items: [ItemSummary] = []
    private(set) var total = 0
    /// False while only the first page is there.
    private(set) var isComplete = true
    private(set) var loadingMoreFailed: UserError?
    private(set) var primaryImages: [Int: Int] = [:]
    private(set) var addressConflicts: [AddressConflict] = []

    /// Changes when the marked record moves in the list, too.
    var selectedPosition: Int? { items.firstIndex { $0.id == selectedId } }
    private(set) var selectedId: Int?
    private(set) var detail: ItemDetail?
    private(set) var draft: RecordDraft?

    /// Waits for an answer to „save or discard?“.
    private(set) var pending: PendingAction?

    /// Counts every change of the data, for views that load for themselves.
    private(set) var revision = 0
    /// Counts the collections that were opened. The same numbers mean other
    /// records in the next one.
    private(set) var session = 0

    struct PendingAction: Identifiable {
        let id = UUID()
        fileprivate let run: @MainActor () async -> Void
    }

    /// Told which collection the user works with now.
    @ObservationIgnored var collectionOpened: ((Int) -> Void)?
    @ObservationIgnored private var generation = 0
    @ObservationIgnored private var running = 0

    init(kernel: Kernel) { self.kernel = kernel }

    var isDirty: Bool { draft?.isDirty ?? false }
    var collection: Collection? { collections.first { $0.id == collectionId } }
    var addressConflict: AddressConflict? { addressConflicts.first { $0.itemId == selectedId } }

    var status: String {
        let count = Format.plural(total, t("Datensatz"), t("Datensätze"))
        return message.isEmpty || isDirty ? count : "\(count) · \(message)"
    }

    /// The caption of a field: the user's own, else the one of the language.
    func caption(_ field: String) -> String { captions[field] ?? field }

    // MARK: Loading

    /// Loads everything anew — at the start and whenever the collection was
    /// replaced underneath.
    /// `usable` runs as soon as one can work — of a large collection the first
    /// page is there, the rest follows.
    func start(preferring preferred: Int? = nil, usable: (@MainActor () async -> Void)? = nil) async {
        // All of it, also what is overwritten in a moment: when loading fails,
        // the records of the previous collection must not stay on screen.
        generation += 1
        session += 1
        revision += 1
        isReady = false
        collections = []
        collectionId = 0
        catalogs = [:]
        items = []
        total = 0
        isComplete = true
        loadingMoreFailed = nil
        primaryImages = [:]
        addressConflicts = []
        selectedId = nil
        detail = nil
        draft = nil
        pending = nil
        openTrain = nil
        openLayout = nil
        searchText = ""
        await guarded { [self] in
            let workspace = try await kernel.workspace()
            collections = workspace.collections
            collectionId =
                collections.contains { $0.id == preferred } ? preferred ?? 0 : workspace.activeCollection
            take(workspace.labels)
            query = SearchQuery(collectionId: collectionId)
            await loadCatalogs()
            let mine = await loadFirstPage()
            isReady = true
            await usable?()
            await loadRest(mine)
        }
    }

    private func take(_ labels: [FieldLabel]) {
        self.labels = labels
        captions = Dictionary(
            labels.map { ($0.field, Language.shared.isEnglish ? $0.labelEn : $0.label) },
            uniquingKeysWith: { first, _ in first })
    }

    func languageChanged() {
        take(labels)
        if let item = detail?.item { draft?.languageChanged(item: item) }
    }

    func loadCatalogs() async {
        let wanted = collectionId
        // Without catalogues every field is still an ordinary text field.
        let loaded = (try? await kernel.catalogOverview(in: wanted)) ?? []
        guard collectionId == wanted else { return }
        catalogs = Dictionary(loaded.map { ($0.fieldName, $0) }, uniquingKeysWith: { first, _ in first })
    }

    func reload() async { await loadRest(await loadFirstPage()) }

    /// Returns which loading this was: a newer one makes the rest of it void.
    private func loadFirstPage() async -> Int {
        generation += 1
        let mine = generation
        await guarded { [self] in
            let result = try await kernel.search(query, limit: Self.firstPage)
            guard mine == generation else { return }
            show(result, complete: result.items.count >= result.total)
            await keepOrMoveSelection()
        }
        return mine
    }

    private func loadRest(_ mine: Int) async {
        guard mine == generation else { return }
        revision += 1
        await loadCompanions(mine)
        if !isComplete { await loadEverything() }
    }

    private func show(_ result: SearchResult, complete: Bool) {
        items = result.items
        total = result.total
        isComplete = complete
        loadingMoreFailed = nil
    }

    private func keepOrMoveSelection() async {
        guard let selectedId else {
            await select(items.first?.id)
            return
        }
        // Beyond the first page it may still be there.
        guard isComplete, !items.contains(where: { $0.id == selectedId }) else { return }
        if isDirty {
            message = t(
                "Der geänderte Datensatz passt nicht mehr zur Auswahl. Er bleibt offen, bis Sie ihn speichern oder verlassen."
            )
        } else {
            await select(items.first?.id)
        }
    }

    /// Pictures and address conflicts: nice to have, never a reason for an
    /// error in front of the list.
    private func loadCompanions(_ mine: Int) async {
        async let images = try? kernel.primaryImages(in: collectionId)
        async let conflicts = try? kernel.addressConflicts(in: collectionId)
        let loaded = await (images, conflicts)
        guard mine == generation else { return }
        primaryImages = loaded.0 ?? primaryImages
        addressConflicts = loaded.1 ?? []
    }

    func loadEverything() async {
        guard !isComplete else { return }
        let mine = generation
        do {
            let result = try await kernel.search(query)
            guard mine == generation else { return }
            show(result, complete: true)
            await keepOrMoveSelection()
        } catch {
            guard mine == generation else { return }
            loadingMoreFailed = .from(error)
        }
    }

    /// For what must not be incomplete, such as a printout. A search that starts
    /// meanwhile makes the running one void, so this goes on until all is there.
    /// False when it could not be loaded.
    func loadCompletely() async -> Bool {
        while !isComplete {
            await loadEverything()
            if loadingMoreFailed != nil { return false }
        }
        return true
    }

    func reloadLabels() async {
        await guarded { [self] in take(try await kernel.labels()) }
        await loadCatalogs()
        await reload()
    }

    func reloadCollections() async {
        await guarded { [self] in
            collections = try await kernel.collections()
            if collection == nil, let first = collections.first { await openCollection(first.id) }
        }
    }

    // MARK: Selecting

    private func select(_ id: Int?) async {
        selectedId = id
        guard let id else {
            detail = nil
            draft = nil
            return
        }
        await guarded { [self] in
            let loaded = try await kernel.detail(id)
            // A fast hand on the arrow keys overtakes a slow answer.
            guard selectedId == id else { return }
            detail = loaded
            draft = RecordDraft(item: loaded.item)
        }
        // Not readable: then nothing stands in the form, least of all another
        // record than the one marked in the list.
        if selectedId == id, detail?.item.id != id {
            detail = nil
            draft = nil
        }
    }

    /// Loads media, spare parts and so on again and leaves the form alone.
    func refreshDetail() async {
        guard let id = selectedId else { return }
        await guarded { [self] in
            let loaded = try await kernel.detail(id)
            guard selectedId == id else { return }
            detail = loaded
        }
        await loadCompanions(generation)
        revision += 1
    }

    /// Records were changed from outside the form — a catalogue entry was
    /// renamed. The form follows, except where something was typed: otherwise
    /// the next save would write the old value back.
    func recordsChanged() async {
        if let id = selectedId {
            await guarded { [self] in
                let loaded = try await kernel.detail(id)
                guard selectedId == id else { return }
                detail = loaded
                draft?.markSaved(as: loaded.item)
            }
        }
        await loadCatalogs()
        await reload()
    }

    func requestSelect(_ id: Int?) {
        guard id != selectedId else { return }
        whenSaved { [self] in
            error = nil
            await select(id)
        }
    }

    /// Runs `action` with this record chosen — the one a right click was on.
    func withRecord(_ id: Int, _ action: @escaping @MainActor () -> Void) {
        guard id != selectedId else { return action() }
        whenSaved { [self] in
            error = nil
            await select(id)
            action()
        }
    }

    func requestStep(_ offset: Int) {
        guard !items.isEmpty else { return }
        let current = items.firstIndex { $0.id == selectedId } ?? -1
        requestSelect(items[min(max(current + offset, 0), items.count - 1)].id)
    }

    // MARK: Unsaved changes

    /// Runs `action` — after asking, if the form holds unsaved changes.
    func whenSaved(_ action: @escaping @MainActor () async -> Void) {
        if isDirty {
            pending = PendingAction(run: action)
        } else {
            Task { await action() }
        }
    }

    func cancelPending() { pending = nil }

    /// The question travels along: a dialog clears `pending` when it closes,
    /// and that is before the task of its button runs.
    func discard(andThen action: PendingAction) async {
        pending = nil
        if let item = detail?.item { draft = RecordDraft(item: item) }
        await action.run()
    }

    func save(andThen action: PendingAction) async {
        pending = nil
        // Somebody fast has typed on meanwhile: then the question comes again.
        if await save() { whenSaved(action.run) }
    }

    // MARK: Searching

    func requestCollection(_ id: Int) {
        guard id != collectionId else { return }
        whenSaved { [self] in await openCollection(id) }
    }

    func openCollection(_ id: Int) async {
        collectionOpened?(id)
        collectionId = id
        query.collectionId = id
        // Values of the old collection may not even exist in the new one.
        query.filters = []
        selectedId = nil
        await loadCatalogs()
        await reload()
    }

    func setArea(_ area: Area?) async { await change { $0.area = area } }
    func setText(_ text: String) async { await change { $0.text = text.nonBlank?.trimmed } }

    /// An empty value asks for the records without one, nil for all.
    func setFilter(_ field: String, _ value: String?) async {
        await change { query in
            query.filters.removeAll { $0.field == field }
            if let value { query.filters.append(FieldFilter(field: field, value: value)) }
        }
    }

    func clearFilters() async { await change { $0.filters = [] } }
    func setSort(_ sort: [Sorting]) async { await change { $0.sort = sort } }

    func showAll() async {
        searchText = ""
        await change { $0 = SearchQuery(collectionId: $0.collectionId, sort: $0.sort) }
    }

    private func change(_ edit: (inout SearchQuery) -> Void) async {
        var next = query
        edit(&next)
        guard next != query else { return }
        query = next
        message = ""
        await reload()
    }

    // MARK: Changing records

    /// False when nothing was saved; the reason then stands on screen.
    @discardableResult
    func save() async -> Bool {
        guard let draft else { return false }
        draft.endStep()
        guard draft.isDirty else { return true }
        guard let fields = draft.collect() else {
            message = t("Nicht gespeichert — bitte die markierten Felder prüfen.")
            view = .record
            return false
        }
        var saved = false
        await guarded { [self] in
            let item = try await kernel.updateItem(draft.itemId, fields: fields)
            draft.markSaved(as: item)
            saved = true
            message = t("Gespeichert")
            await refreshAfterSaving(draft.itemId)
        }
        return saved
    }

    private func refreshAfterSaving(_ id: Int) async {
        if selectedId == id, let loaded = try? await kernel.detail(id), selectedId == id { detail = loaded }
        await reload()
    }

    func createRecord() {
        whenSaved { [self] in
            await guarded { [self] in
                let created = try await kernel.createItem(
                    in: collectionId, area: query.area ?? .collection, fields: ["name": .string(t("Neuer Datensatz"))])
                // A search that hides the new record would make it look lost.
                if query.text != nil || !query.filters.isEmpty {
                    searchText = ""
                    query = SearchQuery(collectionId: collectionId, area: query.area, sort: query.sort)
                }
                view = .record
                await select(created.id)
                draft?.wantsFocus = "name"
                await reload()
                message = t("Neuer Datensatz angelegt")
            }
        }
    }

    func duplicate() {
        whenSaved { [self] in
            guard let id = selectedId else { return }
            await guarded { [self] in
                let copy = try await kernel.duplicateItem(id)
                await select(copy.id)
                await reload()
                message = t("Datensatz dupliziert") + missingAttachments(copy)
            }
        }
    }

    func changeArea(_ area: Area, copy: Bool) {
        whenSaved { [self] in
            guard let id = selectedId else { return }
            await guarded { [self] in
                let result = try await kernel.changeArea(of: id, to: area, copy: copy)
                await select(copy ? result.id : id)
                await reload()
                message =
                    copy
                    ? t("Nach {bereich} kopiert", ["bereich": area.label]) + missingAttachments(result)
                    : t(
                        "„{name}“ steht jetzt in: {bereich}",
                        ["name": detail?.item.name ?? "", "bereich": area.label])
                if !copy { askForPrice(in: area) }
            }
        }
    }

    /// Bought or sold: what is missing now is the price.
    private func askForPrice(in area: Area) {
        let field: String? =
            switch area {
            case .collection: "purchase_price"
            case .sales: "sale_price"
            case .wanted: nil
            }
        guard view == .record, let field, draft?.field(field)?.text.isEmpty == true else { return }
        draft?.wantsFocus = field
    }

    func moveToCollection(_ target: Int) {
        whenSaved { [self] in
            guard let id = selectedId else { return }
            await guarded { [self] in
                let result = try await kernel.moveItem(id, toCollection: target)
                let name = collections.first { $0.id == target }?.name ?? ""
                selectedId = nil
                await reload()
                message = movedMessage(result, to: name)
            }
        }
    }

    private func movedMessage(_ result: CollectionMove, to name: String) -> String {
        var parts: [String] = []
        if result.detachedFromTrains > 0 {
            parts.append(
                result.detachedFromTrains == 1
                    ? t("einem Zug") : t("{n} Zügen", ["n": result.detachedFromTrains]))
        }
        if result.detachedFromLayouts > 0 {
            parts.append(
                result.detachedFromLayouts == 1
                    ? t("einer Anlage") : t("{n} Anlagen", ["n": result.detachedFromLayouts]))
        }
        if parts.isEmpty { return t("Nach „{sammlung}“ verschoben", ["sammlung": name]) }
        return t(
            "Nach „{sammlung}“ verschoben · aus {zuege} gelöst",
            ["sammlung": name, "zuege": parts.joined(separator: t(" und "))])
    }

    private func missingAttachments(_ result: CopyOutcome) -> String {
        guard let missing = result.missingAttachments, missing > 0 else { return "" }
        let count = Format.plural(missing, t("Anhang"), t("Anhänge"))
        return " · " + t("{anzahl} fehlten und kamen nicht mit", ["anzahl": count])
    }

    func deleteSelected() async {
        guard let id = selectedId else { return }
        await guarded { [self] in
            try await kernel.deleteItem(id)
            // The neighbour is next, not the top of the list.
            let index = items.firstIndex { $0.id == id } ?? 0
            let rest = items.filter { $0.id != id }
            await select(rest.isEmpty ? nil : rest[min(index, rest.count - 1)].id)
            await reload()
            message = t("In den Papierkorb gelegt. 30 Tage lang wiederherstellbar.")
        }
    }

    func confirmSeen() {
        whenSaved { [self] in
            guard let id = selectedId, let item = detail?.item, item.id == id else { return }
            await guarded { [self] in
                var fields = item.fields
                fields["last_seen_at"] = .string(Dates.today)
                fields["presence"] = "vorhanden"
                try await kernel.updateItem(id, fields: fields)
                await select(id)
                await reload()
                message = t("Als gesehen bestätigt — heute")
            }
        }
    }

    func adoptIntoCatalog(_ field: String, _ value: String) async {
        await guarded { [self] in
            // A field that only offers what belongs to the collection would
            // never offer a value adopted for everywhere.
            let scope = try await kernel.catalogSetting(field, in: collectionId).scope
            _ = try await kernel.adoptValues(field, in: scope == .collection ? collectionId : nil, [value])
            await loadCatalogs()
            message = t("„{wert}“ in den Katalog übernommen", ["wert": value])
        }
    }

    // MARK: Errors

    private func guarded(_ work: @MainActor () async throws -> Void) async {
        running += 1
        isBusy = true
        defer {
            running -= 1
            isBusy = running > 0
        }
        do {
            try await work()
        } catch is CancellationError {
            return
        } catch {
            self.error = .from(error)
        }
    }
}
