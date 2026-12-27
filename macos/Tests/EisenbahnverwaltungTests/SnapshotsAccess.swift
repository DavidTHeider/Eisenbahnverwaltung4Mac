import SwiftUI

@testable import Eisenbahnverwaltung

/// For pictures with profiles in them, put a `profile.json` into the
/// folder `data` of the sample: `{"profile": [{"slug": "vater", "name": "Vater"}]}`.
extension Snapshots {
    static let access: [Picture] = [
        ("profile", CGSize(width: 920, height: 620), AnyView(ProfilesSheet(mustChoose: false))),
        ("profilwahl", CGSize(width: 860, height: 560), AnyView(ProfilesSheet(mustChoose: true))),
        ("aufschliessen", CGSize(width: 860, height: 560), AnyView(UnlockView())),
        ("faktor-ein", CGSize(width: 920, height: 700), AnyView(Asked(.turnOn(vater, proposal)))),
        ("faktor-aus", CGSize(width: 700, height: 420), AnyView(Asked(.turnOff(vater)))),
        ("faktor-code", CGSize(width: 700, height: 420), AnyView(Asked(.code(vater)))),
        ("codes", CGSize(width: 800, height: 640), AnyView(RecoveryCodesView(codes: codes) {})),
        ("codes-papier", PrintDocument.portrait, AnyView(codes.document.pages[0])),
        ("schloss", CGSize(width: 800, height: 640), AnyView(Locking { LockSheet(model: $0) })),
        ("schloss-weg", CGSize(width: 700, height: 420), AnyView(Locking { RemoveLockSheet(model: $0) })),
        ("einstellungen", settings, AnyView(SettingsView())),
        ("einstellungen-anzeige", settings, AnyView(DisplaySettings())),
        ("einstellungen-felder", settings, AnyView(WithApp { CaptionSettings(app: $0) })),
        ("einstellungen-kennwort", settings, AnyView(WithApp { LockSettings(app: $0) })),
        ("einstellungen-netz", settings, AnyView(WithApp { NetworkSettings(app: $0) })),
        ("einstellungen-schnittstelle", settings, AnyView(WithApp { OpenInterface(kernel: $0.kernel) })),
        ("einstellungen-ohne", settings, AnyView(NeedsCollection(isLocked: true))),
        ("ueber", CGSize(width: 920, height: 780), AnyView(AboutSheet(resources: resources))),
    ]

    private static let settings = CGSize(width: 900, height: 760)
    private static let vater = Profile(slug: "vater", name: "Vater")
    private static let proposal = SecondFactorProposal(
        base32: "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP",
        adresse: "otpauth://totp/Vater?secret=JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP&issuer=Eisenbahnverwaltung")
    private static let codes = RecoveryCodes(
        codes: (2...9).map { "abcd-efg\($0)" } + ["hjkm-npqr", "stuv-wxyz"], purpose: .collection)
    private static let resources = ProcessInfo.processInfo.environment["EBV_RESOURCES"].map { URL(fileURLWithPath: $0) }
}

private struct WithApp<Content: View>: View {
    @Environment(AppModel.self) private var app
    @ViewBuilder let content: (AppModel) -> Content

    var body: some View { content(app) }
}

private struct OpenInterface: View {
    @State private var model: InterfaceModel

    init(kernel: Kernel) { _model = State(initialValue: InterfaceModel(kernel: kernel)) }

    var body: some View {
        Form { InterfaceSections(model: model) }.formStyle(.grouped)
            .task {
                _ = try? await model.kernel.setInterfacePort(48211)
                await model.turn(on: true)
                model.port = "80"
            }
    }
}

private struct Asked: View {
    let question: ProfilesModel.Question

    init(_ question: ProfilesModel.Question) { self.question = question }

    var body: some View {
        WithApp { ProfileQuestionSheet(model: ProfilesModel(app: $0, mustChoose: false), question: question) }
    }
}

private struct Locking<Content: View>: View {
    @ViewBuilder let content: (LockModel) -> Content

    var body: some View { WithApp { content(LockModel(app: $0)) } }
}
