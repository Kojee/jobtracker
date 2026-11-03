import SwiftUI

/// Sheet to add a company (name, careers URL, website) or edit one (also scrape status and notes).
struct CompanyEditSheet: View {
    enum Mode: Identifiable {
        case add
        case edit(CompanyRow)

        var id: String {
            switch self {
            case .add: "add"
            case let .edit(c): "edit-\(c.id)"
            }
        }
    }

    let mode: Mode
    /// Called with the saved row after a successful write.
    var onSaved: (CompanyRow) -> Void

    @Environment(\.core) private var core
    @Environment(\.dismiss) private var dismiss

    @State private var name = ""
    @State private var careersUrl = ""
    @State private var website = ""
    @State private var scrapeStatus = "untested"
    @State private var notes = ""
    @State private var saving = false
    @State private var error: AppError?

    private var editing: CompanyRow? {
        if case let .edit(c) = mode { return c }
        return nil
    }

    private var trimmedName: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.l) {
            Text(editing == nil ? "Add company" : "Edit \(editing?.name ?? "")")
                .font(TypeScale.section)
            if let error {
                ErrorBanner(error: error, onDismiss: { self.error = nil })
            }
            Form {
                TextField("Name", text: $name, prompt: Text("Company name"))
                TextField("Careers URL", text: $careersUrl, prompt: Text("https://jobs.example.com (job listing page)"))
                TextField("Website", text: $website, prompt: Text("https://example.com"))
                if editing != nil {
                    Picker("Scrape status", selection: $scrapeStatus) {
                        ForEach(CompanyScrapeStatus.all, id: \.self) { status in
                            Text(StatusStyle.scrape(status).label).tag(status)
                        }
                    }
                    TextField("Notes", text: $notes, prompt: Text("Anything to remember about this company"),
                              axis: .vertical)
                        .lineLimit(3...6)
                }
            }
            .formStyle(.columns)
            .disabled(saving)
            Text(editing == nil
                 ? "Ashby, Lever, Greenhouse, Workable, SmartRecruiters and Workday boards are parsed automatically; "
                     + "other pages are read by the agent during /scan."
                 : "Paused companies are skipped by /scan. Setting a company back to Untested makes /scan try it again.")
                .font(TypeScale.caption)
                .foregroundStyle(SemanticColor.textSecondary)
                .fixedSize(horizontal: false, vertical: true)
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }
                    .keyboardShortcut(.cancelAction)
                Button(editing == nil ? "Add" : "Save") { Task { await save() } }
                    .keyboardShortcut(.defaultAction)
                    .disabled(trimmedName.isEmpty || saving)
            }
        }
        .padding(Spacing.xl)
        .frame(width: 520)
        .onAppear(perform: fill)
    }

    private func fill() {
        guard let c = editing else { return }
        name = c.name
        careersUrl = c.careersUrl
        website = c.website
        scrapeStatus = c.scrapeStatus
        notes = c.notes
    }

    private func save() async {
        saving = true
        defer { saving = false }
        let url = careersUrl.trimmingCharacters(in: .whitespacesAndNewlines)
        let site = website.trimmingCharacters(in: .whitespacesAndNewlines)
        do {
            let row: CompanyRow
            if let c = editing {
                row = try await core.updateCompany(id: c.id, name: trimmedName, careersUrl: url, website: site,
                                                   scrapeStatus: scrapeStatus, notes: notes)
            } else {
                row = try await core.createCompany(name: trimmedName, careersUrl: url, website: site)
            }
            onSaved(row)
            dismiss()
        } catch {
            self.error = AppError(error)
        }
    }
}

#Preview("Add") {
    CompanyEditSheet(mode: .add, onSaved: { _ in }).environment(\.core, PreviewCore())
}

#Preview("Edit") {
    CompanyEditSheet(mode: .edit(Fixtures.companies[2]), onSaved: { _ in }).environment(\.core, PreviewCore())
}
