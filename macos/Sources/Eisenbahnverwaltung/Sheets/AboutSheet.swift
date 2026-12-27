import SwiftUI

/// What is this, which version do I have, may I use it, what is inside?
struct AboutSheet: View {
    @Environment(AppModel.self) private var app
    /// Where licence and bill of materials lie. Another place in tests.
    var resources = Bundle.main.resourceURL
    @State private var summary: CollectionSummary?

    /// „macOS 15.6.1“: the second question on the phone, after the version.
    private static var system: String {
        let version = ProcessInfo.processInfo.operatingSystemVersion
        let patch = version.patchVersion > 0 ? ".\(version.patchVersion)" : ""
        return "macOS \(version.majorVersion).\(version.minorVersion)\(patch)"
    }

    var body: some View {
        SheetFrame(
            title: t("Über die Eisenbahnverwaltung"),
            subtitle: t("Fassung, Lizenz und woraus die Anwendung besteht."), width: 600, height: 620
        ) {
            HStack(alignment: .top, spacing: Space.huge) {
                Image(nsImage: NSApplication.shared.applicationIconImage).resizable()
                    .frame(width: 72, height: 72).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: Space.small) {
                    Text(verbatim: "Eisenbahnverwaltung").text(.title)
                    if let info = app.info {
                        Text(t("Fassung {fassung}", ["fassung": info.version])).textSelection(.enabled)
                        Text(verbatim: "\(Self.system) · \(info.arch) · \(info.identifier)")
                            .text(.label).foregroundStyle(.secondary).textSelection(.enabled)
                    }
                    Text(verbatim: "© 2026 \(Licence.holder)").text(.label).foregroundStyle(.secondary)
                    if let page = Updates.releasesPage {
                        Link(t("Alle Fassungen auf GitHub"), destination: page)
                    }
                }
            }
            if let summary { Contents(summary: summary) }
            LicenceSection(licence: Licence(in: resources))
            ComponentsSection(resources: resources)
        } footer: {
            CloseButton()
        }
        .task {
            // Nothing instead of zeros: „0 records“ would be a statement.
            if app.workspace.isReady { summary = try? await app.kernel.summary() }
        }
    }
}

private struct Contents: View {
    let summary: CollectionSummary

    var body: some View {
        SectionHeading(title: t("Was darin steht")).padding(.top, Space.medium)
        HStack(alignment: .top, spacing: Space.huge) {
            Fact(label: t("Sammlungen"), value: String(summary.collections))
            Fact(label: t("Datensätze").capitalizedFirst, value: String(summary.items))
            Fact(label: t("Zuggarnituren"), value: String(summary.trains))
            Fact(label: t("Datenstand"), value: String(summary.schemaVersion))
        }
        Explanation(t("Der Papierkorb ist nicht mitgezählt."))
    }
}

private struct LicenceSection: View {
    let licence: Licence?

    var body: some View {
        SectionHeading(title: t("Lizenz")).padding(.top, Space.medium)
        Text(
            t("Diese Anwendung steht unter der {name}-Lizenz.", ["name": licence?.name ?? "MIT"]) + " "
                + t("Sie dürfen diese Anwendung benutzen, weitergeben und verändern. Eine Gewährleistung gibt es nicht.")
        )
        .fixedSize(horizontal: false, vertical: true)
        if let licence {
            DisclosureGroup(t("Lizenztext im Wortlaut")) {
                Text(licence.text).text(.label).monospaced().textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.top, Space.small)
            }
        }
    }
}

private struct ComponentsSection: View {
    let resources: URL?
    @State private var components: [Component] = []
    @State private var isLoaded = false
    @State private var search = ""

    private var found: [Component] {
        search.trimmed.isEmpty
            ? components
            : components.filter { "\($0.name) \($0.licence)".folded.contains(search.trimmed.folded) }
    }

    var body: some View {
        SectionHeading(title: t("Woraus sie besteht")).padding(.top, Space.medium)
            .task {
                components = await Self.load(resources)
                isLoaded = true
            }
        if components.isEmpty {
            if isLoaded { Text(t("Die Stückliste liegt dieser Fassung nicht bei.")).foregroundStyle(.secondary) }
        } else {
            Text(
                t(
                    "{anzahl} freie Bausteine anderer stecken in dieser Anwendung. Hier stehen sie mit Fassung und Lizenz.",
                    ["anzahl": components.count])
            )
            .fixedSize(horizontal: false, vertical: true)
            DisclosureGroup(t("Bausteine zeigen")) {
                TextField(t("Suchen …"), text: $search).textFieldStyle(.roundedBorder).padding(.top, Space.small)
                LazyVStack(alignment: .leading, spacing: Space.small) {
                    ForEach(found) { component in
                        HStack(alignment: .firstTextBaseline) {
                            Text(component.name)
                            Text(component.version).foregroundStyle(.secondary)
                            Spacer()
                            Text(component.licence).text(.label).foregroundStyle(.secondary)
                                .multilineTextAlignment(.trailing)
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
            }
        }
    }

    @concurrent
    private nonisolated static func load(_ folder: URL?) async -> [Component] { Component.load(in: folder) ?? [] }
}

extension String {
    /// Words that also stand inside sentences are lower case in English.
    fileprivate var capitalizedFirst: String { prefix(1).uppercased() + dropFirst() }
}
