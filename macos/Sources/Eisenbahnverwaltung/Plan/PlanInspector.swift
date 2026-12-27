import SwiftUI

/// What is known about the plan and what is marked in it.
struct PlanInspector: View {
    let model: PlanModel
    @Binding var tab: Tab

    @Environment(\.textScale) private var scale

    enum Tab: String, CaseIterable, Identifiable {
        case selection, check, parts
        var id: String { rawValue }
    }

    var body: some View {
        VStack(spacing: 0) {
            Picker(t("Angaben"), selection: $tab) {
                Text(t("Auswahl")).tag(Tab.selection)
                Text(problems > 0 ? "\(t("Prüfung")) (\(problems))" : t("Prüfung")).tag(Tab.check)
                Text(t("Teile")).tag(Tab.parts)
            }
            .pickerStyle(.segmented).labelsHidden()
            .padding(Space.medium)
            Divider()
            ScrollView {
                Group {
                    switch tab {
                    case .selection: PlanSelectionPanel(model: model)
                    case .check: PlanCheckPanel(model: model)
                    case .parts: PlanPartsPanel(model: model)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .topLeading)
                .padding(Space.large)
            }
        }
        .frame(width: 268 * min(scale, 1.4))
        .background(.background.secondary)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(t("Angaben zum Plan"))
    }

    private var problems: Int { model.findings.count(where: \.isProblem) }
    private var missing: Int { model.parts.reduce(0) { $0 + $1.missing } }
}

// MARK: - Selection

private struct PlanSelectionPanel: View {
    let model: PlanModel

    var body: some View {
        let pieces = model.shown.filter { model.selection.pieces.contains($0.id) }.map(\.piece)
        VStack(alignment: .leading, spacing: Space.large) {
            if let piece = pieces.first, pieces.count == 1, model.selection.objects.isEmpty {
                PiecePanel(piece: piece, model: model).id(piece.id)
            } else if let object = model.resizable {
                ObjectPanel(object: object, model: model).id(object)
            } else if model.selection.isEmpty {
                overview
            } else {
                Text(Format.plural(model.selection.count, t("Stück markiert"), t("Stücke markiert"))).text(.headline)
                if !pieces.isEmpty { HeightPanel(model: model) }
                PlanActions(model: model)
            }
        }
    }

    @ViewBuilder
    private var overview: some View {
        if let plan = model.plan {
            VStack(alignment: .leading, spacing: Space.medium) {
                Text(t("Dieser Plan")).text(.headline)
                Fact(label: t("Gleise"), value: Format.decimal(plan.pieces.count))
                Fact(label: t("Gleislänge"), value: "\(Format.decimal((plan.length / 10).rounded() / 100)) m")
                if plan.isClosed {
                    Label {
                        Text(t("Alle Gleise schließen aneinander an."))
                    } icon: {
                        Image(systemName: "checkmark.circle.fill").foregroundStyle(.green)
                    }
                } else if !plan.openEnds.isEmpty {
                    Fact(label: t("Offene Enden"), value: Format.decimal(plan.openEnds.count))
                }
            }
            Divider()
            VStack(alignment: .leading, spacing: 6) {
                Text(t("Handgriffe")).text(.strong)
                // As wide as the longest word, whatever the text size and language.
                Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: Space.medium, verticalSpacing: Space.small) {
                    ForEach(Self.tips, id: \.keys) { tip in
                        GridRow {
                            Text(t(tip.keys)).text(.label).bold().fixedSize()
                            Text(t(tip.text)).text(.label).foregroundStyle(.secondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
            }
        }
    }

    private static let tips: [(keys: String, text: String)] = [
        (/* t */ "Klick", /* t */ "markiert ein Gleis oder ein offenes Ende"),
        (/* t */ "Doppelklick", /* t */ "markiert alles, was zusammenhängt"),
        (/* t */ "Ziehen", /* t */ "verschiebt Verbundenes gemeinsam; ein zuvor markiertes Gleis löst sich heraus"),
        (/* t */ "R", /* t */ "dreht oder wendet"),
        (/* t */ "S", /* t */ "spiegelt"),
        (/* t */ "E", /* t */ "springt zum nächsten offenen Ende"),
        (/* t */ "Zwei Finger", /* t */ "verschieben den Ausschnitt; Spreizen vergrößert"),
    ]
}

/// The buttons for whatever is marked.
struct PlanActions: View {
    let model: PlanModel

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Button(t("Drehen"), systemImage: "rotate.right") { model.rotateSelection() }
                    .help(t("Drehen oder an seinem Anschluss wenden") + " (R)")
                if !model.selection.pieces.isEmpty {
                    Button(t("Spiegeln"), systemImage: "arrow.trianglehead.left.and.right.righttriangle.left.righttriangle.right") {
                        model.mirrorSelection()
                    }
                    .help(t("Spiegeln") + " (S)")
                }
            }
            HStack(spacing: 6) {
                Button(t("Verdoppeln"), systemImage: "plus.square.on.square") { model.duplicateSelection() }
                    .help(t("Verdoppeln") + " (⌘D)")
                Button(t("Entfernen"), systemImage: "trash") { model.deleteSelection() }
                    .help(t("Entfernen") + " (⌫)")
            }
        }
        .controlSize(.small)
    }
}

private struct PiecePanel: View {
    let piece: PlanPiece
    let model: PlanModel
    @Environment(AppModel.self) private var app
    @State private var label: String
    @State private var length: String
    @State private var radius: String
    @FocusState private var isWriting: Bool

    init(piece: PlanPiece, model: PlanModel) {
        self.piece = piece
        self.model = model
        _label = State(initialValue: piece.label ?? "")
        _length = State(initialValue: Format.input(piece.shape.length))
        _radius = State(initialValue: piece.shape.radius > 0 ? Format.input(piece.shape.radius) : "")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(piece.name ?? piece.shape.name).text(.headline).textSelection(.enabled)
            Text(piece.shape.dimensions).text(.body).foregroundStyle(.secondary)
            if let number = piece.number {
                Text(t("Artikelnummer {nummer}", ["nummer": number])).text(.label).foregroundStyle(.secondary)
                    .textSelection(.enabled)
            }
            if let itemId = piece.itemId {
                Button(t("Datensatz öffnen")) { app.openRecord(itemId) }.buttonStyle(.link)
            }
        }
        FormField(
            label: t("Beschriftung im Plan"), text: $label, prompt: t("zum Beispiel Bahnhof Nord")
        )
        .focused($isWriting)
        .onSubmit { model.setLabel(piece.id, label) }
        .onChange(of: isWriting) { if !isWriting { model.setLabel(piece.id, label) } }
        // Another view, another piece, the end of the application: the cursor
        // does not leave the field first.
        .onDisappear { model.setLabel(piece.id, label) }
        .onChange(of: piece.label) { label = piece.label ?? "" }
        if piece.shape.kind == .flex { flex }
        exchange
        HeightPanel(model: model)
        PlanActions(model: model)
    }

    /// Flexible track is cut to length and bent by hand.
    private var flex: some View {
        HStack(alignment: .bottom, spacing: Space.medium) {
            FormField(label: t("Länge (mm)"), text: $length)
            FormField(label: t("Radius (mm)"), text: $radius, prompt: t("gerade"))
            Button(t("Ändern")) {
                guard case .value(let length) = Numbers.parse(length), length > 0 else { return }
                let radius = if case .value(let radius) = Numbers.parse(radius) { radius } else { 0.0 }
                var new = NewPiece.own(TrackShape(kind: .flex, length: length, radius: radius))
                new.itemId = piece.itemId
                model.exchange(piece.id, for: new)
            }
        }
    }

    private var exchange: some View {
        Menu(t("Austauschen gegen …")) {
            ForEach(ShapeKind.allCases) { kind in
                let pieces = (model.system?.pieces ?? []).filter { $0.shape.kind == kind }.map(NewPiece.init)
                    .flatMap { kind == .curve ? [$0, $0.toTheRight] : [$0] }
                    .filter { $0.article != piece.article || $0.shape.angle != piece.shape.angle }
                if !pieces.isEmpty {
                    Menu(kind.label) {
                        ForEach(pieces) { new in Button(new.described) { model.exchange(piece.id, for: new) } }
                    }
                }
            }
        }
        .fixedSize()
        .help(t("Legt ein anderes Gleis an dieselbe Stelle; was daran hängt, rückt nach."))
        .disabled(model.system == nil)
    }
}

/// Height at both ends of whatever line is marked.
private struct HeightPanel: View {
    let model: PlanModel
    @State private var from = ""
    @State private var to = ""

    var body: some View {
        VStack(alignment: .leading, spacing: Space.small) {
            Text(t("Höhe über der Platte (mm)")).text(.label).foregroundStyle(.secondary)
            if model.path == nil {
                Text(t("Die markierten Gleise bilden keine durchgehende Strecke. Gleiche Werte legen sie alle auf eine Höhe."))
                    .text(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: Space.medium) {
                field(isLine ? t("bei A") : t("Anfang"), $from)
                field(isLine ? t("bei B") : t("Ende"), $to)
                Button(t("Setzen"), action: apply).disabled(values == nil)
            }
            if let gradient, gradient > 0.05 {
                Label(
                    t("{n} % Steigung", ["n": Format.decimal((gradient * 10).rounded() / 10)]),
                    systemImage: gradient > 3.5 ? "exclamationmark.triangle.fill" : "arrow.up.right"
                )
                .text(.label).foregroundStyle(gradient > 3.5 ? .orange : .secondary)
                .help(t("Bis 3 % fahren die meisten Züge ohne Mühe."))
            }
        }
        .onChange(of: model.path, initial: true) { read() }
    }

    private var isLine: Bool { model.selection.pieces.count > 1 && model.path?.isClosed == false }

    private func field(_ label: String, _ text: Binding<String>) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(label).text(.caption).foregroundStyle(.secondary).accessibilityHidden(true)
            TextField("", text: text).labelsHidden().textFieldStyle(.roundedBorder).text(.body)
                .accessibilityLabel(t("Höhe {stelle}", ["stelle": label])).onSubmit(apply)
        }
    }

    private func read() {
        from = Format.input(model.path?.start?.height ?? 0)
        to = Format.input(model.path?.end?.height ?? 0)
    }

    private var values: (Double, Double)? {
        guard case .value(let from) = Numbers.parse(from), case .value(let to) = Numbers.parse(to) else { return nil }
        return (from, to)
    }

    private var gradient: Double? {
        guard let values, let length = model.path?.length, length > 0 else { return nil }
        return abs(values.1 - values.0) / length * 100
    }

    private func apply() {
        if let values { model.setHeights(from: values.0, to: values.1) }
    }
}

private struct ObjectPanel: View {
    let object: PlanObject
    let model: PlanModel
    @State private var text: String
    @State private var width: String
    @State private var depth: String
    @State private var degrees: String
    @FocusState private var isWriting: Bool

    init(object: PlanObject, model: PlanModel) {
        self.object = object
        self.model = model
        _text = State(initialValue: object.text ?? "")
        _width = State(initialValue: Format.input(object.width / 10))
        _depth = State(initialValue: Format.input(object.depth / 10))
        _degrees = State(initialValue: Format.input(((object.degrees * 10).rounded() / 10)))
    }

    var body: some View {
        Text(object.kind.label).text(.headline)
        FormField(label: object.kind == .text ? t("Text") : t("Name"), text: $text)
            .focused($isWriting).onSubmit(apply)
        HStack(spacing: Space.medium) {
            FormField(label: t("Breite (cm)"), text: $width).focused($isWriting).onSubmit(apply)
            FormField(label: t("Tiefe (cm)"), text: $depth).focused($isWriting).onSubmit(apply)
        }
        FormField(label: t("Drehung (°)"), text: $degrees).focused($isWriting).onSubmit(apply)
            .onChange(of: isWriting) { if !isWriting { apply() } }
            .onDisappear(perform: apply)
        PlanActions(model: model)
    }

    /// Only what was typed: the object may have been moved meanwhile, and
    /// rounded numbers must not replace exact ones.
    private func apply() {
        guard let id = object.id, let current = model.object(id) else { return }
        var new = current
        if text.nonBlank != object.text { new.text = text.nonBlank }
        if let value = typed(width, instead: object.width / 10), value > 0 { new.width = value * 10 }
        if let value = typed(depth, instead: object.depth / 10), value > 0 { new.depth = value * 10 }
        if let value = typed(degrees, instead: (object.degrees * 10).rounded() / 10) { new.degrees = value }
        if new != current { model.save(new) }
    }

    private func typed(_ text: String, instead of: Double) -> Double? {
        guard text != Format.input(of), case .value(let value) = Numbers.parse(text) else { return nil }
        return value
    }
}

// MARK: - Check

private struct PlanCheckPanel: View {
    let model: PlanModel

    var body: some View {
        VStack(alignment: .leading, spacing: Space.medium) {
            if model.findings.isEmpty {
                if model.plan?.pieces.isEmpty == false {
                    Label {
                        Text(t("Nichts zu beanstanden."))
                    } icon: {
                        Image(systemName: "checkmark.circle.fill").foregroundStyle(.green)
                    }
                } else {
                    Text(t("Noch liegt kein Gleis.")).foregroundStyle(.secondary)
                }
            }
            ForEach(model.findings) { finding in
                Button { model.show(finding) } label: {
                    HStack(alignment: .firstTextBaseline, spacing: Space.medium) {
                        Image(systemName: finding.isProblem ? "exclamationmark.triangle.fill" : "circle.dotted")
                            .foregroundStyle(finding.isProblem ? .red : .orange)
                        Text(finding.text).text(.body).multilineTextAlignment(.leading)
                            .fixedSize(horizontal: false, vertical: true)
                        Spacer(minLength: 0)
                        Image(systemName: "scope").foregroundStyle(.secondary)
                    }
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .help(t("Im Plan zeigen"))
                Divider()
            }
        }
    }
}

// MARK: - Parts

private struct PlanPartsPanel: View {
    let model: PlanModel
    @Environment(AppModel.self) private var app
    @State private var isAdopting = false

    var body: some View {
        VStack(alignment: .leading, spacing: Space.medium) {
            if model.parts.isEmpty {
                Text(t("Hier steht, welche Gleise der Plan braucht — und welche davon Sie schon haben.")).text(.body)
                    .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            } else {
                summary
                Button(t("Fehlendes auf die Suchliste"), systemImage: "cart.badge.plus") {
                    Task { await wish() }
                }
                .disabled(missing == 0)
                .help(t("Legt für jedes fehlende Gleis einen Eintrag in der Suchliste an, mit Stückzahl."))
                Button(t("In den Bestand übernehmen …"), systemImage: "tray.and.arrow.down") {
                    isAdopting = true
                }
                .help(t("Trägt die Gleise des Plans bei dieser Anlage ein: als gebaut oder als noch zu besorgen."))
                Divider()
                ForEach(model.parts) { part in
                    PartRow(part: part, model: model)
                    Divider()
                }
            }
        }
        .sheet(isPresented: $isAdopting) { PlanAdoptionSheet(model: model) }
    }

    private var missing: Int { model.parts.reduce(0) { $0 + $1.missing } }

    private var summary: some View {
        let needed = model.parts.reduce(0) { $0 + $1.needed }
        let costs = model.parts.compactMap { part in part.price.map { $0 * Double(part.missing) } }.reduce(0, +)
        let unpriced = model.parts.contains { $0.missing > 0 && $0.price == nil }
        return VStack(alignment: .leading, spacing: 2) {
            Text(
                missing == 0
                    ? t("Alle {n} Gleise sind da.", ["n": Format.decimal(needed)])
                    : t("{fehlt} von {n} Gleisen fehlen noch.", ["fehlt": Format.decimal(missing), "n": Format.decimal(needed)])
            )
            .text(.strong)
            if missing > 0, costs > 0 {
                Text(
                    unpriced
                        ? t("Mindestens {preis}; nicht für jedes ist ein Preis bekannt.", ["preis": Format.euro(costs)])
                        : t("Zusammen etwa {preis}", ["preis": Format.euro(costs)])
                )
                .text(.label).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            Text(t("Unter „habe ich“ tragen Sie ein, wie viele Sie besitzen.")).text(.caption)
                .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }

    private func wish() async {
        do {
            let outcome = try await model.kernel.planWish(model.layout.id)
            var parts = [t("{n} neu auf der Suchliste", ["n": Format.decimal(outcome.added)])]
            if outcome.alreadyThere > 0 {
                parts.append(t("{n} standen schon dort", ["n": Format.decimal(outcome.alreadyThere)]))
            }
            if outcome.withoutArticle > 0 {
                parts.append(t("{n} ohne Artikelnummer ausgelassen", ["n": Format.decimal(outcome.withoutArticle)]))
            }
            model.say(parts.joined(separator: " · "))
            await model.refreshAdvice()
            await app.workspace.recordsChanged()
        } catch {
            model.error = .from(error)
        }
    }
}

private struct PartRow: View {
    let part: PlanPart
    let model: PlanModel
    @Environment(\.textScale) private var scale
    @State private var owned = ""
    @FocusState private var isWriting: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: Space.small) {
            Text([part.number, part.name].compactMap(\.self).joined(separator: " · ")).text(.body)
                .fixedSize(horizontal: false, vertical: true)
            HStack(spacing: Space.medium) {
                Text(t("{n} im Plan", ["n": Format.decimal(part.needed)]))
                Spacer(minLength: 0)
                if part.article != nil || part.itemId != nil {
                    Text(t("habe ich")).foregroundStyle(.secondary)
                    TextField("", text: $owned).labelsHidden().textFieldStyle(.roundedBorder)
                        .multilineTextAlignment(.trailing).frame(width: 46 * scale)
                        .focused($isWriting).onSubmit(apply)
                        .accessibilityLabel(t("Davon vorhanden: {name}", ["name": part.name]))
                        .onChange(of: isWriting) { if !isWriting { apply() } }
                        .onDisappear(perform: apply)
                }
            }
            .text(.label)
            if part.missing > 0 {
                HStack {
                    Badge(
                        text: part.missing == 1 ? t("1 fehlt") : t("{n} fehlen", ["n": Format.decimal(part.missing)]),
                        tone: .warning)
                    if part.isOnWishList { Badge(text: t("auf der Suchliste")) }
                }
            }
        }
        .onChange(of: part.owned, initial: true) { owned = String(part.owned) }
    }

    private func apply() {
        guard let quantity = Int(owned.trimmed), quantity >= 0 else {
            owned = String(part.owned)
            return
        }
        model.setStock(part, quantity: quantity)
    }
}
