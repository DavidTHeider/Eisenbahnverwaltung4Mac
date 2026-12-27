import Observation

/// What a view or a sheet needs to do something: a flag that it is at it, and
/// the error if it did not work out.
@MainActor @Observable
final class Activity {
    private(set) var isBusy = false
    var error: UserError?
    @ObservationIgnored private var running = 0

    /// True when it worked.
    @discardableResult
    func run(_ work: @MainActor () async throws -> Void) async -> Bool {
        running += 1
        isBusy = true
        error = nil
        defer {
            running -= 1
            isBusy = running > 0
        }
        do {
            try await work()
            return true
        } catch is CancellationError {
            return false
        } catch {
            self.error = .from(error)
            return false
        }
    }
}
