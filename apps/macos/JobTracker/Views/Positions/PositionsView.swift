import SwiftUI

/// Placeholder. Package 16 replaces it with the positions list and drawer (PositionsView.vue, PositionDrawer.vue).
struct PositionsView: View {
    @Environment(\.core) private var core

    var body: some View {
        SectionPlaceholder(title: "Positions", systemImage: SidebarItem.positions.systemImage,
                           summary: "Every scanned, captured and manual position, ranked by priority.") {
            let total = try await core.countPositions()
            let open = try await core.countPositions(filter: PositionFilter(openOnly: true))
            return .init(value: "\(total)", label: "positions (\(open) open)")
        }
    }
}

#Preview { PositionsView().environment(\.core, PreviewCore()) }
