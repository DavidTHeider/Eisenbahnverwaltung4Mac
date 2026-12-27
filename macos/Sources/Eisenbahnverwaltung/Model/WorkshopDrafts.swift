import Foundation

/// A spare part while it is being written.
@MainActor
struct SparePartDraft {
    enum Field { case name, quantity }

    /// Nil for a new one.
    private(set) var id: Int?
    var name = ""
    var number = ""
    var manufacturer = ""
    var quantity = "1"
    var notes = ""
    private(set) var problems: [Field: String] = [:]

    init() {}

    init(_ part: SparePart) {
        id = part.id
        name = part.name
        number = part.partNumber ?? ""
        manufacturer = part.manufacturer ?? ""
        quantity = Format.input(Double(part.quantity))
        notes = part.notes ?? ""
    }

    /// Nil when something is missing or unreadable; `problems` then says what.
    mutating func collect() -> SparePartFields? {
        problems = [:]
        if name.nonBlank == nil {
            problems[.name] = t("Bitte geben Sie eine Bezeichnung für das Ersatzteil ein.")
        }
        guard let count = Numbers.count(quantity) else {
            problems[.quantity] = t("Bitte geben Sie die Menge als ganze Zahl ab 1 an, zum Beispiel 2.")
            return nil
        }
        guard problems.isEmpty else { return nil }
        return SparePartFields(
            name: name.trimmed, partNumber: number.nonBlank?.trimmed, manufacturer: manufacturer.nonBlank?.trimmed,
            quantity: count, notes: notes.nonBlank?.trimmed)
    }

    func save(_ fields: SparePartFields, to item: Int, in workspace: WorkspaceModel) async throws {
        if let id {
            try await workspace.kernel.updateSparePart(of: item, id, fields)
        } else {
            try await workspace.kernel.addSparePart(to: item, fields)
        }
        await workspace.refreshDetail()
        workspace.message =
            id == nil
            ? t("Das Ersatzteil „{teil}“ ist angelegt.", ["teil": fields.name])
            : t("Das Ersatzteil „{teil}“ ist geändert.", ["teil": fields.name])
    }

    static func remove(_ part: SparePart, in workspace: WorkspaceModel) async throws {
        try await workspace.kernel.removeSparePart(of: part.itemId, part.id)
        await workspace.refreshDetail()
        workspace.message = t("Das Ersatzteil „{teil}“ ist entfernt.", ["teil": part.name])
    }
}

/// An entry of the service history while it is being written.
@MainActor
struct MaintenanceDraft {
    enum Field { case kind, title, date, cost, hours }

    /// What the core offers. Written down here for their translation, and for
    /// the moment before the core has answered.
    static let usualKinds = [
        /* t */ "Wartung", /* t */ "Umbau", /* t */ "Reparatur", /* t */ "Reinigung",
    ]
    /// The choice that opens the field for a word of one's own.
    static let ownKind = ""

    private(set) var id: Int?
    var kind = usualKinds[0]
    var customKind = ""
    var title = ""
    /// Most entries are written on the day of the work.
    var date = Format.date(Dates.today)
    var cost = ""
    var hours = ""
    var notes = ""
    private(set) var problems: [Field: String] = [:]
    /// The date as it is stored, which need not be one.
    private var storedDate: String?

    init() {}

    init(_ event: MaintenanceEvent, kinds: [String] = usualKinds) {
        id = event.id
        let isUsual = kinds.contains(event.eventType)
        kind = isUsual ? event.eventType : Self.ownKind
        customKind = isUsual ? "" : event.eventType
        title = event.title
        storedDate = event.eventDate
        date = Format.date(event.eventDate)
        cost = Format.input(event.cost, money: true)
        hours = Format.input(event.operatingHours)
        notes = event.notes ?? ""
    }

    mutating func collect() -> MaintenanceFields? {
        problems = [:]
        let chosen = (kind == Self.ownKind ? customKind : kind).trimmed
        if chosen.isEmpty {
            problems[.kind] = t("Bitte geben Sie an, um welche Art von Arbeit es sich handelt.")
        }
        if title.nonBlank == nil { problems[.title] = t("Bitte geben Sie einen Titel für den Eintrag ein.") }
        let day = readDate()
        let costs = read(
            cost, .cost,
            invalid: /* t */ "„{wert}“ ist kein Betrag. Bitte geben Sie zum Beispiel 24,50 ein.",
            negative: t("Ein Betrag unter null ergibt keine Kosten."))
        let reading = read(
            hours, .hours,
            invalid: /* t */ "„{wert}“ ist keine Stundenzahl. Bitte geben Sie zum Beispiel 42,5 ein.",
            negative: t("Betriebsstunden unter null gibt es nicht."))
        guard problems.isEmpty else { return nil }
        return MaintenanceFields(
            eventType: chosen, title: title.trimmed, eventDate: day, cost: costs, notes: notes.nonBlank?.trimmed,
            operatingHours: reading)
    }

    private mutating func readDate() -> String? {
        guard let text = date.nonBlank?.trimmed else { return nil }
        // Untouched it stays as it is: an old „Frühjahr 1998“ must not stop
        // anyone from correcting the costs.
        if let storedDate, text == Format.date(storedDate).trimmed { return storedDate }
        if let day = Dates.isoFromInput(text) { return day }
        problems[.date] = t("Bitte geben Sie das Datum als Tag.Monat.Jahr an, zum Beispiel 30.06.2026.")
        return nil
    }

    private mutating func read(_ text: String, _ field: Field, invalid: String, negative: String) -> Double? {
        switch Numbers.parse(text) {
        case .empty: return nil
        case .value(let number) where number >= 0: return number
        case .value: problems[field] = negative
        case .invalid: problems[field] = t(invalid, ["wert": text.trimmed])
        }
        return nil
    }

    func save(_ fields: MaintenanceFields, to item: Int, in workspace: WorkspaceModel) async throws {
        if let id {
            try await workspace.kernel.updateMaintenance(of: item, id, fields)
        } else {
            try await workspace.kernel.addMaintenance(to: item, fields)
        }
        await workspace.refreshDetail()
        workspace.message =
            id == nil
            ? t("Der Eintrag „{titel}“ ist angelegt.", ["titel": fields.title])
            : t("Der Eintrag „{titel}“ ist geändert.", ["titel": fields.title])
    }

    static func remove(_ event: MaintenanceEvent, in workspace: WorkspaceModel) async throws {
        try await workspace.kernel.removeMaintenance(of: event.itemId, event.id)
        await workspace.refreshDetail()
        workspace.message = t("Der Eintrag „{titel}“ ist entfernt.", ["titel": event.title])
    }
}

extension Numbers {
    /// A number of pieces: whole, and at least one. Nil for everything else —
    /// „12x“ is not guessed to be twelve.
    static func count(_ text: String) -> Int? {
        guard case .value(let number) = parse(text), number >= 1 else { return nil }
        return Int(exactly: number)
    }
}
