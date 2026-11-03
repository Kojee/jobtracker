import SwiftUI

/// Centered placeholder for an empty list or page, with an optional action.
struct EmptyState: View {
    let title: String
    let systemImage: String
    var message: String?
    var actionTitle: String?
    var action: (() -> Void)?

    var body: some View {
        ContentUnavailableView {
            Label(title, systemImage: systemImage)
        } description: {
            if let message { Text(message) }
        } actions: {
            if let actionTitle, let action {
                Button(actionTitle, action: action)
            }
        }
    }
}

#Preview {
    EmptyState(title: "No positions yet", systemImage: "briefcase",
               message: "Run /scan from your agent to fetch the careers pages.", actionTitle: "Refresh", action: {})
}
