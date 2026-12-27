import SwiftUI

/// The tools above the drawing.
struct PlanToolbar: View {
    let model: PlanModel
    @Binding var sheet: PlanSheet?
    @Binding var showsPalette: Bool
    @Binding var showsInspector: Bool
    @Binding var showsNumbers: Bool
    let importPlan: () -> Void

    var body: some View {
        HStack(spacing: Space.medium) {
            toggle(t("Gleise ein- oder ausblenden"), "sidebar.leading", $showsPalette)
            Divider().frame(height: 18)
            button(undoTitle, "arrow.uturn.backward") { model.undo() }.disabled(model.plan?.history.back ?? 0 == 0)
            button(redoTitle, "arrow.uturn.forward") { model.redo() }.disabled(model.plan?.history.forward ?? 0 == 0)
            Divider().frame(height: 18)
            button(t("Kleiner") + " (−)", "minus.magnifyingglass") { model.zoom(by: 0.8) }
            button(t("Größer") + " (+)", "plus.magnifyingglass") { model.zoom(by: 1.25) }
            button(t("Ganzen Plan zeigen") + " (0)", "arrow.up.left.and.down.right.magnifyingglass") { model.fit() }
            Divider().frame(height: 18)
            menus
            Spacer(minLength: 0)
            button(t("Plan drucken …"), "printer") { sheet = .print }.disabled(model.plan?.isEmpty != false)
            toggle(t("Angaben ein- oder ausblenden"), "sidebar.trailing", $showsInspector)
        }
        .buttonStyle(ToolStyle())
        .padding(.horizontal, Space.medium).padding(.vertical, 5)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(t("Werkzeuge"))
    }

    @ViewBuilder
    private var menus: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: Space.medium) { menuItems.labelStyle(.titleAndIcon) }
            HStack(spacing: Space.medium) { menuItems.labelStyle(.iconOnly) }
        }
        .menuStyle(.borderlessButton)
        .text(.body)
    }

    @ViewBuilder
    private var menuItems: some View {
        Menu { PlanFigureItems(model: model) } label: { Label(t("Figur"), systemImage: "capsule") }
            .fixedSize().help(t("Eine fertige Figur hinzufügen"))
        Menu { PlanObjectItems(model: model) } label: { Label(t("Objekt"), systemImage: "building.2") }
            .fixedSize().help(t("Grundplatte, Gebäude, Bahnsteig oder Text hinzufügen"))
        Button { sheet = .gap } label: { Label(t("Lücke schließen"), systemImage: "link") }
            .disabled((model.plan?.openEnds.count ?? 0) < 2)
            .help(t("Sucht Gleise, die zwei offene Enden verbinden"))
            .fixedSize()
        Menu {
            Toggle(t("Artikelnummern anzeigen"), isOn: $showsNumbers)
            Divider()
            PlanFileItems(model: model, importPlan: importPlan, open: { sheet = $0 })
        } label: {
            Label(t("Mehr"), systemImage: "ellipsis.circle")
        }
        .fixedSize().help(t("Sichern, einlesen, leeren"))
    }

    /// The system’s own borderless style shows a usable button in the grey of
    /// one that is not.
    private struct ToolStyle: ButtonStyle {
        @Environment(\.isEnabled) private var isEnabled

        func makeBody(configuration: Configuration) -> some View {
            configuration.label
                .padding(.horizontal, 3).padding(.vertical, 1)
                .contentShape(.rect)
                .background(.primary.opacity(configuration.isPressed ? 0.15 : 0), in: .rect(cornerRadius: 5))
                .opacity(isEnabled ? 1 : 0.35)
        }
    }

    private var undoTitle: String {
        let step = PlanStep.label(model.plan?.history.nextBack)
        return [t("Rückgängig"), step].filter { !$0.isEmpty }.joined(separator: ": ") + " (⌘Z)"
    }

    private var redoTitle: String {
        let step = PlanStep.label(model.plan?.history.nextForward)
        return [t("Wiederholen"), step].filter { !$0.isEmpty }.joined(separator: ": ") + " (⇧⌘Z)"
    }

    private func button(_ title: String, _ symbol: String, action: @escaping () -> Void) -> some View {
        Button(action: action) { Image(systemName: symbol).imageScale(.large).frame(minWidth: 22, minHeight: 20) }
            .help(title).accessibilityLabel(title)
    }

    private func toggle(_ title: String, _ symbol: String, _ isOn: Binding<Bool>) -> some View {
        button(title, symbol) { isOn.wrappedValue.toggle() }
            .foregroundStyle(isOn.wrappedValue ? Color.accentColor : .secondary)
            .accessibilityAddTraits(isOn.wrappedValue ? .isSelected : [])
    }
}

// The same items stand above the drawing and in the menu bar.

struct PlanFigureItems: View {
    let model: PlanModel

    var body: some View {
        ForEach(PlanTemplate.allCases) { template in
            if template == .circle {
                Button(template.label) { model.addTemplate(template, straights: 1) }
            } else {
                Menu(template.label) {
                    ForEach([1, 2, 3, 4, 6], id: \.self) { count in
                        Button(t("mit {n} Geraden je Seite", ["n": count])) {
                            model.addTemplate(template, straights: count)
                        }
                    }
                }
            }
        }
    }
}

struct PlanObjectItems: View {
    let model: PlanModel

    var body: some View {
        ForEach(PlanObject.Kind.allCases) { kind in
            Button(kind.label, systemImage: kind.symbol) { model.add(kind) }
        }
    }
}

struct PlanFileItems: View {
    let model: PlanModel
    let importPlan: () -> Void
    let open: (PlanSheet) -> Void

    var body: some View {
        Button(t("Plan einlesen …"), action: importPlan)
        Button(t("Plan als Datei sichern …")) { export(FilePanels.trackPlans, model.kernel.planExport) }
        Button(t("Als Zeichnung (SVG) sichern …")) { export(FilePanels.drawings, model.kernel.planExportDrawing) }
        Button(t("Teileliste (CSV) sichern …")) { export(FilePanels.csv, model.kernel.planExportParts) }
        Divider()
        Button(t("In den Bestand übernehmen …")) { open(.adopt) }
            .disabled(model.parts.isEmpty)
        Divider()
        // No question: „Rückgängig“ brings it back.
        Button(t("Plan leeren")) {
            model.clear()
            model.say(t("Der Plan ist leer. ⌘Z holt ihn zurück."))
        }
        .disabled(model.plan?.isEmpty != false)
    }

    private func export(_ kinds: [String], _ write: @escaping @MainActor (Int, String) async throws -> Void) {
        Task {
            let name = model.layout.name.replacingOccurrences(of: "/", with: "-")
            guard
                let path = await FilePanels.save(
                    t("Wohin soll die Datei?"), suggested: "\(name).\(kinds.first ?? "")", kinds)
            else { return }
            do {
                try await write(model.layout.id, path)
                model.say(t("Gesichert: {pfad}", ["pfad": Format.place(path)]))
            } catch {
                model.error = .from(error)
            }
        }
    }
}
