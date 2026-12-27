import Observation

/// The door for other programs on this computer.
@MainActor @Observable
final class InterfaceModel {
    let kernel: Kernel
    let activity = Activity()

    private(set) var state: InterfaceState?
    private(set) var commands: InterfaceCommands?
    /// Comes from the core exactly once. Nobody can ask for it again.
    private(set) var key: String?
    /// What stands in the field. Applied on demand only: on the way from 4711
    /// to 5000 every key pressed would be a port of its own.
    var port = ""

    init(kernel: Kernel) { self.kernel = kernel }

    var isOn: Bool { state?.eingeschaltet ?? false }
    var portIsChanged: Bool { state.map { String($0.port) != port.trimmed } ?? false }
    var portProblem: String? {
        guard portIsChanged, validPort == nil else { return nil }
        return t("Bitte wählen Sie eine Zahl zwischen 1024 und 65535.")
    }
    private var validPort: Int? { Int(port.trimmed).flatMap { (1024...65535).contains($0) ? $0 : nil } }

    func address(_ path: String) -> String {
        state.map { "http://\($0.adresse):\($0.port)/\(path)" } ?? ""
    }

    func load() async {
        await activity.run { [self] in
            take(try await kernel.interfaceState())
            commands = try await kernel.interfaceCommands()
        }
    }

    /// Always with the smaller right. More is a decision of its own.
    func turn(on: Bool) async {
        key = nil
        let worked = await activity.run { [self] in
            if on { take(try await kernel.enableInterface(writing: false)) } else {
                take(try await kernel.disableInterface())
            }
        }
        // The switch shows what is, not what was wanted.
        if !worked { state = try? await kernel.interfaceState() }
    }

    func allowWriting(_ allowed: Bool) async {
        await activity.run { [self] in take(try await kernel.setInterfaceScope(writing: allowed)) }
    }

    func applyPort() async {
        guard portIsChanged, let validPort else { return }
        await activity.run { [self] in take(try await kernel.setInterfacePort(validPort)) }
    }

    func renewKey() async {
        await activity.run { [self] in take(try await kernel.renewInterfaceKey()) }
    }

    func forgetKey() { key = nil }

    private func take(_ fresh: InterfaceState) {
        state = fresh
        port = String(fresh.port)
    }

    private func take(_ fresh: InterfaceKey) {
        take(fresh.zustand)
        key = fresh.kennwort
    }
}
