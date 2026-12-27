import Foundation

/// An error as the core hands it to a person: what happened, why, and what to
/// do about it. Both languages travel along, so switching the language also
/// switches an error that is already on screen.
struct UserError: Error, Equatable, Codable, Sendable {
    let code: String
    let message: String
    var reason: String?
    let remedy: String
    var messageEn: String?
    var reasonEn: String?
    var remedyEn: String?

    /// Whatever is not one of ours. The details belong in the log, not in
    /// front of the user.
    static let unexpected = UserError(
        code: "EBV-APP-0002",
        message: "Die Aktion konnte nicht ausgeführt werden.",
        reason: "Ein unerwarteter interner Fehler ist aufgetreten.",
        remedy: "Bitte versuchen Sie es erneut. Wenn der Fehler bleibt, exportieren Sie über das Menü „Hilfe“ die Diagnose und schicken Sie sie mit.",
        messageEn: "The action could not be carried out.",
        reasonEn: "An unexpected internal error occurred.",
        remedyEn: "Please try again. If the problem persists, export the diagnostics from the “Help” menu and send them along."
    )

    init(
        code: String, message: String, reason: String? = nil, remedy: String,
        messageEn: String? = nil, reasonEn: String? = nil, remedyEn: String? = nil
    ) {
        self.code = code
        self.message = message
        self.reason = reason
        self.remedy = remedy
        self.messageEn = messageEn
        self.reasonEn = reasonEn
        self.remedyEn = remedyEn
    }

    static func from(_ error: any Error) -> UserError {
        error as? UserError ?? .unexpected
    }
}

@MainActor
extension UserError {
    var localMessage: String { Language.shared.isEnglish ? messageEn ?? message : message }
    var localReason: String? { Language.shared.isEnglish ? reasonEn ?? reason : reason }
    var localRemedy: String { Language.shared.isEnglish ? remedyEn ?? remedy : remedy }
}
