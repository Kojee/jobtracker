import SwiftUI

/// Sidebar destinations, in display order. Adding a page: add a case here, a title and icon, and a branch in
/// `SidebarItem.destination`.
enum SidebarItem: String, CaseIterable, Identifiable, Hashable {
    case positions, apply, companies, scans, skills, applications, profile, connect

    var id: String { rawValue }

    var title: String {
        switch self {
        case .positions: "Positions"
        case .apply: "Apply"
        case .companies: "Companies"
        case .scans: "Scans"
        case .skills: "Skills"
        case .applications: "Applications"
        case .profile: "Profile"
        case .connect: "Connect"
        }
    }

    var systemImage: String {
        switch self {
        case .positions: "briefcase"
        case .apply: "paperplane"
        case .companies: "building.2"
        case .scans: "arrow.triangle.2.circlepath"
        case .skills: "graduationcap"
        case .applications: "chart.bar.xaxis"
        case .profile: "person.crop.circle"
        case .connect: "point.3.connected.trianglepath.dotted"
        }
    }

    /// Groups in the sidebar.
    enum Section: String, CaseIterable {
        case work = "Job search"
        case sources = "Sources"
        case me = "You"
        case settings = "Settings"
    }

    var section: Section {
        switch self {
        case .positions, .apply, .applications: .work
        case .companies, .scans, .skills: .sources
        case .profile: .me
        case .connect: .settings
        }
    }

    /// Keyboard shortcut ⌘1...⌘8.
    var shortcut: KeyEquivalent { KeyEquivalent(Character(String((Self.allCases.firstIndex(of: self) ?? 0) + 1))) }

    @MainActor @ViewBuilder
    var destination: some View {
        switch self {
        case .positions: PositionsView()
        case .apply: ApplyView()
        case .companies: CompaniesView()
        case .scans: ScansView()
        case .skills: SkillsView()
        case .applications: ApplicationsView()
        case .profile: ProfileView()
        case .connect: ConnectView()
        }
    }
}
