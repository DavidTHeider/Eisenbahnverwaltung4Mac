import Foundation
import Observation

/// One field of the form while it is being edited.
///
/// An object of its own, so typing in one field redraws one field and not all
/// sixty.
@MainActor @Observable
final class FieldDraft: Identifiable {
    let spec: FieldSpec
    fileprivate(set) var problem: String?
    @ObservationIgnored fileprivate var saved: String
    @ObservationIgnored fileprivate weak var draft: RecordDraft?

    var text: String {
        didSet { if text != oldValue { draft?.changed(self, from: oldValue) } }
    }

    nonisolated var id: String { spec.name }

    fileprivate init(spec: FieldSpec, text: String) {
        self.spec = spec
        self.text = text
        saved = text
    }
}

/// The record as it stands in the form, with its way back.
@MainActor @Observable
final class RecordDraft {
    let itemId: Int
    let fields: [FieldDraft]
    private(set) var isDirty = false
    private(set) var canUndo = false
    private(set) var canRedo = false
    /// The field the cursor should go to next. The form clears it.
    var wantsFocus: String?

    /// One step back is one stretch of work in one field, not one keystroke.
    private struct Step {
        let field: FieldDraft
        let before: String
        var after: String
    }
    @ObservationIgnored private var history: [Step] = []
    @ObservationIgnored private var future: [Step] = []
    @ObservationIgnored private var mayExtendLastStep = false
    @ObservationIgnored private var isStepping = false

    init(item: Item) {
        itemId = item.id
        fields = Fields.all.map { FieldDraft(spec: $0, text: Self.text(of: $0, in: item)) }
        for field in fields { field.draft = self }
    }

    func field(_ name: String) -> FieldDraft? { fields.first { $0.spec.name == name } }

    static func text(of spec: FieldSpec, in item: Item) -> String {
        guard let value = item.fields[spec.name] else { return "" }
        if spec.isNumeric { return Format.input(value.number, money: spec.kind == .money) }
        if spec.kind == .date { return Format.date(value.string) }
        return value.string ?? ""
    }

    fileprivate func changed(_ field: FieldDraft, from old: String) {
        field.problem = nil
        if wantsFocus != nil { wantsFocus = nil }
        if !isStepping {
            if mayExtendLastStep, let last = history.last, last.field === field {
                history[history.count - 1].after = field.text
            } else {
                history.append(Step(field: field, before: old, after: field.text))
            }
            future.removeAll()
            mayExtendLastStep = true
        }
        refresh()
    }

    /// Leaving a field ends the step: the next change is a step of its own.
    func endStep() { mayExtendLastStep = false }

    func undo() {
        guard let step = history.popLast() else { return }
        future.append(step)
        put(step.before, into: step.field)
    }

    func redo() {
        guard let step = future.popLast() else { return }
        history.append(step)
        put(step.after, into: step.field)
    }

    private func put(_ text: String, into field: FieldDraft) {
        isStepping = true
        field.text = text
        isStepping = false
        mayExtendLastStep = false
        refresh()
    }

    private func refresh() {
        isDirty = fields.contains { $0.text != $0.saved }
        canUndo = !history.isEmpty
        canRedo = !future.isEmpty
    }

    /// The values for the core, or nil when something is not readable. The
    /// fields in question then carry their `problem`.
    func collect() -> [String: JSONValue]? {
        var values: [String: JSONValue] = [:]
        var allGood = true
        for field in fields {
            field.problem = nil
            let text = field.text.trimmed
            guard field.spec.isNumeric else {
                if field.spec.kind == .date, field.text != field.saved, Dates.isImpossible(text) {
                    allGood = false
                    field.problem = t("Den Tag „{eingabe}“ gibt es nicht.", ["eingabe": text])
                }
                let stored = field.spec.kind == .date ? Dates.isoFromInput(text) ?? text : text
                values[field.spec.name] = stored.isEmpty ? .null : .string(stored)
                continue
            }
            switch Numbers.parse(text) {
            case .empty:
                values[field.spec.name] = .null
            case .value(let number) where field.spec.kind != .year || number == number.rounded():
                values[field.spec.name] = .number(number)
            default:
                allGood = false
                field.problem =
                    field.spec.kind == .year
                    ? t("„{eingabe}“ ist keine Jahreszahl. Bitte geben Sie zum Beispiel 1937 ein.", ["eingabe": text])
                    : t(
                        "„{eingabe}“ ist keine gültige Zahl. Bitte geben Sie zum Beispiel 249,90 ein.",
                        ["eingabe": text])
            }
        }
        wantsFocus = fields.first { $0.problem != nil }?.id
        // The core insists on a text here and explains what is wrong with ""
        // better than a decoding error would.
        if values["name"] == .null { values["name"] = "" }
        return allGood ? values : nil
    }

    /// Titles of the tabs with an unreadable field.
    var problemGroups: [String] {
        let bad = Set(fields.filter { $0.problem != nil }.map(\.spec.name))
        return Fields.groups.filter { $0.fields.contains { bad.contains($0.name) } }.map(\.title)
    }

    /// What is in the core now counts as saved. Undo keeps working across it.
    func markSaved(as item: Item) {
        isStepping = true
        for field in fields {
            let stored = Self.text(of: field.spec, in: item)
            // Whoever typed on while saving keeps what they typed.
            if field.text == field.saved || field.text.trimmed == stored || normalised(field) == stored {
                field.text = stored
            }
            field.saved = stored
        }
        isStepping = false
        mayExtendLastStep = false
        refresh()
    }

    /// The same value in the notation it comes back in: „1.249,9“ and
    /// „1249,9“, „1.3.2024“ and „01.03.2024“.
    private func normalised(_ field: FieldDraft) -> String {
        if field.spec.isNumeric, case .value(let number) = Numbers.parse(field.text) {
            return Format.input(number, money: field.spec.kind == .money)
        }
        if field.spec.kind == .date { return Format.date(Dates.isoFromInput(field.text)) }
        return field.text.trimmed
    }

    /// Prices and dates are written differently in the two languages.
    func languageChanged(item: Item) {
        guard !isDirty else { return }
        markSaved(as: item)
        for field in fields { field.saved = Self.text(of: field.spec, in: item) }
        isStepping = true
        for field in fields { field.text = field.saved }
        isStepping = false
        history.removeAll()
        future.removeAll()
        refresh()
    }
}
