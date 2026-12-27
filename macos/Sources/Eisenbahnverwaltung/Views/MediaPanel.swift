import QuickLook
import SwiftUI

/// Pictures and documents of the chosen record. Files are copied into the
/// collection, never merely linked.
struct MediaPanel: View {
    @Environment(AppModel.self) private var app
    @State var model = MediaModel()
    @State private var isTargeted = false

    var body: some View {
        Group {
            if let detail = app.workspace.detail {
                VStack(spacing: 0) {
                    MediaList(detail: detail, model: model)
                    Divider()
                    MediaFooter(model: model)
                }
            } else {
                EmptyState(
                    title: t("Keine Medien"),
                    description: t("Bilder und Dokumente eines Datensatzes erscheinen hier."), symbol: "photo")
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .onDrop(of: AttachmentSource.types, isTargeted: $isTargeted) { _ in
            guard app.workspace.detail != nil else { return false }
            // Read at once and in order; the item providers would hand over
            // one by one, whenever they please.
            return add(from: NSPasteboard(name: .drag))
        }
        .overlay { if isTargeted, app.workspace.detail != nil { DropHint() } }
        .onChange(of: app.workspace.selectedId) {
            model.selection = nil
            model.failures = []
            model.activity.error = nil
        }
    }

    private func add(from pasteboard: NSPasteboard) -> Bool {
        let things = AttachmentSource.read(from: pasteboard)
        guard !things.isEmpty else {
            app.workspace.message = t("Daraus lässt sich nichts anhängen. Bitte sichern Sie es zuerst als Datei.")
            return false
        }
        Task { await model.add(things, in: app) }
        return true
    }
}

private struct DropHint: View {
    var body: some View {
        RoundedRectangle(cornerRadius: 10)
            .fill(.background.opacity(0.85))
            .strokeBorder(Color.accentColor, style: StrokeStyle(lineWidth: 2, dash: [7, 5]))
            .overlay {
                Label(t("Hier ablegen, um es anzuhängen"), systemImage: "arrow.down.doc")
                    .text(.headline).multilineTextAlignment(.center).padding(Space.large)
            }
            .padding(Space.medium)
            .allowsHitTesting(false)
    }
}

private struct MediaFooter: View {
    @Environment(AppModel.self) private var app
    let model: MediaModel

    var body: some View {
        HStack(spacing: Space.medium) {
            Button(t("Hinzufügen …"), systemImage: "plus") {
                Task {
                    let paths = await FilePanels.openSeveral(
                        t("Bild oder Dokument hinzufügen"), FilePanels.attachments)
                    await model.add(paths.map(AttachmentSource.file), in: app)
                }
            }
            .help(t("Bilder und Dokumente auswählen, auch mehrere auf einmal"))
            Button(t("Einfügen"), systemImage: "doc.on.clipboard") { model.paste(in: app) }
                .labelStyle(.iconOnly)
                .help(t("Bild oder Dateien aus der Zwischenablage einfügen"))
            Spacer(minLength: 0)
            BusyMark(isBusy: model.activity.isBusy)
        }
        .padding(Space.medium)
    }
}

extension MediaModel {
    /// What was copied elsewhere: files from the Finder, a picture from a
    /// website, a screenshot.
    func paste(in app: AppModel) {
        let things = AttachmentSource.read(from: .general)
        guard !things.isEmpty else {
            app.workspace.message = t("In der Zwischenablage ist weder ein Bild noch eine Datei.")
            return
        }
        Task { await add(things, in: app) }
    }
}

private struct MediaList: View {
    @Environment(AppModel.self) private var app
    let detail: ItemDetail
    @Bindable var model: MediaModel

    @State private var renamed: MediaEntry?
    @State private var title = ""
    @State private var removed: MediaEntry?
    @State private var previewed: URL?
    /// In the order of the list, for leafing through with the arrow keys.
    @State private var previews: [(key: MediaKey, url: URL)] = []

    var body: some View {
        List(selection: $model.selection) {
            MediaProblems(model: model)
            if let main = detail.mainImage {
                Section {
                    MainPicture(entry: main, isMissing: detail.isMissing(main)) { actions(main) }
                        .id(main.path).tag(main.key)
                    rows(.image)
                } header: {
                    heading(t("Bilder"))
                }
            }
            if !detail.documents.isEmpty {
                Section { rows(.document) } header: { heading(t("Dokumente")) }
            }
        }
        .listStyle(.inset)
        .overlay {
            if detail.attachments.isEmpty, model.failures.isEmpty, model.activity.error == nil {
                EmptyState(
                    title: t("Noch nichts angehängt"),
                    description: t("Ziehen Sie Bilder und Dokumente hierher.") + " "
                        + t("Bilder und Dokumente werden in die Sammlung kopiert, nicht bloß verknüpft."),
                    symbol: "photo.badge.plus"
                )
                // The list below keeps the click, and with it ⌘V.
                .allowsHitTesting(false)
            }
        }
        .accessibilityLabel(t("Medien"))
        .contextMenu(forSelectionType: MediaKey.self) { keys in
            if let entry = entry(keys.first) { actions(entry) }
        } primaryAction: { keys in
            if let entry = entry(keys.first) { Task { await model.open(entry, in: app) } }
        }
        .onKeyPress(.space) { togglePreview() }
        .onDeleteCommand { removed = entry(model.selection) }
        .onPasteCommand(of: AttachmentSource.types) { _ in model.paste(in: app) }
        .quickLookPreview($previewed, in: previews.map(\.url))
        .onChange(of: previewed) {
            if let shown = previews.first(where: { $0.url == previewed }) { model.selection = shown.key }
        }
        .alert(t("Umbenennen"), isPresented: $renamed.isSet, presenting: renamed) { entry in
            TextField(t("Titel"), text: $title)
            Button(t("Übernehmen")) { Task { await model.rename(entry, to: title, in: app) } }
            Button(t("Abbrechen"), role: .cancel) {}
        } message: { entry in
            Text(t("Ohne Titel steht hier wieder „{name}“.", ["name": entry.originalFilename]))
        }
        .confirmationDialog(
            t("„{name}“ wird gelöscht.", ["name": removed?.label ?? ""]), isPresented: $removed.isSet,
            presenting: removed
        ) { entry in
            Button(t("Anhang entfernen"), role: .destructive) { Task { await model.remove(entry, in: app) } }
            Button(t("Abbrechen"), role: .cancel) {}
        } message: { _ in
            Text(t("Die Datei wird dabei mitgelöscht. Es gibt keinen Papierkorb für Anhänge."))
        }
    }

    /// The word is also used for counting, in English in small letters.
    private func heading(_ text: String) -> some View { Text(text.localizedCapitalized).text(.label) }

    private func rows(_ kind: MediaKind) -> some View {
        ForEach(model.others(kind, in: detail), id: \.key) { entry in
            MediaRow(entry: entry, isMissing: detail.isMissing(entry)) { actions(entry) }.id(entry.path)
        }
        .onMove { source, target in Task { await model.move(kind, from: source, to: target, in: app) } }
    }

    private func entry(_ key: MediaKey?) -> MediaEntry? { detail.attachments.first { $0.key == key } }

    @ViewBuilder
    private func actions(_ entry: MediaEntry) -> some View {
        let isMissing = detail.isMissing(entry)
        let isMain = entry.key == detail.mainImage?.key
        Button(t("Öffnen")) { Task { await model.open(entry, in: app) } }.disabled(isMissing)
        Button(t("Vorschau")) { Task { await preview(entry) } }.disabled(isMissing)
        Button(t("Im Finder zeigen")) { Task { await model.reveal(entry, in: app) } }.disabled(isMissing)
        Divider()
        if entry.kind == .image, !isMain {
            Button(t("Als Hauptbild")) { Task { await model.makeMain(entry, in: app) } }
        }
        Button(t("Umbenennen …")) {
            title = entry.title ?? ""
            renamed = entry
        }
        if !isMain {
            Button(t("Nach oben")) { Task { await model.move(entry, by: -1, in: app) } }
                .disabled(!model.canMove(entry, by: -1, in: detail))
            Button(t("Nach unten")) { Task { await model.move(entry, by: 1, in: app) } }
                .disabled(!model.canMove(entry, by: 1, in: detail))
        }
        Divider()
        Button(t("Entfernen …"), role: .destructive) { removed = entry }
    }

    private func togglePreview() -> KeyPress.Result {
        guard previewed == nil else {
            previewed = nil
            return .handled
        }
        guard let entry = entry(model.selection) else { return .ignored }
        Task { await preview(entry) }
        return .handled
    }

    private func preview(_ entry: MediaEntry) async {
        guard let url = await model.url(of: entry, in: app) else { return }
        let main = detail.mainImage.map { [$0] } ?? []
        let shown = main + model.others(.image, in: detail) + model.others(.document, in: detail)
        var found: [(key: MediaKey, url: URL)] = []
        for other in shown where !detail.isMissing(other) {
            if let path = try? await app.kernel.mediaPath(other.kind, other.id) {
                found.append((other.key, URL(fileURLWithPath: path)))
            }
        }
        previews = found
        previewed = url
    }
}

/// What did not work, by name. Rows of the list, so a long text scrolls and
/// never pushes the column apart.
private struct MediaProblems: View {
    let model: MediaModel

    var body: some View {
        if let error = model.activity.error {
            ErrorCard(error: error, dismiss: { model.activity.error = nil }).selectionDisabled().listRowSeparator(.hidden)
        }
        ForEach(model.failures) { failure in
            VStack(alignment: .leading, spacing: Space.small) {
                Text(t("„{name}“ wurde nicht angehängt.", ["name": failure.name])).text(.strong)
                    .fixedSize(horizontal: false, vertical: true)
                ErrorCard(error: failure.error, dismiss: { model.failures.removeAll { $0.id == failure.id } })
            }
            .selectionDisabled().listRowSeparator(.hidden)
        }
    }
}

private struct MainPicture<Actions: View>: View {
    let entry: MediaEntry
    let isMissing: Bool
    @ViewBuilder let actions: Actions
    @State private var isUnreadable = false

    var body: some View {
        VStack(alignment: .leading, spacing: Space.small) {
            // The frame decides the size, not the picture: a row that waits
            // for its picture would otherwise jump when it arrives.
            Rectangle().fill(.quaternary.opacity(0.4))
                .aspectRatio(4 / 3, contentMode: .fit)
                .overlay {
                    MediaImage(id: isMissing ? nil : entry.id, points: 420) { isUnreadable = true }
                }
                .clipShape(.rect(cornerRadius: 6))
            MediaCaption(entry: entry, isMain: true, isMissing: isMissing, isUnreadable: isUnreadable) { actions }
        }
        .padding(.vertical, Space.small)
        .moveDisabled(true)
    }
}

private struct MediaRow<Actions: View>: View {
    let entry: MediaEntry
    let isMissing: Bool
    @ViewBuilder let actions: Actions
    @State private var isUnreadable = false

    var body: some View {
        HStack(spacing: Space.medium) {
            Group {
                if entry.kind == .image {
                    MediaImage(id: isMissing ? nil : entry.id, points: 96, fit: .fill) { isUnreadable = true }
                } else {
                    Image(systemName: symbol).imageScale(.large).foregroundStyle(.secondary).accessibilityHidden(true)
                }
            }
            // Does not grow with the text: that needs the room more.
            .frame(width: 44, height: 34)
            .clipShape(.rect(cornerRadius: 4))
            MediaCaption(entry: entry, isMain: false, isMissing: isMissing, isUnreadable: isUnreadable) { actions }
        }
        .padding(.vertical, 2)
    }

    private var symbol: String {
        switch (entry.originalFilename as NSString).pathExtension.lowercased() {
        case "pdf": "doc.richtext"
        case "xls", "xlsx", "csv", "ods": "tablecells"
        default: "doc.text"
        }
    }
}

/// Name, what is to be said about it, and the menu.
private struct MediaCaption<Actions: View>: View {
    let entry: MediaEntry
    let isMain: Bool
    let isMissing: Bool
    let isUnreadable: Bool
    @ViewBuilder let actions: Actions

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.small) {
            VStack(alignment: .leading, spacing: 2) {
                Text(entry.label).text(.body).lineLimit(2).minimumScaleFactor(1).truncationMode(.middle).help(entry.originalFilename)
                if isMain { Badge(text: t("Hauptbild"), tone: .accent) }
                if isMissing {
                    Badge(text: t("Datei fehlt"), tone: .warning)
                } else if isUnreadable {
                    Badge(text: t("Vorschau nicht verfügbar"), tone: .warning)
                }
            }
            .lineLimit(1).minimumScaleFactor(0.7)
            .accessibilityElement(children: .combine)
            Spacer(minLength: 0)
            Menu { actions } label: { Image(systemName: "ellipsis.circle") }
                .menuStyle(.borderlessButton).menuIndicator(.hidden).fixedSize()
                .help(t("Aktionen für {name}", ["name": entry.label]))
                .accessibilityLabel(t("Aktionen für {name}", ["name": entry.label]))
        }
    }
}
