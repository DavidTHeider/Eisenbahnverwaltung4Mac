/// The commands of the track plan.
extension Kernel {
    func trackLibrary() async throws -> [TrackSystem] { try await call("track_library") }
    func plan(_ layout: Int) async throws -> TrackPlan { try await call("plan_view", ["layoutId": layout]) }
    func planCollectionTracks(_ layout: Int) async throws -> [CollectionTrack] {
        try await call("plan_collection_tracks", ["layoutId": layout])
    }
    func planPath(_ layout: Int, _ ids: [Int]) async throws -> PlanPath? {
        try await call("plan_path", ["layoutId": layout, "ids": ids])
    }
    func planFindings(_ layout: Int) async throws -> [PlanFinding] {
        try await call("plan_check", ["layoutId": layout])
    }
    func planParts(_ layout: Int) async throws -> [PlanPart] { try await call("plan_parts", ["layoutId": layout]) }

    /// At an open end, or freely; without either, on free ground.
    func planPlace(
        _ layout: Int, _ pieces: [JSONValue], at end: EndRef? = nil, pose: Pose? = nil, ownEnd: Int = 0
    ) async throws -> [Int] {
        try await call(
            "plan_place",
            [
                "layoutId": layout, "at": end?.json ?? .null, "pose": pose?.json ?? .null, "myEnd": ownEnd,
                "pieces": JSONValue.array(pieces),
            ])
    }
    /// `snap`: the own end and the open end it is to meet exactly.
    func planShift(
        _ layout: Int, ids: [Int], objects: [Int], _ movement: Movement, snap: (EndRef, EndRef)?
    ) async throws {
        try await run(
            "plan_shift",
            [
                "layoutId": layout, "ids": ids, "objectIds": objects, "movement": movement.json,
                "snap": snap.map { JSONValue.array([$0.0.json, $0.1.json]) } ?? .null,
            ])
    }
    func planDelete(_ layout: Int, ids: [Int], objects: [Int]) async throws {
        try await run("plan_delete", ["layoutId": layout, "ids": ids, "objectIds": objects])
    }
    func planDuplicate(_ layout: Int, ids: [Int], objects: [Int]) async throws -> PlanCopy {
        try await call("plan_duplicate", ["layoutId": layout, "ids": ids, "objectIds": objects])
    }
    func planMirror(_ layout: Int, ids: [Int]) async throws {
        try await run("plan_mirror", ["layoutId": layout, "ids": ids])
    }
    /// Holds the piece where it is joined and builds it in by its next end.
    func planTurn(_ layout: Int, _ id: Int) async throws {
        try await run("plan_turn", ["layoutId": layout, "segmentId": id])
    }
    /// Returns how many pieces moved along.
    func planExchange(_ layout: Int, _ id: Int, for piece: NewPiece) async throws -> Int {
        try await call("plan_exchange", ["layoutId": layout, "segmentId": id, "piece": piece.json])
    }
    func planSetHeights(_ layout: Int, ids: [Int], from: Double, to: Double) async throws {
        try await run("plan_set_heights", ["layoutId": layout, "ids": ids, "from": from, "to": to])
    }
    func planSetLabel(_ layout: Int, _ id: Int, _ label: String?) async throws {
        try await run("plan_set_label", ["layoutId": layout, "segmentId": id, "label": label])
    }
    func planSave(_ layout: Int, _ object: PlanObject) async throws -> PlanObject {
        try await call("plan_save_object", ["layoutId": layout, "object": object.json])
    }
    func planAdd(_ layout: Int, _ template: PlanTemplate, system: String, straights: Int) async throws -> [Int] {
        try await call(
            "plan_template",
            ["layoutId": layout, "system": system, "template": template.rawValue, "straights": straights])
    }

    func planFillings(_ layout: Int, system: String, from: EndRef, to: EndRef) async throws -> [GapFilling] {
        try await call(
            "plan_bridge", ["layoutId": layout, "system": system.json, "a": from.json, "b": to.json])
    }
    func planFlexFilling(_ layout: Int, from: EndRef, to: EndRef) async throws -> FlexFilling {
        try await call("plan_close_preview", ["layoutId": layout.json, "a": from.json, "b": to.json])
    }
    func planCloseWithFlex(_ layout: Int, from: EndRef, to: EndRef) async throws {
        try await run("plan_close", ["layoutId": layout.json, "a": from.json, "b": to.json])
    }

    func planClear(_ layout: Int) async throws { try await run("plan_clear", ["layoutId": layout]) }
    func planUndo(_ layout: Int) async throws -> PlanStepReport { try await call("plan_undo", ["layoutId": layout]) }
    func planRedo(_ layout: Int) async throws -> PlanStepReport { try await call("plan_redo", ["layoutId": layout]) }

    /// How many of a piece the user owns.
    func planSetStock(_ layout: Int, _ part: PlanPart, quantity: Int) async throws {
        try await run(
            "plan_set_stock",
            ["layoutId": layout, "article": part.article, "itemId": part.itemId, "quantity": quantity])
    }
    func planWish(_ layout: Int) async throws -> WishOutcome { try await call("plan_wish", ["layoutId": layout]) }
    func planAdoptionPreview(_ layout: Int) async throws -> AdoptionPreview {
        try await call("plan_adopt_preview", ["layoutId": layout])
    }
    func planAdopt(_ layout: Int, installed: Bool) async throws {
        try await run(
            "plan_adopt", ["layoutId": layout, "mode": installed ? "AlsVerbaut" : "AlsVorgesehen"])
    }

    func planExport(_ layout: Int, to path: String) async throws {
        try await run("plan_export", ["layoutId": layout, "path": path])
    }
    func planExportDrawing(_ layout: Int, to path: String) async throws {
        try await run("plan_export_svg", ["layoutId": layout, "path": path])
    }
    func planExportParts(_ layout: Int, to path: String) async throws {
        try await run("plan_export_csv", ["layoutId": layout, "path": path])
    }
    func planPreviewImport(_ layout: Int, from path: String) async throws -> PlanFilePreview {
        try await call("plan_import_preview", ["layoutId": layout, "path": path])
    }
    func planImport(_ layout: Int, from path: String) async throws {
        try await run("plan_import", ["layoutId": layout, "path": path])
    }
}
