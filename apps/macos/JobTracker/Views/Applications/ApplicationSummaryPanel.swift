import SwiftUI

/// Read-only summary of one applied position (inspector of the Applications page).
struct ApplicationSummaryPanel: View {
    let id: Int64

    @Environment(\.core) private var core
    @Environment(\.openURL) private var openURL
    @State private var state: LoadState<PositionDetail> = .idle

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Spacing.m) {
                if let error = state.error {
                    ErrorBanner(error: error, onRetry: { Task { await load() } })
                }
                if let detail = state.value {
                    content(detail)
                }
            }
            .padding(Spacing.l)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .loadingOverlay(state.isLoading)
        .task(id: id) { await load() }
    }

    @ViewBuilder
    private func content(_ d: PositionDetail) -> some View {
        let row = d.row
        VStack(alignment: .leading, spacing: Spacing.xs) {
            Text(row.companyName).font(TypeScale.secondary).foregroundStyle(SemanticColor.textSecondary)
            Text(row.title).font(TypeScale.section).textSelection(.enabled)
            HStack(spacing: Spacing.s) {
                StatusBadge(positionStatus: row.status, isOpen: row.isOpen)
                if !row.isOpen {
                    Text("posting closed").font(TypeScale.caption).foregroundStyle(SemanticColor.textTertiary)
                }
            }
        }
        Grid(alignment: .leading, horizontalSpacing: Spacing.m, verticalSpacing: Spacing.xs) {
            field("Location", row.location.isEmpty ? "—" : row.location)
            if !row.salary.isEmpty { field("Salary", row.salary) }
            field("Match score", row.matchScore.map { String($0) } ?? "—")
            field("Posted", DateFormatting.short(row.postedAt))
            field("Applied", DateFormatting.short(row.appliedAt))
            field("Interviewed", DateFormatting.short(d.interviewedAt))
            field("Rejected", DateFormatting.short(d.rejectedAt))
            field("Position", "#" + String(row.id))
        }
        .font(TypeScale.secondary)
        if !row.url.isEmpty, let url = URL(string: row.url) {
            Button("Open posting") { openURL(url) }
                .help(row.url)
        }
        section("Next action", d.nextAction)
        section("Contact", d.contact)
        section("Notes", d.notes)
        section("Match rationale", d.matchRationale)
        if !d.comments.isEmpty {
            VStack(alignment: .leading, spacing: Spacing.xs) {
                Text("Comments").font(TypeScale.caption.weight(.semibold))
                    .foregroundStyle(SemanticColor.textSecondary)
                ForEach(d.comments) { c in
                    VStack(alignment: .leading, spacing: Spacing.xxs) {
                        Text(DateFormatting.shortDateTime(c.createdAt)).font(TypeScale.caption)
                            .foregroundStyle(SemanticColor.textTertiary)
                        Text(c.text).font(TypeScale.secondary).textSelection(.enabled)
                    }
                }
            }
        }
    }

    private func field(_ label: String, _ value: String) -> some View {
        GridRow {
            Text(label).foregroundStyle(SemanticColor.textSecondary)
            Text(value).monospacedDigit().textSelection(.enabled)
        }
    }

    @ViewBuilder
    private func section(_ title: String, _ text: String) -> some View {
        if !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            VStack(alignment: .leading, spacing: Spacing.xxs) {
                Text(title).font(TypeScale.caption.weight(.semibold)).foregroundStyle(SemanticColor.textSecondary)
                Text(text).font(TypeScale.secondary).textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private func load() async {
        state = .loading
        do {
            state = .loaded(try await core.getPosition(id: id))
        } catch {
            state = .failed(AppError(error))
        }
    }
}

#Preview {
    ApplicationSummaryPanel(id: 2).environment(\.core, PreviewCore()).frame(width: 320, height: 520)
}
