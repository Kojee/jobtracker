import SwiftUI

/// Window content: sidebar + the selected page, a global error banner, and the server status in the toolbar.
struct RootView: View {
    @Environment(\.core) private var core
    @SceneStorage("sidebar.selection") private var selection: SidebarItem = .positions
    @State private var pickedInitialSection = false

    var body: some View {
        NavigationSplitView {
            Sidebar(selection: $selection)
                .navigationSplitViewColumnWidth(min: 180, ideal: 210, max: 280)
        } detail: {
            content
                .safeAreaInset(edge: .top, spacing: 0) {
                    if let error = core.lastError {
                        ErrorBanner(error: error, onDismiss: { core.lastError = nil })
                            .padding([.horizontal, .top], Spacing.m)
                    }
                }
        }
        .environment(\.navigate, NavigateAction { selection = $0 })
        .onAppear {
            if let section = DebugLaunchOptions.initialSection { selection = section }
        }
        // An empty data folder opens on the guide rather than on an empty Positions list.
        .onChange(of: core.stats != nil, initial: true) {
            guard !pickedInitialSection, let stats = core.stats else { return }
            pickedInitialSection = true
            if DebugLaunchOptions.initialSection == nil, GuideChecklist.isFreshInstall(stats) { selection = .guide }
        }
        .onReceive(NotificationCenter.default.publisher(for: .showGuide)) { _ in selection = .guide }
        .toolbar {
            ToolbarItemGroup(placement: .primaryAction) {
                ServerStatusIndicator()
                Button {
                    Task {
                        await core.refreshStats()
                        await core.refreshServerStatus()
                    }
                } label: {
                    Label("Refresh", systemImage: "arrow.clockwise")
                }
                .keyboardShortcut("r", modifiers: .command)
                .help("Refresh counters (⌘R)")
                .disabled(!core.isReady)
            }
        }
    }

    @ViewBuilder
    private var content: some View {
        if core.isReady {
            selection.destination
                .id(selection)
        } else if let error = core.openError {
            EmptyState(title: "Could not open the job tracker data", systemImage: "externaldrive.badge.xmark",
                       message: "\(error.message)\n\nData folder: \(core.dataDirectory)",
                       actionTitle: (core as? CoreClient) == nil ? nil : "Try again") {
                Task { await (core as? CoreClient)?.bootstrap() }
            }
        } else {
            ProgressView("Opening \(core.dataDirectory)")
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }
}

private struct Sidebar: View {
    @Environment(\.core) private var core
    @Binding var selection: SidebarItem

    var body: some View {
        List(selection: Binding<SidebarItem?>(get: { selection }, set: { if let s = $0 { selection = s } })) {
            ForEach(SidebarItem.Section.allCases, id: \.self) { section in
                Section(section.rawValue) {
                    ForEach(section.items) { item in
                        Label(item.title, systemImage: item.systemImage)
                            .badge(Text(badgeText(for: item)))
                            .tag(item)
                    }
                }
            }
        }
        .listStyle(.sidebar)
        .background {
            // ⌘1...⌘9 jump to a page.
            ForEach(SidebarItem.allCases) { item in
                Button("") { selection = item }
                    .keyboardShortcut(item.shortcut, modifiers: .command)
                    .hidden()
            }
        }
    }

    /// Counts from the stats, like the old top bar (Apply shows the queue length). A `Text` badge, because an
    /// `Int` badge is formatted with the locale's thousands grouping ("2.043").
    private func badgeText(for item: SidebarItem) -> String {
        let n = badge(for: item)
        return n == 0 ? "" : String(n)
    }

    private func badge(for item: SidebarItem) -> Int {
        guard let stats = core.stats else { return 0 }
        switch item {
        case .positions: return stats.positionsNew
        case .apply: return stats.positionsReady + stats.positionsReadyClosed
        case .scans: return stats.snapshotsNeedingReview + stats.capturesPending
        default: return 0
        }
    }
}

/// Toolbar pill: green when the local extension/MCP server answers, with the URL in the tooltip.
struct ServerStatusIndicator: View {
    @Environment(\.core) private var core

    var body: some View {
        let status = core.serverStatus
        let running = status?.running == true
        HStack(spacing: Spacing.xs) {
            Circle()
                .fill(running ? SemanticColor.positive : SemanticColor.textTertiary)
                .frame(width: 8, height: 8)
            Text(running ? "Server on :\(String(status!.port))" : "Server off")
                .font(TypeScale.caption)
                .foregroundStyle(SemanticColor.textSecondary)
        }
        .padding(.horizontal, Spacing.s)
        .help(running ? "MCP: \(status!.mcpUrl)" : "The local extension/MCP server is not running")
        .accessibilityElement(children: .combine)
    }
}

#Preview("App") {
    RootView()
        .environment(\.core, PreviewCore())
        .frame(width: 1000, height: 640)
}

#Preview("Failed to open") {
    RootView()
        .environment(\.core, PreviewCore(failing: AppError(kind: .failed, message: "database is locked")))
        .frame(width: 1000, height: 640)
}
