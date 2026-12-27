import SwiftUI

/// The one moment in which the codes can be read. Leaving is possible only
/// after saying that they are safe: there is no way back to them.
struct RecoveryCodesView: View {
    let codes: RecoveryCodes
    let done: () -> Void
    @Environment(\.textScale) private var scale
    @State private var areNoted = false
    @State private var activity = Activity()

    var body: some View {
        SheetFrame(title: t("Ihre Wiederherstellungscodes"), width: 500, error: activity.error) {
            Warning(t("Drucken Sie diese Codes aus. Sie werden nicht noch einmal angezeigt."))
            Text(codes.explanation).fixedSize(horizontal: false, vertical: true)
            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: Space.medium) {
                ForEach(codes.codes, id: \.self) { code in
                    Text(code).font(.system(size: 15 * scale, design: .monospaced)).textSelection(.enabled)
                }
            }
            .padding(Space.large)
            .background(.background.secondary, in: .rect(cornerRadius: 8))
            HStack(spacing: Space.medium) {
                Button(t("Drucken …"), systemImage: "printer") { Printing.run(codes.document) }
                Button(t("Sichern …"), systemImage: "square.and.arrow.down") { Task { await save() } }
                Button(t("Kopieren"), systemImage: "doc.on.doc") { Clipboard.copy(codes.text) }
            }
            Toggle(t("Ich habe die Codes ausgedruckt oder aufgeschrieben"), isOn: $areNoted)
        } footer: {
            Button(t("Fertig"), action: done).keyboardShortcut(.defaultAction).disabled(!areNoted)
        }
        .interactiveDismissDisabled()
    }

    private func save() async {
        let name = t("Wiederherstellungscodes") + ".txt"
        guard let path = await FilePanels.save(t("Wohin mit den Codes?"), suggested: name, ["txt"]) else { return }
        await activity.run { try codes.save(to: path) }
    }
}
