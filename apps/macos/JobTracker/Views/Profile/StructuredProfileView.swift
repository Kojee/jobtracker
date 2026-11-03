import SwiftUI

/// Read-only view of `ProfileRow.dataJson` (the structured profile written by `/profile`): scalars as key/value rows,
/// string lists as chips, lists of objects (experience, education) as cards, nested objects indented.
struct StructuredProfileView: View {
    let dataJson: String

    var body: some View {
        switch ProfileJSON.parse(dataJson) {
        case let .object(object)? where !object.isEmpty:
            VStack(alignment: .leading, spacing: Spacing.m) {
                ForEach(StructuredProfileOrder.sorted(object), id: \.key) { entry in
                    StructuredEntry(key: entry.key, value: entry.value, depth: 0)
                }
            }
            .textSelection(.enabled)
        case .some(let value) where !value.isEmpty:
            Text(value.displayText).font(TypeScale.monoSmall).textSelection(.enabled)
        default:
            Text("Empty. Run /profile in your agent to extract it from the CV.")
                .font(TypeScale.secondary)
                .foregroundStyle(SemanticColor.textSecondary)
        }
    }
}

private struct StructuredEntry: View {
    let key: String
    let value: ProfileJSON
    let depth: Int

    var body: some View {
        switch value {
        case let .array(items) where items.allSatisfy(\.isScalar):
            VStack(alignment: .leading, spacing: Spacing.xs) {
                label
                if items.isEmpty {
                    Text("—").foregroundStyle(SemanticColor.textTertiary)
                } else {
                    ProfileFlowLayout(spacing: Spacing.xs) {
                        ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                            Text(item.displayText)
                                .font(TypeScale.secondary)
                                .padding(.horizontal, Spacing.s)
                                .padding(.vertical, Spacing.xxs)
                                .background(SemanticColor.separator.opacity(0.35), in: Capsule())
                        }
                    }
                }
            }
        case let .array(items):
            DisclosureGroup {
                VStack(alignment: .leading, spacing: Spacing.s) {
                    ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                        StructuredCard(value: item, depth: depth + 1)
                    }
                }
                .padding(.top, Spacing.xs)
            } label: {
                HStack(spacing: Spacing.xs) {
                    label
                    Text(String(items.count)).font(TypeScale.caption).foregroundStyle(SemanticColor.textSecondary)
                }
            }
        case let .object(object):
            DisclosureGroup {
                VStack(alignment: .leading, spacing: Spacing.s) {
                    ForEach(StructuredProfileOrder.sorted(object, preferred: StructuredProfileOrder.entryPreferred),
                            id: \.key) { entry in
                        AnyView(StructuredEntry(key: entry.key, value: entry.value, depth: depth + 1))
                    }
                }
                .padding(.top, Spacing.xs)
                .padding(.leading, Spacing.s)
            } label: { label }
        default:
            HStack(alignment: .firstTextBaseline, spacing: Spacing.s) {
                label.frame(minWidth: 140, alignment: .leading)
                Text(value.displayText)
                    .font(TypeScale.body)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private var label: some View {
        Text(StatusStyle.humanize(key))
            .font(depth == 0 ? TypeScale.secondary.weight(.semibold) : TypeScale.secondary)
            .foregroundStyle(depth == 0 ? SemanticColor.textPrimary : SemanticColor.textSecondary)
    }
}

/// One entry of a list of objects (a job, a degree), as a small card.
private struct StructuredCard: View {
    let value: ProfileJSON
    let depth: Int

    var body: some View {
        Group {
            if case let .object(object) = value {
                VStack(alignment: .leading, spacing: Spacing.xs) {
                    ForEach(StructuredProfileOrder.sorted(object, preferred: StructuredProfileOrder.entryPreferred),
                            id: \.key) { entry in
                        AnyView(StructuredEntry(key: entry.key, value: entry.value, depth: depth))
                    }
                }
            } else {
                AnyView(StructuredEntry(key: "item", value: value, depth: depth))
            }
        }
        .padding(Spacing.s)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(SemanticColor.background, in: RoundedRectangle(cornerRadius: Radius.card))
        .overlay(RoundedRectangle(cornerRadius: Radius.card).strokeBorder(SemanticColor.separator))
    }
}

#Preview {
    ScrollView {
        StructuredProfileView(dataJson: Fixtures.structuredProfileJson).padding()
    }
    .frame(width: 600, height: 600)
}
