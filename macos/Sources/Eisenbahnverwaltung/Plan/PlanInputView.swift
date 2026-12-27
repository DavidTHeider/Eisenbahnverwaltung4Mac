import AppKit
import SwiftUI

/// Mouse, trackpad and keyboard for the drawing. SwiftUI has no gestures for
/// scrolling with two fingers, for modifier keys during a drag and for a menu
/// that depends on where it was opened; AppKit has them all.
struct PlanInput: NSViewRepresentable {
    let model: PlanModel
    /// What is dragged out of the palette, by its id.
    let carried: @MainActor (String) -> NewPiece?
    let menu: @MainActor () -> [PlanMenuItem]
    @Binding var isFocused: Bool

    func makeNSView(context: Context) -> PlanInputView {
        let view = PlanInputView(model: model)
        view.registerForDraggedTypes([.string])
        view.setAccessibilityElement(false)
        return view
    }

    func updateNSView(_ view: PlanInputView, context: Context) {
        view.model = model
        view.carried = carried
        view.contents = menu
        view.focusChanged = { focused in Task { isFocused = focused } }
    }
}

/// An entry of the context menu. Nil as action: a line between two groups.
struct PlanMenuItem {
    var title = ""
    var key = ""
    var isEnabled = true
    var action: (@MainActor () -> Void)?

    static let separator = PlanMenuItem()
}

final class PlanInputView: NSView {
    var model: PlanModel
    var carried: (@MainActor (String) -> NewPiece?)?
    var contents: (@MainActor () -> [PlanMenuItem])?
    var focusChanged: ((Bool) -> Void)?
    private var hoverArea: NSTrackingArea?
    private var actions: [@MainActor () -> Void] = []

    init(model: PlanModel) {
        self.model = model
        super.init(frame: .zero)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { false }

    override func becomeFirstResponder() -> Bool {
        focusChanged?(true)
        return true
    }

    override func resignFirstResponder() -> Bool {
        focusChanged?(false)
        return true
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let hoverArea { removeTrackingArea(hoverArea) }
        let area = NSTrackingArea(
            rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self)
        addTrackingArea(area)
        hoverArea = area
    }

    private func spot(_ event: NSEvent) -> CGPoint { convert(event.locationInWindow, from: nil) }

    // MARK: Mouse

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        if event.modifierFlags.contains(.control) {
            super.mouseDown(with: event)
            return
        }
        model.press(spot(event), extending: event.modifierFlags.contains(.shift), clicks: event.clickCount)
    }

    override func mouseDragged(with event: NSEvent) {
        autoscroll(event)
        model.move(spot(event), freely: event.modifierFlags.contains(.command))
    }

    /// Near the edge the plan comes to meet the hand.
    private func autoscroll(_ event: NSEvent) {
        let place = spot(event)
        let edge = 16.0
        let x = place.x < edge ? 8.0 : place.x > bounds.width - edge ? -8 : 0
        let y = place.y < edge ? 8.0 : place.y > bounds.height - edge ? -8 : 0
        if x != 0 || y != 0 { model.scroll(x, y) }
    }

    override func mouseUp(with event: NSEvent) { model.release() }

    override func mouseMoved(with event: NSEvent) { model.hover(spot(event)) }
    override func mouseExited(with event: NSEvent) { model.hover(nil) }

    // The wheel button, for those who are used to it.
    override func otherMouseDragged(with event: NSEvent) { model.scroll(event.deltaX, event.deltaY) }

    override func scrollWheel(with event: NSEvent) {
        if event.modifierFlags.contains(.command) || !event.hasPreciseScrollingDeltas {
            let step = event.hasPreciseScrollingDeltas ? 0.004 : 0.1
            model.viewport.zoom(by: exp(event.scrollingDeltaY * step), around: spot(event))
        } else {
            model.scroll(event.scrollingDeltaX, event.scrollingDeltaY)
        }
    }

    override func magnify(with event: NSEvent) {
        model.viewport.zoom(by: 1 + event.magnification, around: spot(event))
    }

    override func smartMagnify(with event: NSEvent) { model.fit() }

    // MARK: Keyboard

    override func selectAll(_ sender: Any?) { model.selectAll() }

    override func keyDown(with event: NSEvent) {
        let isShifted = event.modifierFlags.contains(.shift)
        guard event.modifierFlags.isDisjoint(with: [.command, .control, .option]) else {
            super.keyDown(with: event)
            return
        }
        if let key = event.specialKey {
            switch key {
            case .delete, .backspace, .deleteForward: model.deleteSelection()
            case .leftArrow: arrow(-1, 0, isShifted)
            case .rightArrow: arrow(1, 0, isShifted)
            case .upArrow: arrow(0, 1, isShifted)
            case .downArrow: arrow(0, -1, isShifted)
            default: super.keyDown(with: event)
            }
            return
        }
        switch event.charactersIgnoringModifiers?.lowercased() {
        case "r": model.rotateSelection(clockwise: isShifted)
        case "s": model.mirrorSelection()
        case "e": model.chooseNextEnd()
        case "+", "=": model.zoom(by: 1.25)
        case "-": model.zoom(by: 0.8)
        case "0": model.fit()
        case "\u{1B}": if !model.cancelDrag() { model.selection = PlanSelection() }
        default: super.keyDown(with: event)
        }
    }

    /// With objects chosen the arrows move them, otherwise they go from piece
    /// to piece.
    private func arrow(_ x: Double, _ y: Double, _ isShifted: Bool) {
        if model.selection.objects.isEmpty {
            model.selectNeighbour(x + y > 0 ? 1 : -1)
        } else {
            model.nudgeSelection(x * (isShifted ? 1 : 10), y * (isShifted ? 1 : 10))
        }
    }

    // MARK: Context menu

    override func menu(for event: NSEvent) -> NSMenu? {
        window?.makeFirstResponder(self)
        let place = spot(event)
        if let id = model.piece(at: place) {
            if !model.selection.pieces.contains(id) { model.selection = PlanSelection(pieces: [id]) }
        } else if let id = model.object(at: place) {
            if !model.selection.objects.contains(id) { model.selection = PlanSelection(objects: [id]) }
        } else {
            model.selection = PlanSelection()
        }
        let menu = NSMenu()
        menu.autoenablesItems = false
        actions = []
        for entry in contents?() ?? [] {
            guard let action = entry.action else {
                menu.addItem(.separator())
                continue
            }
            let item = NSMenuItem(title: entry.title, action: #selector(choose), keyEquivalent: entry.key)
            item.keyEquivalentModifierMask = []
            item.target = self
            item.tag = actions.count
            item.isEnabled = entry.isEnabled
            actions.append(action)
            menu.addItem(item)
        }
        return menu
    }

    @objc private func choose(_ item: NSMenuItem) {
        if actions.indices.contains(item.tag) { actions[item.tag]() }
    }

    // MARK: Dropping

    private func carry(_ sender: any NSDraggingInfo) -> NSDragOperation {
        guard let id = sender.draggingPasteboard.string(forType: .string), let piece = carried?(id) else { return [] }
        let isFree = NSEvent.modifierFlags.contains(.command)
        model.carry(piece, to: convert(sender.draggingLocation, from: nil), freely: isFree)
        return .copy
    }

    override func draggingEntered(_ sender: any NSDraggingInfo) -> NSDragOperation { carry(sender) }
    override func draggingUpdated(_ sender: any NSDraggingInfo) -> NSDragOperation { carry(sender) }
    override func draggingExited(_ sender: (any NSDraggingInfo)?) { model.drag = nil }

    override func performDragOperation(_ sender: any NSDraggingInfo) -> Bool {
        guard carry(sender) == .copy else { return false }
        model.drop()
        window?.makeFirstResponder(self)
        return true
    }
}
