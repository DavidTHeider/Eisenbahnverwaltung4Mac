import Foundation
import Testing

@testable import Eisenbahnverwaltung

/// Names are strings on both sides; only a comparison notices a typo.
@Suite struct CommandNameTests {
    @Test func theWindowUsesExactlyTheCommandsThereAre() throws {
        let api = try Repository.text("crates/eisenbahn-api/src/lib.rs")
        let bridge = try Repository.text("crates/eisenbahn-bridge/src/commands.rs")
        let known = Set(names(in: api, matching: #"^\s*"([a-z][a-z0-9_]+)"(?:\s*\||\s*=>|,$)"#))
            .union(names(in: bridge, matching: #""([a-z][a-z0-9]*_[a-z0-9_]+)""#))
        var used: Set<String> = []
        for file in try Repository.sources() {
            let text = try String(contentsOf: file, encoding: .utf8)
            used.formUnion(names(in: text, matching: #"(?:call|run|runBlocking)\(\s*"([a-z][a-z0-9_]+)""#))
        }
        #expect(used.subtracting(known).sorted() == [], "the core does not know these")
    }

    private func names(in text: String, matching pattern: String) -> [String] {
        let expression = try? NSRegularExpression(pattern: pattern, options: .anchorsMatchLines)
        let whole = NSRange(text.startIndex..., in: text)
        return expression?.matches(in: text, range: whole).compactMap {
            Range($0.range(at: 1), in: text).map { String(text[$0]) }
        } ?? []
    }
}
