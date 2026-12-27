import SwiftUI

/// What the core takes as well. Said here, while one can still correct it.
@MainActor
enum PlanLimits {
    typealias Entry = (value: Double?, problem: String?)

    static func length(_ text: String) -> Entry {
        entry(text, t("Bitte eine Zahl größer als null, höchstens 50 000.")) { $0 > 0 && $0 <= 50_000 }
    }

    static func angle(_ text: String) -> Entry {
        entry(text, t("Bitte einen Winkel größer als 0° und kleiner als 360°.")) { $0 > 0 && $0 < 360 }
    }

    private static func entry(_ text: String, _ problem: String, _ fits: (Double) -> Bool) -> Entry {
        if text.trimmed.isEmpty { return (nil, nil) }
        guard case .value(let value) = Numbers.parse(text), fits(value) else { return (nil, problem) }
        return (value, nil)
    }
}

/// A piece no list knows: kind and dimensions by hand.
struct PlanDimensionsSheet: View {
    let model: PlanModel
    @Environment(\.dismiss) private var dismiss
    @State private var kind = ShapeKind.straight
    @State private var length = ""
    @State private var radius = ""
    @State private var angle = ""
    @State private var isRight = false

    var body: some View {
        SheetFrame(
            title: t("Gleis mit eigenen Maßen"),
            subtitle: t("Für Gleise, die in keinem der Gleissysteme stehen. Die Maße finden Sie im Katalog des Herstellers."),
            width: 440
        ) {
            Picker(t("Bauform"), selection: $kind) {
                ForEach(ShapeKind.allCases) { Text($0.label).tag($0) }
            }
            if kind.hasSide {
                Picker(t("Richtung"), selection: $isRight) {
                    Text(t("links")).tag(false)
                    Text(t("rechts")).tag(true)
                }
                .pickerStyle(.segmented)
            }
            if kind.hasLength { FormField(label: t("Länge (mm)"), text: $length, problem: PlanLimits.length(length).problem) }
            if kind.hasRadius {
                FormField(
                    label: t("Radius (mm)"), text: $radius, problem: PlanLimits.length(radius).problem,
                    prompt: kind == .flex ? t("leer: gerade") : nil)
            }
            if kind.hasAngle { FormField(label: t("Winkel (°)"), text: $angle, problem: PlanLimits.angle(angle).problem) }
        } footer: {
            CloseButton(label: t("Abbrechen"))
            Button(t("Ansetzen")) {
                if let shape {
                    model.attach(.own(shape))
                    dismiss()
                }
            }
            .keyboardShortcut(.defaultAction).disabled(shape == nil)
        }
    }

    /// Nil as long as something is missing.
    private var shape: TrackShape? {
        var shape = TrackShape(kind: kind)
        if kind.hasLength {
            guard let length = PlanLimits.length(length).value else { return nil }
            shape.length = length
        }
        if kind.hasRadius, kind != .flex || !radius.trimmed.isEmpty {
            guard let radius = PlanLimits.length(radius).value else { return nil }
            shape.radius = radius
        }
        if kind.hasAngle {
            guard let angle = PlanLimits.angle(angle).value else { return nil }
            shape.angle = kind.hasSide && isRight ? -angle : angle
        }
        return shape
    }
}

/// Which pieces lead from one open end to another.
struct PlanGapSheet: View {
    let model: PlanModel
    @Environment(\.dismiss) private var dismiss
    @State private var from: EndRef?
    @State private var to: EndRef?
    @State private var fillings: [GapFilling] = []
    @State private var flex: FlexFilling?
    @State private var isSearching = false

    private struct Question: Equatable { let from, to: EndRef? }

    var body: some View {
        SheetFrame(
            title: t("Lücke schließen"),
            subtitle: t("Welche Gleise verbinden diese beiden offenen Enden?"), width: 500, height: 580
        ) {
            miniature.frame(height: 170)
            if ends.count > 2 {
                HStack(spacing: Space.large) {
                    picker(t("Von"), $from)
                    picker(t("Nach"), $to)
                }
            }
            if isSearching {
                BusyMark(isBusy: true)
            } else if fillings.isEmpty, flex == nil {
                Text(
                    t("Bis zu vier Gleise dieses Systems reichen nicht, und auch ein Flexgleis passt hier nicht. Setzen Sie noch ein Stück an und versuchen Sie es wieder.")
                )
                .fixedSize(horizontal: false, vertical: true)
            }
            ForEach(fillings) { filling in
                row(names(filling), fit(filling.gap, filling.angle)) { from, to in model.fill(filling, from: from, to: to) }
            }
            if let flex {
                row(flex.shape.described, fit(flex.gap, flex.angle)) { from, to in model.fillWithFlex(from: from, to: to) }
            }
        } footer: {
            CloseButton(label: t("Abbrechen"))
        }
        .onAppear {
            let gap = PlanGeometry.likelyGap(ends)
            from = gap?.0.id
            to = gap?.1.id
        }
        .task(id: Question(from: from, to: to)) { await search() }
    }

    private var ends: [TrackEnd] { model.plan?.openEnds ?? [] }

    /// The plan itself lies under this sheet; here one sees which end is which.
    private var miniature: some View {
        let scene = PlanScene(
            pieces: model.shown, gauge: PlanGauge(named: model.system?.gauge ?? model.layout.gauge), showsNumbers: false,
            names: ends.enumerated().map { index, end in
                EndName(end: end, text: String(index + 1), isChosen: end.id == from || end.id == to)
            })
        return Canvas { context, size in
            guard let box = PlanGeometry.bounds(scene.pieces.flatMap { $0.piece.lines.flatMap(\.points) }) else { return }
            let viewport = Viewport.fitting(box, in: size, margin: 34, largest: 1)
            PlanDrawing(scene: scene, viewport: viewport, size: size, textScale: 1).draw(context)
        }
        .background(Color(nsColor: .textBackgroundColor), in: .rect(cornerRadius: 6))
        .clipShape(.rect(cornerRadius: 6))
        .accessibilityHidden(true)
    }

    private func picker(_ title: String, _ choice: Binding<EndRef?>) -> some View {
        Picker(title, selection: choice) {
            ForEach(Array(ends.enumerated()), id: \.element.id) { index, end in
                Text(name(end, index)).tag(EndRef?.some(end.id))
            }
        }
    }

    private func name(_ end: TrackEnd, _ index: Int) -> String {
        let piece = model.shown.first { $0.id == end.segment }?.piece
        let number = t("Ende {n}", ["n": index + 1])
        return [number, piece?.label ?? piece?.number].compactMap(\.self).joined(separator: " · ")
    }

    private func row(
        _ title: String, _ detail: String, lay: @escaping (EndRef, EndRef) -> Void
    ) -> some View {
        Card {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).text(.strong).fixedSize(horizontal: false, vertical: true)
                    Text(detail).text(.label).foregroundStyle(.secondary)
                }
                Spacer()
                Button(t("Einsetzen")) {
                    guard let from, let to else { return }
                    lay(from, to)
                    dismiss()
                }
            }
        }
    }

    private func names(_ filling: GapFilling) -> String {
        let pieces = model.library.flatMap(\.pieces)
        return filling.pieces.map { used in
            let known = pieces.first { $0.article == used.article }.map(NewPiece.init)
            return (used.isRight ? known?.toTheRight : known)?.described ?? used.article
        }
        .joined(separator: "\n")
    }

    private func fit(_ gap: Double, _ angle: Double) -> String {
        let rest = [(gap, " mm"), (abs(angle), "°")].map { (($0 * 10).rounded() / 10, $1) }.filter { $0.0 > 0 }
        guard !rest.isEmpty else { return t("passt genau") }
        return t("passt bis auf {rest}", ["rest": rest.map { Format.decimal($0) + $1 }.joined(separator: ", ")])
    }

    private func search() async {
        fillings = []
        flex = nil
        guard let from, let to, from != to else { return }
        isSearching = true
        defer { isSearching = false }
        let system = model.system?.id ?? model.library.first?.id ?? ""
        let found = try? await model.kernel.planFillings(model.layout.id, system: system, from: from, to: to)
        // No flexible track fits: for the core an error, here simply one
        // proposal less.
        let bent = try? await model.kernel.planFlexFilling(model.layout.id, from: from, to: to)
        guard !Task.isCancelled else { return }
        fillings = found ?? []
        flex = bent
    }
}

/// The pieces of the plan become the inventory of the layout.
struct PlanAdoptionSheet: View {
    let model: PlanModel
    @Environment(AppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @State private var lines: [AdoptionPreview.Line] = []
    @State private var isInstalled = false
    @State private var activity = Activity()

    var body: some View {
        SheetFrame(
            title: t("In den Bestand der Anlage übernehmen"),
            subtitle: t("Trägt die Gleise des Plans bei dieser Anlage ein. Was in keinem Plan liegt — eine Lok etwa —, bleibt unberührt."),
            width: 520, height: 520, error: activity.error
        ) {
            Picker(t("Der Plan ist"), selection: $isInstalled) {
                Text(t("noch in Planung")).tag(false)
                Text(t("fertig gebaut")).tag(true)
            }
            .pickerStyle(.segmented).fixedSize()
            Text(
                isInstalled
                    ? t("Alle Gleise des Plans werden als verbaut eingetragen.")
                    : t("Was Sie haben, bleibt, wie es ist. Was fehlt, steht danach als „fehlt noch“ im Bestand der Anlage.")
            )
            .text(.label).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            if lines.isEmpty, !activity.isBusy {
                Text(t("Der Plan enthält nichts, was sich in den Bestand schreiben ließe."))
            }
            Grid(alignment: .leading, horizontalSpacing: Space.huge, verticalSpacing: 6) {
                ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                    GridRow {
                        VStack(alignment: .leading, spacing: 0) {
                            Text(line.name).text(.body)
                            if line.itemId == nil {
                                Text(isInstalled ? t("wird in Ihrer Sammlung neu angelegt") : t("steht danach auf der Suchliste")).text(.caption).foregroundStyle(.secondary)
                            }
                        }
                        if isInstalled {
                            Text("\(line.before) → \(line.after)").text(.body).monospacedDigit()
                                .gridColumnAlignment(.trailing)
                                .accessibilityLabel(
                                    t("bisher {vorher}, danach {nachher}", ["vorher": line.before, "nachher": line.after]))
                        } else {
                            Text(
                                line.missing == 0
                                    ? t("alles da")
                                    : line.missing == 1 ? t("1 fehlt") : t("{n} fehlen", ["n": line.missing])
                            )
                            .text(.body)
                            .foregroundStyle(line.missing == 0 ? .secondary : .primary).gridColumnAlignment(.trailing)
                        }
                    }
                    Divider()
                }
            }
        } footer: {
            BusyMark(isBusy: activity.isBusy)
            CloseButton(label: t("Abbrechen"))
            Button(t("Übernehmen")) { Task { await adopt() } }
                .keyboardShortcut(.defaultAction).disabled(lines.isEmpty || activity.isBusy)
        }
        .task {
            await activity.run { lines = try await model.kernel.planAdoptionPreview(model.layout.id).lines }
        }
    }

    private func adopt() async {
        let done = await activity.run { try await model.kernel.planAdopt(model.layout.id, installed: isInstalled) }
        guard done else { return }
        dismiss()
        model.say(t("Der Bestand der Anlage ist fortgeschrieben."))
        await model.reload()
        await model.refreshAdvice()
        await app.workspace.recordsChanged()
    }
}
