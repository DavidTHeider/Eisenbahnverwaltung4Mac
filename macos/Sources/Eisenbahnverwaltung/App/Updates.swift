import Foundation
import Observation

/// Looks for a newer version — only when the user switched that on. It is the
/// one place in the whole application that talks to the network.
@MainActor @Observable
final class Updates {
    enum State: Equatable {
        case off, checking, current, noNetwork, nothingPublished
        case refused(tooManyRequests: Bool)
        case available(version: String, page: URL)
    }

    static let repository = "https://github.com/DavidTHeider/Eisenbahnverwaltung4Mac"
    static let releasesPage = URL(string: "\(repository)/releases")
    private static let latest = URL(
        string: "https://api.github.com/repos/DavidTHeider/Eisenbahnverwaltung4Mac/releases/latest")

    private(set) var state = State.off

    var isWanted = Preferences.store.bool(forKey: "checksForUpdates") {
        didSet { Preferences.store.set(isWanted, forKey: "checksForUpdates") }
    }

    func checkIfWanted(current: String) async {
        guard isWanted, let url = Self.latest else {
            state = .off
            return
        }
        state = .checking
        let result = await Self.ask(url, current: current)
        // Switched off while the answer was on its way.
        state = isWanted ? result : .off
    }

    private static func ask(_ url: URL, current: String) async -> State {
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 15)
        request.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        // The one macOS writes by itself names our version and the system's.
        // We promise the user that neither goes out.
        request.setValue("Eisenbahnverwaltung", forHTTPHeaderField: "User-Agent")
        let session = URLSession(configuration: .ephemeral)
        defer { session.finishTasksAndInvalidate() }
        guard let (data, response) = try? await session.data(for: request),
            let http = response as? HTTPURLResponse
        else { return .noNetwork }
        return evaluate(
            status: http.statusCode, data: data,
            remaining: http.value(forHTTPHeaderField: "x-ratelimit-remaining"),
            retryAfter: http.value(forHTTPHeaderField: "retry-after"), current: current)
    }

    static func evaluate(
        status: Int, data: Data, remaining: String?, retryAfter: String?, current: String
    ) -> State {
        switch status {
        case 200..<300: break
        case 404: return .nothingPublished
        case 500...: return .noNetwork
        default: return .refused(tooManyRequests: remaining == "0" || retryAfter != nil)
        }
        struct Release: Decodable { let tag_name: String }
        guard let release = try? JSONDecoder().decode(Release.self, from: data) else { return .noNetwork }
        guard isNewer(release.tag_name, than: current), let page = releasesPage else { return .current }
        // Our own address and not the one from the answer: an answer never
        // decides where the user is sent.
        return .available(version: String(release.tag_name.drop { $0 == "v" }), page: page)
    }

    static func isNewer(_ candidate: String, than current: String) -> Bool {
        guard let new = parse(candidate), let old = parse(current) else { return false }
        return old.lexicographicallyPrecedes(new)
    }

    private static func parse(_ version: String) -> [Int]? {
        let core = version.trimmed.drop { $0 == "v" }.prefix { $0.isNumber || $0 == "." }
        let parts = core.split(separator: ".").compactMap { Int($0) }
        return parts.count >= 3 ? Array(parts.prefix(3)) : nil
    }
}
