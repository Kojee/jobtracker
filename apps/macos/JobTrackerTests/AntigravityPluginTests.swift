import XCTest
@testable import JobTracker

final class AntigravityPluginTests: XCTestCase {
    private var root: URL!
    private var home: URL { root.appendingPathComponent("home") }
    private var source: URL { root.appendingPathComponent("plugin/antigravity/jobtracker") }

    override func setUpWithError() throws {
        root = FileManager.default.temporaryDirectory.appendingPathComponent("agy-\(UUID().uuidString)")
        try write("plugin.json", "{\"name\":\"jobtracker\"}")
        try write("skills/scan/SKILL.md", "scan v2")
    }

    override func tearDownWithError() throws {
        try? FileManager.default.removeItem(at: root)
    }

    private func write(_ path: String, _ text: String, under base: URL? = nil) throws {
        let url = (base ?? source).appendingPathComponent(path)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(text.utf8).write(to: url)
    }

    func testStatusFollowsTheInstalledCopy() throws {
        XCTAssertEqual(AntigravityPlugin.status(source: source, home: home), .noAntigravity)
        try FileManager.default.createDirectory(at: home.appendingPathComponent(".gemini"),
                                                withIntermediateDirectories: true)
        XCTAssertEqual(AntigravityPlugin.status(source: source, home: home), .notInstalled)

        try AntigravityPlugin.install(source: source, home: home)
        XCTAssertEqual(AntigravityPlugin.status(source: source, home: home), .current)

        try write("skills/scan/SKILL.md", "scan v3")
        XCTAssertEqual(AntigravityPlugin.status(source: source, home: home), .outdated)
    }

    func testInstallReplacesAnOlderCopyAndDropsRemovedFiles() throws {
        let dest = AntigravityPlugin.destination(home: home)
        try write("plugin.json", "old", under: dest)
        try write("skills/gone/SKILL.md", "removed in this version", under: dest)

        try AntigravityPlugin.install(source: source, home: home)

        XCTAssertEqual(try String(contentsOf: dest.appendingPathComponent("plugin.json"), encoding: .utf8),
                       "{\"name\":\"jobtracker\"}")
        XCTAssertFalse(FileManager.default.fileExists(atPath: dest.appendingPathComponent("skills/gone").path))
        XCTAssertEqual(AntigravityPlugin.status(source: source, home: home), .current)
    }

    func testTerminalCommandCopiesTheBundledFolder() {
        XCTAssertEqual(ConnectSnippets.antigravityInstallCommand(pluginPath: "/Applications/JobTracker.app/Contents/Resources/plugin"),
                       "mkdir -p ~/.gemini/config/plugins && cp -R "
                       + "/Applications/JobTracker.app/Contents/Resources/plugin/antigravity/jobtracker "
                       + "~/.gemini/config/plugins/")
        XCTAssertTrue(ConnectSnippets.antigravityInstallCommand(pluginPath: "/My Apps/plugin")
            .contains("'/My Apps/plugin/antigravity/jobtracker'"))
    }
}
