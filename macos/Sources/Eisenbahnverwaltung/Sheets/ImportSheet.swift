import SwiftUI

/// A table comes in: choose the file, agree on what each column means, run.
struct ImportSheet: View {
    @Environment(AppModel.self) private var app

    var body: some View { ImportSteps(model: ImportModel(workspace: app.workspace)) }
}

struct ImportSteps: View {
    @Environment(AppModel.self) private var app
    @State var model: ImportModel

    var body: some View {
        SheetFrame(
            title: t("Importieren"),
            subtitle: t(
                "Übernimmt Zeilen aus einer CSV- oder Excel-Datei in die Sammlung „{sammlung}“.",
                ["sammlung": app.workspace.collection?.name ?? ""]),
            width: 740, height: model.preview == nil ? nil : 660, error: model.activity.error
        ) {
            if let report = model.report {
                ImportResult(report: report)
            } else if let preview = model.preview {
                Agreement(model: model, preview: preview)
            } else {
                FileDrop(
                    explanation: t(
                        "Wählen Sie eine CSV- oder Excel-Datei. Vor dem Übernehmen sehen Sie, welche Spalte in welches Feld geht, und die ersten Zeilen zur Kontrolle."
                    ),
                    panelMessage: t("Tabelle zum Importieren wählen"), extensions: FilePanels.tables, open: open)
            }
        } footer: {
            SheetMessage(
                text: model.report == nil && model.preview != nil ? model.blocker ?? "" : "",
                busy: model.activity.isBusy ? t("Die Datei wird eingelesen — bitte warten.") : nil)
            if model.report != nil {
                Button(t("Weitere Datei"), action: pick)
                CloseButton()
            } else {
                CloseButton(label: t("Abbrechen")).disabled(model.activity.isBusy)
                if let preview = model.preview {
                    Button(t("Andere Datei"), action: pick).disabled(model.activity.isBusy)
                    Button(
                        t(
                            "{anzahl} importieren",
                            ["anzahl": Format.plural(preview.totalRows, t("Zeile"), t("Zeilen"))])
                    ) { Task { await model.run() } }
                    .keyboardShortcut(.defaultAction)
                    .disabled(model.blocker != nil || model.activity.isBusy || preview.totalRows == 0)
                }
            }
        }
        .takesFile(open: open)
        .interactiveDismissDisabled(model.activity.isBusy)
    }

    private func open(_ path: String) { Task { await model.open(path) } }

    private func pick() {
        Task {
            guard let path = await FilePanels.open(t("Tabelle zum Importieren wählen"), FilePanels.tables)
            else { return }
            await model.open(path)
        }
    }
}

private struct Agreement: View {
    @Bindable var model: ImportModel
    let preview: ImportPreview
    @State private var showsRows = false

    var body: some View {
        HStack(spacing: Space.medium) {
            Image(systemName: "doc.text").foregroundStyle(.secondary).accessibilityHidden(true)
            Text((model.path as NSString?)?.lastPathComponent ?? "").text(.strong).lineLimit(1).truncationMode(.middle)
                .help(model.path ?? "")
            Text(Format.plural(preview.totalRows, t("Zeile"), t("Zeilen"))).foregroundStyle(.secondary)
            Spacer()
            Picker(t("In den Bereich"), selection: $model.area) {
                ForEach(Area.allCases) { Text($0.label).tag($0) }
            }
            .fixedSize()
        }
        SectionHeading(title: t("Welche Spalte wird welches Feld?"))
        Grid(alignment: .leading, horizontalSpacing: Space.large, verticalSpacing: Space.medium) {
            GridRow {
                Text(t("In der Datei"))
                Text(t("Zum Beispiel"))
                Text(t("Wird zu"))
            }
            .text(.label).foregroundStyle(.secondary)
            Divider()
            ForEach(model.columns, id: \.self) { column in
                ColumnRow(
                    column: column, examples: model.examples(for: column), groups: model.groups,
                    field: Binding(get: { model.mapping[column] }, set: { model.assign($0, to: column) }))
            }
        }
        DisclosureGroup(t("Die ersten Zeilen"), isExpanded: $showsRows) { FirstRows(preview: preview) }
    }
}

private struct ColumnRow: View {
    @Environment(\.textScale) private var scale
    let column: String
    let examples: [String]
    let groups: [FieldChoices]
    @Binding var field: String?

    var body: some View {
        let title = column.nonBlank ?? t("(ohne Überschrift)")
        GridRow {
            Text(title).text(field == nil ? .body : .strong).lineLimit(2)
                .frame(maxWidth: .infinity, alignment: .leading)
            Text(examples.joined(separator: " · ")).foregroundStyle(.secondary).lineLimit(1)
                .frame(maxWidth: .infinity, alignment: .leading)
                .help(examples.joined(separator: "\n"))
            Picker(title, selection: $field) {
                Text(t("nicht übernehmen")).tag(String?.none)
                ForEach(groups) { group in
                    Section(group.title) {
                        ForEach(group.fields) { Text($0.label).tag(String?.some($0.name)) }
                    }
                }
            }
            .labelsHidden().frame(width: 230 * scale, alignment: .leading)
            .foregroundStyle(field == nil ? .secondary : .primary)
        }
    }
}

private struct FirstRows: View {
    let preview: ImportPreview

    var body: some View {
        ScrollView(.horizontal) {
            Grid(alignment: .leading, horizontalSpacing: Space.huge, verticalSpacing: Space.small) {
                GridRow { ForEach(preview.columns.indices, id: \.self) { cell(preview.columns[$0], .strong) } }
                Divider()
                ForEach(preview.rows.indices, id: \.self) { index in
                    let row = preview.rows[index]
                    GridRow {
                        ForEach(preview.columns.indices, id: \.self) { column in
                            cell(row.indices.contains(column) ? row[column] : "", .body)
                        }
                    }
                }
            }
            .padding(.vertical, Space.medium)
        }
        .textSelection(.enabled)
    }

    private func cell(_ text: String, _ role: TextRole) -> some View {
        // Long descriptions would push everything else out of sight.
        Text(text.count > 60 ? text.prefix(60) + "…" : text).text(role).lineLimit(1)
    }
}

/// What arrived, and every row that did not, with its reason.
struct ImportResult: View {
    let report: ImportReport

    var body: some View {
        Label {
            Text(
                t(
                    "{uebernommen} übernommen, {uebersprungen} übersprungen.",
                    [
                        "uebernommen": Format.plural(report.imported, t("Datensatz"), t("Datensätze")),
                        "uebersprungen": report.skipped,
                    ]))
        } icon: {
            Image(systemName: report.problems.isEmpty ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                .foregroundStyle(report.problems.isEmpty ? .green : .orange)
        }
        .text(.headline)
        ProblemList(problems: report.shownProblems)
    }
}

struct ProblemList: View {
    let problems: [String]

    var body: some View {
        if !problems.isEmpty {
            LazyVStack(alignment: .leading, spacing: Space.small) {
                ForEach(problems.indices, id: \.self) { index in
                    Text(problems[index]).fixedSize(horizontal: false, vertical: true)
                }
            }
            .textSelection(.enabled)
        }
    }
}
