import SwiftUI

/// Spacing in steps of four. Nothing in between.
enum Space {
    static let small: CGFloat = 4
    static let medium: CGFloat = 8
    static let large: CGFloat = 12
    static let huge: CGFloat = 20
}

/// An error, completely: what, why, what to do, and the code for asking.
struct ErrorCard: View {
    let error: UserError
    var actionLabel: String?
    var action: (() -> Void)?
    var dismiss: (() -> Void)?

    var body: some View {
        HStack(alignment: .top, spacing: Space.large) {
            Image(systemName: "exclamationmark.triangle.fill")
                .foregroundStyle(.orange).imageScale(.large).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: Space.small) {
                Text(error.localMessage).text(.strong)
                if let reason = error.localReason { Text(reason).text(.body) }
                Text(error.localRemedy).text(.body)
                Text(error.code).text(.caption).foregroundStyle(.secondary).textSelection(.enabled)
                if let actionLabel, let action { Button(actionLabel, action: action).padding(.top, Space.small) }
            }
            .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            if let dismiss {
                Button(action: dismiss) { Image(systemName: "xmark") }
                    .buttonStyle(.borderless)
                    .help(t("Meldung schließen"))
                    .accessibilityLabel(t("Meldung schließen"))
            }
        }
        .padding(Space.large)
        .background(.orange.opacity(0.12), in: .rect(cornerRadius: 8))
        .accessibilityElement(children: .contain)
    }
}

/// Nothing there — and what one can do about it.
struct EmptyState: View {
    let title: String
    var description: String?
    var symbol = "tray"
    var actionLabel: String?
    var action: (() -> Void)?

    var body: some View {
        ContentUnavailableView {
            Label { Text(title).text(.headline) } icon: { Image(systemName: symbol) }
        } description: {
            if let description { Text(description).text(.body) }
        } actions: {
            if let actionLabel, let action { Button(actionLabel, action: action) }
        }
        // Fills the width by itself only where nothing beside it does.
        .frame(maxWidth: .infinity)
    }
}

/// A caption, a control, and below it a help text or what is wrong. The control
/// takes its name from here with `carriesCaption()`. Naming the content as a
/// whole would give a button or a warning beside the control the same name.
struct LabeledField<Content: View>: View {
    let label: String
    var help: String?
    var problem: String?
    @ViewBuilder let content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: Space.small) {
            Text(label).text(.label).foregroundStyle(.secondary).accessibilityHidden(true)
            content
                .environment(\.fieldCaption, FieldCaption(label: label, hint: problem ?? help ?? ""))
            if let problem {
                Label(problem, systemImage: "exclamationmark.circle.fill")
                    .text(.caption).foregroundStyle(.red).fixedSize(horizontal: false, vertical: true)
            } else if let help {
                Text(help).text(.caption).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true).accessibilityHidden(true)
            }
        }
    }
}

/// What a control inside a `LabeledField` is called.
struct FieldCaption: Equatable {
    var label = ""
    var hint = ""
}

extension EnvironmentValues {
    @Entry var fieldCaption = FieldCaption()
}

extension View {
    /// Named by the caption of the `LabeledField` around it.
    func carriesCaption() -> some View { modifier(CarriesCaption()) }
}

private struct CarriesCaption: ViewModifier {
    @Environment(\.fieldCaption) private var caption

    func body(content: Content) -> some View {
        content.accessibilityLabel(caption.label).accessibilityHint(caption.hint)
    }
}

/// The text field for forms and sheets, with its caption.
struct FormField: View {
    let label: String
    @Binding var text: String
    var help: String?
    var problem: String?
    var prompt: String?
    var isSecure = false

    var body: some View {
        LabeledField(label: label, help: help, problem: problem) {
            Group {
                if isSecure {
                    SecureField("", text: $text, prompt: prompt.map { Text($0) })
                } else {
                    TextField("", text: $text, prompt: prompt.map { Text($0) })
                }
            }
            .labelsHidden().textFieldStyle(.roundedBorder).text(.body).carriesCaption()
        }
    }
}

/// A small coloured word beside a name.
struct Badge: View {
    enum Tone { case neutral, accent, warning }
    let text: String
    var tone = Tone.neutral

    private var color: Color {
        switch tone {
        case .neutral: .secondary
        case .accent: .accentColor
        case .warning: .orange
        }
    }

    var body: some View {
        Text(text).text(.caption)
            .padding(.horizontal, 6).padding(.vertical, 1)
            .background(color.opacity(0.18), in: .capsule)
    }
}

/// A number with its caption, for sums and facts.
struct Fact: View {
    let label: String
    let value: String

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(label).text(.label).foregroundStyle(.secondary)
            Text(value).text(.headline).monospacedDigit().textSelection(.enabled)
        }
        .accessibilityElement(children: .combine)
    }
}

/// A heading within a view, optionally with something on the right.
struct SectionHeading<Trailing: View>: View {
    let title: String
    @ViewBuilder var trailing: Trailing

    var body: some View {
        HStack {
            Text(title).text(.headline).accessibilityAddTraits(.isHeader)
            Spacer()
            trailing
        }
    }
}

extension SectionHeading where Trailing == EmptyView {
    init(title: String) { self.init(title: title) { EmptyView() } }
}

/// The frame all sheets share: heading, content that scrolls if it has to,
/// buttons at the bottom. Escape closes.
struct SheetFrame<Content: View, Footer: View>: View {
    let title: String
    var subtitle: String?
    var width: CGFloat = 520
    /// Nil: as high as the content.
    var height: CGFloat?
    var error: UserError?
    /// False for content that scrolls by itself, a list or a table. It then
    /// gets all the room there is.
    var scrolls = true
    @ViewBuilder let content: Content
    @ViewBuilder let footer: Footer

    @Environment(\.textScale) private var scale

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: Space.small) {
                Text(title).text(.title).accessibilityAddTraits(.isHeader)
                if let subtitle {
                    Text(subtitle).text(.body).foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .padding(Space.huge)
            Divider()
            if scrolls {
                ScrollView { stack.frame(maxWidth: .infinity, alignment: .leading).padding(Space.huge) }
                    .scrollBounceBehavior(.basedOnSize)
            } else {
                stack.frame(maxWidth: .infinity, minHeight: 0, maxHeight: .infinity, alignment: .topLeading)
                    .padding(Space.huge)
            }
            Divider()
            HStack(spacing: Space.medium) { footer }
            // Not a spacer: it would share the room with a text on the left.
            .frame(maxWidth: .infinity, alignment: .trailing)
            .padding(Space.large)
        }
        .text(.body)
        .frame(width: min(width * scale, 1100))
        .frame(height: height.map { min($0 * scale, 760) })
        .frame(maxHeight: 760)
        .fixedSize(horizontal: false, vertical: height == nil)
    }

    private var stack: some View {
        VStack(alignment: .leading, spacing: Space.large) {
            if let error { ErrorCard(error: error) }
            content
        }
    }
}

/// „Schließen“, „Abbrechen“ — whatever leaves a sheet. Answers to Escape.
struct CloseButton: View {
    var label: String?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        Button(label ?? t("Schließen")) { dismiss() }.keyboardShortcut(.cancelAction)
    }
}

/// Turns while something happens and takes no room otherwise.
struct BusyMark: View {
    let isBusy: Bool
    var body: some View { if isBusy { ProgressView().controlSize(.small) } }
}

/// A card on the window background, for grouping what belongs together.
struct Card<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: Space.medium) { content }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(Space.large)
            .background(.background.secondary, in: .rect(cornerRadius: 8))
            .overlay { RoundedRectangle(cornerRadius: 8).strokeBorder(.separator.opacity(0.6)) }
    }
}
