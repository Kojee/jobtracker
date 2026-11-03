import SwiftUI

/// Small capsule showing a status. `StatusBadge(positionStatus: row.status)` for positions.
struct StatusBadge: View {
    let style: StatusStyle
    /// Strike through, e.g. a closed posting.
    var struck: Bool = false

    init(_ style: StatusStyle, struck: Bool = false) {
        self.style = style
        self.struck = struck
    }

    init(positionStatus: String, isOpen: Bool = true) {
        self.init(.position(positionStatus), struck: !isOpen)
    }

    var body: some View {
        Text(style.label)
            .font(TypeScale.badge)
            .strikethrough(struck)
            .foregroundStyle(style.foreground)
            .padding(.horizontal, Spacing.s - 2)
            .padding(.vertical, Spacing.xxs)
            .background(style.background, in: RoundedRectangle(cornerRadius: Radius.badge))
            .opacity(struck ? 0.7 : 1)
            .accessibilityLabel("Status: \(style.label)")
    }
}

#Preview {
    VStack(alignment: .leading, spacing: Spacing.s) {
        ForEach(StatusStyle.positionStatuses, id: \.self) { StatusBadge(positionStatus: $0) }
        StatusBadge(positionStatus: "applied", isOpen: false)
        StatusBadge(.scrape("unscrapable"))
    }
    .padding()
}
