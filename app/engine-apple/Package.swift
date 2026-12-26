// swift-tools-version: 6.1
// The Apple engine of ScoutVision: AetherEngine behind the C functions of docs/CONTRACT.md.
// Built as a dynamic library for the Rust shell.
import PackageDescription

let package = Package(
    name: "PlayerBridge",
    platforms: [.macOS("14.4")],
    products: [.library(name: "PlayerBridge", type: .dynamic, targets: ["PlayerBridge"])],
    dependencies: [
        // Pinned to an exact version: the engine changes its interface often.
        // The two object audio traits only add code. A film uses it when it is opened with `heights`.
        .package(
            url: "https://github.com/superuser404notfound/AetherEngine", exact: "7.85.0",
            traits: ["DolbyVisionFelCurves", "DolbyVisionStillReshaping", "TrueHDObjectAudio", "DTSXObjectAudio"]),
        // The engine's own FFmpeg, for what its probe leaves out: chapters, track titles and pixel shape.
        .package(url: "https://github.com/superuser404notfound/FFmpegBuild", exact: "4.2.2"),
    ],
    targets: [
        .target(name: "PlayerBridge", dependencies: [
            .product(name: "AetherEngine", package: "AetherEngine"),
            .product(name: "AetherFFmpegBuild", package: "FFmpegBuild"),
        ]),
    ]
)
