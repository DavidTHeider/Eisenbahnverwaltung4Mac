import SwiftUI

/// What was deleted within the last thirty days.
struct TrashSheet: View {
    @Environment(AppModel.self) private var app

    var body: some View { Content(model: TrashModel(workspace: app.workspace)) }

    private struct Content: View {
        @State var model: TrashModel
        @State private var asksForPurge = false

        var body: some View {
            let selected = model.selected
            SheetFrame(
                title: t("Papierkorb"),
                subtitle: t(
                    "Gelöschte Datensätze bleiben 30 Tage erhalten und lassen sich bis dahin zurückholen."),
                width: 680, height: 500, error: model.activity.error, scrolls: false
            ) {
                if model.items.isEmpty, !model.activity.isBusy {
                    EmptyState(
                        title: t("Der Papierkorb ist leer"),
                        description: t(
                            "Gelöschte Datensätze erscheinen hier und bleiben 30 Tage lang wiederherstellbar."),
                        symbol: "trash")
                } else {
                    table
                }
            } footer: {
                SheetMessage(text: model.message)
                if !model.items.isEmpty {
                    Button(t("Endgültig löschen …")) { asksForPurge = true }
                        .disabled(selected.isEmpty || model.activity.isBusy)
                    Button(t("Wiederherstellen")) { restore(model.selection) }
                        .buttonStyle(.borderedProminent).disabled(selected.isEmpty || model.activity.isBusy)
                }
                CloseButton()
            }
            .task { await model.load() }
            .confirmationDialog(t("Endgültig löschen?"), isPresented: $asksForPurge) {
                Button(t("Endgültig löschen"), role: .destructive) {
                    let ids = model.selection
                    Task { await model.purge(ids) }
                }
                Button(t("Abbrechen"), role: .cancel) {}
            } message: {
                if selected.count == 1, let item = selected.first {
                    Text(
                        t(
                            "„{name}“ wird endgültig gelöscht. Das lässt sich nicht rückgängig machen.",
                            ["name": item.name]))
                } else {
                    Text(
                        t(
                            "{anzahl} werden endgültig gelöscht. Das lässt sich nicht rückgängig machen.",
                            ["anzahl": Format.plural(selected.count, t("Datensatz"), t("Datensätze"))]))
                }
            }
        }

        private var table: some View {
            Table(model.items, selection: $model.selection) {
                TableColumn(t("Bezeichnung")) { Text($0.name).text(.body).lineLimit(1) }.width(min: 160, ideal: 320)
                TableColumn(t("Bereich")) { Text($0.area.label).text(.body).lineLimit(1) }.width(min: 80, ideal: 110)
                TableColumn(t("Verbleibend")) { RemainingTime(days: TrashModel.remainingDays($0.deletedAt)) }
                    .width(min: 100, ideal: 130)
            }
            .contextMenu(forSelectionType: Int.self) { ids in
                Button(t("Wiederherstellen")) { restore(ids) }
                Button(t("Endgültig löschen …"), role: .destructive) {
                    model.selection = ids
                    asksForPurge = true
                }
            } primaryAction: { restore($0) }
            .onDeleteCommand { asksForPurge = !model.selection.isEmpty }
            .accessibilityLabel(t("Gelöschte Datensätze mit verbleibender Frist"))
        }

        private func restore(_ ids: Set<Int>) { Task { await model.restore(ids) } }
    }
}

private struct RemainingTime: View {
    let days: Int?

    var body: some View {
        if let days {
            Text(t("noch {dauer}", ["dauer": Format.plural(days, t("Tag"), t("Tage"))]))
                .text(days <= 3 ? .strong : .body).foregroundStyle(days <= 3 ? .orange : .primary).lineLimit(1)
        } else {
            Text(t("unbekannt")).text(.body)
        }
    }
}
