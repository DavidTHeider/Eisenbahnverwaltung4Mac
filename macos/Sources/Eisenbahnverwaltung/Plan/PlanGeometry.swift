import SwiftUI

/// A place and a direction in the plan, in millimetres and degrees. As in the
/// core: x to the right, y upwards, 0° along x, counterclockwise.
struct Pose: Decodable, Equatable, Sendable {
    var x: Double
    var y: Double
    var degrees: Double

    private enum CodingKeys: String, CodingKey {
        case x = "xMm"
        case y = "yMm"
        case degrees = "richtungGrad"
    }

    init(x: Double, y: Double, degrees: Double = 0) {
        self.x = x
        self.y = y
        self.degrees = degrees
    }

    var point: CGPoint { CGPoint(x: x, y: y) }
    var radians: Double { degrees * .pi / 180 }
    var reversed: Pose { Pose(x: x, y: y, degrees: degrees + 180) }
    var mirrored: Pose { Pose(x: x, y: -y, degrees: -degrees) }

    func distance(to other: Pose) -> Double { hypot(x - other.x, y - other.y) }

    var json: JSONValue {
        ["x_mm": .number(x), "y_mm": .number(y), "richtung_grad": .number(degrees)]
    }
}

/// A rigid movement: what lay at `from` lies at `to` afterwards.
struct Movement: Equatable, Sendable {
    var from: Pose
    var to: Pose

    static func shift(_ x: Double, _ y: Double) -> Movement {
        Movement(from: Pose(x: 0, y: 0), to: Pose(x: x, y: y))
    }

    static func rotation(_ degrees: Double, around centre: CGPoint) -> Movement {
        Movement(
            from: Pose(x: centre.x, y: centre.y), to: Pose(x: centre.x, y: centre.y, degrees: degrees))
    }

    var isNothing: Bool { from == to }

    func apply(_ pose: Pose) -> Pose {
        let point = apply(pose.point)
        return Pose(x: point.x, y: point.y, degrees: pose.degrees + to.degrees - from.degrees)
    }

    func apply(_ point: CGPoint) -> CGPoint { point.applying(transform) }

    var transform: CGAffineTransform {
        CGAffineTransform(translationX: to.x, y: to.y)
            .rotated(by: (to.degrees - from.degrees) * .pi / 180)
            .translatedBy(x: -from.x, y: -from.y)
    }

    var json: JSONValue { ["von": from.json, "nach": to.json] }
}

/// One straight or one arc. Every piece consists of these.
struct TrackLine: Decodable, Equatable, Sendable {
    let start: Pose
    let length: Double
    /// 0 for a straight.
    let radius: Double
    /// Positive to the left.
    let angle: Double

    private enum CodingKeys: String, CodingKey {
        case start = "anfang"
        case length = "laengeMm"
        case radius = "radiusMm"
        case angle = "winkelGrad"
    }

    init(start: Pose, length: Double, radius: Double, angle: Double) {
        self.start = start
        self.length = length
        self.radius = radius
        self.angle = angle
    }

    var mirrored: TrackLine {
        TrackLine(start: start.mirrored, length: length, radius: radius, angle: -angle)
    }

    private var isArc: Bool { radius > 0 && angle != 0 }
    private var side: Double { angle > 0 ? 1 : -1 }
    private var centre: CGPoint {
        CGPoint(
            x: start.x - side * radius * sin(start.radians), y: start.y + side * radius * cos(start.radians))
    }

    /// The pose after a part of the way, from 0 to 1.
    func pose(at part: Double) -> Pose {
        guard isArc else {
            return Pose(
                x: start.x + cos(start.radians) * length * part, y: start.y + sin(start.radians) * length * part,
                degrees: start.degrees)
        }
        let degrees = start.degrees + angle * part
        let radians = degrees * .pi / 180
        return Pose(
            x: centre.x + side * radius * sin(radians), y: centre.y - side * radius * cos(radians), degrees: degrees)
    }

    func add(to path: inout Path) {
        path.move(to: start.point)
        if isArc {
            path.addRelativeArc(
                center: centre, radius: radius, startAngle: .degrees(start.degrees - side * 90),
                delta: .degrees(angle))
        } else {
            path.addLine(to: pose(at: 1).point)
        }
    }

    /// The line as points, close enough for a finger or a mouse.
    var points: [CGPoint] {
        let steps = isArc ? max(Int(min(abs(angle), 360) / 5), 2) : 1
        return (0...steps).map { pose(at: Double($0) / Double(steps)).point }
    }
}

enum PlanGeometry {
    /// Which cell of a grid of 4 mm a place is in. `Int` alone would stop the
    /// application at a number it cannot hold.
    static func cell(_ millimetres: Double) -> Int {
        Int(max(-1e12, min(1e12, millimetres / 4)).rounded())
    }

    static func distance(_ point: CGPoint, _ a: CGPoint, _ b: CGPoint) -> Double {
        let (dx, dy) = (b.x - a.x, b.y - a.y)
        let square = dx * dx + dy * dy
        let part = square > 0 ? min(max(((point.x - a.x) * dx + (point.y - a.y) * dy) / square, 0), 1) : 0
        return hypot(point.x - a.x - part * dx, point.y - a.y - part * dy)
    }

    static func distance(_ point: CGPoint, _ line: [CGPoint]) -> Double {
        zip(line, line.dropFirst()).map { distance(point, $0, $1) }.min() ?? .infinity
    }

    /// The two open ends somebody most likely wants to join: the closest pair
    /// that looks at each other.
    static func likelyGap(_ ends: [TrackEnd]) -> (TrackEnd, TrackEnd)? {
        var best: (TrackEnd, TrackEnd)?
        var least = Double.infinity
        for (index, one) in ends.enumerated() {
            for other in ends[(index + 1)...] {
                let (dx, dy) = (other.pose.x - one.pose.x, other.pose.y - one.pose.y)
                let isAhead = cos(one.pose.radians) * dx + sin(one.pose.radians) * dy >= 0
                let isAheadOfOther = cos(other.pose.radians) * dx + sin(other.pose.radians) * dy <= 0
                let distance = hypot(dx, dy) + (isAhead && isAheadOfOther && one.segment != other.segment ? 0 : 1e6)
                if distance < least { (best, least) = ((one, other), distance) }
            }
        }
        return best
    }

    static func bounds(_ points: some Sequence<CGPoint>) -> CGRect? {
        var box: CGRect?
        for point in points {
            let spot = CGRect(origin: point, size: .zero)
            box = box.map { $0.union(spot) } ?? spot
        }
        return box
    }
}

/// Which part of the plan is on screen, and how large.
struct Viewport: Equatable {
    /// Points per millimetre.
    var scale: Double = 0.4
    /// Where the origin of the plan lies on screen.
    var origin = CGPoint(x: 80, y: 300)

    static let range = 0.02...4.0

    var transform: CGAffineTransform {
        CGAffineTransform(a: scale, b: 0, c: 0, d: -scale, tx: origin.x, ty: origin.y)
    }

    func screen(_ point: CGPoint) -> CGPoint { point.applying(transform) }
    func plan(_ point: CGPoint) -> CGPoint {
        CGPoint(x: (point.x - origin.x) / scale, y: (origin.y - point.y) / scale)
    }

    mutating func pan(_ x: Double, _ y: Double) {
        origin.x += x
        origin.y += y
    }

    /// What lies under `point` stays under it.
    mutating func zoom(by factor: Double, around point: CGPoint) {
        let fixed = plan(point)
        scale = min(max(scale * factor, Self.range.lowerBound), Self.range.upperBound)
        origin = CGPoint(x: point.x - fixed.x * scale, y: point.y + fixed.y * scale)
    }

    static func fitting(_ box: CGRect, in size: CGSize, margin: Double = 48, largest: Double = 1) -> Viewport {
        let width = max(size.width - 2 * margin, 40)
        let height = max(size.height - 2 * margin, 40)
        let wanted = min(width / max(box.width, 1), height / max(box.height, 1), largest)
        let scale = min(max(wanted, range.lowerBound), range.upperBound)
        return Viewport(
            scale: scale,
            origin: CGPoint(x: size.width / 2 - box.midX * scale, y: size.height / 2 + box.midY * scale))
    }
}
