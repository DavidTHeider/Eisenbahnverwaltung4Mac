import SwiftUI

/// The lists behind the fields: fields on the left, the entries of one of them
/// on the right.
struct CatalogsSheet: View {
    @Environment(AppModel.self) private var app

    var body: some View { Content(model: CatalogsModel(workspace: app.workspace)) }

    private struct Content: View {
        @State var model: CatalogsModel
        /// A row is being edited: Escape then belongs to the row.
        @State private var isEditing = false

        var body: some View {
            SheetFrame(
                title: t("Kataloge"),
                subtitle: t(
                    "Zu jedem Feld eine Liste der Werte, die immer wieder vorkommen. Beim Erfassen wählen Sie daraus, statt zu tippen."
                ),
                width: 900, height: 700, error: model.activity.error, scrolls: false
            ) {
                HStack(alignment: .top, spacing: Space.huge) {
                    FieldList(model: model)
                    if model.setting != nil { CatalogDetail(model: model, isEditing: $isEditing) } else { Spacer() }
                }
            } footer: {
                Button(t("In Datei sichern …"), action: export)
                    .help(t("Schreibt alle Kataloge in eine Datei, zum Aufheben oder Weitergeben."))
                Button(t("Aus Datei einlesen …"), action: pick)
                    .help(t("Zeigt erst, was dazukäme. Vorhandene Einträge bleiben, wie sie sind."))
                SheetMessage(text: model.message)
                CloseButton().disabled(isEditing)
            }
            .task { await model.start() }
            .sheet(item: $model.adoption, onDismiss: model.cancelAdoption) { AdoptionSheet(model: model, adoption: $0) }
            .sheet(item: $model.deletion) { ReplacementSheet(model: model, deletion: $0) }
            .sheet(item: $model.fileImport) { CatalogFileSheet(model: model, file: $0) }
        }

        private func export() {
            Task {
                guard
                    let path = await FilePanels.save(
                        t("Kataloge sichern"), suggested: t("Kataloge") + ".csv", FilePanels.csv)
                else { return }
                _ = await model.export(to: path)
            }
        }

        private func pick() {
            Task {
                guard let path = await FilePanels.open(t("Kataloge einlesen"), FilePanels.tables) else { return }
                await model.preview(path)
            }
        }
    }
}

private struct FieldList: View {
    @Environment(AppModel.self) private var app
    @Environment(\.textScale) private var scale
    let model: CatalogsModel

    var body: some View {
        List(
            selection: Binding(
                get: { model.field }, set: { field in if let field { Task { await model.select(field) } } })
        ) {
            ForEach(model.groups) { group in
                Section {
                    ForEach(group.fields, id: \.self) { field in
                        let catalog = app.workspace.catalogs[field]
                        FieldRow(
                            caption: app.workspace.caption(field), count: catalog?.entries.count ?? 0,
                            isBound: catalog?.enabled ?? false
                        )
                        .tag(field)
                    }
                } header: {
                    Text(group.title).text(.label)
                }
            }
        }
        .listStyle(.bordered(alternatesRowBackgrounds: false))
        .frame(width: 230 * min(scale, 1.4))
        .accessibilityLabel(t("Felder"))
    }
}

private struct FieldRow: View {
    let caption: String
    let count: Int
    let isBound: Bool

    var body: some View {
        HStack(spacing: Space.small) {
            Text(caption).text(.body).lineLimit(1)
            Spacer()
            if isBound {
                Image(systemName: "lock.fill").imageScale(.small).foregroundStyle(.secondary)
                    .help(t("Nur Werte aus der Liste")).accessibilityLabel(t("Nur Werte aus der Liste"))
            }
            if count > 0 { Text(Format.decimal(count)).text(.caption).foregroundStyle(.secondary).monospacedDigit() }
        }
        .accessibilityElement(children: .combine)
    }
}
