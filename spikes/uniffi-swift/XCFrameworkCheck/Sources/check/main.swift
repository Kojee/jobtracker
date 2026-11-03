import Foundation
import JobTrackerCore

let dir = FileManager.default.temporaryDirectory.appendingPathComponent("jobtracker-xcf-\(UUID().uuidString)")
let core = try Core.open(dataDir: dir.path)
print("xcframework: coreVersion() = \(coreVersion()), Core.open -> \(core)")
