import CoreImage
import Foundation
import SwiftUI
import Testing

@testable import Eisenbahnverwaltung

/// Settings, licence, local interface: whatever can run beside the other
/// suites. What swaps the collection stands in `AccessTests.Flow`.
@MainActor @Suite(.serialized) struct AccessTests {
    // MARK: Licence and components

    @Test func theLicenceNamesTheProjectAndNoPerson() throws {
        let licence = try #require(Licence(in: Repository.root))
        #expect(licence.name == "MIT")
        let holders = licence.text.split(separator: "\n").filter { $0.hasPrefix("Copyright") }
        #expect(holders == ["Copyright (c) 2026 \(Licence.holder)"])
        #expect(licence.text.hasSuffix("SOFTWARE."))
        #expect(Licence(in: Repository.root.appendingPathComponent("macos")) == nil)
    }

    /// As `cargo cyclonedx` writes it. `tools/bundle.sh` puts the real one into
    /// the bundle.
    @Test func theBillOfMaterialsIsReadable() throws {
        let text = """
            {"bomFormat": "CycloneDX", "components": [
              {"type": "library", "name": "zip", "version": "2.1.0", "licenses": [{"expression": "MIT"}]},
              {"type": "library", "name": "aes", "version": "0.8.4", "licenses": [{"expression": "MIT OR Apache-2.0"}]},
              {"type": "library", "name": "aes", "version": "0.8.4", "licenses": [{"expression": "MIT OR Apache-2.0"}]},
              {"type": "library", "name": "eisenbahn-core", "version": "1.6.0", "licenses": [{"expression": "MIT"}]}]}
            """
        #expect(
            Component.parse(Data(text.utf8)) == [
                Component(name: "aes", version: "0.8.4", licence: "MIT OR Apache-2.0"),
                Component(name: "zip", version: "2.1.0", licence: "MIT"),
            ])
    }

    @Test func theBundleCarriesWhatTheWindowReads() throws {
        #expect(try Repository.text("tools/bundle.sh").contains("Resources/\(Component.file)"))
    }

    @Test func aMissingOrBrokenBillOfMaterialsIsNoError() {
        #expect(Component.load(in: Repository.root) == nil)
        #expect(Component.parse(Data("kaputt".utf8)) == nil)
    }

    // MARK: The code for the phone

    @Test func theQRCodeSaysWhatItShould() throws {
        let address = "otpauth://totp/M%C3%BCllers%20Anlage?secret=\(String(repeating: "A2", count: 16))&issuer=Eisenbahnverwaltung"
        let renderer = ImageRenderer(content: QRCodeView(text: address, side: 300))
        renderer.scale = 2
        let picture = CIImage(cgImage: try #require(renderer.cgImage))
        let detector = CIDetector(ofType: CIDetectorTypeQRCode, context: nil)
        let read = detector?.features(in: picture).compactMap { ($0 as? CIQRCodeFeature)?.messageString }
        #expect(read == [address])
    }

    @Test func theKeyIsShownInGroups() {
        #expect("ABCDEFGHIJ".inGroupsOfFour == "ABCD EFGH IJ")
        #expect("".inGroupsOfFour == "")
    }

    // MARK: Typing at once

    @Test func theFirstFieldHasTheKeyboard() async throws {
        let app = AppModel(kernel: try RealKernel.shared.get())
        let model = ProfilesModel(app: app, mustChoose: false)
        let profile = Profile(slug: "a", name: "A")
        let views: [(String, AnyView)] = [
            ("unlock", AnyView(UnlockView())),
            ("code", AnyView(ProfileQuestionSheet(model: model, question: .code(profile)))),
            (
                "setup",
                AnyView(
                    ProfileQuestionSheet(
                        model: model, question: .turnOn(profile, SecondFactorProposal(base32: "AAAA", adresse: "x"))))
            ),
            ("lock", AnyView(LockSheet(model: LockModel(app: app)))),
            ("remove lock", AnyView(RemoveLockSheet(model: LockModel(app: app)))),
        ]
        for (name, view) in views {
            let window = NSWindow(
                contentRect: CGRect(x: -4000, y: 0, width: 800, height: 600), styleMask: .titled, backing: .buffered,
                defer: false)
            window.isReleasedWhenClosed = false
            window.contentView = NSHostingView(rootView: view.environment(app))
            window.orderFrontRegardless()
            #expect(await eventually { window.firstResponder is NSText }, "\(name)")
            window.close()
        }
    }

    // MARK: Recovery codes

    @Test func savedCodesAreForTheUserOnly() throws {
        let codes = RecoveryCodes(codes: ["abcd-efgh", "jkmn-pqrs"], purpose: .profile(name: "Vater"))
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("\(UUID().uuidString).txt")
        defer { try? FileManager.default.removeItem(at: file) }
        try codes.save(to: file.path)
        let text = try String(contentsOf: file, encoding: .utf8)
        #expect(text.contains("Vater") && text.contains("abcd-efgh\njkmn-pqrs\n"))
        let rights = try FileManager.default.attributesOfItem(atPath: file.path)[.posixPermissions] as? Int
        #expect(rights == 0o600)
        #expect(throws: UserError.self) { try codes.save(to: "/nirgendwo/codes.txt") }
        #expect(!Printing.pdf(codes.document).isEmpty)
    }

    // MARK: Updates

    @Test func everyAnswerOfTheUpdateSearchIsExplained() {
        func ask(_ status: Int, _ body: String = "", remaining: String? = nil) -> Updates.State {
            Updates.evaluate(
                status: status, data: Data(body.utf8), remaining: remaining, retryAfter: nil, current: "1.6.0")
        }
        #expect(ask(200, #"{"tag_name":"v1.6.0"}"#) == .current)
        #expect(ask(404) == .nothingPublished)
        #expect(ask(503) == .noNetwork)
        #expect(ask(403) == .refused(tooManyRequests: false))
        #expect(ask(403, remaining: "0") == .refused(tooManyRequests: true))
        guard case .available("1.10.0", _) = ask(200, #"{"tag_name":"v1.10.0"}"#) else {
            Issue.record("a newer version was not recognised")
            return
        }
        let states: [Updates.State] = [
            .off, .checking, .current, .noNetwork, .nothingPublished, .refused(tooManyRequests: true),
            .refused(tooManyRequests: false), ask(200, #"{"tag_name":"v1.10.0"}"#),
        ]
        let sentences = states.map { $0.explanation(current: "1.6.0") }
        #expect(Set(sentences).count == states.count)
        #expect(!sentences.contains { $0.contains("{") })
    }

    // MARK: Appearance

    @Test func theAppearanceIsRemembered() throws {
        let app = AppModel(kernel: try RealKernel.shared.get())
        let before = app.appearance
        defer { app.appearance = before }
        app.appearance = .dark
        #expect(AppModel(kernel: app.kernel).appearance == .dark)
        app.appearance = .system
        #expect(AppModel(kernel: app.kernel).appearance == .system)
    }

    // MARK: Captions

    @Test func aCaptionChangesAndComesBack() async throws {
        let workspace = WorkspaceModel(kernel: try RealKernel.shared.get())
        await workspace.start()
        let model = CaptionsModel(workspace: workspace)
        await model.load()
        let field = "train_class"
        let shipped = model.shippedCaption(field)
        #expect(!shipped.isEmpty && shipped != field)
        #expect(Fields.all.allSatisfy { model.shipped[$0.name] != nil })
        #expect(model.own(field) == "")

        await model.set(field, to: " Klasse des Wagens ")
        #expect(model.activity.error == nil)
        #expect(model.own(field) == "Klasse des Wagens")
        #expect(workspace.caption(field) == "Klasse des Wagens")
        #expect(model.shippedCaption(field) == shipped)

        await model.set(field, to: "")
        #expect(model.own(field) == "")
        #expect(workspace.caption(field) == shipped)

        // Typing the shipped one means the shipped one, translated and all.
        await model.set(field, to: "Klasse")
        await model.set(field, to: shipped)
        #expect(model.own(field) == "")
    }

    // MARK: The local interface

    @Test func theInterfaceOpensAndShutsWithTheSmallerRight() async throws {
        let model = InterfaceModel(kernel: try RealKernel.shared.get())
        await model.load()
        #expect(model.activity.error == nil)
        #expect(!model.isOn && model.key == nil)
        let commands = try #require(model.commands)
        #expect(commands.lesend.contains("item_search") && commands.schreibend.contains("item_update"))

        // Not 4711: the application itself may be running on this Mac.
        model.port = "80"
        #expect(model.portProblem != nil)
        await model.applyPort()
        #expect(model.state?.port != 80)
        model.port = String(Int.random(in: 40000...60000))
        #expect(model.portProblem == nil && model.portIsChanged)
        await model.applyPort()
        #expect(model.activity.error == nil && !model.portIsChanged)

        await model.turn(on: true)
        #expect(model.activity.error == nil)
        #expect(model.isOn && model.state?.mayWrite == false && model.state?.hatKennwort == true)
        let first = try #require(model.key)
        #expect(!first.isEmpty)
        let port = try #require(model.state?.port)
        #expect(model.address("mcp") == "http://127.0.0.1:\(port)/mcp")

        await model.allowWriting(true)
        #expect(model.state?.mayWrite == true)
        await model.allowWriting(false)
        #expect(model.state?.mayWrite == false)

        await model.renewKey()
        #expect(model.key != nil && model.key != first)
        model.forgetKey()
        #expect(model.key == nil)

        await model.turn(on: false)
        #expect(!model.isOn && model.key == nil && model.state?.hatKennwort == false)
    }
}
