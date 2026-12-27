import SwiftUI

/// Which end of which piece. 0 is its start, 1 the way straight on, 2 and 3
/// the branches.
struct EndRef: Decodable, Hashable, Sendable {
    let segment: Int
    let number: Int

    private enum CodingKeys: String, CodingKey {
        case segment = "segmentId"
        case number = "nummer"
    }

    init(_ segment: Int, _ number: Int) {
        self.segment = segment
        self.number = number
    }

    var json: JSONValue { ["segment_id": segment.json, "nummer": number.json] }
}

struct TrackEnd: Decodable, Equatable, Sendable, Identifiable {
    let segment: Int
    let number: Int
    /// Pointing away from the piece.
    let pose: Pose
    let height: Double

    private enum CodingKeys: String, CodingKey {
        case segment = "segmentId"
        case number = "nummer"
        case pose = "lage"
        case height = "hoeheMm"
    }

    var id: EndRef { EndRef(segment, number) }

    /// The tolerances of the core. Only for showing what is about to happen;
    /// what counts is worked out there.
    func meets(_ other: TrackEnd) -> Bool {
        guard segment != other.segment, pose.distance(to: other.pose) < 1, abs(height - other.height) < 1 else {
            return false
        }
        let turn = (pose.degrees - other.pose.degrees - 180).remainder(dividingBy: 360)
        return abs(turn) < 1
    }
}

/// The kinds of construction, spelled as in the core.
enum ShapeKind: String, CaseIterable, Identifiable, Sendable {
    case straight = "Gerade"
    case curve = "Bogen"
    case turnout = "Weiche"
    case curvedTurnout = "Bogenweiche"
    case threeWay = "Dreiwegweiche"
    case crossing = "Kreuzung"
    case doubleSlip = "Kreuzungsweiche"
    case flex = "Flex"
    case bufferStop = "Prellbock"

    var id: String { rawValue }

    @MainActor var label: String {
        switch self {
        case .straight: t("Gerade")
        case .curve: t("Bogen")
        case .turnout: t("Weiche")
        case .curvedTurnout: t("Bogenweiche")
        case .threeWay: t("Dreiwegweiche")
        case .crossing: t("Kreuzung")
        case .doubleSlip: t("Doppelkreuzungsweiche")
        case .flex: t("Flexgleis")
        case .bufferStop: t("Prellbock")
        }
    }

    var hasLength: Bool { self != .curve && self != .bufferStop }
    var hasRadius: Bool {
        switch self {
        case .curve, .turnout, .curvedTurnout, .threeWay, .flex: true
        default: false
        }
    }
    var hasAngle: Bool { self != .straight && self != .flex && self != .bufferStop }
    /// There is a left one and a right one.
    var hasSide: Bool { self == .curve || self == .turnout || self == .curvedTurnout }
}

/// Kind and dimensions of a piece.
struct TrackShape: Decodable, Equatable, Sendable {
    var kind: ShapeKind
    var length: Double = 0
    var radius: Double = 0
    /// Positive to the left.
    var angle: Double = 0

    init(kind: ShapeKind, length: Double = 0, radius: Double = 0, angle: Double = 0) {
        self.kind = kind
        self.length = length
        self.radius = radius
        self.angle = angle
    }

    init(from decoder: any Decoder) throws {
        let value = try JSONValue(from: decoder)
        let (name, sizes): (String?, [String: JSONValue]) =
            switch value {
            case .string(let name): (name, [:])
            case .object(let object):
                if let (name, inner) = object.first, case .object(let sizes) = inner { (name, sizes) } else { (nil, [:]) }
            default: (nil, [:])
            }
        guard let kind = name.flatMap(ShapeKind.init) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "shape"))
        }
        // With or without the conversion of names: a dictionary keeps its keys.
        func size(_ keys: String...) -> Double { keys.lazy.compactMap { sizes[$0]?.number }.first ?? 0 }
        self.init(
            kind: kind, length: size("laenge_mm", "laengeMm"), radius: size("radius_mm", "radiusMm"),
            angle: size("winkel_grad", "winkelGrad"))
    }

    var json: JSONValue {
        guard kind != .bufferStop else { return .string(kind.rawValue) }
        var sizes: [String: JSONValue] = [:]
        if kind.hasLength { sizes["laenge_mm"] = .number(length) }
        if kind.hasRadius { sizes["radius_mm"] = .number(radius) }
        if kind.hasAngle { sizes["winkel_grad"] = .number(angle) }
        return .object([kind.rawValue: .object(sizes)])
    }

    /// „Bogen rechts“ — what the piece is, without its dimensions.
    @MainActor var name: String {
        guard kind.hasSide, angle != 0 else { return kind.label }
        return "\(kind.label) \(angle > 0 ? t("links") : t("rechts"))"
    }

    /// „R 360 mm · 30°“.
    @MainActor var dimensions: String {
        var parts: [String] = []
        if kind.hasRadius, radius > 0 { parts.append("R \(Format.decimal(radius)) mm") }
        if kind.hasAngle, angle != 0 { parts.append("\(Format.decimal(abs(angle)))°") }
        if kind.hasLength, length > 0 { parts.append("\(Format.decimal(length)) mm") }
        return parts.joined(separator: " · ")
    }

    @MainActor var described: String {
        [name, dimensions].filter { !$0.isEmpty }.joined(separator: ", ")
    }
}

/// How high a piece lies at its two ends.
struct Heights: Decodable, Equatable, Sendable {
    let start: Double
    let end: Double

    private enum CodingKeys: String, CodingKey {
        case start = "anfangMm"
        case end = "endeMm"
    }

    var isLevel: Bool { start == 0 && end == 0 }
}

/// A piece in the plan.
struct PlanPiece: Decodable, Equatable, Sendable, Identifiable {
    let id: Int
    let pose: Pose
    let shape: TrackShape
    let height: Heights
    let lines: [TrackLine]
    let ends: [TrackEnd]
    let gradient: Double
    let itemId: Int?
    let name: String?
    let article: String?
    let label: String?

    private enum CodingKeys: String, CodingKey {
        case id, itemId, name, label
        case pose = "lage"
        case shape = "bauform"
        case height = "hoehe"
        case lines = "linien"
        case ends = "enden"
        case gradient = "steigungProzent"
        case article = "artikel"
    }

    /// The number on the box: „24130“ of „maerklin-c/24130“.
    var number: String? { article?.split(separator: "/").last.map(String.init) }

    @MainActor var title: String {
        [number, name ?? shape.name].compactMap(\.self).joined(separator: " · ")
    }
}

/// What else lies on the layout.
struct PlanObject: Decodable, Hashable, Sendable, Identifiable {
    enum Kind: String, Decodable, CaseIterable, Identifiable, Sendable {
        case plate = "platte"
        case platform = "bahnsteig"
        case building = "gebaeude"
        case tunnel
        case road = "strasse"
        case area = "flaeche"
        case text

        var id: String { rawValue }

        @MainActor var label: String {
            switch self {
            case .plate: t("Grundplatte")
            case .platform: t("Bahnsteig")
            case .building: t("Gebäude")
            case .tunnel: t("Tunnel")
            case .road: t("Straße")
            case .area: t("Fläche")
            case .text: t("Beschriftung")
            }
        }

        var symbol: String {
            switch self {
            case .plate: "rectangle"
            case .platform: "rectangle.split.1x2"
            case .building: "building.2"
            case .tunnel: "circle.bottomhalf.filled"
            case .road: "road.lanes"
            case .area: "tree"
            case .text: "textformat"
            }
        }

        /// Millimetres, for something of the usual size in H0.
        var usualSize: CGSize {
            switch self {
            case .plate: CGSize(width: 2000, height: 1000)
            case .platform: CGSize(width: 600, height: 60)
            case .building: CGSize(width: 200, height: 120)
            case .tunnel: CGSize(width: 500, height: 200)
            case .road: CGSize(width: 800, height: 80)
            case .area: CGSize(width: 400, height: 300)
            case .text: CGSize(width: 300, height: 50)
            }
        }
    }

    /// Missing until it is stored.
    var id: Int?
    var kind: Kind
    /// The centre.
    var x: Double
    var y: Double
    var width: Double
    var depth: Double
    var degrees: Double
    var text: String?

    private enum CodingKeys: String, CodingKey {
        case id, text
        case kind = "art"
        case x = "xMm"
        case y = "yMm"
        case width = "breiteMm"
        case depth = "tiefeMm"
        case degrees = "drehungGrad"
    }

    static func new(_ kind: Kind, at centre: CGPoint) -> PlanObject {
        let size = kind.usualSize
        return PlanObject(
            id: nil, kind: kind, x: centre.x, y: centre.y, width: size.width, depth: size.height, degrees: 0, text: nil)
    }

    var json: JSONValue {
        [
            "id": id.json, "art": .string(kind.rawValue), "x_mm": .number(x), "y_mm": .number(y),
            "breite_mm": .number(width), "tiefe_mm": .number(depth), "drehung_grad": .number(degrees),
            "text": text.json,
        ]
    }

    var pose: Pose { Pose(x: x, y: y, degrees: degrees) }

    func moved(_ movement: Movement) -> PlanObject {
        let pose = movement.apply(pose)
        var copy = self
        copy.x = pose.x
        copy.y = pose.y
        copy.degrees = pose.degrees
        return copy
    }

    /// From the coordinates of the object, centre at zero, into the plan.
    var transform: CGAffineTransform {
        CGAffineTransform(translationX: x, y: y).rotated(by: degrees * .pi / 180)
    }

    var corners: [CGPoint] {
        [(-1.0, -1.0), (1, -1), (1, 1), (-1, 1)].map { x, y in
            CGPoint(x: x * width / 2, y: y * depth / 2).applying(transform)
        }
    }

    func contains(_ point: CGPoint, tolerance: Double = 0) -> Bool {
        let local = point.applying(transform.inverted())
        return abs(local.x) <= width / 2 + tolerance && abs(local.y) <= depth / 2 + tolerance
    }
}

struct PlanHistory: Decodable, Equatable, Sendable {
    let back: Int
    let forward: Int
    let nextBack: String?
    let nextForward: String?

    private enum CodingKeys: String, CodingKey {
        case back = "zurueck"
        case forward = "vor"
        case nextBack = "naechsterZurueck"
        case nextForward = "naechsterVor"
    }
}

/// Everything the drawing shows.
struct TrackPlan: Decodable, Equatable, Sendable {
    let pieces: [PlanPiece]
    let objects: [PlanObject]
    let openEnds: [TrackEnd]
    let isClosed: Bool
    let length: Double
    let history: PlanHistory

    private enum CodingKeys: String, CodingKey {
        case pieces = "stuecke"
        case objects = "objekte"
        case openEnds = "offeneEnden"
        case isClosed = "geschlossen"
        case length = "gesamtlaengeMm"
        case history = "historie"
    }

    var isEmpty: Bool { pieces.isEmpty && objects.isEmpty }
}

struct TrackSystem: Decodable, Equatable, Sendable, Identifiable {
    let id: String
    let name: String
    let manufacturer: String
    let gauge: String
    let pieces: [LibraryPiece]

    private enum CodingKeys: String, CodingKey {
        case id = "kennung"
        case name
        case manufacturer = "hersteller"
        case gauge = "spurweite"
        case pieces = "stuecke"
    }
}

/// End number and place, as the library lists them.
struct NumberedPose: Decodable, Equatable, Sendable {
    let number: Int
    let pose: Pose

    init(number: Int, pose: Pose) {
        self.number = number
        self.pose = pose
    }

    init(from decoder: any Decoder) throws {
        var container = try decoder.unkeyedContainer()
        number = try container.decode(Int.self)
        pose = try container.decode(Pose.self)
    }
}

struct LibraryPiece: Decodable, Equatable, Sendable, Identifiable {
    let article: String
    let number: String
    let short: String
    let name: String
    let shape: TrackShape
    let lines: [TrackLine]
    let ends: [NumberedPose]

    private enum CodingKeys: String, CodingKey {
        case article = "artikel"
        case number = "nummer"
        case short = "kurz"
        case name
        case shape = "bauform"
        case lines = "linien"
        case ends = "enden"
    }

    var id: String { article }
}

/// A track piece of the user's own collection.
struct CollectionTrack: Decodable, Equatable, Sendable, Identifiable {
    let itemId: Int
    let name: String
    let manufacturer: String?
    let number: String?
    let shape: TrackShape
    let lines: [TrackLine]
    let ends: [NumberedPose]

    private enum CodingKeys: String, CodingKey {
        case itemId, name
        case manufacturer = "hersteller"
        case number = "nummer"
        case shape = "bauform"
        case lines = "linien"
        case ends = "enden"
    }

    var id: Int { itemId }
}

/// A piece that is about to be laid, wherever it comes from.
struct NewPiece: Equatable, Sendable, Identifiable {
    /// Unique among everything on offer; travels along when dragged.
    let id: String
    let number: String
    let short: String
    let name: String
    let shape: TrackShape
    var article: String?
    var itemId: Int?
    var isRight = false
    var lines: [TrackLine] = []
    var ends: [NumberedPose] = []

    /// The same curve, bent the other way.
    var toTheRight: NewPiece {
        var copy = NewPiece(
            id: id + "/r", number: number, short: short, name: name,
            shape: TrackShape(kind: shape.kind, length: shape.length, radius: shape.radius, angle: -shape.angle),
            article: article, itemId: itemId)
        copy.isRight = true
        copy.lines = lines.map(\.mirrored)
        copy.ends = ends.map { NumberedPose(number: $0.number, pose: $0.pose.mirrored) }
        return copy
    }

    var json: JSONValue {
        if let article { return ["artikel": .string(article), "rechts": .bool(isRight)] }
        // The shape already says which way it bends.
        return ["bauform": shape.json, "item_id": itemId.json]
    }

    /// Where the drawing sits around when it is dragged.
    var centre: CGPoint {
        PlanGeometry.bounds(lines.flatMap(\.points)).map { CGPoint(x: $0.midX, y: $0.midY) } ?? .zero
    }
}

extension NewPiece {
    init(_ piece: LibraryPiece) {
        self.init(
            id: piece.article, number: piece.number, short: piece.short, name: piece.name, shape: piece.shape,
            article: piece.article, lines: piece.lines, ends: piece.ends)
    }

    init(_ track: CollectionTrack) {
        self.init(
            id: "item/\(track.itemId)", number: track.number ?? "", short: "", name: track.name, shape: track.shape,
            itemId: track.itemId, lines: track.lines, ends: track.ends)
    }
}

/// Something the check noticed.
struct PlanFinding: Decodable, Equatable, Sendable, Identifiable {
    enum Kind: String, Decodable, Sendable {
        case openEnd = "offenes_ende"
        case smallGap = "kleine_luecke"
        case step = "hoehensprung"
        case steep = "steile_steigung"
        case overlap = "ueberschneidung"
        case offPlate = "neben_der_platte"
    }

    let kind: Kind
    let segments: [Int]
    let x: Double
    let y: Double
    let value: Double?

    private enum CodingKeys: String, CodingKey {
        case kind = "art"
        case segments = "segmente"
        case x = "xMm"
        case y = "yMm"
        case value = "wert"
    }

    var id: String { "\(kind.rawValue)-\(segments)-\(x)-\(y)" }

    /// An open end is normal while one is building; the rest is not.
    var isProblem: Bool { kind != .openEnd }

    @MainActor var text: String {
        let number = Format.decimal(value.map { ($0 * 10).rounded() / 10 })
        return switch kind {
        case .openEnd: t("Hier ist das Gleis zu Ende.")
        case .smallGap: t("Zwei Enden verfehlen sich um {n} mm.", ["n": number])
        case .step: t("Zwischen zwei Gleisen ist eine Stufe von {n} mm.", ["n": number])
        case .steep: t("{n} % Steigung — das schaffen viele Züge nicht.", ["n": number])
        case .overlap: t("Hier liegen zwei Gleise übereinander.")
        case .offPlate: t("Dieses Gleis ragt über die Grundplatte hinaus.")
        }
    }
}

/// Pieces that fill a gap.
struct GapFilling: Decodable, Equatable, Sendable, Identifiable {
    struct Piece: Decodable, Equatable, Sendable {
        let article: String
        let isRight: Bool

        private enum CodingKeys: String, CodingKey {
            case article = "artikel"
            case isRight = "rechts"
        }

        var json: JSONValue { ["artikel": .string(article), "rechts": .bool(isRight)] }
    }

    let pieces: [Piece]
    let gap: Double
    let angle: Double

    private enum CodingKeys: String, CodingKey {
        case pieces = "stuecke"
        case gap = "restlueckeMm"
        case angle = "restwinkelGrad"
    }

    var id: String { pieces.map { "\($0.article)\($0.isRight)" }.joined() }
}

/// The flexible track that would fit between two ends.
struct FlexFilling: Decodable, Equatable, Sendable {
    let shape: TrackShape
    let gap: Double
    let angle: Double

    private enum CodingKeys: String, CodingKey {
        case shape = "bauform"
        case gap = "restlueckeMm"
        case angle = "restwinkelGrad"
    }
}

/// One line of the parts list.
struct PlanPart: Decodable, Equatable, Sendable, Identifiable {
    let article: String?
    let itemId: Int?
    let manufacturer: String?
    let number: String?
    let name: String
    let shape: TrackShape
    let needed: Int
    let owned: Int
    let missing: Int
    let price: Double?
    let isOnWishList: Bool

    private enum CodingKeys: String, CodingKey {
        case itemId, name
        case article = "artikel"
        case manufacturer = "hersteller"
        case number = "nummer"
        case shape = "bauform"
        case needed = "gebraucht"
        case owned = "vorhanden"
        case missing = "fehlt"
        case price = "preis"
        case isOnWishList = "aufSuchliste"
    }

    var id: String { article ?? itemId.map { "item/\($0)" } ?? "\(shape)" }
}

struct WishOutcome: Decodable, Equatable, Sendable {
    let added: Int
    let alreadyThere: Int
    let withoutArticle: Int

    private enum CodingKeys: String, CodingKey {
        case added = "angelegt"
        case alreadyThere = "schonDa"
        case withoutArticle = "ohneArtikel"
    }
}

/// The line the chosen pieces form.
struct PlanPath: Decodable, Equatable, Sendable {
    let order: [Int]
    let start: TrackEnd?
    let end: TrackEnd?
    let length: Double
    let isClosed: Bool

    private enum CodingKeys: String, CodingKey {
        case order = "reihenfolge"
        case start = "anfang"
        case end = "ende"
        case length = "laengeMm"
        case isClosed = "geschlossen"
    }
}

struct PlanCopy: Decodable, Equatable, Sendable {
    let ids: [Int]
    let objectIds: [Int]
}

struct PlanStepReport: Decodable, Equatable, Sendable {
    let step: String
    private enum CodingKeys: String, CodingKey { case step = "schritt" }
}

struct PlanFilePreview: Decodable, Equatable, Sendable {
    let name: String
    let pieces: Int
    let known: Int
    let unknown: Int
    let unknownShapes: Int

    private enum CodingKeys: String, CodingKey {
        case name = "anlageInDatei"
        case pieces = "segmente"
        case known = "zuzuordnen"
        case unknown = "ohneDatensatz"
        case unknownShapes = "unbekannteBauform"
    }
}

struct AdoptionPreview: Decodable, Equatable, Sendable {
    struct Line: Decodable, Equatable, Sendable {
        /// Nil: the record comes into being along the way.
        let itemId: Int?
        let name: String
        let before: Int
        let after: Int
        let missing: Int

        private enum CodingKeys: String, CodingKey {
            case itemId, name
            case missing = "fehlt"
            case before = "vorher"
            case after = "nachher"
        }
    }

    let lines: [Line]
    private enum CodingKeys: String, CodingKey { case lines = "zeilen" }
}

/// The ready-made figures, spelled as in the core.
enum PlanTemplate: String, CaseIterable, Identifiable, Sendable {
    case circle = "kreis"
    case oval
    case passingLoop = "ausweichgleis"
    case siding = "abstellgleis"
    case doubleTrack = "zweigleisig"

    var id: String { rawValue }

    @MainActor var label: String {
        switch self {
        case .circle: t("Kreis")
        case .oval: t("Oval")
        case .passingLoop: t("Oval mit Ausweichgleis")
        case .siding: t("Oval mit Abstellgleis")
        case .doubleTrack: t("Zweigleisiges Oval")
        }
    }

    var symbol: String {
        switch self {
        case .circle: "circle"
        case .oval: "capsule"
        case .passingLoop: "arrow.triangle.branch"
        case .siding: "arrow.turn.down.right"
        case .doubleTrack: "circle.circle"
        }
    }
}
