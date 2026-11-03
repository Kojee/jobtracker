import Foundation
import JobTrackerCore

print("coreVersion() = \(coreVersion())")

let dir = FileManager.default.temporaryDirectory
    .appendingPathComponent("jobtracker-spike-\(UUID().uuidString)")
do {
    let core = try Core.open(dataDir: dir.path)
    print("Core.open(dataDir: \(dir.path)) -> \(core)")
    let files = try FileManager.default.contentsOfDirectory(atPath: dir.path)
    print("data dir now contains: \(files.sorted())")
    // A stub call: package 14 has not implemented it, so the Rust side panics. UniFFI turns the panic into a
    // Swift error (InternalError / rustPanic) instead of aborting; show that here.
    do {
        _ = try core.listCompanies()
    } catch {
        print("listCompanies() stub -> \(type(of: error)): \(error)")
    }
    // A typed error from Rust: CoreError.Failed (flat error, message only).
    do {
        _ = try Core.open(dataDir: "/dev/null/not-a-dir")
    } catch let e as CoreError {
        print("Core.open(bad path) -> CoreError: \(e)")
    }
} catch {
    print("Core.open failed: \(error)")
    exit(1)
}
