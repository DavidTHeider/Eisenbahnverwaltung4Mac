import Foundation

/// Where the settings of the window live.
///
/// A run on another data folder — tests, screenshots, a trial — gets settings
/// of its own and never touches those of the user.
enum Preferences {
    nonisolated(unsafe) static let store: UserDefaults = {
        if isTesting {
            // Its own and empty each time: a test must not depend on the last
            // trial run, nor change what it had set.
            let suite = "io.github.eisenbahnverwaltung4mac.tests"
            let store = UserDefaults(suiteName: suite) ?? .standard
            store.removePersistentDomain(forName: suite)
            return store
        }
        guard ProcessInfo.processInfo.environment["EISENBAHN_DATA_DIR"] != nil else { return .standard }
        return UserDefaults(suiteName: "io.github.eisenbahnverwaltung4mac.trial") ?? .standard
    }()

    static let isTesting = NSClassFromString("XCTestCase") != nil
}
