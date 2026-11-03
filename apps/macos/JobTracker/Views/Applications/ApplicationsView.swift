import SwiftUI

/// Placeholder. Package 17 replaces it with the applications chart (ApplicationsView.vue, Swift Charts).
struct ApplicationsView: View {
    @Environment(\.core) private var core

    var body: some View {
        SectionPlaceholder(title: "Applications", systemImage: SidebarItem.applications.systemImage,
                           summary: "Applications sent per day, interviews and rejections.") {
            let rows = try await core.applications()
            return .init(value: "\(rows.count)", label: "applications sent")
        }
    }
}

#Preview { ApplicationsView().environment(\.core, PreviewCore()) }
