import SwiftUI

/// Spare parts and the service history of one record.
///
/// Lists and above all the total come from the core after every change: a sum
/// of our own would drift from the printed sheet one day.
struct WorkshopTab: View {
    let itemId: Int

    /// Written in a sheet and not in the page: whatever is half finished can
    /// then not be left behind by changing the tab or the record.
    private enum Form: Identifiable {
        case part(SparePart?)
        case event(MaintenanceEvent?)

        var id: String {
            switch self {
            case .part(let part): "part-\(part?.id ?? 0)"
            case .event(let event): "event-\(event?.id ?? 0)"
            }
        }
    }

    @Environment(AppModel.self) private var app
    @State private var activity = Activity()
    @State private var kinds = MaintenanceDraft.usualKinds
    @State private var intervals: [ServiceInterval] = []
    @State private var form: Form?
    @State private var removedPart: SparePart?
    @State private var removedEvent: MaintenanceEvent?

    var body: some View {
        let workspace = app.workspace
        VStack(alignment: .leading, spacing: Space.huge) {
            if let error = activity.error { ErrorCard(error: error, dismiss: { activity.error = nil }) }
            if let detail = workspace.detail, detail.item.id == itemId {
                SparePartsCard(
                    parts: detail.spareParts, add: { form = .part(nil) }, edit: { form = .part($0) },
                    remove: { removedPart = $0 })
                MaintenanceCard(
                    events: detail.maintenance, cost: detail.maintenanceCost, intervals: intervals,
                    add: { form = .event(nil) }, edit: { form = .event($0) }, remove: { removedEvent = $0 })
            }
        }
        .task(id: workspace.revision) { await load() }
        .sheet(item: $form) { form in
            Group {
                switch form {
                case .part(let part): SparePartSheet(itemId: itemId, part: part)
                case .event(let event): MaintenanceSheet(itemId: itemId, event: event, kinds: kinds)
                }
            }
            .environment(app)
            .environment(\.textScale, app.textSize.factor)
        }
        .holdsMenuBar(while: form != nil)
        .confirmationDialog(
            t("Ersatzteil „{name}“ entfernen?", ["name": removedPart?.name ?? ""]),
            isPresented: $removedPart.isSet, presenting: removedPart
        ) { part in
            Button(t("Ersatzteil entfernen"), role: .destructive) {
                Task { await activity.run { try await SparePartDraft.remove(part, in: workspace) } }
            }
            Button(t("Abbrechen"), role: .cancel) {}
        } message: { _ in
            Text(
                t(
                    "Das Ersatzteil wird sofort entfernt. Anders als ein Datensatz landet es nicht im Papierkorb. Das Modell selbst bleibt unverändert."
                ))
        }
        .confirmationDialog(
            t("Eintrag „{titel}“ entfernen?", ["titel": removedEvent?.title ?? ""]),
            isPresented: $removedEvent.isSet, presenting: removedEvent
        ) { event in
            Button(t("Wartung entfernen"), role: .destructive) {
                Task { await activity.run { try await MaintenanceDraft.remove(event, in: workspace) } }
            }
            Button(t("Abbrechen"), role: .cancel) {}
        } message: { _ in
            Text(
                t(
                    "Der Eintrag wird sofort entfernt und die Wartungskosten sinken entsprechend. Anders als ein Datensatz landet er nicht im Papierkorb."
                ))
        }
    }

    private func load() async {
        // Without them the fixed kinds are offered and the hint is missing,
        // nothing worse.
        async let offered = try? app.kernel.maintenanceKinds()
        async let hours = try? app.kernel.maintenanceIntervals(of: itemId)
        let loaded = await (offered, hours)
        guard !Task.isCancelled else { return }
        kinds = loaded.0 ?? kinds
        intervals = loaded.1 ?? []
    }
}

private struct SparePartsCard: View {
    let parts: [SparePart]
    let add: () -> Void
    let edit: (SparePart) -> Void
    let remove: (SparePart) -> Void

    var body: some View {
        Card {
            SectionHeading(title: t("Ersatzteile")) {
                Button(t("Ersatzteil anlegen …"), systemImage: "plus", action: add)
            }
            if parts.isEmpty {
                EmptyState(
                    title: t("Noch keine Ersatzteile"),
                    description: t(
                        "Halten Sie fest, welche Teile Sie für dieses Modell auf Lager haben — Haftreifen, Kupplungen, Schleifer."
                    ), symbol: "shippingbox")
                .frame(maxWidth: .infinity)
            } else {
                EntryList(label: t("Ersatzteile"), entries: parts) { part in
                    [
                        EntryAction(title: t("Ersatzteil ändern"), symbol: "pencil", role: .primary) { edit(part) },
                        EntryAction(title: t("Ersatzteil entfernen"), symbol: "trash", role: .removal) {
                            remove(part)
                        },
                    ]
                } row: { part in
                    HStack(alignment: .firstTextBaseline, spacing: Space.large) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(part.name).text(.strong)
                            RowDetail([part.partNumber, part.manufacturer])
                            RowNote(part.notes)
                        }
                        Spacer(minLength: 0)
                        Text(t("{n} Stück", ["n": Format.decimal(part.quantity)])).monospacedDigit()
                    }
                }
            }
        }
    }
}

private struct MaintenanceCard: View {
    let events: [MaintenanceEvent]
    let cost: Double
    let intervals: [ServiceInterval]
    let add: () -> Void
    let edit: (MaintenanceEvent) -> Void
    let remove: (MaintenanceEvent) -> Void

    var body: some View {
        Card {
            SectionHeading(title: t("Wartungen und Umbauten")) {
                Button(t("Wartung anlegen …"), systemImage: "plus", action: add)
            }
            // Before the list, because it answers what one asks it: is
            // something due again? Nothing there means nothing to work out.
            ForEach(intervals, id: \.eventType) { interval in
                Label(
                    t(
                        "{stunden} Stunden seit der letzten {art} am {datum}",
                        [
                            "stunden": Format.decimal(interval.hours), "art": t(interval.eventType),
                            "datum": Format.date(interval.since),
                        ]), systemImage: "gauge.with.needle"
                )
                .foregroundStyle(.secondary)
            }
            if events.isEmpty {
                EmptyState(
                    title: t("Noch keine Wartungen"),
                    description: t(
                        "Halten Sie fest, was Sie an diesem Modell gemacht haben — gefettet, digitalisiert, lackiert. Mit Datum und Kosten, wenn Sie mögen."
                    ), symbol: "wrench.and.screwdriver")
                .frame(maxWidth: .infinity)
            } else {
                EntryList(label: t("Wartungen und Umbauten"), entries: events) { event in
                    [
                        EntryAction(title: t("Wartung ändern"), symbol: "pencil", role: .primary) { edit(event) },
                        EntryAction(title: t("Wartung entfernen"), symbol: "trash", role: .removal) {
                            remove(event)
                        },
                    ]
                } row: { event in
                    MaintenanceRow(event: event)
                }
                Divider()
                HStack(spacing: Space.small) {
                    Spacer()
                    Text(t("Wartungskosten insgesamt:"))
                    Text(Format.euro(cost)).text(.strong).monospacedDigit()
                }
                .accessibilityElement(children: .combine)
            }
        }
    }
}

private struct MaintenanceRow: View {
    let event: MaintenanceEvent

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.large) {
            VStack(alignment: .leading, spacing: 2) {
                Text(event.title).text(.strong)
                RowDetail([
                    t(event.eventType), event.eventDate.map(Format.date) ?? t("ohne Datum"),
                    event.operatingHours.map { t("bei {n} Betriebsstunden", ["n": Format.decimal($0)]) },
                ])
                RowNote(event.notes)
            }
            Spacer(minLength: 0)
            if let cost = event.cost { Text(Format.euro(cost)).monospacedDigit() }
        }
    }
}

/// What is known, in one line; what is not leaves no gap.
private struct RowDetail: View {
    let parts: [String?]

    init(_ parts: [String?]) { self.parts = parts }

    var body: some View {
        let text = parts.compactMap { $0?.nonBlank }.joined(separator: " · ")
        if !text.isEmpty { Text(text).text(.label).foregroundStyle(.secondary) }
    }
}

private struct RowNote: View {
    let note: String?

    init(_ note: String?) { self.note = note }

    var body: some View {
        if let note = note?.nonBlank {
            Text(note).text(.label).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }
}

extension Optional {
    /// For questions about one thing: open while there is one.
    var isSet: Bool {
        get { self != nil }
        set { if !newValue { self = nil } }
    }
}
