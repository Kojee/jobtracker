import SwiftUI

/// "New position": company, title, URL, location -> `createPosition` (a manual position).
struct NewPositionSheet: View {
    @Environment(\.core) private var core
    @Environment(\.dismiss) private var dismiss

    var onCreated: (PositionDetail) -> Void

    @State private var companies: LoadState<[CompanyRow]> = .idle
    @State private var companyId: Int64?
    @State private var title = ""
    @State private var url = ""
    @State private var location = ""
    @State private var saving = false
    @State private var error: AppError?

    private var canSave: Bool {
        companyId != nil && !title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && !saving
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.m) {
            Text("New position").font(TypeScale.pageTitle)
            if let error { ErrorBanner(error: error, onDismiss: { self.error = nil }) }
            Form {
                Picker("Company", selection: $companyId) {
                    Text("Choose…").tag(Int64?.none)
                    ForEach(companies.value ?? []) { c in Text(c.name).tag(Optional(c.id)) }
                }
                TextField("Title", text: $title)
                TextField("URL", text: $url, prompt: Text("https://…"))
                TextField("Location", text: $location)
            }
            .formStyle(.columns)
            .loadingOverlay(companies.isLoading)
            Text("The browser extension captures the rendered page and fills the description; add a position here "
                + "only when there is nothing to capture.")
                .font(TypeScale.caption)
                .foregroundStyle(SemanticColor.textSecondary)
                .fixedSize(horizontal: false, vertical: true)
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Add position") { Task { await create() } }
                    .keyboardShortcut(.defaultAction)
                    .disabled(!canSave)
            }
        }
        .padding(Spacing.xl)
        .frame(width: 460)
        .task { await loadCompanies() }
    }

    private func loadCompanies() async {
        companies = .loading
        do {
            companies = .loaded(try await core.listCompanies()
                .sorted { $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedAscending })
        } catch {
            companies = .failed(AppError(error))
            self.error = AppError(error)
        }
    }

    private func create() async {
        guard let companyId else { return }
        saving = true
        defer { saving = false }
        do {
            let detail = try await core.createPosition(
                companyId: companyId, title: title.trimmingCharacters(in: .whitespacesAndNewlines),
                url: url.trimmingCharacters(in: .whitespacesAndNewlines),
                location: location.trimmingCharacters(in: .whitespacesAndNewlines))
            await core.refreshStats()
            onCreated(detail)
            dismiss()
        } catch {
            self.error = AppError(error)
        }
    }
}

/// "Edit details…": title, URL, location, salary, description (the old drawer's "Edit fields").
struct EditPositionSheet: View {
    @Environment(\.dismiss) private var dismiss

    let detail: PositionDetail
    /// Returns true when saved.
    var onSave: (PositionPatch) async -> Bool

    @State private var title = ""
    @State private var url = ""
    @State private var location = ""
    @State private var salary = ""
    @State private var description = ""
    @State private var saving = false

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.m) {
            Text("Edit position").font(TypeScale.pageTitle)
            Form {
                TextField("Title", text: $title)
                TextField("URL", text: $url)
                TextField("Location", text: $location)
                TextField("Salary", text: $salary)
            }
            .formStyle(.columns)
            Text("Description").font(TypeScale.secondary).foregroundStyle(SemanticColor.textSecondary)
            TextEditor(text: $description)
                .font(TypeScale.body)
                .frame(minHeight: 200)
                .overlay(RoundedRectangle(cornerRadius: Radius.badge).strokeBorder(SemanticColor.separator))
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Save") { Task { await save() } }
                    .keyboardShortcut(.defaultAction)
                    .disabled(saving || title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
        .padding(Spacing.xl)
        .frame(width: 560)
        .onAppear {
            title = detail.row.title
            url = detail.row.url
            location = detail.row.location
            salary = detail.row.salary
            description = detail.description
        }
    }

    private func save() async {
        func changed(_ new: String, _ old: String) -> String? { new == old ? nil : new }
        let patch = PositionPatch(title: changed(title.trimmingCharacters(in: .whitespacesAndNewlines), detail.row.title),
                                  url: changed(url.trimmingCharacters(in: .whitespacesAndNewlines), detail.row.url),
                                  location: changed(location, detail.row.location),
                                  salary: changed(salary, detail.row.salary),
                                  description: changed(description, detail.description))
        saving = true
        defer { saving = false }
        if await onSave(patch) { dismiss() }
    }
}

#Preview("New position") {
    NewPositionSheet { _ in }.environment(\.core, PreviewCore())
}

#Preview("Edit position") {
    EditPositionSheet(detail: Fixtures.detail(for: Fixtures.positions[0])) { _ in true }
}
