import AppKit
import Observation
import UniformTypeIdentifiers

/// What can be attached: a file, or a picture that is not a file yet.
enum AttachmentSource: Equatable, Sendable {
    case file(String)
    case picture(Data)

    static let types: [UTType] = [.fileURL, .image]

    /// Files come first: beside a file the Finder also offers its icon.
    static func read(from pasteboard: NSPasteboard) -> [AttachmentSource] {
        let options: [NSPasteboard.ReadingOptionKey: Any] = [.urlReadingFileURLsOnly: true]
        let files = pasteboard.readObjects(forClasses: [NSURL.self], options: options) as? [URL] ?? []
        if !files.isEmpty { return files.map { .file($0.path) } }
        return (pasteboard.pasteboardItems ?? []).compactMap { item in
            let pictures = item.types.filter { UTType($0.rawValue)?.conforms(to: .image) ?? false }
            guard let type = pictures.first(where: { $0 == .png }) ?? pictures.first else { return nil }
            return item.data(forType: type).map(AttachmentSource.picture)
        }
    }
}

/// Pictures and documents have their own tables and therefore the same
/// numbers. Only both together name one attachment.
struct MediaKey: Hashable, Sendable {
    let kind: MediaKind
    let id: Int
}

extension MediaEntry {
    var key: MediaKey { MediaKey(kind: kind, id: id) }
}

extension ItemDetail {
    var mainImage: MediaEntry? { images.first(where: \.isPrimary) ?? images.first }
    var attachments: [MediaEntry] { images + documents }

    func isMissing(_ entry: MediaEntry) -> Bool { missingFiles.contains { $0.key == entry.key } }
}

/// Everything the media column can do with the attachments of a record.
@MainActor @Observable
final class MediaModel {
    struct Failure: Identifiable {
        let id = UUID()
        let name: String
        let error: UserError
    }

    let activity = Activity()
    var failures: [Failure] = []
    var selection: MediaKey?

    /// The new order while the core still writes it. Without it a dragged row
    /// would jump back for a moment.
    private var order: [MediaKey]?

    // MARK: Adding

    /// Attaches one after the other. What does not work is remembered by name
    /// and does not stop the rest.
    func add(_ things: [AttachmentSource], in app: AppModel) async {
        // The record it was dropped on, even if another one is chosen meanwhile.
        guard let item = app.workspace.detail?.item.id, !things.isEmpty else { return }
        if !activity.isBusy { failures = [] }
        // Another collection has other records under the same numbers.
        let kernel = app.kernel.boundToCollection()
        var added: [MediaEntry] = []
        await activity.run {
            for thing in things {
                do {
                    added.append(try await attach(thing, to: item, kernel))
                } catch is CancellationError {
                    throw CancellationError()
                } catch {
                    failures.append(Failure(name: Self.name(of: thing), error: .from(error)))
                }
            }
        }
        guard let last = added.last else { return }
        await app.workspace.refreshDetail()
        if app.workspace.detail?.item.id == item { selection = last.key }
        app.workspace.message = t(
            "{anzahl} hinzugefügt", ["anzahl": Format.plural(added.count, t("Anhang"), t("Anhänge"))])
    }

    private func attach(_ thing: AttachmentSource, to item: Int, _ kernel: Kernel) async throws -> MediaEntry {
        switch thing {
        case .file(let path):
            return try await kernel.attachMedia(to: item, path: path)
        case .picture(let data):
            // The core copies files, so the picture becomes one for a moment.
            let file = try await Self.writeTemporaryFile(data, name: Self.name(of: thing))
            defer { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) }
            return try await kernel.attachMedia(to: item, path: file.path)
        }
    }

    private static func name(of thing: AttachmentSource) -> String {
        switch thing {
        case .file(let path): (path as NSString).lastPathComponent
        case .picture: t("Eingefügtes Bild") + ".png"
        }
    }

    private nonisolated static let temporaryPrefix = "ebv-einfuegen-"

    /// In a folder of its own, because the name of the file is what the list
    /// shows later.
    @concurrent
    private nonisolated static func writeTemporaryFile(_ data: Data, name: String) async throws -> URL {
        guard let png = NSBitmapImageRep(data: data)?.representation(using: .png, properties: [:]) else {
            throw unreadablePicture
        }
        let folder = FileManager.default.temporaryDirectory
            .appendingPathComponent(temporaryPrefix + UUID().uuidString)
        do {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            let file = folder.appendingPathComponent(name)
            try png.write(to: file)
            return file
        } catch {
            try? FileManager.default.removeItem(at: folder)
            throw error
        }
    }

    static func temporaryFolders() -> Set<String> {
        let all = try? FileManager.default.contentsOfDirectory(atPath: FileManager.default.temporaryDirectory.path)
        return Set((all ?? []).filter { $0.hasPrefix(temporaryPrefix) })
    }

    /// The core's own words for a file it cannot use.
    private nonisolated static let unreadablePicture = UserError(
        code: "EBV-MEDIA-0001",
        message: "Diese Datei kann nicht übernommen werden.",
        reason: "Das Bild in der Zwischenablage lässt sich nicht lesen.",
        remedy: "Bitte wählen Sie ein Bild (JPEG, PNG, GIF, WebP, HEIC) oder ein Dokument (PDF, Text, Word, Excel) aus.",
        messageEn: "This file cannot be attached.",
        reasonEn: "The picture on the clipboard cannot be read.",
        remedyEn: "Please choose an image (JPEG, PNG, GIF, WebP, HEIC) or a PDF document.")

    // MARK: Order

    /// Everything of a kind as it stands below the main picture.
    func others(_ kind: MediaKind, in detail: ItemDetail) -> [MediaEntry] {
        let main = detail.mainImage?.key
        let entries = kind == .image ? detail.images.filter { $0.key != main } : detail.documents
        guard let order else { return entries }
        let places = Dictionary(order.enumerated().map { ($1, $0) }, uniquingKeysWith: { first, _ in first })
        guard entries.allSatisfy({ places[$0.key] != nil }) else { return entries }
        return entries.sorted { places[$0.key, default: 0] < places[$1.key, default: 0] }
    }

    func move(_ kind: MediaKind, from source: IndexSet, to target: Int, in app: AppModel) async {
        guard let detail = app.workspace.detail else { return }
        var entries = others(kind, in: detail)
        let before = entries
        entries.move(fromOffsets: source, toOffset: target)
        guard entries != before else { return }
        order = entries.map(\.key)
        defer { order = nil }
        // The main picture stands first on screen, so it does in the order.
        let main = kind == .image ? detail.mainImage.map { [$0.id] } ?? [] : []
        await change(t("Reihenfolge geändert"), in: app) {
            try await app.kernel.reorderMedia(kind, main + entries.map(\.id))
        }
    }

    func move(_ entry: MediaEntry, by offset: Int, in app: AppModel) async {
        guard let detail = app.workspace.detail, canMove(entry, by: offset, in: detail),
            let index = others(entry.kind, in: detail).firstIndex(where: { $0.key == entry.key })
        else { return }
        // A target counts the gaps before the move, hence one more downwards.
        await move(entry.kind, from: [index], to: offset > 0 ? index + offset + 1 : index + offset, in: app)
    }

    func canMove(_ entry: MediaEntry, by offset: Int, in detail: ItemDetail) -> Bool {
        let entries = others(entry.kind, in: detail)
        guard let index = entries.firstIndex(where: { $0.key == entry.key }) else { return false }
        return entries.indices.contains(index + offset)
    }

    // MARK: Changing

    func makeMain(_ entry: MediaEntry, in app: AppModel) async {
        await change(t("Hauptbild gesetzt"), in: app) { try await app.kernel.setPrimaryImage(entry.id) }
    }

    /// A blank title brings the name of the file back.
    func rename(_ entry: MediaEntry, to title: String, in app: AppModel) async {
        await change(t("Titel geändert"), in: app) {
            try await app.kernel.setMediaTitle(entry.kind, entry.id, title.nonBlank?.trimmed)
        }
    }

    func remove(_ entry: MediaEntry, in app: AppModel) async {
        await change(t("„{name}“ entfernt", ["name": entry.label]), in: app) {
            try await app.kernel.removeMedia(entry.kind, entry.id)
            // The database gives the number to the next picture, which must
            // not appear with the face of this one.
            app.images.clear()
        }
        if selection == entry.key { selection = nil }
    }

    private func change(_ message: String, in app: AppModel, _ work: @MainActor () async throws -> Void) async {
        guard await activity.run(work) else { return }
        await app.workspace.refreshDetail()
        app.workspace.message = message
    }

    // MARK: Looking at the file

    /// Nil when the file is gone; the reason then stands in the column.
    func url(of entry: MediaEntry, in app: AppModel) async -> URL? {
        var path: String?
        await activity.run { path = try await app.kernel.mediaPath(entry.kind, entry.id) }
        return path.map { URL(fileURLWithPath: $0) }
    }

    func open(_ entry: MediaEntry, in app: AppModel) async {
        guard let url = await url(of: entry, in: app) else { return }
        if !NSWorkspace.shared.open(url) {
            app.workspace.message = t("Für diese Datei ist auf diesem Mac kein Programm eingerichtet.")
        }
    }

    func reveal(_ entry: MediaEntry, in app: AppModel) async {
        if let url = await url(of: entry, in: app) { Finder.reveal(url.path) }
    }
}
