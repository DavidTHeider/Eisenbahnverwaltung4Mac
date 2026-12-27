import SwiftUI

/// A password. Can be made visible: a whole sentence typed blind goes wrong.
struct PasswordField: View {
    let label: String
    @Binding var text: String
    var help: String?
    var problem: String?
    @State private var isVisible = false

    var body: some View {
        LabeledField(label: label, help: help, problem: problem) {
            HStack(spacing: Space.small) {
                Group {
                    if isVisible { TextField("", text: $text) } else { SecureField("", text: $text) }
                }
                .labelsHidden().textFieldStyle(.roundedBorder).text(.body).autocorrectionDisabled()
                .carriesCaption()
                Button {
                    isVisible.toggle()
                } label: {
                    Image(systemName: isVisible ? "eye.slash" : "eye")
                }
                .buttonStyle(.borderless)
                .help(isVisible ? t("Eingabe verbergen") : t("Eingabe anzeigen"))
                .accessibilityLabel(isVisible ? t("Eingabe verbergen") : t("Eingabe anzeigen"))
            }
        }
    }
}

/// A key, an address or a code: readable, selectable, copied with one click.
struct CopyableText: View {
    let text: String
    /// How it looks, where that is not what gets copied.
    var display: String?
    var copyLabel: String?
    @State private var wasCopied = false

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.medium) {
            Text(display ?? text).monospaced().textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
            Button(wasCopied ? t("Kopiert") : copyLabel ?? t("Kopieren")) {
                Clipboard.copy(text)
                wasCopied = true
            }
            .controlSize(.small)
        }
        .task(id: wasCopied) {
            guard wasCopied, (try? await Task.sleep(for: .seconds(2))) != nil else { return }
            wasCopied = false
        }
    }
}

/// Something the user must not overlook before going on.
struct Warning: View {
    let text: String

    init(_ text: String) { self.text = text }

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.medium) {
            Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange).accessibilityHidden(true)
            Text(text).fixedSize(horizontal: false, vertical: true)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(Space.large)
        .background(.orange.opacity(0.12), in: .rect(cornerRadius: 8))
        .accessibilityElement(children: .combine)
    }
}

/// Fills the window while there is no collection behind it: nothing to close,
/// only a question to answer.
struct GateFrame<Content: View, Footer: View>: View {
    let symbol: String
    let title: String
    let subtitle: String
    @ViewBuilder let content: Content
    @ViewBuilder let footer: Footer
    @Environment(\.textScale) private var scale

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Space.huge) {
                HStack(alignment: .top, spacing: Space.large) {
                    Image(systemName: symbol).font(.system(size: 30 * scale)).foregroundStyle(.tint)
                        .accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: Space.small) {
                        Text(title).text(.title).accessibilityAddTraits(.isHeader)
                        Text(subtitle).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                }
                content
                HStack(spacing: Space.medium) { footer }
            }
            .text(.body)
            .frame(maxWidth: 480 * scale, alignment: .leading)
            .padding(Space.huge)
            .frame(maxWidth: .infinity)
        }
        .scrollBounceBehavior(.basedOnSize)
        .defaultScrollAnchor(.center, for: .alignment)
    }
}
