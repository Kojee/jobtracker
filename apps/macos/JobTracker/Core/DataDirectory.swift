import Foundation

/// Where the app keeps its database, snapshots, documents and uploads.
enum DataDirectory {
    static let overrideKey = "JOBTRACKER_DATA_DIR"

    /// `JOBTRACKER_DATA_DIR` from the environment, else the same key as a launch argument / user default
    /// (`open JobTracker.app --args -JOBTRACKER_DATA_DIR /tmp/x`), else `~/Library/Application Support/JobTracker`.
    static func resolve(
        environment: [String: String] = ProcessInfo.processInfo.environment,
        defaults: UserDefaults = .standard
    ) -> String {
        if let dir = environment[overrideKey], !dir.isEmpty { return expand(dir) }
        if let dir = defaults.string(forKey: overrideKey), !dir.isEmpty { return expand(dir) }
        return defaultURL.path
    }

    static var defaultURL: URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent("Library/Application Support")
        return base.appendingPathComponent("JobTracker", isDirectory: true)
    }

    private static func expand(_ path: String) -> String {
        (path as NSString).expandingTildeInPath
    }
}

enum AppEnvironment {
    /// True inside the unit-test host: the app must not open the real data folder or start the server then.
    static var isRunningTests: Bool {
        ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] != nil
    }
}
