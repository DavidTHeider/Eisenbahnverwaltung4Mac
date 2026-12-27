import SwiftUI

@testable import Eisenbahnverwaltung

extension Snapshots {
    /// The size a sheet takes at the chosen size of text.
    private static func sheet(_ width: CGFloat, _ height: CGFloat) -> CGSize {
        let size = ProcessInfo.processInfo.environment["EBV_TEXT"].flatMap(TextSize.init) ?? .normal
        return CGSize(width: min(width * size.factor, 1100), height: min(height * size.factor, 760))
    }

    static let data: [Picture] = [
        ("sammlungen", sheet(620, 540), AnyView(CollectionsSheet())),
        ("papierkorb", sheet(680, 500), AnyView(PreparedTrash())),
        ("export", sheet(720, 640), AnyView(ExportSheet())),
        ("import", sheet(740, 460), AnyView(ImportSheet())),
        ("import-spalten", sheet(740, 660), AnyView(PreparedImport(runs: false))),
        ("import-ergebnis", sheet(740, 660), AnyView(PreparedImport(runs: true))),
        ("altbestand", sheet(560, 480), AnyView(PreparedLegacy(runs: false))),
        ("altbestand-fertig", sheet(560, 560), AnyView(PreparedLegacy(runs: true))),
        ("sicherungen", sheet(720, 620), AnyView(BackupsSheet())),
        ("sicherungen-kennwort", sheet(720, 620), AnyView(PreparedBackups(step: .password))),
        ("zurueckspielen", sheet(560, 420), AnyView(PreparedBackups(step: .question))),
        ("kataloge", sheet(900, 700), AnyView(CatalogsSheet())),
        ("kataloge-gebunden", CGSize(width: 700, height: 1100), AnyView(PreparedCatalog(step: .bound))),
        ("kataloge-uebernehmen", sheet(500, 520), AnyView(PreparedCatalog(step: .adoption))),
        ("kataloge-ersetzen", sheet(500, 420), AnyView(PreparedCatalog(step: .replacement))),
    ]
}

/// The sheets in the middle of their work, with the sample collection.
private struct PreparedImport: View {
    let runs: Bool
    @Environment(AppModel.self) private var app
    @State private var model: ImportModel?

    var body: some View {
        ZStack { if let model { ImportSteps(model: model) } }
            .task {
                let next = ImportModel(workspace: app.workspace)
                let path = FileManager.default.temporaryDirectory.appendingPathComponent("Vereinsliste.csv")
                // As a spreadsheet on Windows writes it, with what people type.
                let text = #"""
                    Bezeichnung;Hersteller;Artikel-Nr.;Art;Kaufpreis;Gekauft am;Standort;Notizen
                    "BR 50 1002";Märklin;37819;Dampflok;1.249,90 €;03.05.19;"Vitrine 1";"Rauchsatz, ""neu"""
                    Köf II;Brawa;0472;Diesellok;149,-;2018-11-02;Schachtel 9;
                    VT 11.5;Märklin;37605;Triebwagen;viel;31.02.2020;Vitrine 2;Preis unklar
                    ;Roco;66215;Güterwagen;24,5;12.12.2021;;ohne Namen
                    E 18 08;Roco;63629;Elok;219,00;1.1.2020;Vitrine 2;
                    """#
                try? text.data(using: .windowsCP1252)?.write(to: path)
                await next.open(path.path)
                if runs { _ = await next.run() }
                model = next
            }
    }
}

private struct PreparedTrash: View {
    @Environment(AppModel.self) private var app
    @State private var isReady = false

    var body: some View {
        ZStack { if isReady { TrashSheet() } }
            .task {
                for name in ["Schienenbus VT 98", "Kesselwagen Shell", "Donnerbüchse"] {
                    let item = try? await app.kernel.createItem(
                        in: app.workspace.collectionId, area: .collection, fields: ["name": .string(name)])
                    if let item { try? await app.kernel.deleteItem(item.id) }
                }
                isReady = true
            }
    }
}

private struct PreparedLegacy: View {
    let runs: Bool
    @Environment(AppModel.self) private var app
    @State private var model: LegacyModel?

    var body: some View {
        ZStack { if let model { LegacySteps(model: model) } }
            .task {
                let next = LegacyModel(workspace: app.workspace)
                if let path = try? oldCollection(named: "Dachboden") { await next.open(path) }
                if runs { _ = await next.run() }
                model = next
            }
    }
}

private struct PreparedBackups: View {
    enum Step { case password, question }
    let step: Step
    @Environment(AppModel.self) private var app
    @State private var model: BackupsModel?

    var body: some View {
        ZStack {
            if let model {
                if let choice = model.choice {
                    RestoreQuestion(model: model, choice: choice)
                } else {
                    BackupList(model: model)
                }
            }
        }
        .task {
            let next = BackupsModel(workspace: app.workspace)
            _ = await next.create()
            if step == .password {
                next.protects = true
                next.password = "ein Satz"
                next.repeated = "ein Satz"
                _ = await next.create()
                next.protects = true
                next.password = "ein Satz"
                next.repeated = "ein Saz"
            } else if let file = next.files.first(where: { !$0.isEncrypted }) {
                await next.choose(file)
            }
            model = next
        }
    }
}

private struct PreparedCatalog: View {
    enum Step { case bound, adoption, replacement }
    let step: Step
    @Environment(AppModel.self) private var app
    @State private var model: CatalogsModel?
    @State private var isEditing = false

    var body: some View {
        ZStack {
            if let model {
                if let adoption = model.adoption {
                    AdoptionSheet(model: model, adoption: adoption)
                } else if let deletion = model.deletion {
                    ReplacementSheet(model: model, deletion: deletion)
                } else {
                    CatalogDetail(model: model, isEditing: $isEditing).padding()
                }
            }
        }
        .task {
            let next = CatalogsModel(workspace: app.workspace)
            await next.start()
            await next.select("manufacturer")
            switch step {
            case .bound:
                _ = await next.add("Dingler", everywhere: false)
                _ = await next.add("Günther", everywhere: true)
                if let retired = next.entries.first(where: { $0.value == "Günther" }) {
                    await next.setOffered(retired, false)
                }
                let item = try? await app.kernel.createItem(
                    in: app.workspace.collectionId, area: .collection,
                    fields: ["name": "Eigenbau", "manufacturer": "Bastler Müller"])
                if item == nil { return }
                if next.entries.isEmpty { _ = await next.add("Roco", everywhere: true) }
                await next.setBound(true)
                if let adoption = next.adoption { _ = await next.adopt(adoption, values: []) }
            case .adoption:
                for field in next.groups.flatMap(\.fields) where next.adoption == nil {
                    await next.select(field)
                    await next.setBound(true)
                }
            case .replacement:
                await next.select("gattung")
                await next.offerExisting()
                if let adoption = next.adoption {
                    _ = await next.adopt(adoption, values: Set(adoption.proposals.map(\.value)))
                }
                if let entry = next.entries.first(where: { !$0.isSystem }) { await next.askDelete(entry) }
            }
            model = next
        }
    }
}
