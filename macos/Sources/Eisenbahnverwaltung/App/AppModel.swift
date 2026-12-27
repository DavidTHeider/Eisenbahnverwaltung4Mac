import AppKit
import Observation

/// What the sheets are called. One at a time, always.
enum Sheet: String, Identifiable {
    case introduction, help, palette, about
    case area, moveToCollection, delete
    case collections, profiles, catalogs, backups, trash
    case importTable, importLegacy, export
    case stock, duplicates, labels

    var id: String { rawValue }
}

/// The running application: the shared workspace plus everything around it.
@MainActor @Observable
final class AppModel {
    let kernel: Kernel
    let workspace: WorkspaceModel
    let images: ImageStore
    let updates = Updates()

    var sheet: Sheet?
    /// A view shows a form of its own. The menu bar then waits as it does for
    /// `sheet`: ⌥↓ would swap the record underneath and the entry were gone.
    var hasOpenForm = false
    var showsFilter = false
    var showsMedia = Preferences.store.object(forKey: "showsMedia") as? Bool ?? true {
        didSet { Preferences.store.set(showsMedia, forKey: "showsMedia") }
    }

    /// As wished, and where there is a record to go with it.
    var presentsMedia: Bool {
        get { showsMedia && workspace.view.isAboutRecord }
        set { if workspace.view.isAboutRecord { showsMedia = newValue } }
    }
    /// The explanations below the fields. Helpful at first, in the way later.
    var showsFieldHelp = Preferences.store.object(forKey: "showsFieldHelp") as? Bool ?? true {
        didSet { Preferences.store.set(showsFieldHelp, forKey: "showsFieldHelp") }
    }
    var textSize = TextSize(rawValue: Preferences.store.string(forKey: "textSize") ?? "") ?? .normal {
        didSet { Preferences.store.set(textSize.rawValue, forKey: "textSize") }
    }
    var appearance = Appearance(rawValue: Preferences.store.string(forKey: "appearance") ?? "") ?? .system {
        didSet {
            Preferences.store.set(appearance.rawValue, forKey: "appearance")
            appearance.apply()
        }
    }
    var settingsTab = SettingsTab.display
    /// Counts the wishes to see the settings. Only a view can open them.
    private(set) var settingsRequests = 0
    /// Counts the wishes to jump into the search field.
    private(set) var searchFocusRequests = 0

    @ObservationIgnored private var hasStarted = false
    private(set) var info: AppInfo?
    private(set) var lock: LockState?
    private(set) var profiles: ProfileState?
    private(set) var profilesFailed: UserError?
    /// A protected profile the profile sheet is to ask the code for at once.
    var profileAwaitingCode: Profile?

    /// What the view on screen can put on paper. Nil: nothing.
    @ObservationIgnored var printable: (@MainActor () async -> PrintDocument?)?
    /// Whose it is. A view that leaves must not clear what its successor set.
    @ObservationIgnored var printableOwner: UUID?
    /// Set while a view is on screen that edits something other than the
    /// chosen record. ⌘Z, ⌘D and ⌘⌫ then mean what one sees there.
    var ownEditing: OwnEditing?
    var planner: PlannerOnScreen?
    /// The layouts, while they are on screen.
    var layouts: LayoutsModel?

    init(kernel: Kernel) {
        self.kernel = kernel
        workspace = WorkspaceModel(kernel: kernel)
        images = ImageStore(kernel: kernel)
        workspace.collectionOpened = { [weak self] id in
            guard let self else { return }
            Preferences.store.set(id, forKey: lastCollectionKey)
        }
    }

    /// Each profile has collections of its own, and their numbers repeat.
    private var lastCollectionKey: String { "lastCollection.\(profiles?.active ?? "")" }

    /// The collection is there but asks for its password.
    var isLocked: Bool { lock?.verschlossen == true && !workspace.isReady }
    var mustChooseProfile: Bool { profiles?.mustChoose ?? false }
    /// A question comes first: nothing around it may be used.
    var isBehindGate: Bool { mustChooseProfile || isLocked }
    /// There is a collection, and nothing asks for an answer first.
    var takesCommands: Bool { workspace.isReady && !isBehindGate }

    /// Which profile is open, for the window. Empty where there are none:
    /// whoever never made one should not notice that they exist.
    var profileCaption: String {
        if profilesFailed != nil { return t("Profil: unbekannt") }
        guard let state = profiles, !state.profiles.isEmpty else { return "" }
        guard let open = state.profiles.first(where: { $0.slug == state.active }) else { return t("Ohne Profil") }
        return t("Profil: {name}", ["name": open.name])
    }

    /// Once. The window may close and open again; what is typed and chosen
    /// lives here and stays.
    func start() async {
        guard !hasStarted else { return }
        hasStarted = true
        appearance.apply()
        let replacements = kernel.replacements()
        await loadCollection()
        // For as long as the application runs: load anew when the core swapped
        // the collection underneath.
        Task { [weak self] in
            for await _ in replacements { await self?.loadCollection() }
        }
        // Nothing to open, a lock, a question about the profile: usable as well.
        // The core counts the first report only.
        try? await kernel.reportReady()
        info = try? await kernel.appInfo()
        if workspace.isReady, !Preferences.store.bool(forKey: "introductionSeen") { sheet = .introduction }
        // A damaged list of profiles: the collection on screen may not be the
        // one the user expects, and only this sheet can say so.
        if profilesFailed != nil { sheet = .profiles }
        if let info { await updates.checkIfWanted(current: info.version) }
    }

    private func loadCollection() async {
        images.clear()
        await refreshLock()
        await refreshProfiles()
        guard !mustChooseProfile, lock?.verschlossen != true || lock == nil else {
            // Nothing to load, and an error about it would only repeat what
            // the screen says anyway.
            await workspace.start()
            workspace.error = nil
            return
        }
        await workspace.start(preferring: Preferences.store.object(forKey: lastCollectionKey) as? Int) { [self] in
            try? await kernel.reportReady()
        }
    }

    func refreshLock() async { lock = try? await kernel.lockState() }

    func refreshProfiles() async {
        do {
            profiles = try await kernel.profileState()
            profilesFailed = nil
        } catch {
            profilesFailed = .from(error)
        }
    }

    func showSettings(_ tab: SettingsTab) {
        settingsTab = tab
        settingsRequests += 1
    }

    func focusSearch() { searchFocusRequests += 1 }

    func stepTextSize(_ offset: Int) {
        textSize = textSize.stepped(by: offset)
        workspace.message = t("Schriftgröße: {stufe}", ["stufe": textSize.label])
    }

    func undo() {
        if FirstResponder.handlesUndo(in: self) {
            FirstResponder.send("undo:")
        } else if !FirstResponder.isInMainWindow {
            NSSound.beep()
        } else if let ownEditing {
            ownEditing.undo()
        } else {
            workspace.draft?.undo()
        }
    }

    func redo() {
        if FirstResponder.handlesUndo(in: self) {
            FirstResponder.send("redo:")
        } else if !FirstResponder.isInMainWindow {
            NSSound.beep()
        } else if let ownEditing {
            ownEditing.redo()
        } else {
            workspace.draft?.redo()
        }
    }

    func duplicate() {
        guard FirstResponder.isInMainWindow else { return NSSound.beep() }
        if let ownEditing { ownEditing.duplicate() } else { workspace.duplicate() }
    }

    func openRecord(_ id: Int) {
        workspace.whenSaved { [self] in
            workspace.requestSelect(id)
            workspace.view = .record
        }
    }

    func requestDelete() {
        // ⌘⌫ in a text field means „delete to the start of the line“.
        if FirstResponder.isTyping, FirstResponder.isDeleteShortcut(NSApp.currentEvent) {
            FirstResponder.send("deleteToBeginningOfLine:")
        } else if !FirstResponder.isInMainWindow {
            NSSound.beep()
        } else if let ownEditing {
            ownEditing.delete()
        } else if workspace.selectedId != nil {
            sheet = .delete
        }
    }

    func printCurrentView() async {
        guard let printable else {
            workspace.message = t("Diese Ansicht lässt sich nicht drucken.")
            return
        }
        guard await workspace.loadCompletely() else {
            workspace.error = workspace.loadingMoreFailed
            return
        }
        guard let document = await printable() else { return }
        Printing.run(document)
    }

    func exportDiagnostics() async {
        do {
            let path = try await kernel.exportDiagnostics()
            workspace.message = t("Diagnose gespeichert: {pfad}", ["pfad": Format.place(path)])
            Finder.reveal(path)
        } catch {
            workspace.error = .from(error)
        }
    }
}

/// What the usual editing commands do in a view of its own.
struct OwnEditing {
    /// A view that leaves must not clear what its successor set.
    let owner: ObjectIdentifier
    let undo: @MainActor () -> Void
    let redo: @MainActor () -> Void
    let duplicate: @MainActor () -> Void
    let delete: @MainActor () -> Void
}

/// The track plan on screen, for the menu bar.
struct PlannerOnScreen {
    let model: PlanModel
    let open: @MainActor (PlanSheet) -> Void
    let importPlan: @MainActor () -> Void
}

/// Looks at who has the keyboard.
@MainActor
enum FirstResponder {
    static var isTyping: Bool { NSApp.keyWindow?.firstResponder is NSText }

    /// ⌘⌫ itself, not a click on the bin or on the menu item: those mean the
    /// record, wherever the cursor happens to be.
    static func isDeleteShortcut(_ event: NSEvent?) -> Bool {
        guard let event, event.type == .keyDown else { return false }
        return event.keyCode == 51 && event.modifierFlags.contains(.command)
    }

    /// The settings and panels are windows, too. What is chosen in the main
    /// window is not meant there.
    static var isInMainWindow: Bool {
        guard let window = NSApp.keyWindow else { return true }
        return (window.sheetParent ?? window).identifier?.rawValue.hasPrefix(MainWindow.id) == true
    }

    /// ⌘Z takes back typed text, not a step of the record or the plan.
    static func handlesUndo(in app: AppModel) -> Bool {
        let window = NSApp.keyWindow
        return undoMeansText(
            isTyping: isTyping, inMainWindow: isInMainWindow, inSheet: app.sheet != nil || window?.sheetParent != nil,
            ownEditing: app.ownEditing != nil,
            inSearchField: (window?.firstResponder as? NSText)?.delegate is NSSearchField)
    }

    /// Only the form of a record keeps steps of its own for what is typed.
    static func undoMeansText(
        isTyping: Bool, inMainWindow: Bool, inSheet: Bool, ownEditing: Bool, inSearchField: Bool
    ) -> Bool {
        isTyping && (!inMainWindow || inSheet || ownEditing || inSearchField)
    }

    static func send(_ selector: String) {
        NSApp.sendAction(Selector((selector)), to: nil, from: nil)
    }
}

@MainActor
enum Finder {
    static func reveal(_ path: String) {
        NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)])
    }
}
