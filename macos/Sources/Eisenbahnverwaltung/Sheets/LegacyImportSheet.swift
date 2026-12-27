import SwiftUI

/// The file of an earlier version: look first, then take it over.
struct LegacyImportSheet: View {
    @Environment(AppModel.self) private var app

    var body: some View { LegacySteps(model: LegacyModel(workspace: app.workspace)) }
}

struct LegacySteps: View {
    @Environment(AppModel.self) private var app
    @State var model: LegacyModel

    var body: some View {
        SheetFrame(
            title: t("Alte Sammlung übernehmen"),
            subtitle: t("Übernimmt die Datei einer früheren Fassung — zusätzlich zu dem, was schon da ist."),
            width: 560, error: model.activity.error
        ) {
            if let result = model.result {
                outcome(result)
            } else if let found = model.found {
                Text((model.path as NSString?)?.lastPathComponent ?? "").text(.strong).help(model.path ?? "")
                SectionHeading(title: t("Das steht in der Datei"))
                LegacyFacts(report: found)
                Text(
                    t(
                        "Die alte Datei bleibt unverändert liegen. Was hier hinzukommt, kommt zusätzlich — nichts von dem, was Sie schon erfasst haben, wird ersetzt."
                    )
                )
                .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            } else {
                FileDrop(
                    explanation: t(
                        "Gesucht ist die Datei mit der Endung „.db“. Lassen Sie sie in ihrem Ordner liegen: Die Bilder und Dokumente daneben kommen mit."
                    ),
                    panelMessage: t("Alte Sammlung wählen"), extensions: FilePanels.oldCollections, open: open)
            }
        } footer: {
            SheetMessage(
                text: "",
                busy: model.activity.isBusy && model.found != nil
                    ? t("Die alte Sammlung wird übernommen — bei vielen Bildern dauert das.") : nil)
            if model.result != nil {
                CloseButton()
            } else {
                CloseButton(label: t("Abbrechen")).disabled(model.activity.isBusy)
                if model.found != nil {
                    Button(t("Andere Datei"), action: pick).disabled(model.activity.isBusy)
                    Button(t("Jetzt übernehmen")) { Task { await model.run() } }
                        .keyboardShortcut(.defaultAction).disabled(model.activity.isBusy)
                }
            }
        }
        .takesFile(open: open)
        .interactiveDismissDisabled(model.activity.isBusy)
    }

    @ViewBuilder
    private func outcome(_ result: LegacyReport) -> some View {
        Label(
            t(
                "Alte Sammlung übernommen: {datensaetze}",
                ["datensaetze": Format.plural(result.items, t("Datensatz"), t("Datensätze"))]),
            systemImage: "checkmark.circle.fill"
        )
        .text(.headline)
        LegacyFacts(report: result)
        let losses = LegacyModel.losses(result)
        if !losses.isEmpty {
            Card {
                Label(t("Nicht alles kam an:"), systemImage: "exclamationmark.triangle.fill").text(.strong)
                ProblemList(problems: losses)
            }
        }
        // The records are in collections of their own. Without a way there it
        // looks as if nothing had happened.
        ForEach(model.created) { collection in
            Button(t("„{name}“ öffnen", ["name": collection.name])) {
                app.sheet = nil
                app.workspace.requestCollection(collection.id)
            }
        }
    }

    private func open(_ path: String) { Task { await model.open(path) } }

    private func pick() {
        Task {
            guard let path = await FilePanels.open(t("Alte Sammlung wählen"), FilePanels.oldCollections)
            else { return }
            await model.open(path)
        }
    }
}

private struct LegacyFacts: View {
    let report: LegacyReport

    var body: some View {
        Grid(alignment: .leading, horizontalSpacing: Space.huge, verticalSpacing: Space.small) {
            row(t("Sammlungen"), report.collections)
            row(t("Datensätze").asLabel, report.items)
            row(t("Züge"), report.trains)
            row(t("Wertelisten"), report.valueListEntries)
            row(t("Bilder und Dokumente"), report.mediaReferences)
        }
    }

    private func row(_ label: String, _ value: Int) -> some View {
        GridRow {
            Text(label)
            Text(Format.decimal(value)).monospacedDigit().gridColumnAlignment(.trailing)
        }
        .accessibilityElement(children: .combine)
    }
}
