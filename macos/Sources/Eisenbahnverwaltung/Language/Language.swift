import Foundation
import Observation

/// German or English, switchable while the application runs.
@MainActor @Observable
final class Language {
    enum Choice: String, CaseIterable, Identifiable {
        case german = "de"
        case english = "en"

        var id: String { rawValue }
        var label: String { self == .german ? "Deutsch" : "English" }
        var locale: Locale { Locale(identifier: self == .german ? "de_DE" : "en_GB") }
    }

    static let shared = Language()

    var choice: Choice {
        didSet {
            Preferences.store.set(choice.rawValue, forKey: "language")
            // The parts macOS draws itself — „Bearbeiten“, the file dialogs —
            // follow this list, from the next start on.
            Preferences.store.set([choice.rawValue], forKey: "AppleLanguages")
        }
    }

    var isEnglish: Bool { choice == .english }
    var locale: Locale { choice.locale }

    private init() {
        let stored = Preferences.store.string(forKey: "language")
        choice = stored.flatMap(Choice.init) ?? .german
    }
}

/// Translates a German text. What has no English wording stays German: a gap
/// is visible but never breaks a screen.
@MainActor
func t(_ text: String, _ values: [String: any CustomStringConvertible] = [:]) -> String {
    var result = Language.shared.isEnglish ? English.words[text] ?? text : text
    for (name, value) in values {
        result = result.replacingOccurrences(of: "{\(name)}", with: value.description)
    }
    return result
}
