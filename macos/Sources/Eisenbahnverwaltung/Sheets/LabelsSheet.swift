import SwiftUI

/// Labels for boxes and shelves. The code is for the user's phone: it leads
/// from the box in the hand back to the number of the record.
struct LabelsSheet: View {
    @Environment(AppModel.self) private var app
    @State private var formatId = Preferences.store.string(forKey: Self.key) ?? ""
    @State private var onlySelected = false
    @State private var skipped = 0
    @State private var pageIndex = 0

    private static let key = "labelFormat"

    private var format: LabelFormat { LabelFormat.all.first { $0.id == formatId } ?? LabelFormat.all[0] }

    var body: some View {
        let workspace = app.workspace
        let items = onlySelected ? workspace.items.filter { $0.id == workspace.selectedId } : workspace.items
        let sheet = LabelSheet(items: items, format: format, skipped: format.hasLines ? 0 : skipped)
        SheetFrame(
            title: t("Etiketten"),
            subtitle: t("Ein Etikett je Datensatz der Trefferliste, zum Aufkleben auf Schachtel oder Regal."),
            width: 780, height: 660, error: workspace.loadingMoreFailed
        ) {
            if workspace.items.isEmpty {
                EmptyState(
                    title: t("Nichts zu beschriften"),
                    description: t("Sobald die Trefferliste etwas enthält, entsteht hier ein Bogen."), symbol: "qrcode"
                )
                .frame(maxWidth: .infinity)
            } else {
                HStack(alignment: .top, spacing: Space.huge) {
                    options(sheet).frame(maxWidth: .infinity, alignment: .leading)
                    LabelPreview(sheet: sheet, index: min(pageIndex, sheet.pages.count - 1)) { pageIndex = $0 }
                }
            }
        } footer: {
            CloseButton()
            Button(t("Drucken …")) { Printing.run(sheet.document, over: NSApp.keyWindow) }
                .keyboardShortcut(.defaultAction)
                .disabled(sheet.count == 0 || !workspace.isComplete)
        }
        .task { await workspace.loadEverything() }
        .onChange(of: formatId) {
            Preferences.store.set(formatId, forKey: Self.key)
            skipped = 0
            pageIndex = 0
        }
    }

    @ViewBuilder
    private func options(_ sheet: LabelSheet) -> some View {
        VStack(alignment: .leading, spacing: Space.huge) {
            LabeledField(label: t("Wofür?")) {
                Picker(t("Wofür?"), selection: $onlySelected) {
                    Text(t("Alle Treffer")).tag(false)
                    Text(t("Nur der ausgewählte Datensatz")).tag(true)
                }
                .pickerStyle(.radioGroup).labelsHidden().carriesCaption()
                .disabled(!app.workspace.items.contains { $0.id == app.workspace.selectedId })
            }
            LabeledField(label: t("Worauf?")) {
                Picker(t("Worauf?"), selection: Binding(get: { format.id }, set: { formatId = $0 })) {
                    ForEach(LabelFormat.all) { Text(t($0.title)).tag($0.id) }
                }
                .pickerStyle(.radioGroup).labelsHidden().carriesCaption()
            }
            if !format.hasLines {
                LabeledField(
                    label: t("Angebrochener Bogen"),
                    help: t("So viele Etiketten sind auf dem ersten Bogen schon abgezogen.")
                ) {
                    Stepper(value: $skipped, in: 0...(format.perPage - 1)) {
                        Text(Format.decimal(skipped)).monospacedDigit()
                    }.carriesCaption()
                }
                note(t("Drucken Sie zuerst auf normales Papier und halten Sie es gegen den Bogen. Im Druckfenster muss die Größe auf 100 % stehen."))
            }
            VStack(alignment: .leading, spacing: Space.small) {
                Text(t("{anzahl} Etiketten · {mit} tragen einen Code.", ["anzahl": sheet.count, "mit": sheet.withCode]))
                if sheet.withCode < sheet.count {
                    note(t("Einen Code gibt es nur mit einer Inventarnummer ohne Umlaute und Sonderzeichen."))
                }
            }
        }
    }

    private func note(_ text: String) -> some View {
        Text(text).text(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }
}

/// The page as it will come out of the printer.
private struct LabelPreview: View {
    let sheet: LabelSheet
    let index: Int
    let show: (Int) -> Void

    private static let width: CGFloat = 300

    var body: some View {
        let paper = PrintDocument.portrait
        let factor = Self.width / paper.width
        VStack(spacing: Space.medium) {
            LabelPage(labels: sheet.pages[index], format: sheet.format)
                .frame(width: paper.width, height: paper.height)
                .background(.white)
                .environment(\.colorScheme, .light)
                .scaleEffect(factor, anchor: .topLeading)
                .frame(width: Self.width, height: paper.height * factor, alignment: .topLeading)
                .clipped()
                .overlay { Rectangle().strokeBorder(.separator) }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(t("Vorschau"))
            if sheet.pages.count > 1 {
                HStack(spacing: Space.medium) {
                    turn("chevron.left", t("Vorige Seite"), to: index - 1)
                    Text(t("Seite {seite} von {anzahl}", ["seite": index + 1, "anzahl": sheet.pages.count]))
                        .monospacedDigit()
                    turn("chevron.right", t("Nächste Seite"), to: index + 1)
                }
            }
        }
    }

    private func turn(_ symbol: String, _ name: String, to page: Int) -> some View {
        Button { show(page) } label: { Image(systemName: symbol) }
            .disabled(!sheet.pages.indices.contains(page))
            .help(name).accessibilityLabel(name)
    }
}

/// One sheet of labels, in real size.
struct LabelPage: View {
    let labels: [LabelContent?]
    let format: LabelFormat

    var body: some View {
        ZStack(alignment: .topLeading) {
            Color.clear
            ForEach(labels.indices, id: \.self) { index in
                if let label = labels[index] {
                    let place = format.frame(at: index)
                    LabelView(label: label, hasLines: format.hasLines)
                        .frame(width: place.width, height: place.height)
                        .offset(x: place.minX, y: place.minY)
                }
            }
        }
        .foregroundStyle(.black)
    }
}

private struct LabelView: View {
    let label: LabelContent
    let hasLines: Bool

    var body: some View {
        HStack(spacing: 4) {
            if let code = label.code {
                LabelCodeShape(modules: LabelCode.modules(code)).fill(.black).frame(width: 78, height: 78)
            }
            VStack(alignment: .leading, spacing: 2) {
                if let number = label.number { Text(number).font(.system(size: 9, design: .monospaced)).lineLimit(2) }
                Text(label.name).font(.system(size: 11, weight: .semibold)).lineLimit(4)
                if let location = label.location { Text(location).font(.system(size: 9)).lineLimit(2) }
            }
            .minimumScaleFactor(0.6)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.leading, label.code == nil ? 12 : 6)
        .padding(.trailing, 8).padding(.vertical, 8)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .overlay { if hasLines { Rectangle().strokeBorder(.black.opacity(0.35), lineWidth: 0.5) } }
    }
}
