import SwiftUI

/// Placeholder. Package 20 replaces it with the companies list (CompaniesView.vue).
struct CompaniesView: View {
    @Environment(\.core) private var core

    var body: some View {
        SectionPlaceholder(title: "Companies", systemImage: SidebarItem.companies.systemImage,
                           summary: "Companies and their careers pages, with scrape status and adapter.") {
            let companies = try await core.listCompanies()
            let unscrapable = companies.filter { $0.scrapeStatus == "unscrapable" }.count
            return .init(value: "\(companies.count)", label: "companies (\(unscrapable) to check manually)")
        }
    }
}

#Preview { CompaniesView().environment(\.core, PreviewCore()) }
