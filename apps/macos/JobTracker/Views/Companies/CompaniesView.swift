import SwiftUI

/// Companies and their careers pages (CompaniesView.vue): scrape status, adapter, notes, open positions; add, edit,
/// delete; and a "Check manually" mode for the unscrapable sites. Scans themselves run from the agent (`/scan`).
struct CompaniesView: View {
    enum ListMode: String, CaseIterable, Identifiable {
        case all, manual
        var id: String { rawValue }
    }

    @Environment(\.core) private var core

    @State private var state: LoadState<[CompanyRow]> = .idle
    @State private var filter = CompanyFilter()
    @State private var mode: ListMode = .all
    @State private var selection: CompanyRow.ID?
    @State private var sortOrder = [KeyPathComparator(\CompanyRow.name, comparator: .localizedStandard)]
    @State private var sheet: CompanyEditSheet.Mode?
    @State private var pendingDelete: CompanyRow?
    /// Companies marked checked during this session (the FFI row does not carry `last_checked_manually_at`).
    @State private var checkedNow: [Int64: Date] = [:]

    private var companies: [CompanyRow] { state.value ?? [] }

    private var shown: [CompanyRow] { filter.apply(companies).sorted(using: sortOrder) }

    var body: some View {
        // The table is the page's root so it gets the remaining height; header and footnote sit in safe-area insets
        // (a Table inside a VStack can push the window content past its bounds).
        content
            .padding(.horizontal, Spacing.page)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .safeAreaInset(edge: .top, spacing: 0) {
                VStack(alignment: .leading, spacing: Spacing.m) {
                    header
                    if let error = state.error {
                        ErrorBanner(error: error, onRetry: { Task { await reload() } })
                    }
                }
                .padding([.horizontal, .top], Spacing.page)
                .padding(.bottom, Spacing.m)
            }
            .safeAreaInset(edge: .bottom, spacing: 0) {
                footnote
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, Spacing.page)
                    .padding(.vertical, Spacing.s)
                    .background(SemanticColor.background)
            }
            .navigationTitle("Companies")
            .task(id: core.dataVersion) { await reload() }
            .sheet(item: $sheet) { mode in
                CompanyEditSheet(mode: mode) { _ in Task { await reload(); await core.refreshStats() } }
            }
            .confirmationDialog(pendingDelete.map { "Delete \($0.name)?" } ?? "Delete company?",
                                isPresented: Binding(get: { pendingDelete != nil },
                                                     set: { if !$0 { pendingDelete = nil } }),
                                presenting: pendingDelete) { company in
                Button("Delete company and positions", role: .destructive) { Task { await delete(company) } }
                Button("Cancel", role: .cancel) {}
            } message: { company in
                Text(deleteMessage(company))
            }
    }

    @ViewBuilder
    private var content: some View {
        switch mode {
        case .all: allCompanies
        case .manual:
            ManualCheckList(companies: CompanyFilter.manualCheck(filter.apply(companies)),
                            checkedNow: checkedNow,
                            onChecked: { c in Task { await markChecked(c) } },
                            onEdit: { sheet = .edit($0) })
        }
    }

    // MARK: header and filters

    private var header: some View {
        VStack(alignment: .leading, spacing: Spacing.m) {
            HStack(alignment: .firstTextBaseline, spacing: Spacing.s) {
                Text("Companies").font(TypeScale.pageTitle)
                Text(String(companies.count))
                    .font(TypeScale.secondary)
                    .foregroundStyle(SemanticColor.textSecondary)
                Spacer()
                Picker("View", selection: $mode) {
                    Text("All companies").tag(ListMode.all)
                    Text("Check manually (\(String(CompanyFilter.manualCheck(companies).count)))").tag(ListMode.manual)
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .fixedSize()
                Button { sheet = .add } label: { Label("Add company", systemImage: "plus") }
                    .keyboardShortcut("n", modifiers: .command)
            }
            HStack(spacing: Spacing.m) {
                TextField("Search name, URL, adapter, notes", text: $filter.search)
                    .textFieldStyle(.roundedBorder)
                    .frame(maxWidth: 320)
                if mode == .all {
                    Picker("Status", selection: $filter.status) {
                        Text("All").tag(String?.none)
                        ForEach(CompanyScrapeStatus.all, id: \.self) { status in
                            Text(StatusStyle.scrape(status).label).tag(Optional(status))
                        }
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .fixedSize()
                }
                Spacer()
            }
        }
    }

    private var footnote: some View {
        Text("Scans run from your agent: type /scan to fetch every careers page. ATS boards are parsed automatically; "
             + "other pages are read by the agent, which marks a company unscrapable when it cannot read it.")
            .font(TypeScale.caption)
            .foregroundStyle(SemanticColor.textSecondary)
    }

    // MARK: table

    @ViewBuilder
    private var allCompanies: some View {
        if state.value != nil && companies.isEmpty {
            EmptyState(title: "No companies yet", systemImage: "building.2",
                       message: "Add the companies you want to follow with their careers page URL, then run /scan "
                           + "from your agent to fetch their open positions.",
                       actionTitle: "Add company") { sheet = .add }
        } else if state.value != nil && shown.isEmpty {
            EmptyState(title: "No companies match", systemImage: "line.3.horizontal.decrease.circle",
                       message: "Change the search or the status filter.",
                       actionTitle: "Clear filters") { filter = CompanyFilter() }
        } else {
            table
                .frame(minWidth: 0, maxWidth: .infinity, minHeight: 0, maxHeight: .infinity)
                .loadingOverlay(state.isLoading)
        }
    }

    private var table: some View {
        Table(shown, selection: $selection, sortOrder: $sortOrder) {
            TableColumn("Name", value: \.name, comparator: .localizedStandard) { c in
                VStack(alignment: .leading, spacing: Spacing.xxs) {
                    Text(c.name).fontWeight(.medium)
                    if !c.notes.isEmpty {
                        Text(c.notes)
                            .font(TypeScale.caption)
                            .foregroundStyle(SemanticColor.textSecondary)
                            .lineLimit(1)
                            .help(c.notes)
                    }
                }
            }
            .width(min: 110, ideal: 150)
            TableColumn("Careers URL") { c in
                if let url = URL(string: c.careersUrl), !c.careersUrl.isEmpty {
                    Link(destination: url) {
                        Text(c.careersUrlDisplay).lineLimit(1).truncationMode(.middle)
                    }
                    .help(c.careersUrl)
                } else {
                    StatusBadge(StatusStyle(label: "Missing URL", tone: .attention))
                }
            }
            .width(min: 120, ideal: 210)
            TableColumn("Adapter", value: \.adapter) { c in
                Text(c.adapter.isEmpty ? "—" : c.adapter)
                    .font(TypeScale.monoSmall)
                    .foregroundStyle(c.adapter.isEmpty ? SemanticColor.textTertiary : SemanticColor.textSecondary)
            }
            .width(min: 60, ideal: 80)
            TableColumn("Status", value: \.scrapeStatusSortKey) { c in
                StatusBadge(.scrape(c.scrapeStatus))
            }
            .width(min: 80, ideal: 90)
            TableColumn("Scrape note") { c in
                ScrapeNoteCell(note: c.scrapeNote)
            }
            .width(min: 90, ideal: 160)
            TableColumn("Last scanned", value: \.lastScannedSortKey) { c in
                Text(DateFormatting.shortDateTime(c.lastScannedAt, placeholder: "Never"))
                    .foregroundStyle(c.lastScannedAt == nil ? SemanticColor.textTertiary : SemanticColor.textSecondary)
            }
            .width(min: 90, ideal: 130)
            TableColumn("Open", value: \.openPositions) { c in
                Text(String(c.openPositions))
                    .monospacedDigit()
                    .foregroundStyle(c.openPositions == 0 ? SemanticColor.textTertiary : SemanticColor.textPrimary)
                    .frame(maxWidth: .infinity, alignment: .trailing)
            }
            .width(min: 40, ideal: 44)
            TableColumn("") { c in
                HStack(spacing: Spacing.xs) {
                    Button { sheet = .edit(c) } label: { Image(systemName: "pencil") }
                        .help("Edit \(c.name)")
                        .accessibilityLabel("Edit \(c.name)")
                    Button { pendingDelete = c } label: { Image(systemName: "trash") }
                        .help("Delete \(c.name) and its positions")
                        .accessibilityLabel("Delete \(c.name)")
                }
                .buttonStyle(.borderless)
            }
            .width(52)
        }
        .contextMenu(forSelectionType: CompanyRow.ID.self) { ids in
            if let id = ids.first, let c = companies.first(where: { $0.id == id }) {
                Button("Edit…") { sheet = .edit(c) }
                if let url = c.openableURL {
                    Link("Open careers page", destination: url)
                }
                if c.scrapeStatus == "unscrapable" {
                    Button("Mark checked manually") { Task { await markChecked(c) } }
                }
                Divider()
                Button("Delete…", role: .destructive) { pendingDelete = c }
            }
        } primaryAction: { ids in
            if let id = ids.first, let c = companies.first(where: { $0.id == id }) { sheet = .edit(c) }
        }
    }

    // MARK: actions

    private func deleteMessage(_ c: CompanyRow) -> String {
        let open = c.openPositions == 1 ? "1 open position" : "\(String(c.openPositions)) open positions"
        return "This also deletes every position of \(c.name) (\(open), plus closed ones), with their "
            + "comments, documents and scores. Adding a company with the same name restores them."
    }

    private func reload() async {
        if state.value == nil { state = .loading }
        do {
            state = .loaded(try await core.listCompanies())
        } catch {
            state = .failed(AppError(error))
        }
    }

    private func markChecked(_ c: CompanyRow) async {
        do {
            _ = try await core.markCompanyChecked(id: c.id)
            checkedNow[c.id] = .now
        } catch {
            core.report(error)
        }
    }

    private func delete(_ c: CompanyRow) async {
        pendingDelete = nil
        do {
            try await core.deleteCompany(id: c.id)
            if selection == c.id { selection = nil }
            await reload()
            await core.refreshStats()
        } catch {
            core.report(error)
        }
    }
}

/// Scrape note truncated to one line; hover for a tooltip, click for the full text in a popover.
private struct ScrapeNoteCell: View {
    let note: String
    @State private var showing = false

    var body: some View {
        if note.isEmpty {
            Text("—").foregroundStyle(SemanticColor.textTertiary)
        } else {
            Button { showing = true } label: {
                Text(note)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .foregroundStyle(SemanticColor.textSecondary)
            }
            .buttonStyle(.plain)
            .help(note)
            .popover(isPresented: $showing, arrowEdge: .bottom) {
                Text(note)
                    .textSelection(.enabled)
                    .frame(width: 320, alignment: .leading)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(Spacing.m)
            }
        }
    }
}

#Preview { CompaniesView().environment(\.core, PreviewCore()).frame(width: 1100, height: 600) }

#Preview("Empty") { CompaniesView().environment(\.core, PreviewCore(empty: true)).frame(width: 900, height: 500) }
