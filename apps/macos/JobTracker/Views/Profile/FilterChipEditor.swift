import SwiftUI

/// The editing rules of a scan-filter list: trimmed, no empty entries, no duplicates (case-insensitive, since the
/// filters match case-insensitively), insertion order kept.
struct FilterChipList: Equatable {
    private(set) var items: [String]

    init(_ items: [String] = []) {
        self.items = []
        for item in items { add(item) }
    }

    /// Adds `raw` trimmed; false (and no change) when it is blank or already present.
    @discardableResult
    mutating func add(_ raw: String) -> Bool {
        let value = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !value.isEmpty, !contains(value) else { return false }
        items.append(value)
        return true
    }

    /// Adds every comma-separated part of `raw` (pasting "London, Remote" adds two). True if anything was added.
    @discardableResult
    mutating func addAll(_ raw: String) -> Bool {
        raw.split(separator: ",").reduce(false) { added, part in add(String(part)) || added }
    }

    @discardableResult
    mutating func remove(_ item: String) -> Bool {
        guard let i = items.firstIndex(where: { $0.caseInsensitiveCompare(item) == .orderedSame }) else { return false }
        items.remove(at: i)
        return true
    }

    func contains(_ item: String) -> Bool {
        items.contains { $0.caseInsensitiveCompare(item.trimmingCharacters(in: .whitespaces)) == .orderedSame }
    }
}

/// Token editor: chips with ×, a text field that adds on Enter. Calls `onCommit` with the new list after each change.
struct FilterChipEditor: View {
    let title: String
    let help: String
    let items: [String]
    var placeholder = "Add…"
    var tone: StatusTone = .info
    let onCommit: ([String]) -> Void

    @State private var draft = ""

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.s) {
            Text(title).font(TypeScale.secondary.weight(.medium))
            Text(help)
                .font(TypeScale.caption)
                .foregroundStyle(SemanticColor.textSecondary)
                .fixedSize(horizontal: false, vertical: true)
            if items.isEmpty {
                Text("Empty: no filtering on this dimension.")
                    .font(TypeScale.caption)
                    .foregroundStyle(SemanticColor.textTertiary)
            } else {
                ProfileFlowLayout(spacing: Spacing.xs) {
                    ForEach(items, id: \.self) { item in chip(item) }
                }
            }
            TextField(placeholder, text: $draft)
                .textFieldStyle(.roundedBorder)
                .frame(maxWidth: 280)
                .onSubmit(add)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func chip(_ item: String) -> some View {
        HStack(spacing: Spacing.xs) {
            Text(item).font(TypeScale.secondary)
            Button {
                var list = FilterChipList(items)
                if list.remove(item) { onCommit(list.items) }
            } label: {
                Image(systemName: "xmark").font(.caption2.weight(.bold))
            }
            .buttonStyle(.borderless)
            .help("Remove \(item)")
            .accessibilityLabel("Remove \(item)")
        }
        .foregroundStyle(tone.foreground)
        .padding(.horizontal, Spacing.s)
        .padding(.vertical, Spacing.xxs + 1)
        .background(tone.background, in: Capsule())
    }

    private func add() {
        var list = FilterChipList(items)
        if list.addAll(draft) { onCommit(list.items) }
        draft = ""
    }
}

/// Lays children out left to right, wrapping to new lines.
struct ProfileFlowLayout: Layout {
    var spacing: CGFloat = Spacing.xs

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let rows = arrange(subviews, width: proposal.width ?? .infinity)
        let width = rows.map(\.width).max() ?? 0
        let height = rows.map(\.height).reduce(0, +) + spacing * CGFloat(max(0, rows.count - 1))
        return CGSize(width: width, height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var y = bounds.minY
        for row in arrange(subviews, width: bounds.width) {
            var x = bounds.minX
            for index in row.indices {
                let size = subviews[index].sizeThatFits(.unspecified)
                subviews[index].place(at: CGPoint(x: x, y: y), proposal: ProposedViewSize(size))
                x += size.width + spacing
            }
            y += row.height + spacing
        }
    }

    private struct Row {
        var indices: [Int] = []
        var width: CGFloat = 0
        var height: CGFloat = 0
    }

    private func arrange(_ subviews: Subviews, width: CGFloat) -> [Row] {
        var rows: [Row] = []
        var current = Row()
        for index in subviews.indices {
            let size = subviews[index].sizeThatFits(.unspecified)
            let needed = current.indices.isEmpty ? size.width : current.width + spacing + size.width
            if needed > width, !current.indices.isEmpty {
                rows.append(current)
                current = Row()
            }
            current.width = current.indices.isEmpty ? size.width : current.width + spacing + size.width
            current.height = max(current.height, size.height)
            current.indices.append(index)
        }
        if !current.indices.isEmpty { rows.append(current) }
        return rows
    }
}

#Preview {
    FilterChipEditor(title: "Title keywords", help: "Only keep positions whose title contains one of these.",
               items: ["engineer", "developer", "machine learning"], onCommit: { _ in })
        .padding()
        .frame(width: 420)
}
