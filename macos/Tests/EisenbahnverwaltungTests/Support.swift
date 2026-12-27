import Foundation

@testable import Eisenbahnverwaltung

enum Repository {
    static let root = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent()

    static func text(_ path: String) throws -> String {
        try String(contentsOf: root.appendingPathComponent(path), encoding: .utf8)
    }

    /// Every Swift source of the application.
    static func sources() throws -> [URL] {
        let folder = root.appendingPathComponent("macos/Sources/Eisenbahnverwaltung")
        let files = FileManager.default.enumerator(at: folder, includingPropertiesForKeys: nil)
        return (files?.allObjects as? [URL] ?? []).filter { $0.pathExtension == "swift" }
    }
}

/// The real core on a folder that is thrown away. One for all tests: the core
/// allows itself only once per process.
enum RealKernel {
    static let shared: Result<Kernel, any Error> = Result {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("ebv-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        setenv("EISENBAHN_DATA_DIR", folder.path, 1)
        return try Kernel.start()
    }
}

/// Waits for something that happens in a task of its own.
@MainActor
func eventually(_ condition: @MainActor () -> Bool) async -> Bool {
    for _ in 0..<400 {
        if condition() { return true }
        try? await Task.sleep(for: .milliseconds(10))
    }
    return condition()
}
