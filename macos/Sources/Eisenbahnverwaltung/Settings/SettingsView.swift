import SwiftUI

enum SettingsTab { case display, captions, password, network }

/// The settings window (⌘,). It opens at any time, also while the collection
/// is locked or not chosen yet: what needs an open one says so.
struct SettingsView: View {
    @Environment(AppModel.self) private var app
    @Environment(\.textScale) private var scale

    var body: some View {
        @Bindable var app = app
        TabView(selection: $app.settingsTab) {
            Tab(t("Darstellung"), systemImage: "textformat.size", value: .display) { DisplaySettings() }
            Tab(t("Feldbeschriftungen"), systemImage: "character.cursor.ibeam", value: .captions) { CaptionSettings(app: app) }
            Tab(t("Kennwort"), systemImage: "lock", value: .password) { LockSettings(app: app) }
            // The advice of the core about a port in use names this tab.
            Tab(t("Netz"), systemImage: "network", value: .network) { NetworkSettings(app: app) }
        }
        .text(.body)
        .controlSize(app.textSize == .normal ? .regular : .large)
        .frame(width: min(600 * scale, 1000), height: min(560 * scale, 760))
    }
}

/// Stands in for a tab that needs an open collection.
struct NeedsCollection: View {
    let isLocked: Bool

    var body: some View {
        EmptyState(
            title: isLocked ? t("Ihre Sammlung ist verschlossen") : t("Es ist keine Sammlung geöffnet"),
            description: isLocked
                ? t("Schließen Sie sie zuerst im Hauptfenster auf. Danach finden Sie die Einstellungen hier.")
                : t("Wählen Sie zuerst im Hauptfenster, womit Sie arbeiten möchten."),
            symbol: isLocked ? "lock.fill" : "tray")
    }
}

/// Explains what stands above it.
struct Explanation: View {
    let text: String

    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text).text(.label).foregroundStyle(.secondary).multilineTextAlignment(.leading)
            .fixedSize(horizontal: false, vertical: true).frame(maxWidth: .infinity, alignment: .leading)
    }
}

struct DisplaySettings: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        @Bindable var app = app
        @Bindable var language = Language.shared
        Form {
            Section {
                Picker(t("Sprache"), selection: $language.choice) {
                    // Each in its own language: that is how one looks for it.
                    ForEach(Language.Choice.allCases) { Text(verbatim: $0.label).tag($0) }
                }
                .pickerStyle(.segmented)
            } footer: {
                Explanation(
                    t("Gilt für die Bedienoberfläche. Ihre eigenen Einträge bleiben, wie Sie sie geschrieben haben.")
                        + " " + t("Was macOS selbst beschriftet, folgt nach dem nächsten Start."))
            }
            Section {
                Picker(t("Schriftgröße"), selection: $app.textSize) {
                    ForEach(TextSize.allCases) { size in
                        HStack(alignment: .firstTextBaseline, spacing: Space.medium) {
                            // As large as it will be: seen instead of imagined.
                            Text(size.label).font(.system(size: 13 * size.factor))
                            Text(size.hint).text(.label).foregroundStyle(.secondary)
                        }
                        .tag(size)
                    }
                }
                .pickerStyle(.radioGroup)
            } footer: {
                Explanation(t("Gilt für alle Fenster. Über die Tastatur geht es auch: ⌘+ und ⌘-, zurück mit ⌘0."))
            }
            Section {
                Picker(t("Erscheinungsbild"), selection: $app.appearance) {
                    ForEach(Appearance.allCases) { Text($0.label).tag($0) }
                }
                Toggle(t("Erläuterungen unter den Feldern zeigen"), isOn: $app.showsFieldHelp)
            }
        }
        .formStyle(.grouped)
    }
}

extension TextSize {
    @MainActor var hint: String {
        switch self {
        case .normal: t("Die Standardgröße.")
        case .large: t("Ein Viertel größer.")
        case .veryLarge: t("Die Hälfte größer.")
        case .largest: t("Doppelt so groß.")
        }
    }
}
