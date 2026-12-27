import SwiftUI

/// „Do I still have traction tyres 7153?“ — the question before ordering.
struct StockSheet: View {
    @Environment(AppModel.self) private var app
    @State private var stock: [StockRow]?
    @State private var text = ""
    @State private var activity = Activity()
    @FocusState private var isFocused: Bool

    var body: some View {
        let shown = (stock ?? []).filter { $0.matches(text) }
        SheetFrame(
            title: t("Ersatzteilbestand"),
            subtitle: t("Alle Ersatzteile dieser Sammlung, zusammengezählt über alle Modelle."), width: 680, height: 600,
            error: activity.error
        ) {
            if let stock {
                if stock.isEmpty {
                    EmptyState(
                        title: t("Noch keine Ersatzteile"),
                        description: t(
                            "Sobald Sie an einem Modell Ersatzteile festhalten, stehen sie hier zusammengezählt — mit der Frage im Blick, ob noch welche da sind."
                        ),
                        symbol: "shippingbox").frame(maxWidth: .infinity)
                } else {
                    FormField(label: t("Bestand durchsuchen"), text: $text, prompt: t("Suchen …")).focused($isFocused)
                    if shown.isEmpty {
                        EmptyState(
                            title: t("Nichts gefunden"),
                            description: t("Gesucht wird nach Bezeichnung, Nummer, Hersteller und Modell."),
                            symbol: "magnifyingglass").frame(maxWidth: .infinity)
                    }
                    LazyVStack(spacing: 0) {
                        ForEach(shown) { StockLine(row: $0) }
                    }
                }
            } else if activity.error == nil {
                ProgressView(t("Der Bestand wird gezählt …")).frame(maxWidth: .infinity)
            }
        } footer: {
            CloseButton()
        }
        .task {
            await activity.run {
                stock = try await app.kernel.sparePartStock(in: app.workspace.collectionId).map(StockRow.init)
            }
            isFocused = true
        }
    }
}

private struct StockLine: View {
    let row: StockRow

    var body: some View {
        VStack(alignment: .leading, spacing: Space.small) {
            HStack(alignment: .firstTextBaseline) {
                Text(row.name).text(.strong).textSelection(.enabled)
                Text([row.partNumber, row.manufacturer].compactMap(\.self).joined(separator: " · "))
                    .foregroundStyle(.secondary).textSelection(.enabled)
                Spacer()
                Text(t("{menge} Stück", ["menge": Format.decimal(row.quantity)])).text(.strong).monospacedDigit()
            }
            .accessibilityElement(children: .combine)
            WrappingRow(spacing: Space.large) {
                ForEach(row.uses) { use in
                    JumpToRecord(
                        id: use.itemId,
                        label: t("{modell} ({menge})", ["modell": use.name, "menge": Format.decimal(use.quantity)]))
                }
            }
            Divider().padding(.top, Space.small)
        }
        .padding(.top, Space.medium)
    }
}

/// Found, not forbidden: some people do own a model twice.
struct DuplicatesSheet: View {
    @Environment(AppModel.self) private var app
    @State private var groups: [DuplicateGroup]?
    @State private var activity = Activity()

    var body: some View {
        SheetFrame(
            title: t("Doppelt erfasst?"), subtitle: t("Datensätze, die dasselbe Modell zu sein scheinen."), width: 600,
            height: 560, error: activity.error
        ) {
            if let groups {
                if groups.isEmpty {
                    EmptyState(
                        title: t("Nichts doppelt"),
                        description: t(
                            "Keine zwei Datensätze teilen sich eine Inventarnummer oder dieselbe Artikelnummer desselben Herstellers."
                        ),
                        symbol: "checkmark.circle").frame(maxWidth: .infinity)
                } else {
                    Text(
                        t(
                            "Gefunden, nicht beanstandet: manchmal besitzt man ein Modell wirklich zweimal. Sehen Sie nach und entscheiden Sie selbst — hier wird nichts gelöscht."
                        )
                    )
                    .fixedSize(horizontal: false, vertical: true)
                    Text(Format.plural(groups.count, t("Fund"), t("Funde"))).foregroundStyle(.secondary)
                    ForEach(Array(groups.enumerated()), id: \.offset) { _, group in DuplicateCard(group: group) }
                }
            } else if activity.error == nil {
                ProgressView(t("Die Sammlung wird verglichen …")).frame(maxWidth: .infinity)
            }
        } footer: {
            CloseButton()
        }
        .task {
            await activity.run { groups = try await app.kernel.duplicates(in: app.workspace.collectionId) }
        }
    }
}

private struct DuplicateCard: View {
    let group: DuplicateGroup

    var body: some View {
        Card {
            HStack(alignment: .firstTextBaseline) {
                Text(group.value).text(.strong).textSelection(.enabled)
                Text(
                    group.kind == .inventoryNumber
                        ? t("Dieselbe Inventarnummer") : t("Derselbe Hersteller und dieselbe Artikelnummer")
                )
                .text(.caption).foregroundStyle(.secondary)
            }
            ForEach(group.items) { member in
                HStack(alignment: .firstTextBaseline, spacing: Space.large) {
                    JumpToRecord(id: member.id, label: member.name)
                    Spacer()
                    // As it is written there: „A-100“ and „a-100“ are one find.
                    Text(member.written).text(.label).monospaced().foregroundStyle(.secondary).lineLimit(1)
                }
            }
        }
    }
}

private struct JumpToRecord: View {
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    let id: Int
    let label: String

    var body: some View {
        Button(label) {
            dismiss()
            app.workspace.jump(to: id)
        }
        .buttonStyle(.link).lineLimit(1)
        .help(t("Datensatz öffnen"))
    }
}
