import SwiftUI

/// The Apply queue (ApplyView.vue): positions `/prep` prepared that are still new/looking, open first and best
/// priority first, each with its prep note, drafted answers and documents. ↑/↓ move, ⌘↩ marks the selected one
/// as applied.
struct ApplyView: View {
    @Environment(\.core) private var core

    @State private var state: LoadState<[PositionRow]> = .idle
    @State private var rows: [PositionRow] = []
    @State private var details: [Int64: PositionDetail] = [:]
    @State private var documents: [Int64: [DocumentRow]] = [:]
    @State private var selection: Int64?
    @State private var busy: Int64?
    @State private var writeError: AppError?
    @State private var confirmApplied: PositionRow?
    @State private var askPassReason: PositionRow?
    @FocusState private var focused: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            header
                .padding(.horizontal, Spacing.page)
                .padding(.top, Spacing.page)
                .padding(.bottom, Spacing.m)
            if let error = state.error ?? writeError {
                ErrorBanner(error: error, onRetry: state.error == nil ? nil : { Task { await reload() } },
                            onDismiss: { writeError = nil })
                    .padding(.horizontal, Spacing.page)
                    .padding(.bottom, Spacing.m)
            }
            if rows.isEmpty, state.value != nil {
                EmptyState(title: "Nothing prepared", systemImage: SidebarItem.apply.systemImage,
                           message: "Run /prep in your agent to prepare the next batch: a tailored CV, a cover "
                               + "letter and drafted answers for the best-ranked positions.",
                           actionTitle: "Reload", action: { Task { await reload() } })
            } else {
                queue
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .loadingOverlay(state.isLoading && rows.isEmpty)
        .navigationTitle("Apply")
        .background {
            // ⌘↩ anywhere on the page marks the selected position as applied.
            Button("Mark selected as applied") {
                if let row = selectedRow { confirmApplied = row }
            }
            .keyboardShortcut(.return, modifiers: .command)
            .disabled(selectedRow == nil || busy != nil)
            .hidden()
        }
        .confirmationDialog(confirmTitle, isPresented: Binding(get: { confirmApplied != nil },
                                                               set: { if !$0 { confirmApplied = nil } }),
                            presenting: confirmApplied) { row in
            Button("Mark as applied") { Task { await setStatus(row, "applied") } }
                .keyboardShortcut(.defaultAction)
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("This freezes the CV and cover letter as the sent versions.")
        }
        .sheet(item: $askPassReason) { row in
            PassReasonSheet(title: "\(row.title) at \(row.companyName)") { reason in
                Task { await setStatus(row, "not_interested", passReason: reason) }
            }
        }
        .task { await reload() }
        .onChange(of: core.dataVersion) { _, _ in Task { await reload(quiet: true) } }
    }

    private var confirmTitle: String {
        guard let row = confirmApplied else { return "" }
        return "Mark \(row.companyName) — \(row.title) as applied?"
    }

    private var selectedRow: PositionRow? { rows.first { $0.id == selection } }

    private var header: some View {
        VStack(alignment: .leading, spacing: Spacing.xs) {
            HStack(alignment: .firstTextBaseline, spacing: Spacing.m) {
                Text("Apply queue").font(TypeScale.pageTitle)
                Text(String(rows.count)).font(TypeScale.secondary).foregroundStyle(SemanticColor.textSecondary)
                Spacer()
                Button {
                    Task { await reload() }
                } label: {
                    Label("Reload", systemImage: "arrow.clockwise")
                }
                .labelStyle(.iconOnly)
                .help("Reload")
            }
            Text("Prepared by /prep. Open the posting, let the browser extension fill the form, check it, submit, "
                + "then mark it applied here (⌘↩) or from the extension. ↑/↓ move between applications.")
                .font(TypeScale.secondary)
                .foregroundStyle(SemanticColor.textSecondary)
                .lineLimit(2)
            // No .fixedSize here: the split view measures the page at tiny widths, and a vertically fixed
            // paragraph then reports a huge minimum height that pushes the whole window content off screen.
        }
    }

    private var queue: some View {
        ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(spacing: Spacing.m) {
                    ForEach(rows) { row in
                        ApplyCard(row: row, detail: details[row.id], documents: documents[row.id],
                                  isSelected: selection == row.id, isBusy: busy == row.id,
                                  onSelect: { selection = row.id; focused = true },
                                  onMarkApplied: { selection = row.id; confirmApplied = row },
                                  onNotInterested: { askPassReason = row })
                            .id(row.id)
                    }
                }
                .padding(.horizontal, Spacing.page)
                .padding(.bottom, Spacing.page)
            }
            .focusable()
            .focusEffectDisabled()
            .focused($focused)
            .onKeyPress(.downArrow) { move(1, proxy) }
            .onKeyPress(.upArrow) { move(-1, proxy) }
        }
    }

    private func move(_ delta: Int, _ proxy: ScrollViewProxy) -> KeyPress.Result {
        guard let next = ApplySelection.move(selection, by: delta, in: rows.map(\.id)) else { return .ignored }
        selection = next
        withAnimation(.easeInOut(duration: 0.15)) { proxy.scrollTo(next, anchor: .center) }
        return .handled
    }

    // MARK: loading and writing

    /// `quiet`: a refresh because the data changed elsewhere: no loading state, focus left where it is.
    private func reload(quiet: Bool = false) async {
        if !quiet || state.value == nil { state = .loading }
        do {
            let loaded = try await core.applyQueue()
            rows = loaded
            state = .loaded(loaded)
            let ids = Set(loaded.map(\.id))
            details = details.filter { ids.contains($0.key) }
            documents = documents.filter { ids.contains($0.key) }
            if selection == nil || !ids.contains(selection ?? -1) { selection = loaded.first?.id }
            if !quiet { focused = true }
            await loadExtras(for: loaded)
        } catch {
            state = .failed(AppError(error))
        }
    }

    /// Prep note, answers and documents of each card, one position at a time in queue order.
    private func loadExtras(for rows: [PositionRow]) async {
        for row in rows {
            if Task.isCancelled { return }
            do {
                details[row.id] = try await core.getPosition(id: row.id)
                documents[row.id] = try await core.positionDocuments(positionId: row.id)
            } catch {
                writeError = AppError(error)
            }
        }
    }

    private func setStatus(_ row: PositionRow, _ status: String, passReason: String? = nil) async {
        busy = row.id
        defer { busy = nil }
        do {
            var patch = PositionPatch()
            patch.status = status
            patch.passReason = passReason
            _ = try await core.updatePosition(id: row.id, patch: patch)
            selection = ApplySelection.afterRemoving(row.id, from: rows.map(\.id))
            rows.removeAll { $0.id == row.id }
            await core.refreshStats()
            await reload()
        } catch {
            writeError = AppError(error)
        }
    }
}

#Preview("Queue") {
    ApplyView().environment(\.core, PreviewCore()).frame(width: 900, height: 700)
}

#Preview("Empty") {
    ApplyView().environment(\.core, PreviewCore(empty: true)).frame(width: 900, height: 500)
}
