import AppKit
import SwiftUI
import Testing

@testable import Eisenbahnverwaltung

/// Pictures of single views without starting the application: for looking at a
/// view while it is being built.
///
///     EBV_SNAPSHOTS=<folder for the pictures> EBV_SAMPLE=<folder of a sample collection> \
///         swift test --filter Snapshots
///
/// `EBV_ONLY=liste,preise` limits it to some of them, `EBV_LANGUAGE=en` and
/// `EBV_TEXT=sehr-gross` show them the other way. Without these variables the suite does nothing. The sample comes from
/// `cargo run -p eisenbahn-api --example beispielsammlung`.
@MainActor @Suite(.serialized, .enabled(if: ProcessInfo.processInfo.environment["EBV_SNAPSHOTS"] != nil))
struct Snapshots {
    @Test func pictures() async throws {
        let environment = ProcessInfo.processInfo.environment
        let sample = try #require(environment["EBV_SAMPLE"])
        setenv("EISENBAHN_DATA_DIR", sample, 1)
        let app = AppModel(kernel: try Kernel.start())
        await app.start()
        app.sheet = nil
        // Kept in the settings that the other tests share.
        let before = Language.shared.choice
        defer { Language.shared.choice = before }
        if let language = environment["EBV_LANGUAGE"].flatMap(Language.Choice.init) {
            Language.shared.choice = language
            app.workspace.languageChanged()
        }
        app.textSize = environment["EBV_TEXT"].flatMap(TextSize.init) ?? .normal
        let wanted = environment["EBV_ONLY"]?.split(separator: ",").map(String.init)
        for (name, size, view) in Self.views where wanted?.contains(name) ?? true {
            try await save(view, name: name, size: size, app: app)
        }
    }

    typealias Picture = (String, CGSize, AnyView)

    private static let views: [Picture] =
        [
            ("datensatz", CGSize(width: 760, height: 700), AnyView(RecordView())),
            ("liste", CGSize(width: 760, height: 500), AnyView(ItemTable())),
        ] + records + overviews + data + access + plan

    private func save(_ view: AnyView, name: String, size: CGSize, app: AppModel) async throws {
        let host = NSHostingView(
            rootView: view.text(.body).environment(app).environment(\.textScale, app.textSize.factor).environment(\.locale, Language.shared.locale)
                .frame(width: size.width, height: size.height).background(.background))
        let window = NSWindow(
            contentRect: CGRect(origin: CGPoint(x: -4000, y: 0), size: size), styleMask: .titled, backing: .buffered,
            defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = host
        window.orderFrontRegardless()
        // Time for `task` and for the pictures.
        try await Task.sleep(for: .milliseconds(700))
        let picture = try #require(host.bitmapImageRepForCachingDisplay(in: host.bounds))
        host.cacheDisplay(in: host.bounds, to: picture)
        window.close()
        let folder = URL(fileURLWithPath: ProcessInfo.processInfo.environment["EBV_SNAPSHOTS"] ?? ".")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try picture.representation(using: .png, properties: [:])?
            .write(to: folder.appendingPathComponent("\(name).png"))
    }
}
