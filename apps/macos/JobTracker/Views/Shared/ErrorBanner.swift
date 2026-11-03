import SwiftUI

/// Dismissable banner for an `AppError`, shown at the top of a page or of the window.
struct ErrorBanner: View {
    let error: AppError
    var onRetry: (() -> Void)?
    var onDismiss: (() -> Void)?

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Spacing.s) {
            Image(systemName: error.kind == .invalid ? "exclamationmark.circle.fill" : "exclamationmark.triangle.fill")
                .foregroundStyle(SemanticColor.negative)
            VStack(alignment: .leading, spacing: Spacing.xxs) {
                Text(error.title).font(TypeScale.section)
                Text(error.message)
                    .font(TypeScale.secondary)
                    .foregroundStyle(SemanticColor.textSecondary)
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: Spacing.s)
            if let onRetry {
                Button("Retry", action: onRetry)
            }
            if let onDismiss {
                Button(action: onDismiss) { Image(systemName: "xmark") }
                    .buttonStyle(.borderless)
                    .help("Dismiss")
                    .accessibilityLabel("Dismiss")
            }
        }
        .padding(Spacing.m)
        .background(SemanticColor.negative.opacity(0.1), in: RoundedRectangle(cornerRadius: Radius.card))
        .overlay(RoundedRectangle(cornerRadius: Radius.card).strokeBorder(SemanticColor.negative.opacity(0.3)))
    }
}

#Preview {
    ErrorBanner(error: AppError(kind: .invalid, message: "applied_at: \"03/11\" is not a YYYY-MM-DD date"),
                onRetry: {}, onDismiss: {})
        .padding()
        .frame(width: 520)
}
