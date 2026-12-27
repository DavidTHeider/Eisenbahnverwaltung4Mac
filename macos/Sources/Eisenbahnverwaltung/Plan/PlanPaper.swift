import SwiftUI

/// The plan on paper: on one sheet, or in a scale that takes several to be
/// glued together — up to life-size, for laying the track on top of it.
enum PlanPaper {
    static let pointsPerMillimetre = 72 / 25.4
    /// Neighbouring sheets repeat this much, for gluing.
    static let overlap: CGFloat = 20

    /// 1:1, 1:2 … Nil: whatever fits on one sheet.
    static let scales: [Double?] = [nil, 10, 5, 2, 1]

    @MainActor static var printable: CGSize {
        let size = PrintDocument(title: "", landscape: true, pages: []).size
        let margin = 2 * PrintPage<EmptyView>.margin
        return CGSize(width: size.width - margin, height: size.height - margin - 70)
    }

    static func bounds(_ plan: TrackPlan, bed: Double) -> CGRect? {
        let tracks = plan.pieces.flatMap { $0.lines.flatMap(\.points) }
        let objects = plan.objects.flatMap(\.corners)
        return PlanGeometry.bounds(tracks + objects)?.insetBy(dx: -bed, dy: -bed)
    }

    /// How many sheets across and down.
    @MainActor static func sheets(_ box: CGRect, scale: Double?) -> (columns: Int, rows: Int) {
        guard let scale else { return (1, 1) }
        let points = pointsPerMillimetre / scale
        func count(_ length: Double, _ room: Double) -> Int {
            length * points <= room ? 1 : Int(((length * points - overlap) / (room - overlap)).rounded(.up))
        }
        return (count(box.width, printable.width), count(box.height, printable.height))
    }

    @MainActor
    static func document(_ model: PlanModel, scale: Double?, withParts: Bool) -> PrintDocument? {
        guard let plan = model.plan else { return nil }
        let gauge = PlanGauge(named: model.system?.gauge ?? model.layout.gauge)
        guard let box = bounds(plan, bed: gauge.bed) else { return nil }
        let scene = PlanScene(
            pieces: model.shown, objects: plan.objects, gauge: gauge, showsNumbers: true, isPaper: true)
        let room = printable
        let (columns, rows) = sheets(box, scale: scale)
        let partsPages = withParts ? parts(model.parts) : []
        let count = columns * rows + partsPages.count
        var pages: [AnyView] = []
        for row in 0..<rows {
            for column in 0..<columns {
                let viewport: Viewport
                if let scale {
                    let points = pointsPerMillimetre / scale
                    viewport = Viewport(
                        scale: points,
                        origin: CGPoint(
                            x: -box.minX * points - Double(column) * (room.width - overlap),
                            y: box.maxY * points - Double(row) * (room.height - overlap)))
                } else {
                    viewport = .fitting(box, in: room, margin: 8, largest: pointsPerMillimetre)
                }
                let ratio = scale ?? pointsPerMillimetre / viewport.scale
                var subtitle = t("Maßstab etwa 1:{n}. Genau ist der Balken unten links.", ["n": Format.decimal(ratio.rounded())])
                if columns * rows > 1 {
                    subtitle += " · " + t("Blatt {spalte} von links, {zeile} von oben", ["spalte": column + 1, "zeile": row + 1])
                }
                pages.append(
                    AnyView(
                        PrintPage(title: model.layout.name, subtitle: subtitle, number: pages.count + 1, count: count) {
                            Canvas { context, size in
                                PlanDrawing(scene: scene, viewport: viewport, size: size, textScale: 0.9).draw(context)
                            }
                            .frame(width: room.width, height: room.height)
                            .border(Color(white: 0.7), width: columns * rows > 1 ? 0.5 : 0)
                            .clipped()
                        }))
            }
        }
        for rows in partsPages {
            pages.append(
                AnyView(
                    PrintPage(title: model.layout.name, subtitle: t("Teileliste"), number: pages.count + 1, count: count) {
                        PartsTable(parts: rows)
                    }))
        }
        return PrintDocument(title: model.layout.name, landscape: true, pages: pages)
    }

    private static func parts(_ parts: [PlanPart]) -> [[PlanPart]] { parts.isEmpty ? [] : parts.pages(of: 24) }

    private struct PartsTable: View {
        let parts: [PlanPart]

        var body: some View {
            Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 4) {
                GridRow {
                    Text(t("Artikelnummer"))
                    Text(t("Gleis"))
                    Text(t("Hersteller"))
                    ForEach([t("im Plan"), t("vorhanden"), t("fehlt")], id: \.self) { Text($0).gridColumnAlignment(.trailing) }
                }
                .font(.system(size: 9, weight: .semibold))
                Divider()
                ForEach(parts) { part in
                    GridRow {
                        Text(part.number ?? "")
                        // The names of the known systems carry the dimensions.
                        Text(part.article == nil ? [part.name, part.shape.dimensions].filter { !$0.isEmpty }.joined(separator: ", ") : part.name)
                            .lineLimit(1)
                        Text(part.manufacturer ?? "")
                        Text(String(part.needed))
                        Text(String(part.owned))
                        Text(part.missing > 0 ? String(part.missing) : "—")
                    }
                    .font(.system(size: 9)).monospacedDigit()
                }
            }
        }
    }
}

/// What of the plan goes on paper, and how large.
struct PlanPrintSheet: View {
    let model: PlanModel
    @Environment(\.dismiss) private var dismiss
    @State private var scale: Double?
    @State private var withParts = true

    var body: some View {
        SheetFrame(title: t("Plan drucken"), width: 460) {
            Picker(t("Größe"), selection: $scale) {
                ForEach(PlanPaper.scales, id: \.self) { Text(name($0)).tag($0) }
            }
            .pickerStyle(.radioGroup)
            Text(
                scale == 1
                    ? t("In Originalgröße: Die Blätter zusammenkleben, und die Gleise passen genau darauf.")
                    : t("Mehrere Blätter überlappen sich um einen schmalen Rand, zum Zusammenkleben.")
            )
            .text(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Toggle(t("Teileliste mitdrucken"), isOn: $withParts).disabled(model.parts.isEmpty)
        } footer: {
            CloseButton(label: t("Abbrechen"))
            Button(t("Drucken …")) {
                let document = PlanPaper.document(model, scale: scale, withParts: withParts)
                dismiss()
                // Once the sheet is gone: a window shows one at a time.
                Task {
                    try? await Task.sleep(for: .milliseconds(350))
                    if let document { Printing.run(document) }
                }
            }
            .keyboardShortcut(.defaultAction)
        }
    }

    private func name(_ scale: Double?) -> String {
        guard let scale else { return t("Auf ein Blatt") }
        let gauge = PlanGauge(named: model.system?.gauge ?? model.layout.gauge)
        guard let box = model.plan.flatMap({ PlanPaper.bounds($0, bed: gauge.bed) }) else { return "1:\(Int(scale))" }
        let (columns, rows) = PlanPaper.sheets(box, scale: scale)
        return "1:\(Int(scale)) — \(Format.plural(columns * rows, t("Blatt"), t("Blätter")))"
    }
}
