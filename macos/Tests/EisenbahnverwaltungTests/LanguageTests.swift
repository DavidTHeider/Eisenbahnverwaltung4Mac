import Foundation
import Testing

@testable import Eisenbahnverwaltung

/// Whoever switches to English must not meet German in the middle.
@MainActor @Suite struct LanguageTests {
    /// Texts that reach `t` through a variable.
    private var indirect: Set<String> {
        var texts = Set(ViewName.allCases.map(\.rawValue))
        texts.formUnion(Fields.groups.map(\.title))
        texts.formUnion(Fields.all.map(\.help))
        texts.formUnion([RecordView.workshop, RecordView.trains, RecordView.layouts])
        texts.formUnion(AppCommand.all.map(\.title))
        texts.formUnion(AppCommand.Group.allCases.map(\.rawValue))
        texts.formUnion(Help.introduction.flatMap { [$0.title, $0.text] })
        for view in ViewName.allCases {
            texts.insert(Help.about(view).summary)
            texts.formUnion(Help.about(view).points)
        }
        texts.formUnion(marked)
        return texts
    }

    /// Texts in data, marked in the source with `/* t */`.
    private var marked: Set<String> { literals(#"/\* t \*/\s*""#) }
    private var direct: Set<String> { literals(#"(?<![A-Za-z0-9_])t\(\s*""#) }

    @Test func everythingShownHasAnEnglishWording() {
        let missing = direct.union(indirect).filter { !$0.isEmpty && English.words[$0] == nil }
        #expect(missing.sorted() == [])
    }

    @Test func nothingIsTranslatedThatIsNeverShown() {
        let shown = direct.union(indirect)
        #expect(English.words.keys.filter { !shown.contains($0) }.sorted() == [])
    }

    @Test func bothWordingsFillInTheSameValues() {
        for (german, english) in English.words {
            #expect(placeholders(german) == placeholders(english), "\(german)")
        }
    }

    @Test func switchingWorksWhileRunning() {
        let before = Language.shared.choice
        defer { Language.shared.choice = before }
        Language.shared.choice = .english
        #expect(t("Speichern") == "Save")
        #expect(Format.euro(1234.5) == "€1,234.50")
        Language.shared.choice = .german
        #expect(t("Speichern") == "Speichern")
        #expect(Format.euro(1234.5) == "1.234,50\u{a0}€")
    }

    private func placeholders(_ text: String) -> [String] {
        text.matches(of: /\{[a-z]+\}/).map { String($0.output) }.sorted()
    }

    /// The string literals that follow `start`, with their escapes resolved.
    private func literals(_ start: String) -> Set<String> {
        var found: Set<String> = []
        let expression = try? NSRegularExpression(pattern: start + #"((?:[^"\\]|\\.)*)""#)
        for file in (try? Repository.sources()) ?? [] {
            guard let text = try? String(contentsOf: file, encoding: .utf8) else { continue }
            for match in expression?.matches(in: text, range: NSRange(text.startIndex..., in: text)) ?? [] {
                guard let range = Range(match.range(at: 1), in: text) else { continue }
                found.insert(
                    text[range].replacingOccurrences(of: "\\\"", with: "\"").replacingOccurrences(of: "\\n", with: "\n"))
            }
        }
        return found
    }
}
