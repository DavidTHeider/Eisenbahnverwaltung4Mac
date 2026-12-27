import CEisenbahn
import Foundation
import os

/// The one door to the Rust core.
///
/// Every command is a name and a JSON object, every answer is JSON. The calls
/// block, so they run on a queue of their own: neither the window nor Swift's
/// small pool of concurrency threads ever waits for the database. Decoding
/// happens there as well.
struct Kernel: Sendable {
    struct Reply: Sendable {
        let status: Int32
        let data: Data
    }

    /// Replaceable, so a test can stand in for the core.
    typealias Transport = @Sendable (_ command: String, _ arguments: Data) -> Reply

    let transport: Transport
    private let collections = Collections()
    /// The collection this one is for. Nil: whichever is open.
    private var boundTo: Int?

    private static let queue = DispatchQueue(label: "kernel", qos: .userInitiated, attributes: .concurrent)
    private static let log = Logger(subsystem: "io.github.eisenbahnverwaltung4mac", category: "ui")

    init(transport: @escaping Transport) {
        self.transport = transport
    }

    /// Fires when the open collection was replaced by another one — a restored
    /// backup, another profile, a lock that was opened. Everything on screen
    /// belongs to the old one then. Every listener has a stream of its own.
    func replacements() -> AsyncStream<Void> { collections.listen() }

    /// The same core, but only for the collection open now. Once it was
    /// replaced every command throws `CancellationError`: the numbers of the old
    /// records mean other ones in the new collection.
    func boundToCollection() -> Kernel {
        var bound = self
        bound.boundTo = collections.current
        return bound
    }

    /// Starts the core. Throws only when the application cannot run at all —
    /// above all when it is already running.
    static func start() throws -> Kernel {
        let reply = take(ebv_start())
        if reply.status == 1 { throw decodeError(reply.data) }
        return Kernel { command, arguments in
            let name = Data(command.utf8)
            return name.withUnsafeBytes { name in
                arguments.withUnsafeBytes { arguments in
                    take(
                        ebv_call(
                            name.bindMemory(to: UInt8.self).baseAddress, name.count,
                            arguments.bindMemory(to: UInt8.self).baseAddress, arguments.count))
                }
            }
        }
    }

    /// Copies what Rust returned and gives the memory back, in one place.
    private static func take(_ reply: EbvReply) -> Reply {
        defer { ebv_free(reply) }
        guard let bytes = reply.data else { return Reply(status: reply.status, data: Data()) }
        return Reply(status: reply.status, data: Data(bytes: bytes, count: reply.length))
    }

    func call<Value: Decodable & Sendable>(
        _ command: String, _ arguments: [String: any JSONConvertible] = [:]
    ) async throws -> Value {
        let encoded = try JSONEncoder().encode(arguments.mapValues(\.json))
        return try await withCheckedThrowingContinuation { continuation in
            Self.queue.async {
                continuation.resume(with: Result { try answer(command, encoded) })
            }
        }
    }

    /// A command whose answer is of no interest.
    func run(_ command: String, _ arguments: [String: any JSONConvertible] = [:]) async throws {
        let _: Ignored = try await call(command, arguments)
    }

    /// For the one moment that cannot wait: quitting.
    func runBlocking(_ command: String) {
        _ = transport(command, Data("{}".utf8))
    }

    private func answer<Value: Decodable>(_ command: String, _ arguments: Data) throws -> Value {
        if let boundTo, boundTo != collections.current { throw CancellationError() }
        let reply = transport(command, arguments)
        if reply.status == 1 { throw Self.decodeError(reply.data) }
        if reply.status == 2 { collections.replace() }
        if Value.self == Ignored.self, let nothing = Ignored() as? Value { return nothing }
        do {
            return try Self.decoder().decode(Value.self, from: reply.data)
        } catch {
            // Where it broke, never what stood there: contents stay out of the log.
            Self.log.error(
                "answer of \(command, privacy: .public) has an unknown shape at \(Self.place(of: error), privacy: .public)")
            throw UserError.unexpected
        }
    }

    private static func place(of error: any Error) -> String {
        let context: DecodingError.Context? =
            switch error as? DecodingError {
            case .typeMismatch(_, let context), .valueNotFound(_, let context), .dataCorrupted(let context): context
            case .keyNotFound(_, let context): context
            default: nil
            }
        return context?.codingPath.map(\.stringValue).joined(separator: ".") ?? "?"
    }

    private static func decodeError(_ data: Data) -> UserError {
        (try? decoder().decode(UserError.self, from: data)) ?? .unexpected
    }

    static func decoder() -> JSONDecoder {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return decoder
    }

    /// Counts the collections that were open and tells who wants to know.
    private final class Collections: Sendable {
        private struct State {
            var current = 0
            var listeners: [UUID: AsyncStream<Void>.Continuation] = [:]
        }

        private let state = OSAllocatedUnfairLock(initialState: State())

        var current: Int { state.withLock(\.current) }

        func replace() {
            let listeners = state.withLock { state in
                state.current += 1
                return Array(state.listeners.values)
            }
            listeners.forEach { $0.yield() }
        }

        func listen() -> AsyncStream<Void> {
            let id = UUID()
            let (stream, listener) = AsyncStream<Void>.makeStream(bufferingPolicy: .bufferingNewest(1))
            state.withLock { $0.listeners[id] = listener }
            listener.onTermination = { [weak self] _ in self?.state.withLock { $0.listeners[id] = nil } }
            return stream
        }
    }

    private struct Ignored: Decodable, Sendable {
        init() {}
        init(from decoder: any Decoder) throws {}
    }
}
