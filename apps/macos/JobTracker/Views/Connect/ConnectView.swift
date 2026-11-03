import SwiftUI

/// Placeholder. Package 21 replaces it with connect-your-agent and settings (token, MCP snippets, data folder).
struct ConnectView: View {
    @Environment(\.core) private var core

    var body: some View {
        SectionPlaceholder(title: "Connect", systemImage: SidebarItem.connect.systemImage,
                           summary: "Connect an agent to the local MCP server; extension token; data folder "
                               + "(\(core.dataDirectory)).") {
            await core.refreshServerStatus()
            guard let status = core.serverStatus else { throw AppError.unavailable("No server status.") }
            return .init(value: status.mcpUrl, label: status.running ? "MCP server running" : "MCP server stopped")
        }
    }
}

#Preview { ConnectView().environment(\.core, PreviewCore()) }
