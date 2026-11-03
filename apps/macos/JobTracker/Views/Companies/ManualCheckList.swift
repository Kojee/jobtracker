import SwiftUI

/// The "Check manually" mode of the Companies page: unscrapable companies with why /scan cannot read them, a link to
/// open the page, and "Mark checked" once you looked (use the browser extension on interesting postings).
struct ManualCheckList: View {
    let companies: [CompanyRow]
    /// Companies marked checked during this session, with when.
    var checkedNow: [Int64: Date] = [:]
    var onChecked: (CompanyRow) -> Void
    var onEdit: (CompanyRow) -> Void

    var body: some View {
        if companies.isEmpty {
            EmptyState(title: "Nothing to check by hand", systemImage: "checkmark.seal",
                       message: "Every company's careers page can be read by /scan.")
        } else {
            VStack(alignment: .leading, spacing: Spacing.s) {
                Text("Open each page, look for new postings and capture interesting ones with the browser extension; "
                     + "then mark the company checked.")
                    .font(TypeScale.secondary)
                    .foregroundStyle(SemanticColor.textSecondary)
                List(companies) { c in
                    row(c)
                }
                .listStyle(.inset(alternatesRowBackgrounds: true))
            }
        }
    }

    private func row(_ c: CompanyRow) -> some View {
        HStack(alignment: .top, spacing: Spacing.m) {
            VStack(alignment: .leading, spacing: Spacing.xs) {
                HStack(spacing: Spacing.s) {
                    Text(c.name).font(TypeScale.section)
                    StatusBadge(.scrape(c.scrapeStatus))
                }
                if let url = c.openableURL {
                    Link(destination: url) {
                        Label(url.absoluteString.replacingOccurrences(of: #"^https?://"#, with: "",
                                                                      options: .regularExpression),
                              systemImage: "arrow.up.right.square")
                    }
                    .font(TypeScale.secondary)
                    .lineLimit(1)
                    .truncationMode(.middle)
                }
                if !c.scrapeNote.isEmpty {
                    Text(c.scrapeNote)
                        .font(TypeScale.secondary)
                        .foregroundStyle(SemanticColor.textSecondary)
                        .textSelection(.enabled)
                }
                if !c.notes.isEmpty {
                    Label(c.notes, systemImage: "note.text")
                        .font(TypeScale.caption)
                        .foregroundStyle(SemanticColor.textSecondary)
                }
            }
            Spacer(minLength: Spacing.m)
            VStack(alignment: .trailing, spacing: Spacing.xs) {
                if let at = checkedNow[c.id] {
                    Label("Checked \(DateFormatting.shortDateTime(at))", systemImage: "checkmark.circle.fill")
                        .font(TypeScale.secondary)
                        .foregroundStyle(SemanticColor.positive)
                } else {
                    Button("Mark checked") { onChecked(c) }
                        .help("Record that you looked at \(c.name)'s careers page today")
                }
                Button("Edit…") { onEdit(c) }
                    .buttonStyle(.link)
                    .font(TypeScale.caption)
            }
        }
        .padding(.vertical, Spacing.xs)
    }
}

#Preview {
    ManualCheckList(companies: CompanyFilter.manualCheck(Fixtures.companies), onChecked: { _ in }, onEdit: { _ in })
        .padding()
        .frame(width: 700, height: 300)
}
