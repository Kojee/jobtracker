import SwiftUI

/// Placeholder. Package 17 replaces it with the Apply queue (ApplyView.vue).
struct ApplyView: View {
    @Environment(\.core) private var core

    var body: some View {
        SectionPlaceholder(title: "Apply", systemImage: SidebarItem.apply.systemImage,
                           summary: "Prepared applications (tailored CV, cover letter, answers) waiting to be sent.") {
            let queue = try await core.applyQueue()
            return .init(value: "\(queue.count)", label: "prepared positions in the queue")
        }
    }
}

#Preview { ApplyView().environment(\.core, PreviewCore()) }
