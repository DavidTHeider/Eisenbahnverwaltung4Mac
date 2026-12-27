import SwiftUI

/// Which of the values in the records go into the catalogue.
struct AdoptionSheet: View {
    @Environment(\.dismiss) private var dismiss
    let model: CatalogsModel
    let adoption: CatalogsModel.Adoption
    @State private var chosen: Set<String>

    init(model: CatalogsModel, adoption: CatalogsModel.Adoption) {
        self.model = model
        self.adoption = adoption
        _chosen = State(initialValue: Set(adoption.proposals.map(\.value)))
    }

    var body: some View {
        SheetFrame(
            title: t("Vorhandene Werte übernehmen"),
            subtitle: t("In Ihren Datensätzen stehen bereits Werte. Sollen sie in den Katalog aufgenommen werden?"),
            width: 500, height: adoption.proposals.count > 8 ? 560 : nil
        ) {
            ForEach(adoption.proposals) { proposal in
                HStack(alignment: .firstTextBaseline) {
                    Toggle(
                        isOn: Binding(
                            get: { chosen.contains(proposal.value) },
                            set: { if $0 { chosen.insert(proposal.value) } else { chosen.remove(proposal.value) } })
                    ) {
                        Text(proposal.value)
                        if proposal.spellings.count > 1 {
                            Text(
                                t(
                                    "Auch geschrieben als: {andere}",
                                    ["andere": proposal.spellings.dropFirst().joined(separator: ", ")])
                            )
                            .text(.caption)
                        }
                    }
                    Spacer()
                    Text(Format.plural(proposal.count, t("Datensatz"), t("Datensätze"))).foregroundStyle(.secondary)
                }
            }
            if adoption.binds, chosen.count < adoption.proposals.count {
                Text(t("Was Sie weglassen, bleibt in den Datensätzen stehen und wird dort als „nicht im Katalog“ gekennzeichnet."))
                    .text(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        } footer: {
            Button(chosen.isEmpty ? t("Alle") : t("Keine")) {
                chosen = chosen.isEmpty ? Set(adoption.proposals.map(\.value)) : []
            }
            SheetMessage(text: "")
            CloseButton(label: t("Abbrechen"))
            Button(adoption.binds ? t("Übernehmen und einschalten") : t("Übernehmen")) {
                Task { _ = await model.adopt(adoption, values: chosen) }
            }
            .keyboardShortcut(.defaultAction).disabled(!adoption.binds && chosen.isEmpty)
        }
    }
}

/// An entry that is in use needs a successor — or merely retires.
struct ReplacementSheet: View {
    @Environment(AppModel.self) private var app
    let model: CatalogsModel
    let deletion: CatalogsModel.Deletion
    @State private var replacement = ""

    var body: some View {
        let others = model.offered.filter { $0.id != deletion.entry.id }
        SheetFrame(title: t("„{name}“ löschen?", ["name": deletion.entry.value]), width: 500) {
            Text(usage).fixedSize(horizontal: false, vertical: true)
            if others.isEmpty {
                Text(t("Legen Sie zuerst den Eintrag an, der dort stattdessen stehen soll."))
                    .fixedSize(horizontal: false, vertical: true)
            } else {
                Picker(t("Ersetzen durch"), selection: $replacement) {
                    Text(t("— bitte wählen —")).tag("")
                    ForEach(others) { Text($0.value).tag($0.value) }
                }
            }
            Text(
                t(
                    "Soll der Wert in den Datensätzen bleiben? Dann genügt „Nicht mehr anbieten“: Er verschwindet nur aus der Auswahl."
                )
            )
            .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        } footer: {
            CloseButton(label: t("Abbrechen"))
            Button(t("Nicht mehr anbieten")) { Task { await model.setOffered(deletion.entry, false) } }
                .disabled(!deletion.entry.active)
            Button(t("Ersetzen und löschen")) {
                Task { await model.delete(deletion, replacement: replacement) }
            }
            .keyboardShortcut(.defaultAction).disabled(replacement.isEmpty)
        }
    }

    private var usage: String {
        var text = t(
            "„{wert}“ steht in {anzahl}.",
            [
                "wert": deletion.entry.value,
                "anzahl": Format.plural(deletion.usage.total, t("Datensatz"), t("Datensätzen")),
            ])
        let perCollection = deletion.usage.perCollection.filter { $0.count == 2 }
        if perCollection.contains(where: { $0[0] != app.workspace.collectionId }) {
            // A deletion here reaches into the other collections.
            text +=
                " ("
                + perCollection.map { pair in
                    let name = app.workspace.collections.first { $0.id == pair[0] }?.name ?? "?"
                    return "\(name): \(Format.decimal(pair[1]))"
                }.joined(separator: ", ") + ")"
        }
        if deletion.usage.inTrash > 0 {
            text +=
                " "
                + t(
                    "Dazu {anzahl} im Papierkorb.",
                    ["anzahl": Format.plural(deletion.usage.inTrash, t("Datensatz"), t("Datensätze"))])
        }
        return text
    }
}

/// What a file of catalogues would do, before it does it.
struct CatalogFileSheet: View {
    let model: CatalogsModel
    let file: CatalogsModel.FileImport

    var body: some View {
        let problems = file.report.shownProblems
        SheetFrame(
            title: t("Kataloge einlesen"), subtitle: (file.path as NSString).lastPathComponent, width: 520,
            height: problems.count > 6 ? 480 : nil
        ) {
            Text(
                t(
                    "{neu} Einträge kämen dazu, {uebersprungen} würden übersprungen.",
                    ["neu": file.report.imported, "uebersprungen": file.report.skipped])
            )
            .text(.strong)
            ProblemList(problems: problems)
        } footer: {
            CloseButton(label: t("Abbrechen"))
            Button(t("Einlesen")) { Task { _ = await model.importFile(file) } }
                .keyboardShortcut(.defaultAction).disabled(file.report.imported == 0)
        }
    }
}
