import SwiftUI

/// Several people on one computer, each with a collection of their own. With
/// `mustChoose` it stands in front of the window at the start.
struct ProfilesSheet: View {
    let mustChoose: Bool
    @Environment(AppModel.self) private var app

    var body: some View { ProfilesContent(app: app, mustChoose: mustChoose) }
}

private struct ProfilesContent: View {
    @State private var model: ProfilesModel
    @State private var isRenaming = false

    init(app: AppModel, mustChoose: Bool) {
        _model = State(initialValue: ProfilesModel(app: app, mustChoose: mustChoose))
    }

    var body: some View {
        frame
            .disabled(model.activity.isBusy)
            .task { await model.appear() }
            .sheet(item: $model.question) { question in
                ProfileQuestionSheet(model: model, question: question)
                    .environment(\.textScale, model.app.textSize.factor)
                    .environment(\.locale, Language.shared.locale)
            }
            .confirmationDialog(
                t("Profil aus der Liste nehmen"),
                isPresented: Binding(get: { model.removal != nil }, set: { if !$0 { model.removal = nil } }),
                presenting: model.removal
            ) { removal in
                Button(t("Aus der Liste nehmen"), role: .destructive) {
                    Task { await model.remove(removal.profile) }
                }
                Button(t("Abbrechen"), role: .cancel) {}
            } message: { removal in
                Text(
                    t("„{name}“ verschwindet aus der Liste. Die Daten bleiben liegen.", ["name": removal.profile.name])
                        + (removal.folder.map { "\n\n" + t("Sie finden sie hier:") + "\n" + $0 } ?? ""))
            }
    }

    @ViewBuilder
    private var frame: some View {
        if model.mustChoose {
            GateFrame(symbol: "person.2.fill", title: t("Welche Sammlung?"), subtitle: question) {
                content
            } footer: {
                BusyMark(isBusy: model.activity.isBusy)
            }
        } else {
            SheetFrame(
                title: t("Profile"),
                subtitle: t("Mehrere Menschen an einem Rechner, jeder mit einer eigenen Sammlung."), width: 560
            ) {
                content
                Text(
                    model.profiles.isEmpty
                        ? t(
                            "Profile sind freiwillig. Solange Sie keines anlegen, bleibt Ihre Sammlung, wo sie ist — und der Start bleibt, wie er ist."
                        )
                        : t(
                            "Sprache, Schriftgröße, die Einführung beim ersten Start und die Suche nach einer neuen Fassung gelten für alle Profile zusammen: Sie gehören zum Rechner, nicht zur Sammlung. Ein Profil trennt Daten."
                        )
                )
                .text(.label).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            } footer: {
                BusyMark(isBusy: model.activity.isBusy)
                // While a name is being changed, Escape belongs to that field.
                Button(t("Schließen")) { model.app.sheet = nil }
                    .keyboardShortcut(isRenaming ? nil : .cancelAction)
            }
        }
    }

    private var question: String {
        if model.finding != nil {
            return t("Beim Start stimmte etwas mit Ihrem Profil nicht. Bitte wählen Sie, womit Sie weiterarbeiten möchten.")
        }
        if model.profiles.count == 1, let only = model.profiles.first {
            return t("„{name}“ ist mit einem zweiten Faktor geschützt.", ["name": only.name])
        }
        return t("An diesem Rechner gibt es mehrere Profile. Bitte wählen Sie eines aus.")
    }

    @ViewBuilder
    private var content: some View {
        if let finding = model.finding { ErrorCard(error: finding) }
        if let error = model.activity.error ?? model.app.profilesFailed { ErrorCard(error: error) }
        if !model.profiles.isEmpty {
            VStack(spacing: Space.medium) {
                WithoutProfileRow(model: model)
                ForEach(model.profiles) { ProfileRow(model: model, profile: $0, isRenaming: $isRenaming) }
            }
        }
        HStack(alignment: .bottom, spacing: Space.medium) {
            FormField(label: t("Neues Profil"), text: $model.newName, prompt: t("Name, zum Beispiel „Vater“"))
                .onSubmit { Task { await model.create() } }
            Button(t("Anlegen")) { Task { await model.create() } }.disabled(model.newName.trimmed.isEmpty)
        }
    }
}

/// The collection everybody starts with. Among the others, so that nobody takes
/// it for the one of the first profile — or for lost.
private struct WithoutProfileRow: View {
    let model: ProfilesModel

    var body: some View {
        let isOpen = !model.mustChoose && model.active == nil
        Card {
            HStack(spacing: Space.medium) {
                Image(systemName: isOpen ? "house.circle.fill" : "house.circle")
                    .imageScale(.large).foregroundStyle(.tint).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 1) {
                    Text(t("Ohne Profil")).text(.strong)
                    Text(t("Die Sammlung, mit der Sie begonnen haben.")).text(.label).foregroundStyle(.secondary)
                }
                if isOpen { Badge(text: t("geöffnet"), tone: .accent) }
                Spacer()
                if !isOpen {
                    Button(t("Öffnen")) { model.leave() }
                        .accessibilityLabel(t("„{name}“ öffnen", ["name": t("Ohne Profil")]))
                }
            }
        }
        .contentShape(.rect)
        .onTapGesture(count: 2) { if !isOpen { model.leave() } }
    }
}

private struct ProfileRow: View {
    let model: ProfilesModel
    let profile: Profile
    @Binding var isRenaming: Bool
    @State private var name: String?
    @FocusState private var isFocused: Bool

    var body: some View {
        Card {
            if name != nil { rename } else { row }
        }
        .contentShape(.rect)
        .onTapGesture(count: 2) { if !model.isOpen(profile) { model.open(profile) } }
        .contextMenu { actions }
    }

    private var row: some View {
        HStack(spacing: Space.medium) {
            Image(systemName: model.isOpen(profile) ? "person.crop.circle.fill" : "person.crop.circle")
                .imageScale(.large).foregroundStyle(.tint).accessibilityHidden(true)
            Text(profile.name).text(.strong).lineLimit(2)
            if model.isOpen(profile) { Badge(text: t("geöffnet"), tone: .accent) }
            if model.wantsCode(profile) { Badge(text: t("mit Code")) }
            Spacer()
            if !model.isOpen(profile) {
                Button(t("Öffnen")) { model.open(profile) }
                    .keyboardShortcut(model.mustChoose && model.suggested == profile ? .defaultAction : nil)
                    .accessibilityLabel(t("„{name}“ öffnen", ["name": profile.name]))
            }
            Menu {
                actions
            } label: {
                Image(systemName: "ellipsis.circle")
            }
            .menuStyle(.borderlessButton).menuIndicator(.hidden).fixedSize()
            .help(t("Weitere Aktionen"))
            .accessibilityLabel(t("Weitere Aktionen für „{name}“", ["name": profile.name]))
        }
    }

    private var rename: some View {
        HStack(alignment: .bottom, spacing: Space.medium) {
            FormField(
                label: t("Name des Profils"), text: Binding(get: { name ?? "" }, set: { name = $0 })
            )
            .focused($isFocused)
            .onSubmit { Task { await finishRenaming() } }
            Button(t("Abbrechen")) { stopRenaming() }.keyboardShortcut(.cancelAction)
            Button(t("Umbenennen")) { Task { await finishRenaming() } }
                .disabled((name ?? "").trimmed.isEmpty)
        }
        .onAppear { isFocused = true }
    }

    @ViewBuilder
    private var actions: some View {
        if !model.isOpen(profile) { Button(t("Öffnen")) { model.open(profile) } }
        Button(t("Umbenennen")) {
            name = profile.name
            isRenaming = true
        }
        if model.wantsCode(profile) {
            Button(t("Zweiten Faktor ausschalten …")) { model.question = .turnOff(profile) }
        } else {
            Button(t("Zweiten Faktor einschalten …")) { Task { await model.prepareSecondFactor(profile) } }
        }
        Button(t("Ordner zeigen")) { Task { await model.showFolder(profile) } }
        Divider()
        Button(t("Aus der Liste nehmen …"), role: .destructive) { Task { await model.askToRemove(profile) } }
    }

    private func finishRenaming() async {
        guard let name, !name.trimmed.isEmpty else { return }
        if await model.rename(profile, to: name) { stopRenaming() }
    }

    private func stopRenaming() {
        name = nil
        isRenaming = false
    }
}
