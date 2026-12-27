import CryptoKit
import Foundation
import Testing

@testable import Eisenbahnverwaltung

/// Lock and profiles against the real core.
///
/// These swap the open collection, and there is one core per process: beside
/// `WorkspaceTests` they would pull the ground from under it. They therefore
/// run on their own and are skipped otherwise:
///
///     EBV_ACCESS_TESTS=1 swift test --filter Access
///
/// Inside `AccessTests`, so that the two never run beside each other either.
/// Each test leaves everything as it found it: no lock, no profiles.
extension AccessTests {
    @MainActor
    @Suite(.serialized, .enabled(if: ProcessInfo.processInfo.environment["EBV_ACCESS_TESTS"] != nil))
    struct Flow {
        /// One application for all tests, as in life.
        private static let world: Result<AppModel, any Error> = Result {
            AppModel(kernel: try RealKernel.shared.get())
        }

        let app: AppModel
        var kernel: Kernel { app.kernel }

        init() async throws {
            app = try Self.world.get()
            await app.start()
            app.sheet = nil
            app.workspace.error = nil
            #expect(await eventually { app.workspace.isReady })
            #expect(app.lock?.verschlossen == false)
            #expect(app.profiles?.profiles == [])
        }

        // MARK: The lock

        @Test func lockWrongPasswordRightPasswordRecoveryCodeAndOffAgain() async throws {
            let name = "Bleibt \(UUID().uuidString.prefix(6))"
            _ = try await kernel.createCollection(name: name, description: nil)
            let before = Set(try await kernel.backups().map(\.filename))
            let model = LockModel(app: app)
            #expect(await model.lock(password: "Ein ganzer Satz mit 5 Wörtern"))
            let codes = try #require(model.codes)
            #expect(codes.codes.count == 10)
            #expect(model.isLocked && model.hasRecoveryCodes)
            // The user goes on working, nothing is asked.
            #expect(!app.isLocked && app.workspace.isReady)
            #expect(try await kernel.collections().contains { $0.name == name })
            // What `LockSheet.limits` says: the backup made just before is plain.
            // Not simply the newest one: opening again may already have made the
            // next backup in the background, and that one is locked.
            var plain = 0
            for backup in try await kernel.backups() where !before.contains(backup.filename) {
                if try await !kernel.inspectBackup(backup.filename).verschlosseneSammlung { plain += 1 }
            }
            #expect(plain == 1)

            try await closeAsAfterAStart()
            #expect(app.isLocked && !app.workspace.isReady)
            #expect(app.workspace.error == nil, "the screen says it already")

            model.open(password: "falsch")
            #expect(await eventually { model.activity.error != nil })
            #expect(model.activity.error?.code == "EBV-DB-0005")
            #expect(app.isLocked)

            model.open(password: "Ein ganzer Satz mit 5 Wörtern")
            #expect(await opens())
            #expect(!app.isLocked && model.activity.error == nil)
            #expect(app.workspace.collections.contains { $0.name == name })

            try await closeAsAfterAStart()
            #expect(app.isLocked)
            // As copied from paper: capitals, no hyphen, a blank too many.
            model.open(recoveryCode: " " + codes.codes[3].uppercased().replacingOccurrences(of: "-", with: "") + " ")
            #expect(await opens())

            #expect(await model.removeLock(password: "falsch") == false)
            #expect(model.activity.error != nil && model.isLocked)
            #expect(app.workspace.isReady)
            #expect(await model.removeLock(password: "Ein ganzer Satz mit 5 Wörtern"))
            #expect(!model.isLocked && !model.hasRecoveryCodes)
            #expect(try await kernel.collections().contains { $0.name == name })
        }

        /// More patient than `eventually`: for a recovery code the core derives up
        /// to thirty keys, which takes seconds on a busy machine.
        private func opens() async -> Bool {
            for _ in 0..<10 {
                if await eventually({ app.workspace.isReady }) { return true }
            }
            return false
        }

        /// The core opens a locked file only with its password. Changing the
        /// profile and coming back closes it, as quitting would.
        private func closeAsAfterAStart() async throws {
            try await kernel.leaveProfile()
            #expect(await eventually { app.isLocked })
        }

        // MARK: Profiles

        @Test func createRenameOpenLeaveRemove() async throws {
            let home = app.workspace.collections.map(\.id)
            let marker = try await kernel.createCollection(name: "Ohne Profil", description: nil)
            await app.workspace.reloadCollections()
            let model = ProfilesModel(app: app, mustChoose: false)
            await model.appear()
            #expect(app.profileCaption == "")

            model.newName = "  Müllers Anlage "
            await model.create()
            #expect(model.activity.error == nil && model.newName == "")
            let profile = try #require(model.profiles.first)
            #expect(profile.name == "Müllers Anlage")
            #expect(app.profileCaption == t("Ohne Profil"))

            model.newName = "Müllers Anlage"
            await model.create()
            #expect(model.activity.error?.code == "EBV-PROF-0001")
            #expect(model.newName == "Müllers Anlage", "what was typed stays for correcting")

            #expect(await model.rename(profile, to: "Vater"))
            let renamed = try #require(model.profiles.first)
            #expect(renamed.name == "Vater" && renamed.slug == profile.slug)

            model.open(renamed)
            #expect(await eventually { app.profiles?.active == profile.slug && app.workspace.isReady })
            #expect(app.profileCaption == t("Profil: {name}", ["name": "Vater"]))
            #expect(!app.workspace.collections.contains { $0.name == marker.name })

            model.leave()
            #expect(await eventually { app.profiles?.active == nil && app.workspace.isReady })
            #expect(app.workspace.collections.contains { $0.name == marker.name })
            #expect(app.workspace.collections.count == home.count + 1)

            await model.askToRemove(renamed)
            let folder = try #require(model.removal?.folder)
            await model.remove(renamed)
            #expect(model.profiles.isEmpty)
            #expect(FileManager.default.fileExists(atPath: folder), "the data stays")
            try await kernel.deleteCollection(marker.id, includingContents: true)
        }

        @Test func removingTheOpenProfileAlsoLeavesIt() async throws {
            let model = ProfilesModel(app: app, mustChoose: false)
            model.newName = "Kurz"
            await model.create()
            let profile = try #require(model.profiles.first)
            model.open(profile)
            #expect(await eventually { app.profiles?.active == profile.slug && app.workspace.isReady })
            await model.remove(profile)
            #expect(await eventually { app.profiles?.active == nil && app.profiles?.profiles == [] })
            #expect(await eventually { app.workspace.isReady })
        }

        /// With two profiles the start asks. „None of them“ has to be an answer
        /// and not lead back to the same question.
        @Test func workingWithoutAProfileIsAnAnswer() async throws {
            let model = ProfilesModel(app: app, mustChoose: true)
            for name in ["Eins", "Zwei"] {
                model.newName = name
                await model.create()
            }
            #expect(app.mustChooseProfile)
            #expect(model.suggested?.name == "Eins")
            model.leave()
            #expect(await eventually { !app.mustChooseProfile && app.workspace.isReady })
            for profile in model.profiles { await model.remove(profile) }
            #expect(model.profiles.isEmpty)
        }

        @Test func unsavedChangesAreAskedAboutFirst() async throws {
            let model = ProfilesModel(app: app, mustChoose: false)
            model.newName = "Wartet"
            await model.create()
            let profile = try #require(model.profiles.first)
            app.workspace.createRecord()
            #expect(await eventually { app.workspace.draft != nil })
            app.workspace.draft?.field("name")?.text = "Noch nicht gespeichert"
            #expect(app.workspace.isDirty)

            app.sheet = .profiles
            model.open(profile)
            #expect(app.workspace.pending != nil)
            #expect(app.sheet == nil, "the question hangs on the window")
            #expect(app.profiles?.active == nil)
            app.workspace.cancelPending()
            #expect(app.workspace.draft?.field("name")?.text == "Noch nicht gespeichert")

            model.open(profile)
            let question = try #require(app.workspace.pending)
            app.workspace.cancelPending()
            await app.workspace.discard(andThen: question)
            #expect(await eventually { app.profiles?.active == profile.slug && app.workspace.isReady })
            model.leave()
            #expect(await eventually { app.profiles?.active == nil && app.workspace.isReady })
            await model.remove(profile)
            #expect(model.profiles.isEmpty)
        }

        // MARK: The second factor

        @Test func theSecondFactorFromSetupToOff() async throws {
            let model = ProfilesModel(app: app, mustChoose: false)
            model.newName = "Geschützt"
            await model.create()
            let profile = try #require(model.profiles.first)

            await model.prepareSecondFactor(profile)
            guard case .turnOn(_, let proposal) = model.question else {
                Issue.record("no proposal")
                return
            }
            #expect(proposal.adresse.hasPrefix("otpauth://totp/") && proposal.adresse.contains(proposal.base32))
            await #expect(throws: UserError.self) { try await model.turnOn(profile, proposal, code: "abc") }
            #expect(!model.wantsCode(profile))

            try await model.turnOn(profile, proposal, code: totp(proposal.base32, at: .now))
            let codes = try #require(model.codes)
            #expect(codes.codes.count == 10 && codes.purpose == .profile(name: "Geschützt"))
            #expect(model.wantsCode(profile))
            model.codes = nil
            model.question = nil

            // Opening asks for the code, and the core insists as well.
            model.open(profile)
            #expect(model.question == .code(profile))
            await #expect(throws: UserError.self) { try await kernel.openProfile(profile.slug) }
            do {
                try await model.unlock(profile, code: "abcdef")
                Issue.record("a wrong code opened the profile")
            } catch let error as UserError {
                #expect(error.code == "EBV-MFA-0001")
            }
            // The next window: a code counts only once.
            try await model.unlock(profile, code: " " + totp(proposal.base32, at: .now + 30))
            #expect(model.question == nil)
            #expect(await eventually { app.profiles?.active == profile.slug && app.workspace.isReady })

            // Straight to the code at the next start.
            model.leave()
            #expect(await eventually { app.profiles?.active == nil && app.workspace.isReady })

            await #expect(throws: UserError.self) { try await model.turnOff(profile, code: "abcdef") }
            try await model.turnOff(profile, code: codes.codes[0])
            #expect(!model.wantsCode(profile))
            await model.remove(profile)
            #expect(model.profiles.isEmpty)
        }

        /// RFC 6238, as the phone does it.
        private func totp(_ base32: String, at date: Date) -> String {
            var bits = ""
            for character in base32 {
                let value = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567".firstIndex(of: character)
                    .map { "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567".distance(from: "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567".startIndex, to: $0) }
                let digits = String(value ?? 0, radix: 2)
                bits += String(repeating: "0", count: 5 - digits.count) + digits
            }
            var key = Data()
            while bits.count >= 8 {
                key.append(UInt8(bits.prefix(8), radix: 2) ?? 0)
                bits.removeFirst(8)
            }
            let window = UInt64(date.timeIntervalSince1970 / 30)
            let message = withUnsafeBytes(of: window.bigEndian) { Data($0) }
            let hash = Array(HMAC<Insecure.SHA1>.authenticationCode(for: message, using: SymmetricKey(data: key)))
            let offset = Int(hash[19] & 0x0f)
            let value = hash[offset..<offset + 4].reduce(UInt32(0)) { $0 << 8 | UInt32($1) } & 0x7fff_ffff
            return String(format: "%06d", value % 1_000_000)
        }
    }
}
