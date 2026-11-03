import SwiftUI

/// Placeholder. Package 20 replaces it with the skills ranking (SkillsView.vue).
struct SkillsView: View {
    @Environment(\.core) private var core

    var body: some View {
        SectionPlaceholder(title: "Skills", systemImage: SidebarItem.skills.systemImage,
                           summary: "Technologies the open postings ask for, and which ones you know.") {
            let summary = try await core.skills(includeClosed: false)
            return .init(value: "\(summary.skills.count)",
                         label: "skills across \(summary.positionsAnalysed) analysed positions")
        }
    }
}

#Preview { SkillsView().environment(\.core, PreviewCore()) }
