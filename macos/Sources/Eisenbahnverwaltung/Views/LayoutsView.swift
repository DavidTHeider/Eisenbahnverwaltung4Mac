import SwiftUI

/// One layout at a time: its drawing or its stock. The other layouts stand in
/// a menu, because the drawing needs the width.
struct LayoutsView: View {
    @Environment(AppModel.self) private var app

    var body: some View { Content(model: LayoutsModel(workspace: app.workspace)) }

    private enum Form: Identifiable {
        case new
        case edit(Layout)

        var id: Int {
            switch self {
            case .new: 0
            case .edit(let layout): layout.id
            }
        }
    }

    private struct Content: View {
        @Environment(AppModel.self) private var app
        @State var model: LayoutsModel
        @State private var form: Form?

        var body: some View {
            VStack(spacing: 0) {
                if let layout = model.selected {
                    LayoutBar(
                        model: model, layout: layout, create: { form = .new }, edit: { form = .edit(layout) })
                    Divider()
                }
                if let error = model.activity.error, form == nil {
                    ErrorCard(error: error, dismiss: { model.activity.error = nil }).padding(Space.large)
                }
                if let layout = model.selected {
                    if model.memory.showsStock {
                        LayoutStock(model: model, layout: layout)
                    } else {
                        PlanEditor(layout: layout).id(layout.id)
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                    }
                } else if model.isLoaded {
                    EmptyState(
                        title: t("Noch keine Anlage"),
                        description: t(
                            "Eine Anlage sammelt, was Sie verbaut haben, was bereitliegt und was noch fehlt. Dazu kommt ihr Gleisplan."
                        ),
                        symbol: ViewName.layouts.symbol, actionLabel: t("Anlage anlegen"), action: { form = .new }
                    )
                    .frame(maxHeight: .infinity)
                } else {
                    Spacer(minLength: 0)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            .task(id: LoadKey(app.workspace)) { await model.load() }
            .onAppear { app.layouts = model }
            .onDisappear { if app.layouts === model { app.layouts = nil } }
            .sheet(item: $form) { form in
                Group {
                    switch form {
                    case .new: LayoutSheet(model: model, layout: nil)
                    case .edit(let layout): LayoutSheet(model: model, layout: layout)
                    }
                }
                .inSheet(of: app)
            }
            .holdsMenuBar(while: form != nil)
            .confirmationDialog(
                t("Anlage „{name}“ entfernen?", ["name": model.removal?.layout.name ?? ""]),
                isPresented: Binding(get: { model.removal != nil }, set: { if !$0 { model.removal = nil } }),
                presenting: model.removal
            ) { removal in
                Button(t("Anlage entfernen"), role: .destructive) { Task { await model.remove(removal.layout) } }
                Button(t("Abbrechen"), role: .cancel) {}
            } message: { removal in
                Text(warning(removal))
            }
        }

        private func warning(_ removal: LayoutsModel.Removal) -> String {
            let lost =
                switch removal.assignments {
                case 0: t("Der Gleisplan dieser Anlage geht dabei verloren.")
                case 1: t("Der Gleisplan und die eine Zuordnung dieser Anlage gehen dabei verloren.")
                default:
                    t(
                        "Der Gleisplan und die {n} Zuordnungen dieser Anlage gehen dabei verloren — samt Mengen und Notizen.",
                        ["n": removal.assignments])
                }
            let kept = t(
                "Die Modelle bleiben erhalten und stehen weiterhin in Ihrer Sammlung. Für Anlagen gibt es keinen Papierkorb."
            )
            return lost + " " + kept
        }
    }
}

/// Which layout, and which side of it.
private struct LayoutBar: View {
    @Bindable var model: LayoutsModel
    let layout: Layout
    let create: () -> Void
    let edit: () -> Void

    var body: some View {
        @Bindable var memory = model.memory
        HStack(spacing: Space.medium) {
            Menu {
                Picker(t("Anlage"), selection: Binding(get: { layout.id }, set: { id in Task { await model.show(id) } })) {
                    ForEach(model.layouts) { Text(title(of: $0)).tag($0.id) }
                }
                .pickerStyle(.inline).labelsHidden()
                Divider()
                Button(t("Neue Anlage …"), action: create)
            } label: {
                Text(layout.name).text(.strong).lineLimit(1)
            }
            .fixedSize(horizontal: false, vertical: true)
            // As wide as the window it would pass for a text field.
            .frame(maxWidth: 380)
            .help(t("Eine andere Anlage zeigen oder eine neue anlegen"))
            .accessibilityLabel(t("Anlage")).accessibilityValue(layout.name)
            if let kind = layout.kind {
                Text(kind).text(.label).foregroundStyle(.secondary).lineLimit(1).truncationMode(.tail)
                    .layoutPriority(-1)
            }
            Spacer(minLength: 0)
            Picker(t("Zeigen"), selection: $memory.showsStock) {
                Text(t("Gleisplan")).tag(false)
                Text(t("Bestand")).tag(true)
            }
            .pickerStyle(.segmented).labelsHidden().fixedSize()
            RowMenu(name: layout.name) {
                Button(t("Anlage bearbeiten …"), action: edit)
                Button(t("Neue Anlage …"), action: create)
                Divider()
                Button(t("Anlage entfernen …"), role: .destructive) { Task { await model.askRemoval(of: layout) } }
            }
        }
        .padding(.horizontal, Space.large)
        .padding(.vertical, Space.medium)
    }

    /// The three numbers are the point of it, so they stand at every layout.
    private func title(of entry: LayoutOverview) -> String {
        let counts = [(LayoutRole.installed, entry.verbaut), (.planned, entry.vorgesehen), (.missing, entry.fehlt)]
            .filter { $0.1 > 0 }.map { $0.0.counted($0.1) }.joined(separator: " · ")
        return counts.isEmpty ? entry.layout.name : "\(entry.layout.name) (\(counts))"
    }
}

extension Layout {
    /// „H0 · C-Gleis“.
    var kind: String? { [gauge, trackSystem].compactMap { $0?.nonBlank }.joined(separator: " · ").nonBlank }
}
