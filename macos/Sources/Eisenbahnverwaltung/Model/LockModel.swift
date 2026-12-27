import Observation

/// The password of the collection: opening, locking, taking the lock off.
@MainActor @Observable
final class LockModel {
    let app: AppModel
    let activity = Activity()
    /// Shown once, straight after locking.
    var codes: RecoveryCodes?

    init(app: AppModel) { self.app = app }

    var isLocked: Bool { app.lock?.verschlossen ?? false }
    var hasRecoveryCodes: Bool { app.lock?.hatAusweg ?? false }

    /// Opens a locked collection. It loads by itself afterwards, see
    /// `AppModel.start`.
    func open(password: String? = nil, recoveryCode: String? = nil, then done: @escaping @MainActor () -> Void = {}) {
        app.workspace.whenSaved { [self] in
            let worked = await activity.run { [self] in
                try await app.kernel.unlockCollection(password: password, recoveryCode: recoveryCode?.trimmed)
            }
            if worked { done() }
        }
    }

    /// Locks and hands over the recovery codes. The collection stays open.
    func lock(password: String) async -> Bool {
        await activity.run { [self] in
            codes = RecoveryCodes(codes: try await app.kernel.lockCollection(password: password), purpose: .collection)
            await app.refreshLock()
        }
    }

    func removeLock(password: String) async -> Bool {
        await activity.run { [self] in
            try await app.kernel.removeLock(password: password)
            await app.refreshLock()
            app.workspace.message = t("Ihre Sammlung ist nicht mehr verschlossen.")
        }
    }
}
