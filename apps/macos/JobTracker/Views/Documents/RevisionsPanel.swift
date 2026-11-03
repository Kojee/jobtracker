import SwiftUI

/// Revision list on the left, diff of the selected revision against the current text on the right.
struct RevisionsPanel: View {
    let revisions: [RevisionRow]
    let isLoading: Bool
    let selectedId: Int64?
    let diff: [LineDiff.Line]
    let isBusy: Bool
    var onSelect: (Int64?) -> Void
    var onRestore: () -> Void
    var onRevealPDF: (String) -> Void

    private var selected: RevisionRow? { revisions.first { $0.id == selectedId } }

    var body: some View {
        VSplitView {
            list
                .frame(maxWidth: .infinity, minHeight: 110, idealHeight: 190, maxHeight: 360)
            detail
                .frame(maxWidth: .infinity, minHeight: 200, maxHeight: .infinity)
        }
    }

    private var list: some View {
        List(selection: Binding(get: { selectedId }, set: { onSelect($0) })) {
            ForEach(revisions, id: \.id) { revision in
                RevisionRowView(revision: revision)
                    .tag(Optional(revision.id))
            }
        }
        .listStyle(.inset)
        .overlay {
            if revisions.isEmpty {
                if isLoading {
                    ProgressView()
                } else {
                    EmptyState(title: "No revisions", systemImage: "clock.arrow.circlepath",
                               message: "Each save adds one.")
                }
            }
        }
    }

    @ViewBuilder
    private var detail: some View {
        if let selected {
            VStack(spacing: 0) {
                let stats = LineDiff.stats(diff)
                HStack(spacing: Spacing.s) {
                    Text("Changes from this revision to the current text:")
                        .font(TypeScale.caption)
                        .foregroundStyle(SemanticColor.textSecondary)
                    Text("+\(stats.added)").font(TypeScale.monoSmall).foregroundStyle(SemanticColor.positive)
                    Text("−\(stats.removed)").font(TypeScale.monoSmall).foregroundStyle(SemanticColor.negative)
                    Spacer(minLength: Spacing.s)
                    if selected.sent, let path = selected.pdfPath {
                        Button("Reveal PDF") { onRevealPDF(path) }
                            .help("Show the PDF that was sent in Finder")
                    }
                    Button("Restore") { onRestore() }
                        .disabled(isBusy)
                        .help("Save this revision's text as a new revision")
                }
                .controlSize(.small)
                .padding(.horizontal, Spacing.m)
                .padding(.vertical, Spacing.s)
                Divider()
                if stats.added == 0, stats.removed == 0 {
                    EmptyState(title: "Identical", systemImage: "equal.circle",
                               message: "This revision has the same text as the editor.")
                } else {
                    DiffView(rows: LineDiff.collapse(diff))
                }
            }
        } else {
            EmptyState(title: "Pick a revision", systemImage: "clock.arrow.circlepath",
                       message: "See what changed since then, and restore it if needed.")
        }
    }
}

private struct RevisionRowView: View {
    let revision: RevisionRow

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.xxs) {
            HStack(spacing: Spacing.xs) {
                Text(DateFormatting.shortDateTime(revision.createdAt))
                    .font(TypeScale.secondary)
                if revision.sent {
                    StatusBadge(StatusStyle(label: "Sent", tone: .positive))
                }
                if revision.pdfPath != nil {
                    Image(systemName: "doc.richtext")
                        .foregroundStyle(SemanticColor.textTertiary)
                        .help("A PDF copy is kept for this revision")
                        .accessibilityLabel("PDF available")
                }
            }
            if !revision.note.isEmpty {
                Text(revision.note)
                    .font(TypeScale.caption)
                    .foregroundStyle(SemanticColor.textSecondary)
                    .lineLimit(2)
            }
        }
        .padding(.vertical, Spacing.xxs)
    }
}

/// Monospaced diff (long lines wrap): added lines green, removed lines red and struck through, unchanged lines dimmed.
struct DiffView: View {
    let rows: [LineDiff.Row]

    var body: some View {
        ScrollView(.vertical) {
            LazyVStack(alignment: .leading, spacing: 0) {
                ForEach(Array(rows.enumerated()), id: \.offset) { _, row in
                    switch row {
                    case let .line(line):
                        DiffLineView(line: line)
                    case let .gap(count):
                        Text("⋯ \(count) unchanged lines ⋯")
                            .font(TypeScale.caption.italic())
                            .foregroundStyle(SemanticColor.textTertiary)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, Spacing.xs)
                            .background(SemanticColor.surface)
                    }
                }
            }
            .padding(.vertical, Spacing.xs)
            .textSelection(.enabled)
        }
    }
}

private struct DiffLineView: View {
    let line: LineDiff.Line

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Spacing.xs) {
            Text(marker)
                .foregroundStyle(tint ?? SemanticColor.textTertiary)
                .frame(width: 10)
            Text(line.text.isEmpty ? " " : line.text)
                .strikethrough(line.kind == .removed, color: SemanticColor.negative.opacity(0.6))
                .foregroundStyle(line.kind == .same ? SemanticColor.textSecondary : SemanticColor.textPrimary)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .font(TypeScale.monoSmall)
        .padding(.horizontal, Spacing.s)
        .padding(.vertical, 1)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(tint?.opacity(0.16) ?? .clear)
    }

    private var marker: String {
        switch line.kind {
        case .added: "+"
        case .removed: "−"
        case .same: " "
        }
    }

    private var tint: Color? {
        switch line.kind {
        case .added: SemanticColor.positive
        case .removed: SemanticColor.negative
        case .same: nil
        }
    }
}

#Preview("Revisions") {
    RevisionsPanel(revisions: Fixtures.documentRevisions, isLoading: false,
                   selectedId: Fixtures.documentRevisions[1].id,
                   diff: LineDiff.diff(old: Fixtures.documentRevisionSource, new: Fixtures.documentCv.source),
                   isBusy: false, onSelect: { _ in }, onRestore: {}, onRevealPDF: { _ in })
        .frame(width: 560, height: 640)
}
