import SwiftUI

/// Sidebar destinations, in display order. Adding a page: add a case here, a title and icon, and a branch in
/// `SidebarItem.destination`.
enum SidebarItem: String, CaseIterable, Identifiable, Hashable {
    /// Case order gives the shortcuts ⌘1...⌘9, so append new pages; `Section.items` gives the sidebar order.
    case positions, apply, companies, scans, skills, applications, profile, connect, guide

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
        case .guide: "Get started"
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
        case .guide: "checklist"
        }
    }

    /// Groups in the sidebar.
    enum Section: String, CaseIterable {
        case work = "Job search"
        case sources = "Sources"
        case me = "You"
        case setup = "Setup"

        /// The section's pages, top to bottom.
        var items: [SidebarItem] {
            switch self {
            case .work: [.positions, .apply, .applications]
            case .sources: [.companies, .scans, .skills]
            case .me: [.profile]
            case .setup: [.guide, .connect]
            }
        }
    }

    var section: Section {
        switch self {
        case .positions, .apply, .applications: .work
        case .companies, .scans, .skills: .sources
        case .profile: .me
        case .connect, .guide: .setup
        }
    }

    /// Keyboard shortcut ⌘1...⌘9.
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
        case .guide: GuideView()
        }
    }
}
