import AppKit
import SwiftUI

/// Every scanned, captured and manual position, ranked by priority (PositionsView.vue). Selecting a row opens the
/// drawer in an inspector; "New position" adds one by hand.
struct PositionsView: View {
    @Environment(\.core) private var core

    /// Called by "Open CV editor" / "Open cover letter" in the drawer. Package 19 wires it to the document editor;
    /// while nil, a placeholder sheet shows the document id.
    var onOpenDocument: ((DocumentRow) -> Void)?

    @State private var options = PositionListOptions()
    @State private var searchText = ""
    @State private var rows: [PositionRow] = []
    @State private var loading = false
    @State private var loadError: AppError?
    @State private var loadedOnce = false
    @State private var selection: PositionRow.ID?
    @State private var showInspector = false
    @State private var showNewPosition = false
    @State private var placeholderDocument: DocumentRow?

    private var visibleRows: [PositionRow] { rows.filter(options.includes) }

    var body: some View {
        VStack(spacing: 0) {
            if let loadError {
                ErrorBanner(error: loadError, onRetry: { Task { await reload() } },
                            onDismiss: { self.loadError = nil })
                    .padding(Spacing.m)
            }
            content
        }
        .navigationTitle("Positions")
        .navigationSubtitle(countLabel)
        .searchable(text: $searchText, placement: .toolbar, prompt: "Title, company or location")
        .toolbar { toolbarContent }
        .inspector(isPresented: $showInspector) {
            Group {
                if let id = selection {
                    PositionDrawer(positionId: id,
                                   onChanged: { row in replace(row) },
                                   onDeleted: { id in removeRow(id) },
                                   onOpenDocument: openDocument)
                        .id(id)
                } else {
                    EmptyState(title: "No position selected", systemImage: "sidebar.right",
                               message: "Select a position to see its details.")
                }
            }
            .inspectorColumnWidth(min: 360, ideal: 440, max: 640)
        }
        .sheet(isPresented: $showNewPosition) {
            NewPositionSheet { detail in
                rows.insert(detail.row, at: 0)
                selection = detail.row.id
            }
        }
        .sheet(item: $placeholderDocument) { doc in
            DocumentPlaceholderSheet(document: doc)
        }
        .onChange(of: selection) { _, new in if new != nil { showInspector = true } }
        .onChange(of: options) { _, _ in Task { await reload() } }
        .onChange(of: core.dataVersion) { _, _ in Task { await reload(quiet: true) } }
        .task {
            await reload()
            // Development aid, like DebugLaunchOptions: JOBTRACKER_POSITION=<id> opens that position's drawer.
            if selection == nil, let raw = ProcessInfo.processInfo.environment["JOBTRACKER_POSITION"],
               let id = Int64(raw) {
                selection = id
            }
        }
        .task(id: searchText) {
            // Debounce typing; changing `options.search` triggers the reload.
            guard searchText != options.search else { return }
            try? await Task.sleep(for: .milliseconds(300))
            guard !Task.isCancelled else { return }
            options.search = searchText
        }
    }

    // MARK: content

    @ViewBuilder
    private var content: some View {
        if loadedOnce && visibleRows.isEmpty {
            let pristine = rows.isEmpty && options == PositionListOptions()
            EmptyState(title: pristine ? "No positions yet" : "No matches",
                       systemImage: "briefcase",
                       message: pristine
                           ? "Run /scan from your agent to fetch the careers pages, or add one by hand."
                           : "No positions match these filters.",
                       actionTitle: "New position") { showNewPosition = true }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .loadingOverlay(loading)
        } else {
            PositionsTable(rows: visibleRows, selection: $selection)
                .loadingOverlay(loading && !loadedOnce, label: "Loading positions")
        }
    }

    private var countLabel: String {
        let shown = visibleRows.count
        let hidden = rows.count - shown
        var label = "\(String(shown)) position\(shown == 1 ? "" : "s")"
        if hidden > 0 { label += " · \(String(hidden)) hidden" }
        return label
    }

    @ToolbarContentBuilder
    private var toolbarContent: some ToolbarContent {
        ToolbarItemGroup(placement: .navigation) {
            Picker("Status", selection: $options.status) {
                Text("All statuses").tag(String?.none)
                Divider()
                ForEach(StatusStyle.positionStatuses, id: \.self) { status in
                    Text(StatusStyle.position(status).label).tag(Optional(status))
                }
            }
            .pickerStyle(.menu)
            .labelsHidden()
            .fixedSize()
            .help("Filter by status")

            Toggle(isOn: $options.openOnly) { Text("Open only") }
                .toggleStyle(.button)
                .help("Show only postings still listed on the careers page")

            Menu {
                Toggle("Hide applied", isOn: $options.hideApplied)
                Toggle("Hide not interested", isOn: $options.hideNotInterested)
                if !options.hideTogglesApply {
                    Divider()
                    Text("Ignored while a status is selected")
                }
            } label: {
                Label("Hide", systemImage: options.hideApplied || options.hideNotInterested
                      ? "line.3.horizontal.decrease.circle.fill" : "line.3.horizontal.decrease.circle")
            }
            .help("Hide applied / not interested positions")

            Menu {
                Picker("Sort by", selection: $options.sort) {
                    ForEach(PositionSort.allCases) { Text($0.label).tag($0) }
                }
                .pickerStyle(.inline)
            } label: {
                Label("Sort: \(options.sort.label)", systemImage: "arrow.up.arrow.down")
            }
            .help("Sort by \(options.sort.label.lowercased())")
        }
        ToolbarItem(placement: .primaryAction) {
            Button { showNewPosition = true } label: { Label("New position", systemImage: "plus") }
                .help("Add a position by hand")
        }
        ToolbarItem(placement: .primaryAction) {
            Button { showInspector.toggle() } label: { Label("Details", systemImage: "sidebar.right") }
                .help("Show or hide the details")
        }
    }

    // MARK: data

    /// `quiet`: a refresh because the data changed elsewhere, without the loading indicator.
    private func reload(quiet: Bool = false) async {
        if !quiet { loading = true }
        defer { if !quiet { loading = false } }
        do {
            rows = try await core.listPositions(filter: options.filter)
            loadError = nil
        } catch {
            loadError = AppError(error)
        }
        loadedOnce = true
    }

    private func replace(_ row: PositionRow) {
        if let i = rows.firstIndex(where: { $0.id == row.id }) { rows[i] = row } else { rows.insert(row, at: 0) }
    }

    private func removeRow(_ id: Int64) {
        rows.removeAll { $0.id == id }
        if selection == id { selection = nil }
    }

    private func openDocument(_ doc: DocumentRow) {
        if let onOpenDocument { onOpenDocument(doc) } else { core.openDocumentEditor(doc.id) }
    }
}

/// The macOS table. Columns: priority, score, company, title, location, status, posted, documents.
private struct PositionsTable: View {
    let rows: [PositionRow]
    @Binding var selection: PositionRow.ID?

    var body: some View {
        Table(rows, selection: $selection) {
            TableColumn("Priority") { row in
                Text(String(row.priority))
                    .monospacedDigit()
                    .foregroundStyle(SemanticColor.textSecondary)
                    .help("Match score plus a freshness bonus")
            }
            .width(min: 44, ideal: 52, max: 64)

            TableColumn("Score") { row in ScoreBadge(score: row.matchScore, stale: row.scoreStale) }
                .width(min: 44, ideal: 52, max: 64)

            TableColumn("Company") { row in Text(row.companyName).lineLimit(1) }
                .width(min: 90, ideal: 140)

            TableColumn("Title") { row in
                Text(row.title)
                    .lineLimit(1)
                    .strikethrough(!row.isOpen)
                    .foregroundStyle(row.isOpen ? SemanticColor.textPrimary : SemanticColor.textSecondary)
                    .help(row.title)
            }
            .width(min: 160, ideal: 300)

            TableColumn("Location") { row in
                Text(row.location)
                    .lineLimit(1)
                    .foregroundStyle(SemanticColor.textSecondary)
                    .help(row.location)
            }
            .width(min: 80, ideal: 150)

            TableColumn("Status") { row in StatusBadge(positionStatus: row.status, isOpen: row.isOpen) }
                .width(min: 80, ideal: 96, max: 120)

            TableColumn("Posted") { row in FreshnessLabel(row: row) }
                .width(min: 80, ideal: 100, max: 130)

            TableColumn("Docs") { row in DocumentFlags(row: row) }
                .width(min: 44, ideal: 56, max: 72)
        }
        .tableStyle(.inset(alternatesRowBackgrounds: true))
        .contextMenu(forSelectionType: PositionRow.ID.self) { ids in
            if let row = ids.first.flatMap({ id in rows.first { $0.id == id } }), let url = URL(string: row.url),
               !row.url.isEmpty {
                Button("Open posting") { NSWorkspace.shared.open(url) }
            }
        } primaryAction: { ids in
            // Double-click: open the posting in the browser.
            guard let id = ids.first, let row = rows.first(where: { $0.id == id }),
                  let url = URL(string: row.url), !row.url.isEmpty else { return }
            NSWorkspace.shared.open(url)
        }
    }
}

/// The score, coloured by band (70+ strong, 45+ worth a look); "–" when unscored, dimmed when stale.
struct ScoreBadge: View {
    let score: Int32?
    var stale = false

    var body: some View {
        let band = ScoreBand(score: score)
        Text(score.map { String($0) } ?? "–")
            .font(TypeScale.badge.monospacedDigit())
            .foregroundStyle(band.tone.foreground)
            .padding(.horizontal, Spacing.s - 2)
            .padding(.vertical, Spacing.xxs)
            .background(band == .none ? Color.clear : band.tone.background,
                        in: RoundedRectangle(cornerRadius: Radius.badge))
            .opacity(stale ? 0.6 : 1)
            .help(band.label + (stale ? " (scored against an older profile)" : ""))
            .accessibilityLabel(score.map { "Score \(String($0)), \(band.label)" } ?? "Not scored")
    }
}

/// "3 days ago", highlighted when fresh; the tooltip says whether it is the posting date or first seen.
private struct FreshnessLabel: View {
    let row: PositionRow

    var body: some View {
        let (date, isPosted) = PositionFormatting.freshness(row)
        let fresh = PositionFormatting.isFresh(row)
        Text(date.map { DateFormatting.relative($0) } ?? "—")
            .lineLimit(1)
            .foregroundStyle(fresh ? SemanticColor.info : SemanticColor.textSecondary)
            .fontWeight(fresh ? .medium : .regular)
            .help(date.map { (isPosted ? "Posted " : "First seen ") + DateFormatting.short($0) } ?? "")
    }
}

/// Icons for a tailored CV and a cover letter.
private struct DocumentFlags: View {
    let row: PositionRow

    var body: some View {
        HStack(spacing: Spacing.xs) {
            Image(systemName: "doc.text")
                .foregroundStyle(row.hasTailoredCv ? SemanticColor.accent : SemanticColor.textTertiary.opacity(0.4))
                .help(row.hasTailoredCv ? "Tailored CV" : "No tailored CV")
            Image(systemName: "envelope")
                .foregroundStyle(row.hasCoverLetter ? SemanticColor.accent : SemanticColor.textTertiary.opacity(0.4))
                .help(row.hasCoverLetter ? "Cover letter" : "No cover letter")
        }
        .font(TypeScale.caption)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel([row.hasTailoredCv ? "tailored CV" : nil, row.hasCoverLetter ? "cover letter" : nil]
            .compactMap { $0 }.joined(separator: ", "))
    }
}

/// Stand-in for the document editor (package 19) until `PositionsView.onOpenDocument` is wired.
struct DocumentPlaceholderSheet: View {
    let document: DocumentRow
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.m) {
            Label(PositionFormatting.documentLabel(document.kind), systemImage: "doc.richtext")
                .font(TypeScale.pageTitle)
            Text("Document \(String(document.id))").font(TypeScale.mono).textSelection(.enabled)
            Text("The document editor is not part of this screen yet.")
                .font(TypeScale.secondary)
                .foregroundStyle(SemanticColor.textSecondary)
            HStack {
                Spacer()
                Button("Close") { dismiss() }.keyboardShortcut(.defaultAction)
            }
        }
        .padding(Spacing.xl)
        .frame(width: 380)
    }
}

#Preview("Positions") {
    PositionsView()
        .environment(\.core, PreviewCore())
        .frame(width: 1100, height: 600)
}

#Preview("Empty") {
    PositionsView()
        .environment(\.core, PreviewCore(empty: true))
        .frame(width: 900, height: 500)
}
