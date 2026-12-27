import Testing

@testable import Eisenbahnverwaltung

/// What stands next to the chosen view.
@MainActor @Suite struct WindowTests {
    /// What people look for by the word they know it by.
    @Test(arguments: [
        ("passwort", "settings.password"), ("sprache", "settings.display"), ("dunkel", "settings.display"),
        ("update", "settings.network"), ("feld umbenennen", "settings.captions"),
    ])
    func settingsAreAmongTheCommands(words: String, id: String) {
        #expect(AppCommand.matching(words).map(\.id) == [id])
    }

    @Test func picturesStandOnlyNextToARecord() throws {
        let app = AppModel(kernel: try RealKernel.shared.get())
        let wish = app.showsMedia
        defer { app.showsMedia = wish }
        app.showsMedia = true
        app.workspace.view = .record
        #expect(app.presentsMedia)
        app.workspace.view = .layouts
        #expect(!app.presentsMedia)
        // Neither the window nor a person can lose the wish there.
        app.presentsMedia = false
        #expect(app.showsMedia)
        app.workspace.view = .list
        #expect(app.presentsMedia)
    }
}
