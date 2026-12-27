import AppKit

/// Light, dark, or whatever the system says.
enum Appearance: String, CaseIterable, Identifiable, Sendable {
    case system
    case light = "hell"
    case dark = "dunkel"

    var id: String { rawValue }

    @MainActor var label: String {
        switch self {
        case .system: t("Wie im System eingestellt")
        case .light: t("Hell")
        case .dark: t("Dunkel")
        }
    }

    /// For the whole application at once: every window, sheet and dialog.
    @MainActor func apply() {
        NSApplication.shared.appearance =
            switch self {
            case .system: nil
            case .light: NSAppearance(named: .aqua)
            case .dark: NSAppearance(named: .darkAqua)
            }
    }
}
