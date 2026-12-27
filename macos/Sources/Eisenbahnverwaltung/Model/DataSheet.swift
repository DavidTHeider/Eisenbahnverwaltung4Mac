import Foundation

/// One record on a page: what is filled in, and nothing else. Screen and paper
/// both show exactly this.
struct DataSheet: Equatable {
    struct Row: Identifiable, Equatable {
        let id: Int
        let label: String
        let value: String
        var isTotal = false
    }

    struct Section: Identifiable, Equatable {
        let title: String
        var rows: [Row] = []
        /// A long text has the section to itself.
        var text: String?

        var id: String { title }
    }

    let title: String
    /// Caption and value of what identifies the piece.
    let badges: [Row]
    let picture: MediaEntry?
    let sections: [Section]

    @MainActor
    init(detail: ItemDetail, trains: [Train], showsPrices: Bool, caption: (String) -> String) {
        let item = detail.item
        title = item.name
        badges =
            [Row(id: 0, label: t("Bereich"), value: item.area.label)]
            + ["inventory_number", "operating_number", "scale"].enumerated().compactMap { index, field in
                item.text(field).map { Row(id: index + 1, label: caption(field), value: $0) }
            }
        picture = detail.images.first(where: \.isPrimary) ?? detail.images.first
        var sections: [Section] = []
        for group in Fields.groups {
            // Without prices the whole block goes, not only the amounts: an
            // empty „Kaufpreis“ still tells the reader that there is one.
            if !showsPrices, group.fields.contains(where: { $0.kind == .money }) { continue }
            let filled = group.fields.filter { $0.name != "name" }.compactMap { spec in
                Self.value(of: spec, in: item).map { (spec, $0) }
            }
            let short = filled.filter { $0.0.kind != .longText }
            if !short.isEmpty { sections.append(Section(title: t(group.title), rows: Self.rows(short.map { (caption($0.0.name), $0.1) }))) }
            for (spec, text) in filled where spec.kind == .longText {
                sections.append(Section(title: caption(spec.name), text: text))
            }
        }
        sections.append(
            Section(
                title: t("Ersatzteile"),
                rows: Self.rows(
                    detail.spareParts.map { part in
                        (
                            part.name + (part.partNumber.map { " (\($0))" } ?? ""),
                            t("{menge} Stück", ["menge": Format.decimal(part.quantity)])
                        )
                    })))
        sections.append(Self.workshop(detail, showsPrices: showsPrices))
        sections.append(
            Section(title: t("Züge"), rows: Self.rows(trains.map { ($0.name, $0.description?.nonBlank ?? "") })))
        self.sections = sections.filter { !$0.rows.isEmpty || $0.text != nil }
    }

    @MainActor
    private static func workshop(_ detail: ItemDetail, showsPrices: Bool) -> Section {
        var rows = rows(
            detail.maintenance.map { event in
                let date = event.eventDate == nil ? t("ohne Datum") : Format.date(event.eventDate)
                let cost = showsPrices ? event.cost.map { " · " + Format.euro($0) } ?? "" : ""
                return ("\(t(event.eventType)): \(event.title)", date + cost)
            })
        // The sum of the core, not one of our own: two sums drift apart.
        if showsPrices, detail.maintenanceCost > 0 {
            rows.append(
                Row(
                    id: rows.count, label: t("Wartungskosten"), value: Format.euro(detail.maintenanceCost),
                    isTotal: true))
        }
        return Section(title: t("Wartungen und Umbauten"), rows: rows)
    }

    private static func rows(_ pairs: [(String, String)]) -> [Row] {
        pairs.enumerated().map { Row(id: $0, label: $1.0, value: $1.1) }
    }

    @MainActor
    private static func value(of spec: FieldSpec, in item: Item) -> String? {
        switch spec.kind {
        case .money: item.number(spec.name).map(Format.euro)
        case .number: item.number(spec.name).map { Format.decimal($0) } ?? item.text(spec.name)
        // A number that is a name: no thousands separator.
        case .year: item.number(spec.name).map { String(Int($0)) } ?? item.text(spec.name)
        case .date: item.text(spec.name).map { Format.date($0) }
        case .text, .longText: item.text(spec.name)
        }
    }
}
