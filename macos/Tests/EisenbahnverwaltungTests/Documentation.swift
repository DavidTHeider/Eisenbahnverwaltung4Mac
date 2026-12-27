import AppKit
import SwiftUI
import Testing

@testable import Eisenbahnverwaltung

/// The pictures of the documentation: the real main window with a sample
/// collection, photographed by macOS. Run through `tools/bilder.sh`.
///
/// `EBV_PICTURES` names the folder; `EBV_SAMPLE` the collection. Without them
/// the suite does nothing.
@MainActor @Suite(.serialized, .enabled(if: ProcessInfo.processInfo.environment["EBV_PICTURES"] != nil))
struct Documentation {
    let app: AppModel
    let studio: Studio

    init() async throws {
        let environment = ProcessInfo.processInfo.environment
        setenv("EISENBAHN_DATA_DIR", environment["EBV_SAMPLE"] ?? "", 1)
        Language.shared.choice = .german
        Preferences.store.set(true, forKey: "introductionSeen")
        app = AppModel(kernel: try Kernel.start())
        app.textSize = .normal
        app.appearance = .light
        studio = Studio(app: app, folder: URL(fileURLWithPath: try #require(environment["EBV_PICTURES"])))
        #expect(await eventually { app.workspace.isReady })
        AssemblyMemory.shared.showsStock = false
    }

    /// One after the other in one window: the sample can be open only once.
    @Test func everything() async throws {
        try await pictures()
        try await record()
        try await trackPlan()
    }

    private func pictures() async throws {
        let workspace = app.workspace
        show(.record)
        workspace.requestSelect(workspace.items.first { $0.name.hasPrefix("BR 01") }?.id)
        try await studio.photograph("hauptfenster")
        show(.catalogue)
        try await studio.photograph("katalog")
        show(.trains)
        try await studio.photograph("zugliste")
        show(.statistics)
        try await studio.photograph("auswertung")
        _ = try await plan("Kellerbahn")
        try await studio.photograph("gleisplan")
    }

    private func show(_ view: ViewName) { app.workspace.view = view }

    private func plan(_ name: String) async throws -> PlanModel {
        show(.layouts)
        #expect(await eventually { app.layouts?.isLoaded == true })
        let layouts = try #require(app.layouts)
        await layouts.show(try #require(layouts.layouts.first { $0.layout.name.hasPrefix(name) }?.id))
        #expect(await eventually { app.planner?.model.plan != nil && app.planner?.model.layout.id == layouts.selectedId })
        return try #require(app.planner?.model)
    }

    /// Entering a record, giving it a picture, finding it again.
    private func record() async throws {
        let workspace = app.workspace
        studio.startFilm("datensatz")
        show(.record)
        workspace.requestSelect(workspace.items.first?.id)
        try await studio.film(1.5, after: .seconds(1))
        workspace.createRecord()
        try await studio.film(1, after: .milliseconds(600))
        for (field, text) in [
            ("name", "E 94 279"), ("manufacturer", "Märklin"), ("category", "Eloks"), ("scale", "H0"),
            ("epoch", "III"), ("condition", "neuwertig"), ("storage_location", "Vitrine 2"),
        ] {
            for end in text.indices {
                workspace.draft?.field(field)?.text = String(text[...end])
                try await studio.film(0.07)
            }
            try await studio.film(0.3)
        }
        #expect(await workspace.save())
        try await studio.film(1.5, after: .milliseconds(500))
        let picture = URL(fileURLWithPath: try #require(ProcessInfo.processInfo.environment["EBV_IMAGES"]))
        await MediaModel().add([.file(picture.appendingPathComponent("e94.jpg").path)], in: app)
        try await studio.film(2.5, after: .seconds(1))

        for text in ["m", "mä", "mär", "märk", "märk ", "märk e", "märk el", "märk elo"] {
            workspace.searchText = text
            try await studio.film(0.2, after: .milliseconds(300))
        }
        try await studio.film(1.5)
        show(.catalogue)
        try await studio.film(3, after: .seconds(1))
        workspace.searchText = ""
        await workspace.showAll()
    }

    /// From a figure to a plan that says what is still to be bought.
    private func trackPlan() async throws {
        let model = try await plan("Dachboden")
        studio.startFilm("gleisplan")
        try await studio.film(1.5, after: .seconds(1))
        model.addTemplate(.oval, straights: 3)
        try await step(model, 1.5)

        func piece(_ number: String, right: Bool = false) throws -> NewPiece {
            let found = NewPiece(try #require(model.system?.pieces.first { $0.number == number }))
            return right ? found.toTheRight : found
        }
        // One straight of the lower side becomes a turnout, and a siding follows.
        let straights = model.shown.filter { $0.piece.shape.kind == .straight }
        let lowest = straights.map(\.piece.pose.y).min() ?? 0
        let first = try #require(
            straights.filter { abs($0.piece.pose.y - lowest) < 1 }.min { $0.piece.pose.x < $1.piece.pose.x })
        model.selection = PlanSelection(pieces: [first.id])
        try await step(model, 1)
        model.exchange(first.id, for: try piece("24612"))
        try await step(model, 1.2)
        model.selection = PlanSelection()
        for next in [try piece("24224"), try piece("24188"), try piece("24188"), try piece("24977")] {
            model.attach(next)
            try await step(model, 0.7)
        }
        model.fit()
        try await step(model, 0.8)
        model.add(.plate)
        try await step(model, 1)
        model.selection = PlanSelection()
        try await step(model, 0.6)
        studio.choose("Prüfung")
        try await step(model, 2)
        studio.choose("Teile")
        try await step(model, 3)
    }

    private func step(_ model: PlanModel, _ seconds: Double) async throws {
        await model.settle()
        await model.refreshAdvice()
        try await studio.film(seconds, after: .milliseconds(400))
    }
}

/// A window like the application's own, without taking the keyboard from
/// whoever is working on this Mac.
@MainActor
final class Studio {
    /// Drawn as if in front, wherever it lies.
    private final class Window: NSWindow {
        override var isKeyWindow: Bool { true }
        override var isMainWindow: Bool { true }
        // What macOS itself asks before it greys out the title bar.
        @objc(hasKeyAppearance) var looksKey: Bool { true }
        @objc(hasMainAppearance) var looksMain: Bool { true }
        @objc(_hasActiveAppearance) var looksActive: Bool { true }
        @objc(_hasActiveControls) var controlsLookActive: Bool { true }
    }

    let window: NSWindow
    private let folder: URL
    private var film = URL(fileURLWithPath: "/")
    private var frames: [String] = []

    init(app: AppModel, folder: URL) {
        self.folder = folder
        let content = NSHostingController(
            rootView: MainWindow().environment(app).environment(\.textScale, app.textSize.factor)
                .environment(\.locale, Language.shared.locale))
        content.sceneBridgingOptions = .all
        window = Window(contentViewController: content)
        window.styleMask = [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView]
        window.toolbarStyle = .unified
        window.isReleasedWhenClosed = false
        window.appearance = NSAppearance(named: .aqua)
        window.setContentSize(CGSize(width: 1280, height: 800))
        window.center()
        window.orderBack(nil)
    }

    /// Waits until the view has settled, then takes the picture.
    func photograph(_ name: String, after pause: Duration = .milliseconds(1500)) async throws {
        try await shoot(folder.appendingPathComponent("\(name).png"), after: pause)
    }

    private func shoot(_ file: URL, after pause: Duration) async throws {
        try await Task.sleep(for: pause)
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
        process.arguments = ["-x", "-o", "-l\(window.windowNumber)", file.path]
        try process.run()
        while process.isRunning { try await Task.sleep(for: .milliseconds(10)) }
        #expect(process.terminationStatus == 0 && FileManager.default.fileExists(atPath: file.path))
    }

    func startFilm(_ name: String) {
        film = folder.appendingPathComponent(name)
        try? FileManager.default.createDirectory(at: film, withIntermediateDirectories: true)
        frames = []
    }

    /// One picture of the film, to be shown for `seconds`. The list is what
    /// `ffmpeg -f concat` reads.
    func film(_ seconds: Double, after pause: Duration = .milliseconds(60)) async throws {
        let name = String(format: "%04d.png", frames.count / 2)
        try await shoot(film.appendingPathComponent(name), after: pause)
        frames += ["file '\(name)'", "duration \(seconds)"]
        // The last one once more: without it its duration would not count.
        try (frames + ["file '\(name)'"]).joined(separator: "\n").write(
            to: film.appendingPathComponent("film.txt"), atomically: true, encoding: .utf8)
    }

    /// Clicks a part of a segmented control: what is behind it belongs to the
    /// view alone.
    func choose(_ label: String) {
        func controls(in view: NSView) -> [NSSegmentedControl] {
            (view as? NSSegmentedControl).map { [$0] } ?? view.subviews.flatMap(controls)
        }
        for control in window.contentView.map(controls) ?? [] {
            for part in 0..<control.segmentCount where control.label(forSegment: part)?.hasPrefix(label) == true {
                control.selectedSegment = part
                control.sendAction(control.action, to: control.target)
                return
            }
        }
        Issue.record("no such part: \(label)")
    }
}
