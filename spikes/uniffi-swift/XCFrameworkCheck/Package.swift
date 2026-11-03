// swift-tools-version:5.9
// Same as the parent package but consumes JobTrackerCoreFFI.xcframework as a binaryTarget, which is exactly
// how an Xcode app (or a local Swift package the app depends on) would pull the Rust core in.
// Run ../make-xcframework.sh first, then `swift run -c release check`.
import PackageDescription

let package = Package(
    name: "XCFrameworkCheck",
    platforms: [.macOS(.v13)],
    targets: [
        .binaryTarget(name: "JobTrackerCoreFFI", path: "../JobTrackerCoreFFI.xcframework"),
        .target(
            name: "JobTrackerCore",
            dependencies: ["JobTrackerCoreFFI"],
            path: "Sources/JobTrackerCore",
            linkerSettings: [
                .linkedFramework("Security"),
                .linkedFramework("SystemConfiguration"),
                .linkedFramework("CoreFoundation"),
            ]
        ),
        .executableTarget(name: "check", dependencies: ["JobTrackerCore"], path: "Sources/check"),
    ]
)
