import SwiftUI

/// Browser-extension captures waiting for `/scan` to turn them into positions, with a delete button each.
struct PendingCapturesSection: View {
    @Environment(\.core) private var core
    @State private var state: LoadState<[CaptureRow]> = .idle

    private var captures: [CaptureRow] { state.value ?? [] }

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.s) {
            HStack(alignment: .firstTextBaseline, spacing: Spacing.s) {
                Text("Pending captures").font(TypeScale.section)
                Text(String(captures.count))
                    .font(TypeScale.secondary)
                    .foregroundStyle(SemanticColor.textSecondary)
                Spacer()
                Text("Pages sent from the browser extension. /scan processes them into positions.")
                    .font(TypeScale.caption)
                    .foregroundStyle(SemanticColor.textSecondary)
            }
            if let error = state.error {
                ErrorBanner(error: error, onRetry: { Task { await reload() } })
            }
            if state.value != nil && captures.isEmpty {
                Text("Nothing captured is waiting. Click the extension on a job posting or listing page to send it here.")
                    .font(TypeScale.secondary)
                    .foregroundStyle(SemanticColor.textTertiary)
                    .padding(.vertical, Spacing.s)
            } else {
                table
                    .frame(height: min(220, CGFloat(max(captures.count, 2)) * 28 + 30))
                    .loadingOverlay(state.isLoading)
            }
        }
        .task(id: core.dataVersion) { await reload() }
    }

    private var table: some View {
        Table(captures) {
            TableColumn("Page") { c in
                if let url = URL(string: c.url) {
                    Link(c.title.isEmpty ? c.url : c.title, destination: url)
                        .lineLimit(1)
                        .help(c.url)
                } else {
                    Text(c.title.isEmpty ? c.url : c.title).lineLimit(1)
                }
            }
            .width(min: 160, ideal: 300)
            TableColumn("URL") { c in
                Text(c.url)
                    .font(TypeScale.monoSmall)
                    .foregroundStyle(SemanticColor.textSecondary)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .textSelection(.enabled)
            }
            .width(min: 140, ideal: 300)
            TableColumn("Company") { c in
                Text(c.companyName ?? "—")
                    .foregroundStyle(c.companyName == nil ? SemanticColor.textTertiary : SemanticColor.textPrimary)
            }
            .width(min: 80, ideal: 120)
            TableColumn("Captured") { c in
                Text(DateFormatting.shortDateTime(c.createdAt))
                    .foregroundStyle(SemanticColor.textSecondary)
            }
            .width(min: 90, ideal: 140)
            TableColumn("") { c in
                Button { Task { await delete(c) } } label: { Image(systemName: "trash") }
                    .buttonStyle(.borderless)
                    .help("Delete this capture")
                    .accessibilityLabel("Delete capture \(c.title.isEmpty ? c.url : c.title)")
            }
            .width(28)
        }
    }

    private func reload() async {
        if state.value == nil { state = .loading }
        do {
            state = .loaded(try await core.listCaptures(status: "pending"))
        } catch {
            state = .failed(AppError(error))
        }
    }

    private func delete(_ c: CaptureRow) async {
        do {
            try await core.deleteCapture(id: c.id)
            state = .loaded(captures.filter { $0.id != c.id })
            await core.refreshStats()
        } catch {
            core.report(error)
        }
    }
}

#Preview {
    PendingCapturesSection().environment(\.core, PreviewCore()).padding().frame(width: 900, height: 300)
}
