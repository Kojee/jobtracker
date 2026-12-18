import SwiftUI

/// Applications sent per day (stacked with interviews and rejections), counters, and the list of applications
/// oldest first (ApplicationsView.vue). Selecting a row opens the same position drawer as the Positions page.
struct ApplicationsView: View {
    @Environment(\.core) private var core

    @State private var state: LoadState<[ApplicationRow]> = .idle
    @State private var rows: [ApplicationRow] = []
    @State private var range: ApplicationsRange = .days30
    @State private var shown = Set(ApplicationEvent.allCases)
    @State private var search = ""
    @State private var selection: ApplicationRow.ID?

    private var stats: ApplicationsStats { ApplicationsStats(rows: rows) }
    private var buckets: [DayBucket] { ApplicationsBucketing.buckets(rows, range: range) }
    private var listed: [ApplicationRow] {
        ApplicationsBucketing.filter(ApplicationsBucketing.sortedOldestFirst(rows), search: search)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.l) {
            header
            if let error = state.error {
                ErrorBanner(error: error, onRetry: { Task { await reload() } })
            }
            if rows.isEmpty, state.value != nil {
                EmptyState(title: "No applications yet", systemImage: SidebarItem.applications.systemImage,
                           message: "Positions you mark as applied (from the Apply queue, a position or the "
                               + "extension) show up here.")
            } else {
                tiles
                ApplicationsChart(buckets: buckets, shown: $shown)
                table
            }
        }
        .padding(Spacing.page)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .loadingOverlay(state.isLoading && rows.isEmpty)
        .navigationTitle("Applications")
        .searchable(text: $search, placement: .toolbar, prompt: "Company or title")
        .inspector(isPresented: Binding(get: { selection != nil }, set: { if !$0 { selection = nil } })) {
            Group {
                if let id = selection {
                    PositionDrawer(positionId: id,
                                   onChanged: { _ in Task { await reload() } },
                                   onDeleted: { id in removeRow(id) },
                                   onOpenDocument: { core.openDocumentEditor($0.id) })
                        .id(id)
                }
            }
            .inspectorColumnWidth(min: 360, ideal: 440, max: 640)
        }
        .task(id: core.dataVersion) { await reload() }
    }

    private var header: some View {
        HStack(alignment: .firstTextBaseline, spacing: Spacing.m) {
            Text("Applications").font(TypeScale.pageTitle)
            Text(String(rows.count)).font(TypeScale.secondary).foregroundStyle(SemanticColor.textSecondary)
            Spacer()
            Picker("Range", selection: $range) {
                ForEach(ApplicationsRange.allCases) { Text($0.label).tag($0) }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .fixedSize()
            .help("Days shown in the chart")
            Button {
                Task { await reload() }
            } label: {
                Label("Reload", systemImage: "arrow.clockwise")
            }
            .labelStyle(.iconOnly)
            .help("Reload")
        }
    }

    private var tiles: some View {
        HStack(spacing: Spacing.m) {
            ApplicationsStatTile(label: "Applied", value: stats.applied.formatted(),
                                 detail: "\(stats.appliedLast7Days.formatted()) in the last 7 days")
            ApplicationsStatTile(label: "Interviewing", value: stats.interviewed.formatted())
            ApplicationsStatTile(label: "Offers", value: stats.offers.formatted())
            ApplicationsStatTile(label: "Rejected", value: stats.rejected.formatted())
            ApplicationsStatTile(
                label: "Response rate",
                value: stats.responseRate.map { $0.formatted(.percent.precision(.fractionLength(0))) } ?? "–",
                detail: "interviewing + offers / applied")
        }
    }

    private var table: some View {
        Table(listed, selection: $selection) {
            TableColumn("Company") { Text($0.companyName) }
                .width(min: 100, ideal: 160)
            TableColumn("Title") { Text($0.title).help($0.title) }
                .width(min: 160, ideal: 320)
            TableColumn("Status") { StatusBadge(positionStatus: $0.status) }
                .width(min: 90, ideal: 110, max: 140)
            TableColumn("Applied") { ApplicationsDayCell(value: $0.appliedAt) }
                .width(min: 80, ideal: 100, max: 130)
            TableColumn("Interviewed") { ApplicationsDayCell(value: $0.interviewedAt) }
                .width(min: 80, ideal: 100, max: 130)
            TableColumn("Rejected") { ApplicationsDayCell(value: $0.rejectedAt) }
                .width(min: 80, ideal: 100, max: 130)
        }
        .frame(minHeight: 160)
        .overlay {
            if listed.isEmpty, !search.isEmpty {
                ContentUnavailableView.search(text: search)
            }
        }
    }

    private func removeRow(_ id: Int64) {
        rows.removeAll { $0.id == id }
        if selection == id { selection = nil }
    }

    private func reload() async {
        if state.value == nil { state = .loading }
        do {
            let loaded = try await core.applications()
            rows = loaded
            state = .loaded(loaded)
            if let id = selection, !loaded.contains(where: { $0.id == id }) { selection = nil }
        } catch {
            state = .failed(AppError(error))
        }
    }
}

private struct ApplicationsDayCell: View {
    let value: String?

    var body: some View {
        Text(DateFormatting.short(value))
            .monospacedDigit()
            .foregroundStyle(value == nil ? SemanticColor.textTertiary : SemanticColor.textPrimary)
    }
}

/// Number with a label, for the counters above the chart.
private struct ApplicationsStatTile: View {
    let label: String
    let value: String
    var detail: String?

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.xxs) {
            Text(label).font(TypeScale.caption).foregroundStyle(SemanticColor.textSecondary)
            Text(value).font(TypeScale.metric).lineLimit(1).minimumScaleFactor(0.6)
            Text(detail ?? " ").font(TypeScale.caption).foregroundStyle(SemanticColor.textTertiary).lineLimit(1)
        }
        .padding(Spacing.m)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(SemanticColor.surface, in: RoundedRectangle(cornerRadius: Radius.panel))
        .accessibilityElement(children: .combine)
    }
}

#Preview("Applications") {
    ApplicationsView().environment(\.core, PreviewCore()).frame(width: 1000, height: 760)
}

#Preview("Empty") {
    ApplicationsView().environment(\.core, PreviewCore(empty: true)).frame(width: 1000, height: 600)
}
