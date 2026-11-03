import SwiftUI

/// Small summary tile (label, number, optional detail) used by the Scans and Skills pages.
struct SourcesMetricTile: View {
    let label: String
    let value: String
    var detail: String?
    var tone: StatusTone?
    var compact = false

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.xxs) {
            Text(label)
                .font(TypeScale.caption)
                .foregroundStyle(SemanticColor.textSecondary)
                .lineLimit(1)
            Text(value)
                .font(compact ? .system(.title2, design: .rounded).weight(.semibold).monospacedDigit() : TypeScale.metric)
                .foregroundStyle(tone?.foreground ?? SemanticColor.textPrimary)
                .lineLimit(1)
                .minimumScaleFactor(0.6)
            if let detail {
                Text(detail)
                    .font(TypeScale.caption)
                    .foregroundStyle(SemanticColor.textSecondary)
                    .lineLimit(1)
            }
        }
        .padding(compact ? Spacing.s + 2 : Spacing.m)
        .frame(minWidth: compact ? 96 : 150, maxWidth: .infinity, alignment: .leading)
        .background(SemanticColor.surface, in: RoundedRectangle(cornerRadius: Radius.card))
        .overlay(RoundedRectangle(cornerRadius: Radius.card).strokeBorder(SemanticColor.separator.opacity(0.6)))
        .accessibilityElement(children: .combine)
    }
}

#Preview {
    HStack {
        SourcesMetricTile(label: "Companies", value: "84", compact: true)
        SourcesMetricTile(label: "Errors", value: "3", tone: .negative, compact: true)
        SourcesMetricTile(label: "Positions analysed", value: "412", detail: "96 good fit (score 70+)")
    }
    .padding()
    .frame(width: 600)
}
