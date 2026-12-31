// swift-tools-version: 5.10
import PackageDescription

// The engine is a library made by Cargo (macos/bundle.py builds both). DESKLINK_ENGINE is the folder it is in.
let engine = Context.environment["DESKLINK_ENGINE"] ?? "../engine/target/release"

let package = Package(
    name: "DeskLink",
    platforms: [.macOS(.v14)],
    targets: [
        // The engine's six functions, as C.
        .target(name: "CDeskLink"),
        // What the engine says and everything that can be worked out without a window: tested without the engine.
        .target(name: "DeskLinkModel"),
        .executableTarget(
            name: "DeskLink",
            dependencies: ["CDeskLink", "DeskLinkModel"],
            linkerSettings: [
                .unsafeFlags(["-L\(engine)", "-Xlinker", "-rpath", "-Xlinker", "@executable_path/../Frameworks"]),
                .linkedLibrary("desklink_engine"),
            ]
        ),
        .testTarget(name: "DeskLinkModelTests", dependencies: ["DeskLinkModel"]),
    ]
)
