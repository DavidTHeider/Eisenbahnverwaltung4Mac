import Observation

/// Creating, opening and protecting profiles. What there is stands in
/// `AppModel.profiles`; this does something about it.
@MainActor @Observable
final class ProfilesModel {
    /// What is asked on top of the list.
    enum Question: Identifiable, Equatable {
        case code(Profile)
        case turnOn(Profile, SecondFactorProposal)
        case turnOff(Profile)

        var id: String {
            switch self {
            case .code(let profile): "code \(profile.slug)"
            case .turnOn(let profile, _): "on \(profile.slug)"
            case .turnOff(let profile): "off \(profile.slug)"
            }
        }
    }

    let app: AppModel
    /// At the start, in front of the window. Then there is no sheet to close.
    let mustChoose: Bool
    let activity = Activity()

    var newName = ""
    var question: Question?
    /// Removing asks first and says where the data stays.
    var removal: Removal?
    /// Shown once, straight after switching the second factor on.
    var codes: RecoveryCodes?

    struct Removal: Equatable {
        let profile: Profile
        let folder: String?
    }

    init(app: AppModel, mustChoose: Bool) {
        self.app = app
        self.mustChoose = mustChoose
    }

    var profiles: [Profile] { app.profiles?.profiles ?? [] }
    var active: Profile? { profiles.first(where: isOpen) }
    /// What the start had to say about the last profile. Stays until a choice
    /// is made, unlike an error of the last action.
    var finding: UserError? { app.profiles?.befund }

    func isOpen(_ profile: Profile) -> Bool { app.profiles?.active == profile.slug }
    func wantsCode(_ profile: Profile) -> Bool { app.profiles?.mfa.contains(profile.slug) ?? false }

    /// The one most likely meant: the last one used, else the first.
    var suggested: Profile? {
        guard active == nil else { return nil }
        return profiles.first { $0.slug == app.profiles?.last } ?? profiles.first
    }

    func appear() async {
        await app.refreshProfiles()
        if let waiting = app.profileAwaitingCode {
            app.profileAwaitingCode = nil
            question = .code(waiting)
        } else if mustChoose, finding == nil, let last = suggested, app.profiles?.last == last.slug, wantsCode(last) {
            // The usual start with a protected profile: straight to the code.
            question = .code(last)
        }
    }

    // MARK: The list

    func create() async {
        let name = newName.trimmed
        guard !name.isEmpty else { return }
        await change(t("Profil „{name}“ angelegt", ["name": name])) { [self] in
            _ = try await app.kernel.createProfile(name: name)
            newName = ""
        }
    }

    @discardableResult
    func rename(_ profile: Profile, to name: String) async -> Bool {
        let name = name.trimmed
        guard !name.isEmpty, name != profile.name else { return true }
        return await change(t("Profil heißt jetzt „{name}“", ["name": name])) { [self] in
            try await app.kernel.renameProfile(profile.slug, name: name)
        }
    }

    func askToRemove(_ profile: Profile) async {
        // Without the place the question says less, but it is still asked.
        removal = Removal(profile: profile, folder: try? await app.kernel.profileFolder(profile.slug))
    }

    func remove(_ profile: Profile) async {
        guard !isOpen(profile) else {
            // An open one is left on the way. Otherwise the window would go on
            // working in a profile that is no longer in the list.
            return leaving { [self] in
                try await app.kernel.removeProfile(profile.slug)
                try await app.kernel.leaveProfile()
            }
        }
        await change(t("Profil „{name}“ aus der Liste genommen", ["name": profile.name])) { [self] in
            try await app.kernel.removeProfile(profile.slug)
        }
    }

    func showFolder(_ profile: Profile) async {
        await activity.run { [self] in Finder.reveal(try await app.kernel.profileFolder(profile.slug)) }
    }

    @discardableResult
    private func change(_ message: String, _ work: @escaping @MainActor () async throws -> Void) async -> Bool {
        let worked = await activity.run(work)
        await app.refreshProfiles()
        if worked { app.workspace.message = message }
        return worked
    }

    // MARK: Changing over

    func open(_ profile: Profile) {
        guard wantsCode(profile) else {
            return leaving { [self] in try await app.kernel.openProfile(profile.slug) }
        }
        guard app.workspace.isDirty else {
            question = .code(profile)
            return
        }
        // First the changes, then the code: a code spent on a change-over the
        // user calls off would be gone, a recovery code for good.
        app.sheet = nil
        app.workspace.whenSaved { [app] in
            app.profileAwaitingCode = profile
            app.sheet = .profiles
        }
    }

    /// Checks the code and opens in one step of the core.
    func unlock(_ profile: Profile, code: String) async throws {
        try await app.kernel.unlockProfile(profile.slug, code: code.trimmed)
        question = nil
        if !mustChoose { app.sheet = nil }
    }

    func leave() {
        leaving { [app] in
            try await app.kernel.leaveProfile()
        }
    }

    /// Everything after which another collection is open. The new one loads by
    /// itself, see `AppModel.start`.
    private func leaving(_ work: @escaping @MainActor () async throws -> Void) {
        // The question about unsaved changes hangs on the window and cannot
        // show while a sheet covers it.
        if !mustChoose { app.sheet = nil }
        app.workspace.whenSaved { [self] in
            let worked = await activity.run(work)
            if !worked, !mustChoose { app.workspace.error = activity.error }
        }
    }

    // MARK: The second factor

    func prepareSecondFactor(_ profile: Profile) async {
        await activity.run { [self] in
            question = .turnOn(profile, try await app.kernel.prepareSecondFactor(profile.slug))
        }
    }

    func turnOn(_ profile: Profile, _ proposal: SecondFactorProposal, code: String) async throws {
        let fresh = try await app.kernel.enableSecondFactor(profile.slug, secret: proposal.base32, code: code.trimmed)
        codes = RecoveryCodes(codes: fresh, purpose: .profile(name: profile.name))
        await app.refreshProfiles()
    }

    func turnOff(_ profile: Profile, code: String) async throws {
        try await app.kernel.disableSecondFactor(profile.slug, code: code.trimmed)
        question = nil
        app.workspace.message = t("Der zweite Faktor ist ausgeschaltet.")
        await app.refreshProfiles()
    }
}
