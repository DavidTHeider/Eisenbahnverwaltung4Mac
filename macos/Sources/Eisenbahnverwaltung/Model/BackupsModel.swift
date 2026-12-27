import Foundation
import Observation

/// Making backups and putting one back. Works without an open collection as
/// well: that is when it is needed most.
@MainActor @Observable
final class BackupsModel {
    /// A backup waiting for the last word before it replaces everything.
    struct Choice {
        let file: BackupFile
        /// Nil for one with a password: it can only be looked into while
        /// restoring.
        let contents: BackupContents?
    }

    enum Work { case creating, copying, fetching, restoring }

    let workspace: WorkspaceModel
    let activity = Activity()
    private(set) var files: [BackupFile] = []
    private(set) var hasLoaded = false
    private(set) var choice: Choice?
    private(set) var message = ""
    private(set) var work: Work?

    var protects = false { didSet { if !protects { clearPasswords() } } }
    var password = ""
    /// Typed twice: a slip would make a backup nobody can open.
    var repeated = ""
    var restorePassword = ""

    init(workspace: WorkspaceModel) { self.workspace = workspace }

    private var kernel: Kernel { workspace.kernel }

    /// Why nothing can be created right now, where that needs saying.
    var passwordProblem: String? {
        protects && !repeated.isEmpty && repeated != password ? t("Die beiden Kennwörter sind verschieden.") : nil
    }
    var canCreate: Bool {
        workspace.isReady && !activity.isBusy && (!protects || password.nonBlank != nil && password == repeated)
    }
    var canRestore: Bool {
        guard let choice else { return false }
        return !activity.isBusy && (!choice.file.isEncrypted || restorePassword.nonBlank != nil)
            && choice.contents?.hasDatabase != false
    }

    func load() async {
        await activity.run { files = try await kernel.backups() }
        hasLoaded = true
    }

    func create() async -> Bool {
        guard canCreate else { return false }
        return await run(.creating) {
            let file = try await kernel.createBackup(password: protects ? password : nil)
            message = t("Sicherung angelegt: {datei}", ["datei": Self.moment(of: file)])
            workspace.message = message
            protects = false
            files = try await kernel.backups()
        }
    }

    /// Looks inside before anybody has to decide.
    func choose(_ file: BackupFile) async {
        restorePassword = ""
        message = ""
        await activity.run {
            let contents = file.isEncrypted ? nil : try await kernel.inspectBackup(file.filename)
            choice = Choice(file: file, contents: contents)
        }
    }

    func cancelChoice() {
        choice = nil
        restorePassword = ""
        activity.error = nil
    }

    func copy(_ file: BackupFile, to path: String) async -> Bool {
        await run(.copying) {
            try await kernel.copyBackup(file.filename, to: path)
            message = t("Kopie abgelegt")
            workspace.message = message
        }
    }

    /// Fetches a backup from a stick or another folder and asks at once whether
    /// to put it back: that is what it was fetched for.
    func bringIn(_ path: String) async -> Bool {
        var fetched: BackupFile?
        let worked = await run(.fetching) {
            fetched = try await kernel.bringInBackup(path)
            files = try await kernel.backups()
        }
        if worked, let fetched { await choose(fetched) }
        return worked
    }

    /// Replaces the open collection. The window then loads everything anew by
    /// itself, see `Kernel.replacements`.
    func restore() async -> Bool {
        guard let choice, canRestore else { return false }
        let worked = await run(.restoring) {
            try await kernel.restoreBackup(
                choice.file.filename, password: choice.file.isEncrypted ? restorePassword : nil)
        }
        if worked {
            cancelChoice()
            workspace.message = t("Zurückgespielt: Stand vom {stand}", ["stand": Self.moment(of: choice.file)])
        }
        return worked
    }

    private func run(_ work: Work, _ action: @MainActor () async throws -> Void) async -> Bool {
        self.work = work
        defer { self.work = nil }
        return await activity.run(action)
    }

    private func clearPasswords() {
        password = ""
        repeated = ""
    }

    // MARK: Reading a file

    /// When it was made, for reading. The name carries the moment in UTC.
    static func moment(of file: BackupFile) -> String {
        guard let date = date(in: file.filename) else { return file.filename }
        return date.formatted(
            .dateTime.day(.twoDigits).month(.twoDigits).year().hour(.twoDigits(amPM: .omitted)).minute(.twoDigits)
                .locale(Language.shared.locale))
    }

    static func date(in filename: String) -> Date? {
        guard let match = filename.firstMatch(of: /(\d{4})(\d{2})(\d{2})-(\d{2})(\d{2})(\d{2})/) else { return nil }
        let (_, year, month, day, hour, minute, second) = match.output
        return ISO8601DateFormatter().date(from: "\(year)-\(month)-\(day)T\(hour):\(minute):\(second)Z")
    }

    static func label(of kind: BackupKind) -> String {
        switch kind {
        case .manual: t("selbst angelegt")
        case .automatic: t("automatisch")
        case .migration: t("vor einer Aktualisierung")
        }
    }
}
