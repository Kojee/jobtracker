import SwiftUI

/// Scan runs, what each run did per company, and pending browser captures (ScansView.vue). Scans run from the agent
/// (`/scan`); this page only shows their results.
struct ScansView: View {
    @Environment(\.core) private var core

    @State private var runs: LoadState<[ScanRunRow]> = .idle
    @State private var selectedRun: ScanRunRow.ID?
    /// A `SnapshotStatus` value, or nil for every status. "needs_review" by default: those pages wait for the agent.
    @State private var statusFilter: String? = "needs_review"
    @State private var snapshots: LoadState<[SnapshotRow]> = .idle

    private struct SnapshotQuery: Equatable {
        var runId: Int64?
        var status: String?
    }

    private var runList: [ScanRunRow] { runs.value ?? [] }
    private var currentRun: ScanRunRow? { runList.first { $0.id == selectedRun } }

    var body: some View {
        // Runs and snapshots are the page's root so they get the remaining height; header and captures sit in
        // safe-area insets (a Table inside a VStack can push the window content past its bounds).
        content
            .padding(.horizontal, Spacing.page)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .safeAreaInset(edge: .top, spacing: 0) {
                VStack(alignment: .leading, spacing: Spacing.m) {
                    header
                    if let error = runs.error {
                        ErrorBanner(error: error, onRetry: { Task { await loadRuns() } })
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding([.horizontal, .top], Spacing.page)
                .padding(.bottom, Spacing.m)
            }
            .safeAreaInset(edge: .bottom, spacing: 0) {
                VStack(alignment: .leading, spacing: Spacing.m) {
                    Divider()
                    PendingCapturesSection()
                }
                .padding(.horizontal, Spacing.page)
                .padding(.bottom, Spacing.page)
                .padding(.top, Spacing.m)
                .background(SemanticColor.background)
            }
            .navigationTitle("Scans")
            .task { await loadRuns() }
            .onChange(of: core.dataVersion) { _, _ in
                Task {
                    await loadRuns()
                    await loadSnapshots(quiet: true)
                }
            }
            .task(id: SnapshotQuery(runId: selectedRun, status: statusFilter)) { await loadSnapshots() }
    }

    @ViewBuilder
    private var content: some View {
        if runs.value != nil && runList.isEmpty {
            EmptyState(title: "No scans yet", systemImage: "arrow.triangle.2.circlepath",
                       message: "Type /scan in your agent to fetch every careers page. Its runs, and the pages it "
                           + "could not parse automatically, show up here.")
        } else {
            HStack(alignment: .top, spacing: Spacing.l) {
                runsColumn
                runDetail
            }
        }
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: Spacing.xs) {
            Text("Scans").font(TypeScale.pageTitle)
            Text("Type /scan in your agent to fetch every careers page; it reads the pages that are not standard job "
                 + "boards and marks the sites it cannot read. Then /match scores anything new.")
                .font(TypeScale.secondary)
                .foregroundStyle(SemanticColor.textSecondary)
        }
    }

    // MARK: runs

    private var runsColumn: some View {
        VStack(alignment: .leading, spacing: Spacing.s) {
            Text("Last runs").font(TypeScale.section)
            List(runList, selection: $selectedRun) { run in
                RunRow(run: run).tag(run.id)
            }
            .listStyle(.inset(alternatesRowBackgrounds: false))
            .loadingOverlay(runs.isLoading)
        }
        .frame(width: 230)
    }

    @ViewBuilder
    private var runDetail: some View {
        VStack(alignment: .leading, spacing: Spacing.m) {
            if let run = currentRun {
                let summary = run.summary
                HStack(alignment: .firstTextBaseline) {
                    Text("Run \(String(run.id))").font(TypeScale.section)
                    Text(runTimes(run))
                        .font(TypeScale.secondary)
                        .foregroundStyle(SemanticColor.textSecondary)
                }
                HStack(spacing: Spacing.s) {
                    SourcesMetricTile(label: "Companies", value: String(summary.companies), compact: true)
                    SourcesMetricTile(label: "Parsed automatically", value: String(summary.auto), compact: true)
                    SourcesMetricTile(label: "Needs review", value: String(summary.needsReview),
                                      tone: summary.needsReview > 0 ? .attention : nil, compact: true)
                    SourcesMetricTile(label: "Errors", value: String(summary.errors),
                                      tone: summary.errors > 0 ? .negative : nil, compact: true)
                    SourcesMetricTile(label: "New positions (auto)", value: String(summary.newPositionsAuto),
                                      tone: summary.newPositionsAuto > 0 ? .positive : nil, compact: true)
                }
            } else {
                Text("All runs").font(TypeScale.section)
                Text("Select a run to see its summary and only its pages.")
                    .font(TypeScale.secondary)
                    .foregroundStyle(SemanticColor.textSecondary)
            }
            HStack {
                Picker("Status", selection: $statusFilter) {
                    Text("All statuses").tag(String?.none)
                    Divider()
                    ForEach(SnapshotStatusStyle.all, id: \.self) { status in
                        Text(SnapshotStatusStyle.label(status)).tag(Optional(status))
                    }
                }
                .fixedSize()
                if let rows = snapshots.value {
                    Text(rows.count == 1 ? "1 page" : "\(String(rows.count)) pages")
                        .font(TypeScale.secondary)
                        .foregroundStyle(SemanticColor.textSecondary)
                }
                Spacer()
                if selectedRun != nil {
                    Button("Show all runs") { selectedRun = nil }
                        .buttonStyle(.link)
                }
            }
            snapshotTable
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private func runTimes(_ run: ScanRunRow) -> String {
        let started = DateFormatting.shortDateTime(run.startedAt)
        guard run.finishedAt != nil else { return "started \(started), not finished" }
        return run.durationText.map { "\(started) · took \($0)" } ?? started
    }

    // MARK: snapshots

    @ViewBuilder
    private var snapshotTable: some View {
        if let error = snapshots.error {
            ErrorBanner(error: error, onRetry: { Task { await loadSnapshots() } })
        }
        if let rows = snapshots.value, rows.isEmpty {
            EmptyState(title: statusFilter == "needs_review" ? "Nothing to review" : "No pages",
                       systemImage: "doc.text.magnifyingglass",
                       message: statusFilter == "needs_review"
                           ? "No saved page is waiting for the agent. /scan reads them and records their positions."
                           : "No page matches this status.",
                       actionTitle: statusFilter == nil ? nil : "Show all statuses") { statusFilter = nil }
                .frame(maxHeight: .infinity)
        } else {
            Table(snapshots.value ?? []) {
                TableColumn("Company") { s in
                    Text(s.companyName).fontWeight(.medium)
                }
                .width(min: 100, ideal: 140)
                TableColumn("Adapter") { s in
                    Text(s.adapter.isEmpty ? "—" : s.adapter)
                        .font(TypeScale.monoSmall)
                        .foregroundStyle(SemanticColor.textSecondary)
                }
                .width(min: 60, ideal: 80)
                TableColumn("Status") { s in
                    StatusBadge(SnapshotStatusStyle.style(s.status))
                }
                .width(min: 80, ideal: 100)
                TableColumn("Found") { s in count(s.jobsFound) }
                    .width(min: 36, ideal: 44)
                TableColumn("Kept") { s in count(s.jobsKept) }
                    .width(min: 36, ideal: 44)
                TableColumn("New") { s in count(s.jobsNew, highlight: true) }
                    .width(min: 36, ideal: 44)
                TableColumn("Error") { s in
                    Text(s.error.isEmpty ? "" : s.error)
                        .font(TypeScale.caption)
                        .foregroundStyle(SemanticColor.negative)
                        .lineLimit(2)
                        .help(s.error)
                }
                .width(min: 100, ideal: 150)
                TableColumn("Run") { s in
                    Text(DateFormatting.shortDateTime(s.createdAt))
                        .font(TypeScale.caption)
                        .foregroundStyle(SemanticColor.textSecondary)
                        .help("Run \(String(s.runId))")
                }
                .width(min: 90, ideal: 110)
            }
            .frame(minWidth: 0, maxWidth: .infinity, minHeight: 0, maxHeight: .infinity)
            .loadingOverlay(snapshots.isLoading)
        }
    }

    private func count(_ n: Int32, highlight: Bool = false) -> some View {
        Text(String(n))
            .monospacedDigit()
            .fontWeight(highlight && n > 0 ? .semibold : .regular)
            .foregroundStyle(n == 0 ? SemanticColor.textTertiary
                             : highlight ? SemanticColor.positive : SemanticColor.textPrimary)
            .frame(maxWidth: .infinity, alignment: .trailing)
    }

    // MARK: loading

    private func loadRuns() async {
        if runs.value == nil { runs = .loading }
        do {
            let rows = try await core.listScanRuns(limit: 30)
            runs = .loaded(rows)
            if selectedRun == nil { selectedRun = rows.first?.id }
        } catch {
            runs = .failed(AppError(error))
        }
    }

    /// `quiet`: a refresh because the data changed elsewhere, without the loading indicator.
    private func loadSnapshots(quiet: Bool = false) async {
        // Wait for the runs: the first query should be the latest run's, not every run's.
        guard runs.value != nil else { return }
        let previous = snapshots.value
        if !quiet || previous == nil { snapshots = .loading }
        do {
            snapshots = .loaded(try await core.listSnapshots(runId: selectedRun, status: statusFilter))
        } catch is CancellationError {
            if let previous { snapshots = .loaded(previous) }
        } catch {
            snapshots = .failed(AppError(error))
        }
    }
}

/// One scan run in the runs list: when, how long, and the headline counts.
private struct RunRow: View {
    let run: ScanRunRow

    var body: some View {
        let summary = run.summary
        VStack(alignment: .leading, spacing: Spacing.xxs) {
            HStack {
                Text(DateFormatting.shortDateTime(run.startedAt)).fontWeight(.medium).lineLimit(1)
                Spacer()
                if run.finishedAt == nil {
                    StatusBadge(StatusStyle(label: "Unfinished", tone: .muted))
                        .help("No finish time recorded: the run is in progress or was interrupted")
                } else if let duration = run.durationText {
                    Text(duration).font(TypeScale.caption).foregroundStyle(SemanticColor.textSecondary)
                }
            }
            HStack(spacing: Spacing.s) {
                Text("\(String(summary.companies)) companies")
                if summary.newPositionsAuto > 0 {
                    Text("\(String(summary.newPositionsAuto)) new").foregroundStyle(SemanticColor.positive)
                }
                if summary.needsReview > 0 {
                    Text("\(String(summary.needsReview)) to review").foregroundStyle(SemanticColor.warning)
                }
                if summary.errors > 0 {
                    Text("\(String(summary.errors)) errors").foregroundStyle(SemanticColor.negative)
                }
            }
            .font(TypeScale.caption)
            .foregroundStyle(SemanticColor.textSecondary)
            .lineLimit(1)
        }
        .padding(.vertical, Spacing.xxs)
    }
}

#Preview { ScansView().environment(\.core, PreviewCore()).frame(width: 1100, height: 700) }

#Preview("Empty") { ScansView().environment(\.core, PreviewCore(empty: true)).frame(width: 900, height: 600) }
