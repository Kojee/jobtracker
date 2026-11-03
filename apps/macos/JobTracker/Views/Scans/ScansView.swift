import SwiftUI

/// Placeholder. Package 20 replaces it with scan runs, snapshots and captures (ScansView.vue).
struct ScansView: View {
    @Environment(\.core) private var core

    var body: some View {
        SectionPlaceholder(title: "Scans", systemImage: SidebarItem.scans.systemImage,
                           summary: "Scan runs, page snapshots to review and browser-extension captures.") {
            let runs = try await core.listScanRuns(limit: 1)
            let last = runs.first.map { DateFormatting.shortDateTime($0.startedAt) } ?? "never"
            let review = try await core.listSnapshots(runId: nil, status: "needs_review").count
            return .init(value: "\(review)", label: "snapshots to review · last scan \(last)")
        }
    }
}

#Preview { ScansView().environment(\.core, PreviewCore()) }
