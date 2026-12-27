import SwiftUI

enum TextSize: String, CaseIterable, Identifiable, Sendable {
    case normal
    case large = "gross"
    case veryLarge = "sehr-gross"
    case largest = "am-groessten"

    var id: String { rawValue }

    var factor: CGFloat {
        switch self {
        case .normal: 1
        case .large: 1.25
        case .veryLarge: 1.5
        case .largest: 2
        }
    }

    @MainActor var label: String {
        switch self {
        case .normal: t("Normal")
        case .large: t("Groß")
        case .veryLarge: t("Sehr groß")
        case .largest: t("Am größten")
        }
    }

    func stepped(by offset: Int) -> TextSize {
        let all = Self.allCases
        let index = (all.firstIndex(of: self) ?? 0) + offset
        return all[min(max(index, 0), all.count - 1)]
    }
}

extension EnvironmentValues {
    @Entry var textScale: CGFloat = 1
}

/// The few sizes of text there are. macOS does not scale text by itself, so
/// every text goes through here and follows the setting.
enum TextRole {
    case title, headline, body, strong, label, caption

    var size: CGFloat {
        switch self {
        case .title: 17
        case .headline: 14
        case .body, .strong: 13
        case .label, .caption: 11.5
        }
    }

    var weight: Font.Weight {
        switch self {
        case .title, .headline, .strong: .semibold
        case .body, .label, .caption: .regular
        }
    }
}

private struct ScaledText: ViewModifier {
    @Environment(\.textScale) private var scale
    let role: TextRole

    func body(content: Content) -> some View {
        content.font(.system(size: role.size * scale, weight: role.weight))
    }
}

extension View {
    func text(_ role: TextRole) -> some View { modifier(ScaledText(role: role)) }
}
