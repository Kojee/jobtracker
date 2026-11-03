import SwiftUI

/// Spinner over the content while `isLoading`; the content stays visible (dimmed) so reloads do not flash.
struct LoadingOverlay: ViewModifier {
    let isLoading: Bool
    var label: String?

    func body(content: Content) -> some View {
        content
            .opacity(isLoading ? 0.5 : 1)
            .overlay {
                if isLoading {
                    VStack(spacing: Spacing.s) {
                        ProgressView().controlSize(.regular)
                        if let label {
                            Text(label).font(TypeScale.secondary).foregroundStyle(SemanticColor.textSecondary)
                        }
                    }
                    .padding(Spacing.l)
                    .background(.regularMaterial, in: RoundedRectangle(cornerRadius: Radius.panel))
                }
            }
            .animation(.easeInOut(duration: 0.15), value: isLoading)
    }
}

extension View {
    func loadingOverlay(_ isLoading: Bool, label: String? = nil) -> some View {
        modifier(LoadingOverlay(isLoading: isLoading, label: label))
    }
}

#Preview {
    List(["One", "Two", "Three"], id: \.self) { Text($0) }
        .loadingOverlay(true, label: "Loading positions")
        .frame(width: 300, height: 200)
}
