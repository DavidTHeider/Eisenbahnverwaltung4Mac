import SwiftUI

/// The hits as a table for other programs.
struct ExportSheet: View {
    @Environment(AppModel.self) private var app

    var body: some View { Content(model: ExportModel(workspace: app.workspace)) }

    private struct Content: View {
        @Environment(AppModel.self) private var app
        @State var model: ExportModel

        var body: some View {
            SheetFrame(
                title: t("Exportieren"),
                subtitle: t(
                    "Schreibt die {anzahl} in eine CSV- oder Excel-Datei.",
                    [
                        "anzahl": Format.plural(
                            app.workspace.total, t("gefundenen Datensatz"), t("gefundenen Datensätze"))
                    ]),
                width: 720, height: 640, error: model.activity.error
            ) {
                HStack {
                    Text(t("Welche Felder?")).text(.headline).accessibilityAddTraits(.isHeader)
                    Text("\(model.chosen.count) / \(model.groups.reduce(0) { $0 + $1.fields.count })")
                        .foregroundStyle(.secondary).monospacedDigit()
                    Spacer()
                    Button(t("Alle")) { model.chosen = Set(model.groups.flatMap(\.fields).map(\.name)) }
                    Button(t("Keine")) { model.chosen = [] }
                }
                ForEach(model.groups) { FieldChecks(group: $0, chosen: $model.chosen) }
            } footer: {
                Picker(t("Dateiart"), selection: $model.fileType) {
                    Text("Excel (.xlsx)").tag(ExportModel.FileType.excel)
                    Text("CSV (.csv)").tag(ExportModel.FileType.csv)
                }
                .fixedSize()
                SheetMessage(
                    text: model.chosen.isEmpty
                        ? t("Noch ist kein Feld gewählt — bis dahin bleibt der Export gesperrt.") : "",
                    busy: model.activity.isBusy ? t("Die Datei wird geschrieben — bitte warten.") : nil)
                CloseButton(label: t("Abbrechen"))
                Button(t("Exportieren …"), action: export)
                    .keyboardShortcut(.defaultAction).disabled(!model.canRun)
            }
            .task { await model.load(english: Language.shared.isEnglish) }
            .interactiveDismissDisabled(model.activity.isBusy)
        }

        private func export() {
            Task {
                guard
                    let path = await FilePanels.save(
                        t("Export speichern"), suggested: model.suggestedName, [model.fileType.rawValue])
                else { return }
                if await model.run(to: path, english: Language.shared.isEnglish) { app.sheet = nil }
            }
        }
    }
}

private struct FieldChecks: View {
    @Environment(\.textScale) private var scale
    let group: FieldChoices
    @Binding var chosen: Set<String>

    var body: some View {
        let names = Set(group.fields.map(\.name))
        Card {
            // Ticks and clears the whole group.
            Toggle(
                sources: group.fields.map { isChosen($0.name) }, isOn: \.self
            ) { Text(group.title).text(.strong) }
            .accessibilityHint(names.isSubset(of: chosen) ? t("Keine") : t("Alle"))
            LazyVGrid(
                columns: [GridItem(.adaptive(minimum: 190 * scale), alignment: .topLeading)], alignment: .leading,
                spacing: Space.small
            ) {
                ForEach(group.fields) { field in Toggle(field.label, isOn: isChosen(field.name)) }
            }
            .padding(.leading, Space.huge)
        }
    }

    private func isChosen(_ field: String) -> Binding<Bool> {
        Binding(
            get: { chosen.contains(field) },
            set: { if $0 { chosen.insert(field) } else { chosen.remove(field) } })
    }
}
