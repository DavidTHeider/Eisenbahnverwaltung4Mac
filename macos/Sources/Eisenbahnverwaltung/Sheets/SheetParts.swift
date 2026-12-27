import SwiftUI

/// What just happened, on the left of a sheet's buttons. The status bar of the
/// window lies behind the sheet.
struct SheetMessage: View {
    let text: String
    /// Said while something runs that takes a moment.
    var busy: String?

    var body: some View {
        HStack(spacing: Space.medium) {
            BusyMark(isBusy: busy != nil)
            Text(busy ?? text).text(.label).foregroundStyle(.secondary).lineLimit(2)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        // What the buttons leave: their words are more important.
        .layoutPriority(-1)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.updatesFrequently)
    }
}

extension String {
    /// For a word that otherwise stands inside a sentence: „records“.
    var asLabel: String { prefix(1).uppercased() + dropFirst() }
}

/// The three dots at the end of a row, with everything that can be done to it.
struct RowMenu<Items: View>: View {
    let name: String
    @ViewBuilder let items: Items

    var body: some View {
        Menu { items } label: { Image(systemName: "ellipsis.circle") }
            .menuStyle(.borderlessButton).menuIndicator(.hidden).fixedSize()
            .help(t("Weitere Aktionen"))
            .accessibilityLabel(t("Weitere Aktionen für „{name}“", ["name": name]))
    }
}

/// Where a file goes in: dropped here or chosen with the button.
struct FileDrop: View {
    let explanation: String
    let panelMessage: String
    let extensions: [String]
    let open: (String) -> Void

    @Environment(\.textScale) private var scale
    @State private var isTargeted = false

    var body: some View {
        VStack(spacing: Space.large) {
            Image(systemName: "arrow.down.doc").font(.system(size: 34 * scale)).foregroundStyle(.secondary)
                .accessibilityHidden(true)
            Text(t("Datei hierher ziehen")).text(.headline)
            Button(t("Datei wählen …")) {
                Task { if let path = await FilePanels.open(panelMessage, extensions) { open(path) } }
            }
            .keyboardShortcut(.defaultAction)
            Text(explanation).foregroundStyle(.secondary).multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(Space.huge)
        .frame(maxWidth: .infinity)
        .background(isTargeted ? Color.accentColor.opacity(0.12) : .clear, in: .rect(cornerRadius: 10))
        .overlay {
            RoundedRectangle(cornerRadius: 10)
                .strokeBorder(isTargeted ? Color.accentColor : .secondary.opacity(0.4), style: .init(lineWidth: 1.5, dash: [6, 4]))
        }
        .takesFile($isTargeted, open: open)
    }
}

extension View {
    /// The first of the dropped files. Whether it is of any use, the core says.
    func takesFile(_ isTargeted: Binding<Bool> = .constant(false), open: @escaping (String) -> Void) -> some View {
        dropDestination(for: URL.self) { urls, _ in
            guard let file = urls.first(where: \.isFileURL) else { return false }
            open(file.path)
            return true
        } isTargeted: { isTargeted.wrappedValue = $0 }
    }
}
