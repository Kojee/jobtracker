import AppKit
import SwiftUI

/// Values the agent cards fill into their snippets. `token` is the real token (copied); the code blocks display
/// the masked form unless the user revealed it.
struct ConnectValues: Equatable {
    var port: UInt16
    var token: String

    static let placeholder = ConnectValues(port: 47831, token: "<token>")

    init(port: UInt16, token: String) {
        self.port = port
        self.token = token
    }

    init(_ status: ServerStatus?) {
        if let status {
            self.init(port: status.port, token: status.token)
        } else {
            self = .placeholder
        }
    }

    var maskedToken: String { ConnectSnippets.mask(token) }
}

/// Shows where a bundled folder lives, or why it could not be found.
struct BundledFolderRow: View {
    let folder: BundledFolder
    let url: URL?

    var body: some View {
        if let url {
            HStack(alignment: .firstTextBaseline, spacing: Spacing.m) {
                Text("Folder")
                    .foregroundStyle(SemanticColor.textSecondary)
                    .frame(width: ConnectLayout.labelWidth, alignment: .leading)
                Text(url.path)
                    .font(TypeScale.monoSmall)
                    .textSelection(.enabled)
                    .lineLimit(1)
                    .truncationMode(.middle)
                Spacer(minLength: Spacing.s)
                Button("Reveal in Finder") { NSWorkspace.shared.activateFileViewerSelecting([url]) }
                    .controlSize(.small)
                CopyButton(text: url.path, label: "Copy path").controlSize(.small)
            }
        } else {
            Label("The \(folder.rawValue)/ folder is not bundled with this build. Set \(folder.environmentKey) "
                    + "to the repository's \(folder.rawValue)/ folder, or use the commands below with your own path.",
                  systemImage: "exclamationmark.triangle.fill")
                .font(TypeScale.secondary)
                .foregroundStyle(SemanticColor.warning)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}

// MARK: - Claude Code

struct ClaudeCodeCard: View {
    let values: ConnectValues
    let revealToken: Bool
    var pluginURL: URL? = BundledFolder.plugin.resolve()

    private var pluginPath: String { pluginURL?.path ?? "/path/to/plugin" }

    var body: some View {
        ConnectCard(title: "Connect Claude Code", systemImage: "terminal",
                    subtitle: "Install the Job Tracker plugin: it connects to this server and adds /scan, /match, "
                        + "/skills, /profile, /tailor and /prep.") {
            BundledFolderRow(folder: .plugin, url: pluginURL)
            ConnectStep(number: 1, title: "Add the plugin folder as a marketplace (in Terminal):") {
                CodeBlock(code: ConnectSnippets.marketplaceAddCommand(pluginPath: pluginPath))
            }
            ConnectStep(number: 2, title: "Install the plugin:") {
                CodeBlock(code: ConnectSnippets.pluginInstallCommand)
                Text("Inside Claude Code instead: /plugin marketplace add <folder>, then /plugin install "
                    + "jobtracker@jobtracker.")
                    .font(TypeScale.caption)
                    .foregroundStyle(SemanticColor.textSecondary)
            }
            ConnectStep(number: 3, title: "When the plugin is enabled, Claude Code asks for the token (kept in the "
                + "keychain) and the port. Paste these:") {
                VStack(alignment: .leading, spacing: Spacing.s) {
                    CopyableRow(label: "token", value: values.token,
                                display: revealToken ? values.token : values.maskedToken)
                    CopyableRow(label: "port", value: String(values.port))
                }
                Text("Change them later with /config or claude plugin configure jobtracker.")
                    .font(TypeScale.caption)
                    .foregroundStyle(SemanticColor.textSecondary)
            }
            ConnectStep(number: 4, title: "Restart Claude Code; /mcp should list jobtracker as connected.")
            DisclosureGroup("Manual setup without the plugin (.mcp.json)") {
                VStack(alignment: .leading, spacing: Spacing.s) {
                    Text("Put this in a project's .mcp.json (MCP tools only; the skills come with the plugin). "
                        + "It contains the token: keep it out of version control.")
                        .font(TypeScale.caption)
                        .foregroundStyle(SemanticColor.textSecondary)
                        .fixedSize(horizontal: false, vertical: true)
                    snippet { ConnectSnippets.claudeCodeMCPJSON(port: values.port, token: $0) }
                    Text("Or register it with the CLI:").font(TypeScale.caption)
                        .foregroundStyle(SemanticColor.textSecondary)
                    snippet { ConnectSnippets.claudeMCPAddCommand(port: values.port, token: $0) }
                }
                .padding(.top, Spacing.s)
            }
        }
    }

    private func snippet(_ make: (String) -> String) -> CodeBlock {
        CodeBlock(code: make(revealToken ? values.token : values.maskedToken), copyText: make(values.token))
    }
}

// MARK: - Other MCP clients

struct MCPClientsCard: View {
    enum Client: String, CaseIterable, Identifiable {
        case claudeDesktop = "Claude Desktop"
        case cursor = "Cursor"
        case generic = "Other (streamable HTTP)"

        var id: String { rawValue }

        var caption: String {
            switch self {
            case .claudeDesktop:
                "~/Library/Application Support/Claude/claude_desktop_config.json (Claude Desktop launches local "
                    + "servers over stdio, so this goes through the mcp-remote bridge; needs Node.js). Restart "
                    + "Claude Desktop afterwards."
            case .cursor:
                "~/.cursor/mcp.json (or .cursor/mcp.json in a project). The same block works in most clients with an "
                    + "mcpServers section."
            case .generic:
                "Any client that speaks streamable HTTP. Stdio-only clients can use the bridge below."
            }
        }

        func snippet(port: UInt16, token: String) -> String {
            switch self {
            case .claudeDesktop: ConnectSnippets.claudeDesktopJSON(port: port, token: token)
            case .cursor: ConnectSnippets.cursorJSON(port: port, token: token)
            case .generic: ConnectSnippets.genericHTTP(port: port, token: token)
            }
        }
    }

    let values: ConnectValues
    let revealToken: Bool
    var pluginURL: URL? = BundledFolder.plugin.resolve()

    @State private var client: Client = .claudeDesktop

    var body: some View {
        ConnectCard(title: "Other MCP clients", systemImage: "rectangle.connected.to.line.below") {
            Picker("Client", selection: $client) {
                ForEach(Client.allCases) { Text($0.rawValue).tag($0) }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            CodeBlock(code: client.snippet(port: values.port, token: shown),
                      copyText: client.snippet(port: values.port, token: values.token),
                      caption: client.caption)
            if client == .generic {
                CodeBlock(code: ConnectSnippets.stdioBridgeCommand(port: values.port, token: shown),
                          copyText: ConnectSnippets.stdioBridgeCommand(port: values.port, token: values.token),
                          caption: "stdio bridge")
            }
            Label {
                Text("The workflows are served as MCP prompts named scan, match, skills, profile, tailor and prep "
                    + "(pick them from the client's prompt or slash-command menu). Their text is also in the "
                    + "plugin folder, under prompts/\(pluginURL.map { ": \($0.appendingPathComponent("prompts").path)" } ?? ".")")
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            } icon: {
                Image(systemName: "text.bubble")
            }
            .font(TypeScale.secondary)
            .foregroundStyle(SemanticColor.textSecondary)
        }
    }

    private var shown: String { revealToken ? values.token : values.maskedToken }
}

// MARK: - Chrome extension

struct ExtensionCard: View {
    let values: ConnectValues
    let revealToken: Bool
    var extensionURL: URL? = BundledFolder.extension.resolve()

    var body: some View {
        ConnectCard(title: "Chrome extension", systemImage: "puzzlepiece.extension",
                    subtitle: "Autofills application forms and captures careers pages for /scan.") {
            BundledFolderRow(folder: .extension, url: extensionURL)
            ConnectStep(number: 1, title: "Open chrome://extensions and turn on Developer mode.") {
                CopyButton(text: "chrome://extensions", label: "Copy chrome://extensions").controlSize(.small)
            }
            ConnectStep(number: 2, title: "Click \"Load unpacked\" and select the extension folder above. After an "
                + "app update, press the reload icon on the extension's card.")
            ConnectStep(number: 3, title: "Open the extension's options (right-click its icon → Options) and paste:") {
                VStack(alignment: .leading, spacing: Spacing.s) {
                    CopyableRow(label: "Server URL", value: ConnectSnippets.baseURL(port: values.port))
                    CopyableRow(label: "Token", value: values.token,
                                display: revealToken ? values.token : values.maskedToken)
                }
            }
            ConnectStep(number: 4, title: "Press \"Test connection\" in the options page.")
        }
    }
}

#Preview("Agent cards") {
    ScrollView {
        VStack(spacing: Spacing.l) {
            ClaudeCodeCard(values: ConnectValues(Fixtures.serverStatus), revealToken: false)
            MCPClientsCard(values: ConnectValues(Fixtures.serverStatus), revealToken: false)
            ExtensionCard(values: ConnectValues(Fixtures.serverStatus), revealToken: false)
        }
        .padding()
    }
    .frame(width: 760, height: 900)
    .environment(\.core, PreviewCore())
}
