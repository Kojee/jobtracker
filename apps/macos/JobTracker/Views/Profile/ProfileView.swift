import SwiftUI

/// Placeholder. Package 18 replaces it with the profile editor (ProfileView.vue).
struct ProfileView: View {
    @Environment(\.core) private var core

    var body: some View {
        SectionPlaceholder(title: "Profile", systemImage: SidebarItem.profile.systemImage,
                           summary: "CV, preferences, projects, scan filters, saved answers and application fields.") {
            let profile = try await core.profile()
            let cv = profile.cvFile.isEmpty ? "no CV uploaded" : profile.cvFile
            return .init(value: "v\(profile.version)", label: "profile version · \(cv)")
        }
    }
}

#Preview { ProfileView().environment(\.core, PreviewCore()) }
