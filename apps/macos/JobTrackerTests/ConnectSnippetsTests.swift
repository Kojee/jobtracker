import XCTest
@testable import JobTracker

final class ConnectSnippetsTests: XCTestCase {
    private let token = "a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6"
    private let port: UInt16 = 51234

    private func parse(_ json: String, file: StaticString = #filePath, line: UInt = #line) throws -> [String: Any] {
        let object = try JSONSerialization.jsonObject(with: Data(json.utf8))
        return try XCTUnwrap(object as? [String: Any], file: file, line: line)
    }

    private func server(_ json: String) throws -> [String: Any] {
        let root = try parse(json)
        let servers = try XCTUnwrap(root["mcpServers"] as? [String: Any])
        return try XCTUnwrap(servers["jobtracker"] as? [String: Any])
    }

    // MARK: substitution

    func testClaudeCodeMCPJSONFillsPortAndToken() throws {
        let s = try server(ConnectSnippets.claudeCodeMCPJSON(port: port, token: token))
        XCTAssertEqual(s["type"] as? String, "http")
        XCTAssertEqual(s["url"] as? String, "http://127.0.0.1:51234/mcp")
        XCTAssertEqual((s["headers"] as? [String: String])?["Authorization"], "Bearer \(token)")
    }

    func testCursorJSONFillsPortAndToken() throws {
        let s = try server(ConnectSnippets.cursorJSON(port: port, token: token))
        XCTAssertNil(s["type"])
        XCTAssertEqual(s["url"] as? String, "http://127.0.0.1:51234/mcp")
        XCTAssertEqual((s["headers"] as? [String: String])?["Authorization"], "Bearer \(token)")
    }

    func testClaudeDesktopUsesTheBridgeWithPortAndToken() throws {
        let s = try server(ConnectSnippets.claudeDesktopJSON(port: port, token: token))
        XCTAssertEqual(s["command"] as? String, "npx")
        XCTAssertEqual(s["args"] as? [String],
                       ["-y", "mcp-remote", "http://127.0.0.1:51234/mcp", "--header", "Authorization: Bearer \(token)"])
    }

    func testJSONSnippetsStayValidWithAwkwardTokens() throws {
        let weird = "to\"k\\en\n"
        for json in [ConnectSnippets.claudeCodeMCPJSON(port: port, token: weird),
                     ConnectSnippets.cursorJSON(port: port, token: weird)] {
            let s = try server(json)
            XCTAssertEqual((s["headers"] as? [String: String])?["Authorization"], "Bearer \(weird)")
        }
        let desktop = try server(ConnectSnippets.claudeDesktopJSON(port: port, token: weird))
        XCTAssertEqual((desktop["args"] as? [String])?.last, "Authorization: Bearer \(weird)")
    }

    func testGenericAndCommandSnippetsContainPortAndToken() {
        for text in [ConnectSnippets.genericHTTP(port: port, token: token),
                     ConnectSnippets.stdioBridgeCommand(port: port, token: token),
                     ConnectSnippets.claudeMCPAddCommand(port: port, token: token)] {
            XCTAssertTrue(text.contains("http://127.0.0.1:51234/mcp"), text)
            XCTAssertTrue(text.contains("'Authorization: Bearer \(token)'"), text)
            XCTAssertFalse(text.contains("47831"), text)
        }
        XCTAssertEqual(ConnectSnippets.claudeMCPAddCommand(port: port, token: token),
                       "claude mcp add --transport http jobtracker http://127.0.0.1:51234/mcp "
                           + "--header 'Authorization: Bearer \(token)'")
    }

    func testPluginCommandsQuotePathsWithSpaces() {
        XCTAssertEqual(ConnectSnippets.marketplaceAddCommand(pluginPath: "/Applications/JobTracker.app/Contents/Resources/plugin"),
                       "claude plugin marketplace add /Applications/JobTracker.app/Contents/Resources/plugin")
        XCTAssertEqual(ConnectSnippets.marketplaceAddCommand(pluginPath: "/Users/me/My Apps/plugin"),
                       "claude plugin marketplace add '/Users/me/My Apps/plugin'")
        XCTAssertEqual(ConnectSnippets.shellQuote("it's"), "'it'\\''s'")
        XCTAssertEqual(ConnectSnippets.pluginInstallCommand, "claude plugin install jobtracker@jobtracker")
    }

    func testURLs() {
        XCTAssertEqual(ConnectSnippets.baseURL(port: 47831), "http://127.0.0.1:47831")
        XCTAssertEqual(ConnectSnippets.mcpURL(port: 47831), "http://127.0.0.1:47831/mcp")
        XCTAssertEqual(ConnectValues(nil), ConnectValues.placeholder)
        let status = ServerStatus(running: true, port: port, token: token, mcpUrl: "http://127.0.0.1:51234/mcp")
        XCTAssertEqual(ConnectValues(status), ConnectValues(port: port, token: token))
    }

    // MARK: masking

    func testMaskKeepsFourCharactersAtEachEnd() {
        let masked = ConnectSnippets.mask(token)
        XCTAssertTrue(masked.hasPrefix("a1b2"))
        XCTAssertTrue(masked.hasSuffix("c5d6"))
        XCTAssertEqual(masked, "a1b2" + String(repeating: "•", count: 12) + "c5d6")
        XCTAssertFalse(masked.contains("e5f6"))
    }

    func testMaskCapsBulletsAndHandlesShortTokens() {
        XCTAssertEqual(ConnectSnippets.mask(""), "")
        XCTAssertEqual(ConnectSnippets.mask("short"), "•••••")
        XCTAssertEqual(ConnectSnippets.mask("12345678"), "••••••••")
        XCTAssertEqual(ConnectSnippets.mask("123456789"), "1234•6789")
        XCTAssertEqual(ConnectSnippets.mask(String(repeating: "x", count: 200)).count, 4 + 12 + 4)
    }

    // MARK: other helpers

    func testServerPortParsing() {
        XCTAssertEqual(ServerCard.parsePort("47831"), 47831)
        XCTAssertEqual(ServerCard.parsePort(" 1024 "), 1024)
        XCTAssertNil(ServerCard.parsePort("80"))
        XCTAssertNil(ServerCard.parsePort("70000"))
        XCTAssertNil(ServerCard.parsePort("abc"))
    }

    func testBundledFolderPrefersBundleThenEnvironment() throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("connect-tests-\(UUID().uuidString)")
        defer { try? fm.removeItem(at: root) }
        let bundle = root.appendingPathComponent("Resources")
        let repo = root.appendingPathComponent("repo/plugin")
        try fm.createDirectory(at: repo.appendingPathComponent(".claude-plugin"), withIntermediateDirectories: true)
        try Data("{}".utf8).write(to: repo.appendingPathComponent(".claude-plugin/plugin.json"))

        XCTAssertNil(BundledFolder.plugin.resolve(resourceURL: bundle, environment: [:]))
        XCTAssertEqual(BundledFolder.plugin.resolve(resourceURL: bundle, environment: ["JOBTRACKER_PLUGIN_DIR": repo.path])?.path,
                       repo.path)

        let bundled = bundle.appendingPathComponent("plugin/.claude-plugin")
        try fm.createDirectory(at: bundled, withIntermediateDirectories: true)
        try Data("{}".utf8).write(to: bundled.appendingPathComponent("plugin.json"))
        XCTAssertEqual(BundledFolder.plugin.resolve(resourceURL: bundle, environment: ["JOBTRACKER_PLUGIN_DIR": repo.path])?.path,
                       bundle.appendingPathComponent("plugin").path)
    }

    func testImportReportDecodes() throws {
        let report = try DjangoImportReport.decode(Fixtures.djangoImportReportJSON)
        XCTAssertEqual(report.tables["position"], .init(source: 515, imported: 515))
        XCTAssertEqual(report.filesCopied, 318)
        XCTAssertEqual(report.totalImported, 42 + 515 + 12 + 30)
        XCTAssertEqual(report.sortedTables.map(\.name), ["comment", "company", "document", "position"])
    }
}
