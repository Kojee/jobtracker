import AppKit
import SwiftUI

/// One prepared application in the Apply queue.
struct ApplyCard: View {
    let row: PositionRow
    /// Nil while loading.
    let detail: PositionDetail?
    /// Nil while loading.
    let documents: [DocumentRow]?
    let isSelected: Bool
    let isBusy: Bool
    var onSelect: () -> Void = {}
    var onMarkApplied: () -> Void = {}
    var onNotInterested: () -> Void = {}

    @Environment(\.openURL) private var openURL
    @State private var answersExpanded = false
    @State private var copied: String?

    private var answers: [ApplyPrepAnswer] { detail.map { ApplyPrepAnswer.decodeList($0.prepAnswersJson) } ?? [] }

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.m) {
            header
            if let note = detail?.prepNote, !note.isEmpty {
                Text(note)
                    .font(TypeScale.body)
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
            } else if detail == nil {
                ProgressView().controlSize(.small)
            }
            documentsRow
            if !answers.isEmpty {
                DisclosureGroup(isExpanded: $answersExpanded) {
                    VStack(alignment: .leading, spacing: Spacing.m) {
                        ForEach(Array(answers.enumerated()), id: \.offset) { index, answer in
                            answerView(answer, key: "answer-\(index)")
                        }
                    }
                    .padding(.top, Spacing.s)
                } label: {
                    Text(answers.count == 1 ? "1 drafted answer" : "\(answers.count) drafted answers")
                        .font(TypeScale.secondary)
                }
            }
            actions
        }
        .padding(Spacing.l)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(SemanticColor.surface, in: RoundedRectangle(cornerRadius: Radius.panel))
        .overlay(
            RoundedRectangle(cornerRadius: Radius.panel)
                .strokeBorder(isSelected ? SemanticColor.accent : SemanticColor.separator, lineWidth: isSelected ? 2 : 1)
        )
        .opacity(row.isOpen ? 1 : 0.6)
        .contentShape(Rectangle())
        .onTapGesture(perform: onSelect)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(row.companyName), \(row.title)")
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }

    // MARK: header

    private var header: some View {
        HStack(alignment: .top, spacing: Spacing.m) {
            ScorePill(score: row.matchScore, priority: row.priority, stale: row.scoreStale)
            VStack(alignment: .leading, spacing: Spacing.xxs) {
                HStack(spacing: Spacing.s) {
                    Text(row.companyName).font(TypeScale.section)
                    if !row.isOpen {
                        StatusBadge(StatusStyle(label: "posting closed", tone: .muted))
                    }
                }
                Text(row.title).font(TypeScale.body).textSelection(.enabled)
                HStack(spacing: Spacing.s) {
                    if !row.location.isEmpty { Label(row.location, systemImage: "mappin.and.ellipse") }
                    Label(postedText, systemImage: "calendar")
                    if !row.salary.isEmpty { Label(row.salary, systemImage: "banknote") }
                }
                .font(TypeScale.caption)
                .foregroundStyle(SemanticColor.textSecondary)
                .labelStyle(.titleAndIcon)
            }
            Spacer(minLength: 0)
        }
    }

    private var postedText: String {
        let source = row.postedAt ?? row.firstSeenAt
        guard let date = DateFormatting.parse(source) else { return "posted —" }
        let days = DateFormatting.daysSince(date)
        let age = days == 0 ? "today" : days == 1 ? "yesterday" : "\(days) days ago"
        return (row.postedAt == nil ? "first seen " : "posted ") + age
    }

    // MARK: documents

    private var documentsRow: some View {
        HStack(alignment: .top, spacing: Spacing.l) {
            ForEach(ApplyDocumentKind.allCases) { kind in
                documentView(kind, documents?.first { $0.kind == kind.rawValue })
            }
            Spacer(minLength: 0)
        }
    }

    @ViewBuilder
    private func documentView(_ kind: ApplyDocumentKind, _ doc: DocumentRow?) -> some View {
        VStack(alignment: .leading, spacing: Spacing.xs) {
            HStack(spacing: Spacing.s) {
                Image(systemName: kind == .cv ? "doc.text" : "envelope")
                    .foregroundStyle(SemanticColor.textSecondary)
                Text(kind.label).font(TypeScale.secondary.weight(.medium))
                if let doc {
                    StatusBadge(ApplyDocumentStatus.style(doc.status))
                    if let pages = doc.pageCount {
                        Text(pages == 1 ? "1 page" : "\(pages) pages")
                            .font(TypeScale.caption).foregroundStyle(SemanticColor.textSecondary)
                    }
                } else if documents != nil {
                    Text("none").font(TypeScale.caption).foregroundStyle(SemanticColor.textTertiary)
                }
            }
            if let doc {
                HStack(spacing: Spacing.s) {
                    let pdf = doc.pdfPath.flatMap { FileManager.default.fileExists(atPath: $0) ? $0 : nil }
                    Button("Reveal PDF in Finder") {
                        if let pdf { NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: pdf)]) }
                    }
                    .disabled(pdf == nil)
                    .help(pdf ?? "No compiled PDF")
                    if kind == .coverLetter {
                        Button(copied == "cover" ? "Copied" : "Copy cover letter text") {
                            copy(doc.source, key: "cover")
                        }
                        .disabled(doc.source.isEmpty)
                    }
                }
                .controlSize(.small)
            }
        }
    }

    // MARK: answers

    private func answerView(_ answer: ApplyPrepAnswer, key: String) -> some View {
        VStack(alignment: .leading, spacing: Spacing.xs) {
            HStack(alignment: .firstTextBaseline) {
                Text(answer.question).font(TypeScale.secondary.weight(.semibold))
                    .fixedSize(horizontal: false, vertical: true)
                Spacer()
                Button(copied == key ? "Copied" : "Copy") { copy(answer.answer, key: key) }
                    .controlSize(.small)
            }
            Text(answer.answer).font(TypeScale.body).textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(Spacing.s)
        .background(SemanticColor.background, in: RoundedRectangle(cornerRadius: Radius.card))
    }

    // MARK: actions

    private var actions: some View {
        HStack(spacing: Spacing.s) {
            if let url = URL(string: row.url), !row.url.isEmpty {
                Button {
                    openURL(url)
                } label: {
                    Label("Open posting", systemImage: "arrow.up.right.square")
                }
                .help(row.url)
            }
            Spacer()
            Button("Not interested", action: onNotInterested)
            Button("Mark as applied", action: onMarkApplied)
                .buttonStyle(.borderedProminent)
                .help(isSelected ? "Mark as applied (⌘↩)" : "Mark as applied")
        }
        .disabled(isBusy)
    }

    private func copy(_ text: String, key: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
        copied = key
        Task {
            try? await Task.sleep(for: .seconds(1.5))
            if copied == key { copied = nil }
        }
    }
}

/// Match score in a coloured circle (old web UI: green >= 70, amber >= 45, red below), priority underneath.
private struct ScorePill: View {
    let score: Int32?
    let priority: Int32
    let stale: Bool

    private var tone: StatusTone {
        guard let score else { return .muted }
        return score >= 70 ? .positive : score >= 45 ? .attention : .negative
    }

    var body: some View {
        VStack(spacing: Spacing.xxs) {
            Text(score.map { String($0) } ?? "–")
                .font(TypeScale.section.monospacedDigit())
                .foregroundStyle(tone.foreground)
                .frame(width: 40, height: 40)
                .background(tone.background, in: Circle())
            Text("prio " + String(priority))
                .font(TypeScale.caption.monospacedDigit())
                .foregroundStyle(SemanticColor.textSecondary)
        }
        .help(stale ? "Match score (stale: the profile changed since scoring); priority adds freshness"
            : "Match score; priority adds a freshness bonus")
        .accessibilityElement(children: .combine)
        .accessibilityLabel("Score \(score.map { String($0) } ?? "none"), priority \(String(priority))")
    }
}

#Preview("Card") {
    let row = Fixtures.positions[0]
    var detail = Fixtures.detail(for: row)
    detail.prepAnswersJson = #"[{"question": "Why us?", "answer": "Because agents."}]"#
    let docs = [
        DocumentRow(id: 10, kind: "cv", positionId: row.id, isBase: false, source: "", status: "ok", errorsJson: "[]",
                    pageCount: 2, compiledAt: Fixtures.now, pdfPath: "/tmp/cv.pdf", sent: false, updatedAt: Fixtures.now),
        DocumentRow(id: 11, kind: "cover_letter", positionId: row.id, isBase: false, source: "Dear team,",
                    status: "error", errorsJson: "[]", pageCount: nil, compiledAt: nil, pdfPath: nil,
                    sent: false, updatedAt: Fixtures.now),
    ]
    return ApplyCard(row: row, detail: detail, documents: docs, isSelected: true, isBusy: false)
        .padding()
        .frame(width: 760)
}
