import SwiftUI

@main
struct EisenbahnverwaltungApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @State private var launch = Launch.shared

    var body: some Scene {
        Window("Eisenbahnverwaltung", id: MainWindow.id) {
            LaunchView(launch: launch)
                .environment(\.locale, Language.shared.locale)
        }
        .defaultSize(width: 1280, height: 820)
        .windowToolbarStyle(.unified)
        .commands { MenuBar(app: launch.app) }

        Settings {
            if let app = launch.app {
                SettingsView()
                    .environment(app)
                    .environment(\.textScale, app.textSize.factor)
                    .environment(\.locale, Language.shared.locale)
            }
        }
    }
}

/// The start, up to the moment the core answers.
@MainActor @Observable
final class Launch {
    static let shared = Launch()

    private(set) var app: AppModel?
    private(set) var failure: UserError?

    func run() async {
        guard app == nil, failure == nil else { return }
        do {
            // Opening may include a migration with its backup. The window
            // stands meanwhile and says so.
            let kernel = try await Self.startKernel()
            app = AppModel(kernel: kernel)
        } catch {
            let error = UserError.from(error)
            if error.code == "EBV-APP-0004", Self.showOtherInstance() {
                NSApp.terminate(nil)
            }
            failure = error
        }
    }

    @concurrent
    private nonisolated static func startKernel() async throws -> Kernel { try Kernel.start() }

    /// Already running: bring that window forward instead of explaining.
    private static func showOtherInstance() -> Bool {
        let mine = NSRunningApplication.current
        guard let identifier = mine.bundleIdentifier else { return false }
        let other = NSRunningApplication.runningApplications(withBundleIdentifier: identifier)
            .first { $0.processIdentifier != mine.processIdentifier }
        return other?.activate() ?? false
    }
}

private struct LaunchView: View {
    let launch: Launch

    var body: some View {
        Group {
            if let app = launch.app {
                MainWindow()
                    .environment(app)
                    .environment(\.textScale, app.textSize.factor)
            } else if let failure = launch.failure {
                ErrorCard(error: failure, actionLabel: t("Beenden")) { NSApp.terminate(nil) }
                    .frame(maxWidth: 520).padding(Space.huge)
            } else {
                ProgressView(t("Sammlung wird geöffnet …"))
            }
        }
        .frame(minWidth: 860, minHeight: 560)
        .task { await launch.run() }
    }
}

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        NSWindow.allowsAutomaticWindowTabbing = false
    }

    /// A click in the Dock while only the settings are open.
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows: Bool) -> Bool {
        guard hasVisibleWindows, let window = mainWindow, !window.isVisible, !window.isMiniaturized else { return true }
        window.makeKeyAndOrderFront(nil)
        return false
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    private var mainWindow: NSWindow? {
        NSApp.windows.first { $0.identifier?.rawValue.hasPrefix(MainWindow.id) == true }
    }

    /// Unsaved changes are never lost by quitting: the window asks first.
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard let app = Launch.shared.app else { return .terminateNow }
        guard app.workspace.isDirty else {
            guard let plan = app.planner?.model else {
                app.kernel.prepareToQuit()
                return .terminateNow
            }
            // A plan saves by itself, but not what still stands in a field.
            sender.windows.forEach { $0.makeFirstResponder(nil) }
            Task {
                try? await Task.sleep(for: .milliseconds(50))
                await plan.settle()
                app.kernel.prepareToQuit()
                sender.reply(toApplicationShouldTerminate: true)
            }
            return .terminateLater
        }
        app.sheet = nil
        mainWindow?.makeKeyAndOrderFront(nil)
        app.workspace.whenSaved { NSApp.terminate(nil) }
        return .terminateCancel
    }
}
