import SwiftUI

/// "Connect your agent": the local server (status, port, token, health), how to connect Claude Code, other MCP
/// clients and the Chrome extension, and the data folder with the Django import.
struct ConnectView: View {
    @Environment(\.core) private var core

    /// Latest status from an action on this screen; falls back to the core's observed status.
    @State private var latest: ServerStatus?
    @State private var revealToken = false

    private var status: ServerStatus? { latest ?? core.serverStatus }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Spacing.l) {
                VStack(alignment: .leading, spacing: Spacing.xs) {
                    Text("Connect your agent").font(TypeScale.pageTitle)
                    Text("Your agent reads and writes through the app's local MCP server; the app owns the data, "
                        + "the scraping and the LaTeX compilation. Keep the app running while you use it.")
                        .font(TypeScale.secondary)
                        .foregroundStyle(SemanticColor.textSecondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                ServerCard(status: status, onChange: { latest = $0 }, revealToken: $revealToken)
                ClaudeCodeCard(values: ConnectValues(status), revealToken: revealToken)
                AntigravityCard(values: ConnectValues(status), revealToken: revealToken)
                MCPClientsCard(values: ConnectValues(status), revealToken: revealToken)
                ExtensionCard(values: ConnectValues(status), revealToken: revealToken)
                DataCard()
            }
            .frame(maxWidth: ConnectLayout.maxContentWidth, alignment: .leading)
            .padding(Spacing.page)
            .frame(maxWidth: .infinity, alignment: .top)
        }
        .navigationTitle("Connect")
        .task {
            await core.refreshServerStatus()
            latest = core.serverStatus
        }
        .onChange(of: latest) {
            // Keep the core's observed status (used elsewhere in the shell) in step with this screen's actions.
            Task { await core.refreshServerStatus() }
        }
    }
}

#Preview { ConnectView().environment(\.core, PreviewCore()).frame(width: 900, height: 1100) }
