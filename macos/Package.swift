// swift-tools-version: 6.2
import Foundation
import PackageDescription

// The Rust half is a static library built by cargo beforehand; `just build`
// and `just test` take care of the order.
let rust = Context.environment["EBV_RUST_LIB_DIR"] ?? "\(Context.packageDirectory)/../target/release"

let package = Package(
    name: "Eisenbahnverwaltung",
    platforms: [.macOS(.v15)],
    targets: [
        .systemLibrary(name: "CEisenbahn"),
        .executableTarget(
            name: "Eisenbahnverwaltung",
            dependencies: ["CEisenbahn"],
            linkerSettings: [
                .unsafeFlags(["-L\(rust)", "-leisenbahn_bridge"])
            ]
        ),
        .testTarget(name: "EisenbahnverwaltungTests", dependencies: ["Eisenbahnverwaltung"]),
    ],
    swiftLanguageModes: [.v6]
)
