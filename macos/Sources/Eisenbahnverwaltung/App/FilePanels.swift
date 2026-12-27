import AppKit
import UniformTypeIdentifiers

/// The usual dialogs for files. Extensions instead of types, because the core
/// decides by extension as well.
@MainActor
enum FilePanels {
    static let tables = ["csv", "xlsx"]
    static let anyBackup = ["zip", "db"]
    static let oldCollections = ["db"]
    static let trackPlans = ["ebvgleis"]
    static let drawings = ["svg"]
    static let csv = ["csv"]
    /// Pictures and documents, as the core accepts them.
    static let attachments = [
        "jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "bmp",
        "pdf", "txt", "md", "rtf", "doc", "docx", "xls", "xlsx", "csv", "odt", "ods",
    ]

    static func open(_ message: String, _ extensions: [String]) async -> String? {
        await openSeveral(message, extensions, several: false).first
    }

    static func openSeveral(_ message: String, _ extensions: [String], several: Bool = true) async -> [String] {
        let panel = NSOpenPanel()
        panel.message = message
        panel.allowsMultipleSelection = several
        panel.canChooseDirectories = false
        panel.allowedContentTypes = types(extensions)
        return await show(panel) ? panel.urls.map(\.path) : []
    }

    static func save(_ message: String, suggested name: String, _ extensions: [String]) async -> String? {
        let panel = NSSavePanel()
        panel.message = message
        panel.nameFieldStringValue = name
        panel.allowedContentTypes = types(extensions)
        panel.isExtensionHidden = false
        return await show(panel) ? panel.url?.path : nil
    }

    private static func show(_ panel: NSSavePanel) async -> Bool {
        guard let window = NSApp.keyWindow ?? NSApp.mainWindow else { return panel.runModal() == .OK }
        return await panel.beginSheetModal(for: window) == .OK
    }

    private static func types(_ extensions: [String]) -> [UTType] {
        extensions.compactMap { UTType(filenameExtension: $0) }
    }
}
