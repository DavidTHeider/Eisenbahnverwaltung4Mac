import Foundation
import Testing

@testable import Eisenbahnverwaltung

/// Restoring swaps the one collection all tests work on. So these tests run
/// in a process of their own, started from here.
enum OwnProcess {
    private static let mark = "EBV_OWN_PROCESS"
    static let isOne = ProcessInfo.processInfo.environment[mark] != nil

    /// Runs one suite there and returns what it printed when it failed.
    static func run(_ suite: String) async throws -> String? {
        let process = Process()
        process.executableURL = Bundle.main.executableURL
        var arguments = Array(CommandLine.arguments.dropFirst())
        while let index = arguments.firstIndex(where: { ["--filter", "--skip"].contains($0) }) {
            arguments.removeSubrange(index...min(index + 1, arguments.count - 1))
        }
        process.arguments = arguments + ["--filter", suite]
        process.environment = ProcessInfo.processInfo.environment.merging([mark: "1"]) { _, new in new }
        let output = FileManager.default.temporaryDirectory.appendingPathComponent("ebv-\(UUID().uuidString).txt")
        FileManager.default.createFile(atPath: output.path, contents: nil)
        let handle = try FileHandle(forWritingTo: output)
        process.standardOutput = handle
        process.standardError = handle
        try await withCheckedThrowingContinuation { (done: CheckedContinuation<Void, any Error>) in
            process.terminationHandler = { _ in done.resume() }
            do { try process.run() } catch { done.resume(throwing: error) }
        }
        let text = try String(contentsOf: output, encoding: .utf8)
        // „0 tests“ would be a success as well.
        let passed = process.terminationStatus == 0 && text.contains(/Test run with [1-9][0-9]* test/)
        return passed ? nil : text
    }
}

@Suite(.enabled(if: !OwnProcess.isOne)) struct BackupsTests {
    @Test func backupsInAProcessOfTheirOwn() async throws {
        let failure = try await OwnProcess.run("RestoringTests")
        #expect(failure == nil)
    }

    /// The core names its files in UTC.
    @MainActor @Test func theMomentIsReadFromTheName() throws {
        let date = try #require(BackupsModel.date(in: "sicherung-20260730-124530-001.zip"))
        #expect(date == ISO8601DateFormatter().date(from: "2026-07-30T12:45:30Z"))
        #expect(BackupsModel.date(in: "urlaub.zip") == nil)
    }
}

@MainActor @Suite(.serialized, .enabled(if: OwnProcess.isOne)) struct RestoringTests {
    let app: AppModel
    let model: BackupsModel
    var workspace: WorkspaceModel { app.workspace }

    init() async throws {
        app = AppModel(kernel: try RealKernel.shared.get())
        await app.start()
        model = BackupsModel(workspace: app.workspace)
        await model.load()
    }

    /// Does something that swaps the collection, and waits until the
    /// application has noticed by itself.
    private func replacing(_ work: @MainActor () async throws -> Bool) async throws -> Bool {
        let before = workspace.session
        guard try await work() else { return false }
        return await eventually {
            workspace.session > before && !workspace.isBusy
                && (workspace.isReady || workspace.error != nil || app.isLocked)
        }
    }

    private func create(_ name: String) async throws {
        _ = try await app.kernel.createItem(
            in: workspace.collectionId, area: .collection, fields: ["name": .string(name)])
        await workspace.reload()
    }

    private func names() -> Set<String> { Set(workspace.items.map(\.name)) }

    @Test func backupChangeRestore() async throws {
        try await create("Bleibt")
        #expect(await model.create())
        let file = try #require(model.files.first { $0.kind == .manual })
        #expect(!file.isEncrypted)
        #expect(abs(try #require(BackupsModel.date(in: file.filename)).timeIntervalSinceNow) < 60)
        try await create("Kommt danach")
        let all = workspace.total

        await model.choose(file)
        #expect(model.choice?.contents?.items == all - 1)
        #expect(try await replacing { await model.restore() })
        #expect(names().contains("Bleibt"))
        #expect(!names().contains("Kommt danach"))

        // And the way back: what was replaced lies in the list.
        await model.load()
        for file in model.files where file.kind == .automatic && model.choice?.contents?.items != all {
            await model.choose(file)
        }
        #expect(model.choice?.contents?.items == all)
        #expect(try await replacing { await model.restore() })
        #expect(names().contains("Kommt danach"))
    }

    @Test func aProtectedBackupNeedsItsPassword() async throws {
        try await create("Geheim")
        model.protects = true
        #expect(!model.canCreate)
        model.password = "ein ganzer Satz"
        model.repeated = "ein ganzer Saz"
        #expect(!model.canCreate)
        #expect(model.passwordProblem != nil)
        model.repeated = "ein ganzer Satz"
        #expect(await model.create())
        #expect(model.password.isEmpty && !model.protects)
        let file = try #require(model.files.first { $0.isEncrypted })
        try await create("Nach dem Geheimnis")

        await model.choose(file)
        #expect(model.choice != nil)
        #expect(!model.canRestore)
        model.restorePassword = "falsch"
        #expect(await model.restore() == false)
        #expect(model.activity.error?.code.hasPrefix("EBV-") == true)
        #expect(model.choice != nil)
        // Nothing happened to the open collection.
        await workspace.reload()
        #expect(names().contains("Nach dem Geheimnis"))

        model.restorePassword = "ein ganzer Satz"
        #expect(try await replacing { await model.restore() })
        #expect(names().contains("Geheim") && !names().contains("Nach dem Geheimnis"))
    }

    @Test func aCopyIsTheSameFile() async throws {
        #expect(await model.create())
        let file = try #require(model.files.first)
        let path = try temporaryFile("kopie.zip")
        #expect(await model.copy(file, to: path))
        #expect(try Data(contentsOf: URL(fileURLWithPath: path)).count == file.bytes)
    }

    /// A new computer, an empty folder, and the backup on a stick.
    @Test func aBackupFromAStickIsFetchedAndPutBack() async throws {
        try await create("Vom alten Mac")
        #expect(await model.create())
        let file = try #require(model.files.first { $0.kind == .manual })
        let stick = try temporaryFile("Sicherung vom Stick.zip")
        #expect(await model.copy(file, to: stick))
        try await create("Auf dem neuen Mac")

        #expect(await model.bringIn(stick))
        // The question follows at once.
        let fetched = try #require(model.choice?.file)
        #expect(model.files.contains { $0.filename == fetched.filename })
        #expect(try await replacing { await model.restore() })
        #expect(names().contains("Vom alten Mac") && !names().contains("Auf dem neuen Mac"))

        let photo = try temporaryFile("urlaub.zip")
        try Data("kein Archiv".utf8).write(to: URL(fileURLWithPath: photo))
        #expect(await model.bringIn(photo) == false)
        #expect(model.activity.error != nil && model.choice == nil)
    }

    /// The case backups are made for.
    @Test func aCollectionThatCannotBeOpenedIsBroughtBack() async throws {
        try await create("Gerettet")
        #expect(await model.create())
        let file = try #require(model.files.first)
        let folder = URL(fileURLWithPath: try #require(getenv("EISENBAHN_DATA_DIR").map { String(cString: $0) }))
        let database = try #require(
            FileManager.default.enumerator(at: folder, includingPropertiesForKeys: nil)?.compactMap { $0 as? URL }
                .first { $0.lastPathComponent == "eisenbahnverwaltung.db" })
        // Leaving the profile closes the collection and opens it again.
        for suffix in ["-wal", "-shm"] { try? FileManager.default.removeItem(atPath: database.path + suffix) }
        // With its heading intact: without it the core takes the file for a
        // locked collection.
        try (Data("SQLite format 3\0".utf8) + Data(repeating: 65, count: 8192)).write(to: database)
        #expect(
            try await replacing {
                try? await app.kernel.leaveProfile()
                return true
            })
        #expect(!workspace.isReady)
        #expect(workspace.error != nil)

        let rescue = BackupsModel(workspace: workspace)
        await rescue.load()
        #expect(rescue.activity.error == nil)
        #expect(!rescue.canCreate)
        await rescue.choose(try #require(rescue.files.first { $0.filename == file.filename }))
        #expect(try await replacing { await rescue.restore() })
        #expect(workspace.isReady)
        #expect(names().contains("Gerettet"))
    }

    /// A mistyped password must cost nothing, also with a locked collection:
    /// it stays open, and the next try works.
    @Test func aMistypedPasswordLeavesALockedCollectionOpen() async throws {
        try await create("Verschlossen")
        // The same collection as before, only locked from now on.
        _ = try await app.kernel.lockCollection(password: "Schloss und Riegel")
        await app.refreshLock()
        model.protects = true
        model.password = "ein ganzer Satz"
        model.repeated = "ein ganzer Satz"
        #expect(await model.create())
        await model.choose(try #require(model.files.first { $0.isEncrypted }))
        model.restorePassword = "falsch"
        #expect(await model.restore() == false)
        #expect(model.activity.error?.code == "EBV-BACK-0007")
        #expect(model.choice != nil)
        #expect(!app.isLocked)
        #expect(workspace.isReady)
        #expect(names().contains("Verschlossen"))

        model.restorePassword = "ein ganzer Satz"
        #expect(try await replacing { await model.restore() })
        #expect(app.isLocked)
        #expect(
            try await replacing {
                try await app.kernel.unlockCollection(password: "Schloss und Riegel", recoveryCode: nil)
                return true
            })
        #expect(workspace.isReady)
        #expect(names().contains("Verschlossen"))
    }
}
