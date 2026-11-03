import SwiftUI

/// Temporary page used by the shell's placeholder views: title, what the page will hold, and one live number from
/// the core to prove the wiring. Delete once no view uses it (packages 16 to 21 replace every placeholder).
struct SectionPlaceholder: View {
    struct Metric: Sendable {
        var value: String
        var label: String
    }

    let title: String
    let systemImage: String
    let summary: String
    let load: @MainActor () async throws -> Metric

    @State private var state: LoadState<Metric> = .idle

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.l) {
            Label(title, systemImage: systemImage).font(TypeScale.pageTitle)
            Text(summary).font(TypeScale.secondary).foregroundStyle(SemanticColor.textSecondary)
            if let error = state.error {
                ErrorBanner(error: error, onRetry: { Task { await reload() } })
            }
            VStack(alignment: .leading, spacing: Spacing.xs) {
                Text(state.value?.value ?? "–")
                    .font(TypeScale.metric)
                    .textSelection(.enabled)
                    .accessibilityIdentifier("placeholder-metric")
                Text(state.value?.label ?? " ").font(TypeScale.caption).foregroundStyle(SemanticColor.textSecondary)
            }
            .padding(Spacing.l)
            .frame(minWidth: 220, alignment: .leading)
            .background(SemanticColor.surface, in: RoundedRectangle(cornerRadius: Radius.panel))
            .loadingOverlay(state.isLoading)
            Spacer()
        }
        .padding(Spacing.page)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .navigationTitle(title)
        .task { await reload() }
    }

    private func reload() async {
        state = .loading
        do {
            state = .loaded(try await load())
        } catch {
            state = .failed(AppError(error))
        }
    }
}
