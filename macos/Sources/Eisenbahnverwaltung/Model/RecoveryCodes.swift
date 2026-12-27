import AppKit
import SwiftUI

/// Codes that exist in readable form exactly once: right now.
struct RecoveryCodes: Identifiable, Equatable {
    enum Purpose: Equatable {
        case profile(name: String)
        case collection
    }

    let id = UUID()
    let codes: [String]
    let purpose: Purpose

    @MainActor var title: String {
        switch purpose {
        case .profile(let name): t("Wiederherstellungscodes für das Profil „{name}“", ["name": name])
        case .collection: t("Wiederherstellungscodes für Ihre Sammlung")
        }
    }

    @MainActor var explanation: String {
        switch purpose {
        case .profile:
            t("Jeder öffnet Ihr Profil genau einmal, wenn Ihr Telefon nicht zur Hand ist. Sie werden hier zum einzigen Mal angezeigt.")
        case .collection:
            t("Jeder dieser Codes öffnet Ihre Sammlung, wenn Sie das Kennwort vergessen. Bewahren Sie sie woanders auf als den Rechner.")
        }
    }

    /// For the clipboard and the file.
    @MainActor var text: String {
        (["Eisenbahnverwaltung", title, Format.date(Dates.today), "", explanation, ""] + codes)
            .joined(separator: "\n") + "\n"
    }

    @MainActor var document: PrintDocument {
        PrintDocument(title: title, pages: [AnyView(RecoveryCodesPage(content: self))])
    }

    /// Only the user may read the file, like everything else of the collection.
    @MainActor func save(to path: String) throws {
        let written = FileManager.default.createFile(
            atPath: path, contents: Data(text.utf8), attributes: [.posixPermissions: 0o600])
        guard !written else { return }
        throw UserError(
            code: "EBV-IO-0002",
            message: "Die Datei konnte nicht gespeichert werden.",
            remedy: "Bitte prüfen Sie, ob auf Ihrer Festplatte noch Platz frei ist und ob Sie in den gewählten Ordner schreiben dürfen.",
            messageEn: "The file could not be saved.",
            remedyEn: "Please check that there is still space on your disk and that you are allowed to write to that folder.")
    }
}

private struct RecoveryCodesPage: View {
    let content: RecoveryCodes

    var body: some View {
        PrintPage(title: content.title, subtitle: "Eisenbahnverwaltung", number: 1, count: 1) {
            Text(content.explanation).font(.system(size: 11))
            VStack(alignment: .leading, spacing: 14) {
                ForEach(Array(content.codes.enumerated()), id: \.element) { index, code in
                    HStack(spacing: 14) {
                        Text("\(index + 1).").frame(width: 24, alignment: .trailing)
                        // To tick off what has been used.
                        Rectangle().stroke(.black, lineWidth: 0.7).frame(width: 11, height: 11)
                        Text(code).font(.system(size: 17, design: .monospaced))
                    }
                    .font(.system(size: 11))
                }
            }
            .padding(.top, 16)
        }
    }
}

/// Copying something secret.
@MainActor
enum Clipboard {
    static func copy(_ secret: String) {
        let board = NSPasteboard.general
        board.clearContents()
        board.setString(secret, forType: .string)
        // Asks programs that keep a history of the clipboard to leave it out.
        board.setString("", forType: NSPasteboard.PasteboardType("org.nspasteboard.ConcealedType"))
    }
}
