import SwiftUI

/// What is to be drawn. A value, so that the drawing changes when and only
/// when something in it does — and so that paper gets the same one.
struct PlanScene {
    var pieces: [ShownPiece] = []
    var objects: [PlanObject] = []
    var openEnds: [TrackEnd] = []
    var selection = PlanSelection()
    var target: EndRef?
    var hovered: Int?
    var drag: PlanDrag?
    var path: PlanPath?
    var findings: [PlanFinding] = []
    var gauge: PlanGauge = .h0
    var showsNumbers = true
    /// Ends to be told apart by a letter or number.
    var names: [EndName] = []
    var isPaper = false
}

struct EndName: Equatable {
    let end: TrackEnd
    let text: String
    var isChosen = true
}

/// The widths of the track by scale, in millimetres.
struct PlanGauge: Equatable {
    let bed: Double
    let rails: Double

    static let h0 = PlanGauge(bed: 36, rails: 16.5)

    init(bed: Double, rails: Double) {
        self.bed = bed
        self.rails = rails
    }

    init(named name: String?) {
        switch (name ?? "").folded.replacingOccurrences(of: " ", with: "") {
        case "z": self.init(bed: 15, rails: 6.5)
        case "n": self.init(bed: 20, rails: 9)
        case "tt": self.init(bed: 26, rails: 12)
        case "s": self.init(bed: 48, rails: 22.5)
        case "0", "o": self.init(bed: 64, rails: 32)
        case "1", "i": self.init(bed: 90, rails: 45)
        case "2", "ii", "g", "iim", "iiim": self.init(bed: 100, rails: 45)
        default: self = .h0
        }
    }
}

/// Draws a plan: ground, objects, tracks, marks.
struct PlanDrawing {
    let scene: PlanScene
    let viewport: Viewport
    let size: CGSize
    let textScale: CGFloat

    private var accent: Color { .accentColor }
    private var ink: Color { scene.isPaper ? .black : .primary }

    @MainActor
    func draw(_ context: GraphicsContext) {
        if !scene.isPaper { grid(context) }
        for object in arranged(scene.objects) { draw(object, context) }
        tracks(context)
        if !scene.isPaper { marks(context) }
        texts(context)
        scaleBar(context)
    }

    // MARK: Ground

    private func grid(_ context: GraphicsContext) {
        // Lines closer than this are a grey haze.
        let step: Double = [100, 500, 1000, 5000].first { $0 * viewport.scale >= 24 } ?? 5000
        let corner = viewport.plan(CGPoint(x: 0, y: size.height))
        let far = viewport.plan(CGPoint(x: size.width, y: 0))
        var fine = Path()
        var strong = Path()
        for value in stride(from: (corner.x / step).rounded(.down) * step, through: far.x, by: step) {
            let x = viewport.screen(CGPoint(x: value, y: 0)).x.rounded() + 0.5
            let line = Path { $0.addLines([CGPoint(x: x, y: 0), CGPoint(x: x, y: size.height)]) }
            if value.truncatingRemainder(dividingBy: 1000) == 0 { strong.addPath(line) } else { fine.addPath(line) }
        }
        for value in stride(from: (corner.y / step).rounded(.down) * step, through: far.y, by: step) {
            let y = viewport.screen(CGPoint(x: 0, y: value)).y.rounded() + 0.5
            let line = Path { $0.addLines([CGPoint(x: 0, y: y), CGPoint(x: size.width, y: y)]) }
            if value.truncatingRemainder(dividingBy: 1000) == 0 { strong.addPath(line) } else { fine.addPath(line) }
        }
        context.stroke(fine, with: .color(.primary.opacity(0.05)), lineWidth: 1)
        context.stroke(strong, with: .color(.primary.opacity(0.12)), lineWidth: 1)
    }

    // MARK: Objects

    /// Plates at the bottom, writing on top.
    private func arranged(_ objects: [PlanObject]) -> [PlanObject] {
        func layer(_ kind: PlanObject.Kind) -> Int {
            switch kind {
            case .plate: 0
            case .area: 1
            case .road: 2
            default: 3
            }
        }
        return objects.map(current).filter { $0.kind != .tunnel && $0.kind != .text }
            .enumerated().sorted { (layer($0.element.kind), $0.offset) < (layer($1.element.kind), $1.offset) }
            .map(\.element)
    }

    /// As it lies under the hand that drags it.
    private func current(_ object: PlanObject) -> PlanObject {
        switch scene.drag {
        case .move(let chosen, let movement, _) where object.id.map(chosen.objects.contains) ?? false:
            object.moved(movement)
        case .resize(let resized) where resized.id == object.id: resized
        default: object
        }
    }

    private func outline(_ object: PlanObject, corner: Double = 0) -> Path {
        let rect = CGRect(
            x: -object.width / 2, y: -object.depth / 2, width: object.width, height: object.depth)
        return Path(roundedRect: rect, cornerRadius: min(corner, object.width / 2, object.depth / 2))
            .applying(object.transform).applying(viewport.transform)
    }

    private func color(_ kind: PlanObject.Kind) -> Color {
        switch kind {
        case .plate: scene.isPaper ? .white : Color(red: 0.93, green: 0.85, blue: 0.68)
        case .platform: .gray
        case .building: .brown
        case .tunnel: .gray
        case .road: .gray
        case .area: .green
        case .text: .clear
        }
    }

    private func draw(_ object: PlanObject, _ context: GraphicsContext) {
        let path = outline(object, corner: object.kind == .area ? 40 : 0)
        let opacity =
            switch object.kind {
            case .plate: 0.16
            case .area: 0.18
            case .tunnel: 0.45
            default: 0.35
            }
        context.fill(path, with: .color(color(object.kind).opacity(opacity)))
        let edge: Color = object.kind == .plate ? ink.opacity(0.55) : color(object.kind)
        let isChosen = object.id.map(scene.selection.objects.contains) ?? false
        context.stroke(
            path, with: .color(isChosen ? accent : edge),
            style: StrokeStyle(lineWidth: isChosen ? 2 : object.kind == .plate ? 1.5 : 1))
    }

    // MARK: Tracks

    private func tracks(_ context: GraphicsContext) {
        let moving = { (id: Int) -> Movement? in
            if case .move(let chosen, let movement, _) = scene.drag, chosen.pieces.contains(id) { movement } else { nil }
        }
        // What lies higher covers what runs below.
        let ordered = scene.pieces.sorted {
            ($0.piece.height.start + $0.piece.height.end, $0.id) < ($1.piece.height.start + $1.piece.height.end, $1.id)
        }
        for piece in ordered {
            let isChosen = scene.selection.pieces.contains(piece.id)
            var path = piece.path
            if let movement = moving(piece.id) { path = path.applying(movement.transform) }
            track(
                path, bed: isChosen ? accent.opacity(0.75) : bed(piece), isRaised: !piece.piece.height.isLevel,
                isHovered: scene.hovered == piece.id && !isChosen, context)
            if piece.piece.shape.kind == .bufferStop { bufferStop(piece, moving(piece.id), context) }
        }
        joints(ordered, moving, context)
        if case .carry(let piece, let movement, _) = scene.drag {
            var path = Path()
            piece.lines.forEach { $0.add(to: &path) }
            track(path.applying(movement.transform), bed: accent.opacity(0.5), isRaised: false, isHovered: false, context)
        }
        for object in scene.objects.map(current) where object.kind == .tunnel { draw(object, context) }
    }

    private func bed(_ piece: ShownPiece) -> Color {
        if scene.isPaper { return Color(white: 0.82) }
        return switch piece.piece.shape.kind {
        case .straight, .curve, .bufferStop: .gray.opacity(0.55)
        case .flex: .brown.opacity(0.5)
        default: .indigo.opacity(0.45)
        }
    }

    /// Ballast, and the two rails as soon as there is room for them.
    private func track(_ path: Path, bed: Color, isRaised: Bool, isHovered: Bool, _ context: GraphicsContext) {
        let line = path.applying(viewport.transform)
        let width = max(scene.gauge.bed * viewport.scale, 3)
        let ground: Color = scene.isPaper ? .white : Color(nsColor: .textBackgroundColor)
        // A bridge stands out from what it crosses; everywhere else this
        // keeps the bed from shining through itself.
        context.stroke(line, with: .color(isRaised ? ink.opacity(0.7) : ground), style: .init(lineWidth: width + (isRaised ? 3 : 0)))
        if isRaised { context.stroke(line, with: .color(ground), style: .init(lineWidth: width)) }
        context.stroke(line, with: .color(bed), style: .init(lineWidth: width))
        if isHovered { context.stroke(line, with: .color(accent.opacity(0.25)), style: .init(lineWidth: width)) }
        let rails = scene.gauge.rails * viewport.scale
        if rails >= 4 {
            let rail = min(max(rails * 0.14, 1), 3)
            context.drawLayer { layer in
                layer.stroke(line, with: .color(ink.opacity(0.75)), style: .init(lineWidth: rails + rail))
                layer.blendMode = .destinationOut
                layer.stroke(line, with: .color(.black), style: .init(lineWidth: rails - rail))
            }
        } else {
            context.stroke(line, with: .color(ink.opacity(0.6)), style: .init(lineWidth: 1))
        }
    }

    /// A stroke across the track where one piece ends and the next begins.
    private func joints(_ pieces: [ShownPiece], _ moving: (Int) -> Movement?, _ context: GraphicsContext) {
        let half = max(scene.gauge.bed * viewport.scale, 3) / 2
        var strokes = Path()
        for piece in pieces {
            for end in piece.piece.ends {
                let pose = moving(piece.id)?.apply(end.pose) ?? end.pose
                let spot = viewport.screen(pose.point)
                let (x, y) = (sin(pose.radians) * half, cos(pose.radians) * half)
                strokes.move(to: CGPoint(x: spot.x - x, y: spot.y - y))
                strokes.addLine(to: CGPoint(x: spot.x + x, y: spot.y + y))
            }
        }
        context.stroke(strokes, with: .color(ink.opacity(0.45)), lineWidth: 1)
    }

    private func bufferStop(_ piece: ShownPiece, _ movement: Movement?, _ context: GraphicsContext) {
        let pose = movement?.apply(piece.piece.pose) ?? piece.piece.pose
        let spot = viewport.screen(pose.point)
        let half = max(scene.gauge.bed * viewport.scale, 8) / 2
        let (x, y) = (sin(pose.radians) * half, cos(pose.radians) * half)
        let bar = Path { $0.addLines([CGPoint(x: spot.x - x, y: spot.y - y), CGPoint(x: spot.x + x, y: spot.y + y)]) }
        let isChosen = scene.selection.pieces.contains(piece.id)
        context.stroke(bar, with: .color(isChosen ? accent : .red), style: .init(lineWidth: 4, lineCap: .round))
    }

    // MARK: Marks

    private func marks(_ context: GraphicsContext) {
        let isDragging = scene.drag != nil
        for end in scene.openEnds {
            if case .move(let chosen, _, _) = scene.drag, chosen.pieces.contains(end.segment) { continue }
            let spot = viewport.screen(end.pose.point)
            let isTarget = end.id == scene.target && !isDragging
            let radius: Double = isTarget ? 9 : 5
            let circle = Path(ellipseIn: CGRect(x: spot.x - radius, y: spot.y - radius, width: 2 * radius, height: 2 * radius))
            context.fill(circle, with: .color(.orange))
            context.stroke(circle, with: .color(.white), lineWidth: 1.5)
            if isTarget {
                let plus = Path {
                    $0.addLines([CGPoint(x: spot.x - 4.5, y: spot.y), CGPoint(x: spot.x + 4.5, y: spot.y)])
                    $0.move(to: CGPoint(x: spot.x, y: spot.y - 4.5))
                    $0.addLine(to: CGPoint(x: spot.x, y: spot.y + 4.5))
                }
                context.stroke(plus, with: .color(.white), style: .init(lineWidth: 2, lineCap: .round))
            }
        }
        for finding in scene.findings where finding.isProblem {
            let spot = viewport.screen(CGPoint(x: finding.x, y: finding.y))
            let ring = Path(ellipseIn: CGRect(x: spot.x - 13, y: spot.y - 13, width: 26, height: 26))
            context.stroke(ring, with: .color(.red), lineWidth: 2.5)
        }
        if let snap = snapSpot {
            let ring = Path(ellipseIn: CGRect(x: snap.x - 14, y: snap.y - 14, width: 28, height: 28))
            context.stroke(ring, with: .color(.green), lineWidth: 3)
        }
        if case .frame(let from, let to, _) = scene.drag {
            let (a, b) = (viewport.screen(from), viewport.screen(to))
            let frame = Path(CGRect(x: min(a.x, b.x), y: min(a.y, b.y), width: abs(a.x - b.x), height: abs(a.y - b.y)))
            context.fill(frame, with: .color(accent.opacity(0.1)))
            context.stroke(frame, with: .color(accent), style: .init(lineWidth: 1, dash: [4, 3]))
        }
        handles(context)
    }

    private var snapSpot: CGPoint? {
        let target: EndRef? =
            switch scene.drag {
            case .move(_, _, let snap), .carry(_, _, let snap): snap?.target
            default: nil
            }
        return scene.pieces.lazy.flatMap(\.piece.ends).first { $0.id == target }.map { viewport.screen($0.pose.point) }
    }

    private func handles(_ context: GraphicsContext) {
        guard scene.selection.pieces.isEmpty, scene.selection.objects.count == 1,
            let object = scene.objects.first(where: { $0.id == scene.selection.objects.first })
        else { return }
        for corner in current(object).corners {
            let spot = viewport.screen(corner)
            let square = Path(CGRect(x: spot.x - 4.5, y: spot.y - 4.5, width: 9, height: 9))
            context.fill(square, with: .color(.white))
            context.stroke(square, with: .color(accent), lineWidth: 1.5)
        }
    }

    // MARK: Writing

    private func write(
        _ text: String, at spot: CGPoint, size: CGFloat = 11, weight: Font.Weight = .regular, color: Color? = nil,
        anchor: UnitPoint = .center, hasGround: Bool = true, _ context: GraphicsContext
    ) {
        let resolved = context.resolve(
            Text(text).font(.system(size: size * textScale, weight: weight)).foregroundStyle(color ?? ink))
        let measured = resolved.measure(in: CGSize(width: 400, height: 100))
        if hasGround {
            let box = CGRect(
                x: spot.x - measured.width * anchor.x - 3, y: spot.y - measured.height * anchor.y - 1,
                width: measured.width + 6, height: measured.height + 2)
            let ground: Color = scene.isPaper ? .white : Color(nsColor: .textBackgroundColor)
            context.fill(Path(roundedRect: box, cornerRadius: 3), with: .color(ground.opacity(0.8)))
        }
        context.draw(resolved, at: spot, anchor: anchor)
    }

    @MainActor
    private func texts(_ context: GraphicsContext) {
        for object in scene.objects.map(current) {
            let spot = viewport.screen(CGPoint(x: object.x, y: object.y))
            switch object.kind {
            case .plate:
                let corner = viewport.screen(object.corners[3])
                let sizes = "\(Format.decimal(object.width / 10)) × \(Format.decimal(object.depth / 10)) cm"
                let text = [object.text, sizes].compactMap(\.self).joined(separator: " · ")
                guard object.width * viewport.scale > 90 else { continue }
                write(text, at: CGPoint(x: corner.x + 6, y: corner.y + 5), color: .secondary, anchor: .topLeading,
                    hasGround: false, context)
            case .text:
                let isChosen = object.id.map(scene.selection.objects.contains) ?? false
                write(object.text ?? "", at: spot, size: 13, weight: .semibold, color: isChosen ? accent : nil, context)
            default:
                if let text = object.text { write(text, at: spot, hasGround: object.kind == .tunnel, context) }
            }
        }
        guard scene.drag == nil else { return }
        let middles = scene.pieces.map { viewport.screen($0.middle.point) }
        for (piece, spot) in zip(scene.pieces, middles) {
            if let label = piece.piece.label {
                write(label, at: CGPoint(x: spot.x, y: spot.y - 2), weight: .semibold, context)
            } else if scene.showsNumbers, let number = piece.piece.number,
                (piece.piece.shape.length + piece.piece.shape.radius * abs(piece.piece.shape.angle) * .pi / 180)
                    * viewport.scale > 36 * textScale
            {
                write(
                    number, at: beside(piece.middle, spot, number, among: middles), size: 9,
                    color: scene.isPaper ? .black : .secondary, hasGround: false, context)
            }
        }
        heights(context)
        if !scene.isPaper, scene.selection.pieces.count > 1, let path = scene.path, !path.isClosed {
            if let start = path.start { draw(EndName(end: start, text: "A"), context) }
            if let end = path.end { draw(EndName(end: end, text: "B"), context) }
        }
        for name in scene.names { draw(name, context) }
    }

    /// Beyond the end, where no track is.
    private func draw(_ name: EndName, _ context: GraphicsContext) {
        let pose = name.end.pose
        let spot = viewport.screen(pose.point)
        let away = CGPoint(x: spot.x + cos(pose.radians) * 20, y: spot.y - sin(pose.radians) * 20)
        context.fill(
            Path(ellipseIn: CGRect(x: away.x - 9, y: away.y - 9, width: 18, height: 18)),
            with: .color(name.isChosen ? accent : .gray))
        write(name.text, at: away, weight: .bold, color: .white, hasGround: false, context)
    }

    /// Next to the track, on the side with more room: on top of it, the number
    /// would hide what the drawing is about.
    private func beside(_ middle: Pose, _ spot: CGPoint, _ text: String, among others: [CGPoint]) -> CGPoint {
        let (x, y) = (-sin(middle.radians), -cos(middle.radians))
        let distance =
            scene.gauge.bed * viewport.scale / 2 + 2 + abs(x) * 3 * CGFloat(text.count) * textScale + abs(y) * 6 * textScale
        func room(_ place: CGPoint) -> CGFloat {
            let ground = viewport.plan(place)
            // Buildings and platforms carry a text of their own.
            guard !scene.objects.contains(where: { $0.kind != .plate && $0.kind != .text && $0.contains(ground) })
            else { return 0 }
            return others.reduce(200) { least, other in
                other == spot ? least : min(least, hypot(other.x - place.x, other.y - place.y))
            }
        }
        let one = CGPoint(x: spot.x + x * distance, y: spot.y + y * distance)
        let two = CGPoint(x: spot.x - x * distance, y: spot.y - y * distance)
        return room(two) > room(one) + 1 ? two : one
    }

    /// „+80“ beside every joint that does not lie on the ground.
    @MainActor
    private func heights(_ context: GraphicsContext) {
        guard viewport.scale > 0.12 else { return }
        var written: [CGPoint] = []
        for end in scene.pieces.lazy.flatMap(\.piece.ends) where abs(end.height) >= 0.5 {
            let spot = viewport.screen(end.pose.point)
            guard !written.contains(where: { hypot($0.x - spot.x, $0.y - spot.y) < 30 }) else { continue }
            written.append(spot)
            let beside = scene.gauge.bed * viewport.scale / 2 + 9
            let place = CGPoint(x: spot.x + sin(end.pose.radians) * beside, y: spot.y + cos(end.pose.radians) * beside)
            let sign = end.height > 0 ? "+" : "−"
            write("\(sign)\(Format.decimal(abs(end.height).rounded()))", at: place, size: 9, color: scene.isPaper ? .black : .blue, context)
        }
    }

    /// As long as is written on it — also on paper that was printed smaller.
    @MainActor
    private func scaleBar(_ context: GraphicsContext) {
        let lengths: [Double] = [10, 50, 100, 200, 500, 1000, 2000, 5000]
        let length = lengths.last { $0 * viewport.scale <= 160 } ?? 10
        let (x, y) = (14.0, size.height - 14)
        let bar = Path {
            $0.addLines([
                CGPoint(x: x, y: y - 5), CGPoint(x: x, y: y), CGPoint(x: x + length * viewport.scale, y: y),
                CGPoint(x: x + length * viewport.scale, y: y - 5),
            ])
        }
        context.stroke(bar, with: .color(ink.opacity(0.7)), lineWidth: 1.5)
        let text = length >= 1000 ? "\(Format.decimal(length / 1000)) m" : "\(Format.decimal(length / 10)) cm"
        write(text, at: CGPoint(x: x + length * viewport.scale / 2, y: y - 6), size: 10, anchor: .bottom, hasGround: false, context)
    }
}
