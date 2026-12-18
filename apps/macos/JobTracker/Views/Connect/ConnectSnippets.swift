import Foundation

/// Text the Connect screen shows and copies: install commands and MCP client configs with the real port and token
/// filled in. Pure functions, so they are unit-tested (`ConnectSnippetsTests`). The shapes follow `plugin/README.md`.
enum ConnectSnippets {
    /// MCP server name used in every client config (same as `plugin/.mcp.json`).
    static let serverName = "jobtracker"

    static func baseURL(port: UInt16) -> String { "http://127.0.0.1:\(port)" }
    static func mcpURL(port: UInt16) -> String { "\(baseURL(port: port))/mcp" }
    static func authorizationHeader(token: String) -> String { "Bearer \(token)" }

    // MARK: Claude Code plugin

    /// `claude plugin marketplace add <dir>` (shell-quoted).
    static func marketplaceAddCommand(pluginPath: String) -> String {
        "claude plugin marketplace add \(shellQuote(pluginPath))"
    }

    static let pluginInstallCommand = "claude plugin install jobtracker@jobtracker"

    /// The same two steps typed inside a Claude Code session.
    static func slashCommands(pluginPath: String) -> String {
        "/plugin marketplace add \(pluginPath)\n/plugin install jobtracker@jobtracker"
    }

    /// After replacing the app with a newer one: refresh Claude Code's copy of the plugin.
    static let pluginUpdateCommands = "claude plugin marketplace update jobtracker\n"
        + "claude plugin update jobtracker@jobtracker"

    /// When the update did not take: remove and install again (the token has to be entered again).
    static func pluginReinstallCommands(pluginPath: String) -> String {
        "claude plugin marketplace remove jobtracker\n\(marketplaceAddCommand(pluginPath: pluginPath))\n"
            + pluginInstallCommand
    }

    static let pluginRemoveCommands = "claude plugin uninstall jobtracker@jobtracker\n"
        + "claude plugin marketplace remove jobtracker"

    static let pluginConfigureCommand = "claude plugin configure jobtracker@jobtracker"

    /// Clears the "downloaded from the internet" mark from the app and the helpers inside it.
    static func removeQuarantineCommand(appPath: String) -> String {
        "xattr -dr com.apple.quarantine \(shellQuote(appPath))"
    }

    /// Project-level `.mcp.json` for a manual Claude Code setup (no plugin): the plugin's server with the values
    /// substituted. `type: "http"` is Claude Code's name for streamable HTTP.
    static func claudeCodeMCPJSON(port: UInt16, token: String) -> String {
        """
        {
          "mcpServers": {
            "\(serverName)": {
              "type": "http",
              "url": "\(json(mcpURL(port: port)))",
              "headers": { "Authorization": "\(json(authorizationHeader(token: token)))" }
            }
          }
        }
        """
    }

    /// `claude mcp add` one-liner for the same manual setup.
    static func claudeMCPAddCommand(port: UInt16, token: String) -> String {
        "claude mcp add --transport http \(serverName) \(mcpURL(port: port)) "
            + "--header \(shellQuote("Authorization: \(authorizationHeader(token: token))"))"
    }

    // MARK: other clients

    /// Claude Desktop (`~/Library/Application Support/Claude/claude_desktop_config.json`) launches stdio servers
    /// only, so it goes through the `mcp-remote` bridge mentioned in `plugin/README.md`.
    static func claudeDesktopJSON(port: UInt16, token: String) -> String {
        """
        {
          "mcpServers": {
            "\(serverName)": {
              "command": "npx",
              "args": [
                "-y", "mcp-remote", "\(json(mcpURL(port: port)))",
                "--header", "Authorization: \(json(authorizationHeader(token: token)))"
              ]
            }
          }
        }
        """
    }

    /// Cursor (`~/.cursor/mcp.json`) and most clients with an `mcpServers` block that speaks streamable HTTP.
    static func cursorJSON(port: UInt16, token: String) -> String {
        """
        {
          "mcpServers": {
            "\(serverName)": {
              "url": "\(json(mcpURL(port: port)))",
              "headers": { "Authorization": "\(json(authorizationHeader(token: token)))" }
            }
          }
        }
        """
    }

    /// The raw facts for any streamable-HTTP client, plus a curl smoke test.
    static func genericHTTP(port: UInt16, token: String) -> String {
        """
        Transport: streamable HTTP (stateless, JSON responses)
        URL:       \(mcpURL(port: port))
        Header:    Authorization: \(authorizationHeader(token: token))

        # smoke test: list the tools
        curl -s \(mcpURL(port: port)) \\
          -H \(shellQuote("Authorization: \(authorizationHeader(token: token))")) \\
          -H 'Content-Type: application/json' -H 'Accept: application/json, text/event-stream' \\
          -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}'
        """
    }

    /// Stdio-only clients: the `mcp-remote` bridge command line.
    static func stdioBridgeCommand(port: UInt16, token: String) -> String {
        "npx -y mcp-remote \(mcpURL(port: port)) --header "
            + shellQuote("Authorization: \(authorizationHeader(token: token))")
    }

    // MARK: Antigravity

    /// The Terminal way to do what the card's Install button does.
    static func antigravityInstallCommand(pluginPath: String) -> String {
        "mkdir -p ~/.gemini/config/plugins && cp -R "
            + "\(shellQuote(pluginPath + "/" + AntigravityPlugin.bundledSubpath)) ~/.gemini/config/plugins/"
    }

    // MARK: token masking

    /// `abcd••••••••wxyz`: the first and last four characters, the rest as bullets (at most 12, so the field keeps
    /// a stable width). Tokens of 8 characters or fewer are fully masked; an empty token stays empty.
    static func mask(_ token: String) -> String {
        guard !token.isEmpty else { return "" }
        let bullet: Character = "•"
        guard token.count > 8 else { return String(repeating: bullet, count: token.count) }
        let hidden = min(token.count - 8, 12)
        return String(token.prefix(4)) + String(repeating: bullet, count: hidden) + String(token.suffix(4))
    }

    // MARK: helpers

    /// Escape a string for the inside of a JSON string literal.
    static func json(_ s: String) -> String {
        var out = ""
        for scalar in s.unicodeScalars {
            switch scalar {
            case "\"": out += "\\\""
            case "\\": out += "\\\\"
            case "\n": out += "\\n"
            case "\r": out += "\\r"
            case "\t": out += "\\t"
            case let c where c.value < 0x20: out += String(format: "\\u%04x", c.value)
            default: out.unicodeScalars.append(scalar)
            }
        }
        return out
    }

    /// Single-quote for zsh/bash when the string holds anything beyond a safe set.
    static func shellQuote(_ s: String) -> String {
        let safe = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789/._-+:@=,%")
        if !s.isEmpty, s.unicodeScalars.allSatisfy({ safe.contains($0) }) { return s }
        return "'" + s.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }
}

/// The Antigravity plugin shipped inside the plugin folder (`plugin/antigravity/jobtracker`), and its installed copy
/// in `~/.gemini/config/plugins/jobtracker`. Antigravity keeps the token and port in its own settings, not in this
/// folder, so replacing the folder keeps them.
enum AntigravityPlugin {
    static let bundledSubpath = "antigravity/jobtracker"

    enum Status: Equatable {
        /// No `~/.gemini` folder: Antigravity has never run on this account.
        case noAntigravity
        case notInstalled
        /// Installed, but its files differ from this app's copy (an older app put it there, or it was edited).
        case outdated
        case current
    }

    static func source(pluginURL: URL?) -> URL? {
        pluginURL?.appendingPathComponent(bundledSubpath, isDirectory: true)
    }

    static func destination(home: URL = FileManager.default.homeDirectoryForCurrentUser) -> URL {
        home.appendingPathComponent(".gemini/config/plugins/jobtracker", isDirectory: true)
    }

    static func status(source: URL, home: URL = FileManager.default.homeDirectoryForCurrentUser,
                       fileManager: FileManager = .default) -> Status {
        let dest = destination(home: home)
        guard fileManager.fileExists(atPath: dest.appendingPathComponent("plugin.json").path) else {
            let gemini = home.appendingPathComponent(".gemini", isDirectory: true)
            return fileManager.fileExists(atPath: gemini.path) ? .notInstalled : .noAntigravity
        }
        return files(in: source, fileManager) == files(in: dest, fileManager) ? .current : .outdated
    }

    /// Replace the installed copy with this app's.
    static func install(source: URL, home: URL = FileManager.default.homeDirectoryForCurrentUser,
                        fileManager: FileManager = .default) throws {
        let dest = destination(home: home)
        try fileManager.createDirectory(at: dest.deletingLastPathComponent(), withIntermediateDirectories: true)
        if fileManager.fileExists(atPath: dest.path) { try fileManager.removeItem(at: dest) }
        try fileManager.copyItem(at: source, to: dest)
    }

    /// Relative path → contents of every file under `root`.
    private static func files(in root: URL, _ fileManager: FileManager) -> [String: Data] {
        let base = root.standardizedFileURL.path
        var out: [String: Data] = [:]
        let items = fileManager.enumerator(at: root, includingPropertiesForKeys: [.isRegularFileKey])
        while let url = items?.nextObject() as? URL {
            guard (try? url.resourceValues(forKeys: [.isRegularFileKey]))?.isRegularFile == true,
                  url.lastPathComponent != ".DS_Store" else { continue }
            out[String(url.standardizedFileURL.path.dropFirst(base.count))] = try? Data(contentsOf: url)
        }
        return out
    }
}

/// Folders shipped inside the app bundle (`plugin/`, `extension/`), with a development fallback.
enum BundledFolder: String, CaseIterable {
    case plugin, `extension`

    /// Environment variable pointing at the repo copy, used when the bundle lacks the folder (debug builds until
    /// `project.yml` copies them as resources).
    var environmentKey: String {
        switch self {
        case .plugin: "JOBTRACKER_PLUGIN_DIR"
        case .extension: "JOBTRACKER_EXTENSION_DIR"
        }
    }

    /// The marker file that proves the folder is the right one.
    var marker: String {
        switch self {
        case .plugin: ".claude-plugin/plugin.json"
        case .extension: "manifest.json"
        }
    }

    /// `Bundle.main.resourceURL/<name>` when it exists, else `$<environmentKey>`, else nil.
    func resolve(resourceURL: URL? = Bundle.main.resourceURL,
                 environment: [String: String] = ProcessInfo.processInfo.environment,
                 fileManager: FileManager = .default) -> URL? {
        var candidates: [URL] = []
        if let resourceURL { candidates.append(resourceURL.appendingPathComponent(rawValue, isDirectory: true)) }
        if let dir = environment[environmentKey], !dir.isEmpty {
            candidates.append(URL(fileURLWithPath: (dir as NSString).expandingTildeInPath, isDirectory: true))
        }
        return candidates.first { fileManager.fileExists(atPath: $0.appendingPathComponent(marker).path) }
    }
}
