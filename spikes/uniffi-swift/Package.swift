// swift-tools-version:5.9
// Minimal SwiftPM consumer of the UniFFI bindings. Run ./build.sh (it builds the Rust library, regenerates the
// bindings and copies them into Sources/), then `swift run spike`.
import Foundation
import PackageDescription

// Absolute path to the folder holding libjobtracker_ffi.a (only the .a, so the linker cannot pick the .dylib).
let rustLibDir = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
    .appendingPathComponent("../../target/debug/static-only").standardized.path

let package = Package(
    name: "UniffiSwiftSpike",
    platforms: [.macOS(.v13)],
    targets: [
        // C module exposing the generated header. module.modulemap is the generated JobTrackerCoreFFI.modulemap
        // plus `link "jobtracker_ffi"`, so anything importing it links the Rust static library.
        .systemLibrary(name: "JobTrackerCoreFFI", path: "Sources/JobTrackerCoreFFI"),
        // The generated Swift wrapper (`import JobTrackerCoreFFI` inside).
        .target(
            name: "JobTrackerCore",
            dependencies: ["JobTrackerCoreFFI"],
            path: "Sources/JobTrackerCore",
            linkerSettings: [
                .unsafeFlags(["-L", rustLibDir]),
                // System frameworks the Rust static lib pulls in (reqwest/native-tls, sysinfo-style calls).
                .linkedFramework("Security"),
                .linkedFramework("SystemConfiguration"),
                .linkedFramework("CoreFoundation"),
            ]
        ),
        .executableTarget(name: "spike", dependencies: ["JobTrackerCore"], path: "Sources/spike"),
    ]
)
