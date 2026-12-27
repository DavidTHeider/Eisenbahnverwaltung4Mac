import SwiftUI

/// What can be done with an entry. Said once, offered everywhere: as a button
/// in the row, with a right click, by key and to VoiceOver.
struct EntryAction: Identifiable {
    enum Role {
        /// Also a double click and Return.
        case primary
        /// Also ⌫.
        case removal
    }

    let title: String
    let symbol: String
    let role: Role
    let run: @MainActor () -> Void

    var id: String { title }
}

/// A short list inside a page that scrolls as a whole, where `List` would
/// want a height of its own.
struct EntryList<Entry: Identifiable, Row: View>: View {
    let label: String
    let entries: [Entry]
    /// Words beside the symbols, where there is room for them.
    var showsTitles = false
    let actions: @MainActor (Entry) -> [EntryAction]
    @ViewBuilder let row: (Entry) -> Row

    @State private var selection: Entry.ID?
    @FocusState private var isFocused: Bool

    var body: some View {
        VStack(spacing: 0) {
            ForEach(entries) { entry in
                if entry.id != entries.first?.id { Divider().padding(.horizontal, Space.medium) }
                EntryRow(
                    actions: actions(entry), showsTitles: showsTitles, isSelected: selection == entry.id,
                    isFocused: isFocused
                ) {
                    selection = entry.id
                    isFocused = true
                } content: {
                    row(entry)
                }
            }
        }
        .focusable(interactions: .edit)
        .focused($isFocused)
        .focusEffectDisabled()
        .onKeyPress(.upArrow) { step(-1) }
        .onKeyPress(.downArrow) { step(1) }
        .onKeyPress(.home) { step(-entries.count) }
        .onKeyPress(.end) { step(entries.count) }
        .onKeyPress(.return) { run(.primary) }
        .onKeyPress(.delete) { run(.removal) }
        .onChange(of: isFocused) { if isFocused, selected == nil { selection = entries.first?.id } }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(label)
    }

    private var selected: Entry? { entries.first { $0.id == selection } }

    private func step(_ offset: Int) -> KeyPress.Result {
        guard !entries.isEmpty else { return .ignored }
        let index = entries.firstIndex { $0.id == selection } ?? (offset > 0 ? -1 : entries.count)
        selection = entries[min(max(index + offset, 0), entries.count - 1)].id
        return .handled
    }

    private func run(_ role: EntryAction.Role) -> KeyPress.Result {
        guard let selected, let action = actions(selected).first(where: { $0.role == role }) else { return .ignored }
        action.run()
        return .handled
    }
}

private struct EntryRow<Content: View>: View {
    let actions: [EntryAction]
    let showsTitles: Bool
    let isSelected: Bool
    let isFocused: Bool
    let select: () -> Void
    @ViewBuilder let content: Content

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.medium) {
            content
                .frame(maxWidth: .infinity, alignment: .leading)
                .accessibilityElement(children: .combine)
                .accessibilityAddTraits(isSelected ? .isSelected : [])
                .accessibilityActions {
                    ForEach(actions) { action in Button(action.title, action: action.run) }
                }
            if showsTitles {
                ViewThatFits(in: .horizontal) {
                    buttons.labelStyle(.titleOnly).buttonStyle(.bordered).fixedSize()
                    buttons.labelStyle(.iconOnly).buttonStyle(.borderless)
                }
            } else {
                buttons.labelStyle(.iconOnly).buttonStyle(.borderless)
            }
        }
        .padding(.horizontal, Space.medium)
        .padding(.vertical, Space.medium)
        .background(background, in: .rect(cornerRadius: 6))
        .contentShape(.rect)
        .onTapGesture(count: 2) { actions.first { $0.role == .primary }?.run() }
        .simultaneousGesture(TapGesture().onEnded(select))
        .contextMenu {
            ForEach(actions) { action in
                if action.role == .removal { Divider() }
                Button(action.title, systemImage: action.symbol, action: action.run)
            }
        }
    }

    private var background: Color {
        guard isSelected else { return .clear }
        return isFocused ? .accentColor.opacity(0.22) : .primary.opacity(0.07)
    }

    private var buttons: some View {
        HStack(spacing: Space.medium) {
            ForEach(actions) { action in
                Button(action.title, systemImage: action.symbol, action: action.run)
                    .help(action.title)
            }
        }
    }
}

extension View {
    /// Goes with every sheet a view opens by itself, so the menu bar rests
    /// while something is being written there.
    func holdsMenuBar(while isOpen: Bool) -> some View { modifier(MenuBarHold(isOpen: isOpen)) }
}

private struct MenuBarHold: ViewModifier {
    @Environment(AppModel.self) private var app
    let isOpen: Bool

    func body(content: Content) -> some View {
        content
            .onChange(of: isOpen) { app.hasOpenForm = isOpen }
            .onDisappear { app.hasOpenForm = false }
    }
}
