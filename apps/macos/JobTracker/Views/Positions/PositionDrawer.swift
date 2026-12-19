import AppKit
import SwiftUI

/// Details of one position (PositionDrawer.vue), shown in the positions inspector.
struct PositionDrawer: View {
    @Environment(\.core) private var core

    let positionId: Int64
    /// The row after a write, so the list updates in place.
    var onChanged: (PositionRow) -> Void = { _ in }
    var onDeleted: (Int64) -> Void = { _ in }
    var onOpenDocument: (DocumentRow) -> Void = { _ in }

    @State private var state: LoadState<PositionDetail> = .idle
    @State private var documents: [DocumentRow] = []
    @State private var actionError: AppError?
    @State private var busy = false
    @State private var confirmDelete = false
    @State private var showEditFields = false

    // Edit copies, saved on commit.
    @State private var notes = ""
    @State private var nextAction = ""
    @State private var contact = ""
    @State private var passReason = ""
    @State private var newComment = ""
    @FocusState private var focus: Field?

    private enum Field: Hashable { case notes, nextAction, contact, passReason, comment }

    var body: some View {
        Group {
            if let detail = state.value {
                content(detail)
            } else if let error = state.error {
                EmptyState(title: error.kind == .notFound ? "Position not found" : "Could not load the position",
                           systemImage: "exclamationmark.triangle", message: error.message,
                           actionTitle: "Retry") { Task { await load() } }
            } else {
                ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .task { await load() }
        .onChange(of: core.dataVersion) { _, _ in Task { await refresh() } }
        .onDisappear { saveTextFieldsIfDirty() }
        .onChange(of: focus) { old, _ in
            switch old {
            case .notes: Task { await saveNotes() }
            case .nextAction: Task { await saveNextAction() }
            case .contact: Task { await saveContact() }
            case .passReason: Task { await savePassReason() }
            default: break
            }
        }
    }

    // MARK: layout

    private func content(_ d: PositionDetail) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Spacing.l) {
                header(d)
                if let actionError {
                    ErrorBanner(error: actionError, onDismiss: { self.actionError = nil })
                }
                trackingSection(d)
                matchSection(d)
                documentsSection(d)
                if d.row.preparedAt != nil || !d.prepNote.isEmpty || !PrepAnswer.decode(d.prepAnswersJson).isEmpty {
                    prepSection(d)
                }
                if !d.skills.isEmpty { skillsSection(d) }
                notesSection
                commentsSection(d)
                descriptionSection(d)
            }
            .padding(Spacing.l)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .disabled(busy)
        .confirmationDialog("Delete “\(d.row.title)”?", isPresented: $confirmDelete) {
            Button("Delete position", role: .destructive) { Task { await deletePosition() } }
        } message: {
            Text("Its comments, skills and documents are hidden with it, and scans will not bring it back. "
                + "Adding the posting’s URL again restores it.")
        }
        .sheet(isPresented: $showEditFields) {
            EditPositionSheet(detail: d) { patch in await save(patch) }
        }
    }

    private func header(_ d: PositionDetail) -> some View {
        VStack(alignment: .leading, spacing: Spacing.s) {
            HStack(alignment: .firstTextBaseline) {
                Text(d.row.companyName)
                    .font(TypeScale.secondary)
                    .foregroundStyle(SemanticColor.textSecondary)
                Spacer()
                Menu {
                    Button("Edit details…") { showEditFields = true }
                    if let url = postingURL(d) {
                        Button("Copy posting link") {
                            NSPasteboard.general.clearContents()
                            NSPasteboard.general.setString(url.absoluteString, forType: .string)
                        }
                    }
                    Divider()
                    Button("Delete position…", role: .destructive) { confirmDelete = true }
                } label: {
                    Image(systemName: "ellipsis.circle")
                }
                .menuStyle(.borderlessButton)
                .fixedSize()
                .help("More actions")
            }
            Text(d.row.title)
                .font(TypeScale.pageTitle)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
            HStack(spacing: Spacing.s) {
                StatusBadge(positionStatus: d.row.status, isOpen: d.row.isOpen)
                if !d.row.location.isEmpty {
                    Label(d.row.location, systemImage: "mappin.and.ellipse").lineLimit(1)
                }
                if !d.row.salary.isEmpty {
                    Label(d.row.salary, systemImage: "banknote").lineLimit(1)
                }
            }
            .font(TypeScale.secondary)
            .foregroundStyle(SemanticColor.textSecondary)
            HStack(spacing: Spacing.s) {
                if let url = postingURL(d) {
                    Link(destination: url) { Label("Open posting", systemImage: "arrow.up.right.square") }
                        .help(url.absoluteString)
                }
                Spacer()
                Text(metaLine(d))
                    .font(TypeScale.caption)
                    .foregroundStyle(SemanticColor.textTertiary)
                    .lineLimit(1)
            }
        }
    }

    private func trackingSection(_ d: PositionDetail) -> some View {
        DrawerSection("Tracking") {
            Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: Spacing.m, verticalSpacing: Spacing.s) {
                GridRow {
                    label("Status")
                    Picker("Status", selection: statusBinding(d)) {
                        ForEach(StatusStyle.positionStatuses, id: \.self) {
                            Text(StatusStyle.position($0).label).tag($0)
                        }
                    }
                    .labelsHidden()
                    .fixedSize()
                }
                if (state.value?.row.status ?? d.row.status) == "not_interested" {
                    GridRow(alignment: .top) {
                        label("Why not")
                        PassReasonField(text: $passReason) { Task { await savePassReason() } }
                            .focused($focus, equals: .passReason)
                            .onChange(of: passReason) { old, new in
                                // A quick pick (not typing) saves at once.
                                if PassReason.picks(in: old) != PassReason.picks(in: new) {
                                    Task { await savePassReason() }
                                }
                            }
                            .help("Read by /match, so positions like this one score lower")
                    }
                }
                GridRow {
                    label("Applied")
                    DayField(day: d.row.appliedAt, editable: true) { day in
                        Task { await save(PositionPatch(appliedAt: day ?? "")) }
                    }
                }
                GridRow {
                    label("Interviewed")
                    DayField(day: d.interviewedAt, editable: false, onChange: { _ in })
                        .help("Set when the status changes to Interviewed")
                }
                GridRow {
                    label("Rejected")
                    DayField(day: d.rejectedAt, editable: false, onChange: { _ in })
                        .help("Set when the status changes to Rejected")
                }
                GridRow {
                    label("Next action")
                    TextField("e.g. follow up on Friday", text: $nextAction)
                        .textFieldStyle(.roundedBorder)
                        .focused($focus, equals: .nextAction)
                        .onSubmit { Task { await saveNextAction() } }
                }
                GridRow {
                    label("Contact")
                    TextField("Recruiter or referrer", text: $contact)
                        .textFieldStyle(.roundedBorder)
                        .focused($focus, equals: .contact)
                        .onSubmit { Task { await saveContact() } }
                }
            }
        }
    }

    private func matchSection(_ d: PositionDetail) -> some View {
        DrawerSection("Match") {
            HStack(spacing: Spacing.s) {
                ScoreBadge(score: d.row.matchScore, stale: d.row.scoreStale)
                Text(ScoreBand(score: d.row.matchScore).label).font(TypeScale.secondary)
                if d.row.scoreStale {
                    Text("scored against an older profile")
                        .font(TypeScale.caption)
                        .foregroundStyle(SemanticColor.warning)
                }
                Spacer()
                Text("Priority \(String(d.row.priority))")
                    .font(TypeScale.caption)
                    .foregroundStyle(SemanticColor.textSecondary)
            }
            if d.matchRationale.isEmpty {
                Text("Run /match from your agent to score this position.")
                    .font(TypeScale.caption)
                    .foregroundStyle(SemanticColor.textSecondary)
            } else {
                Text(d.matchRationale)
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private func documentsSection(_ d: PositionDetail) -> some View {
        DrawerSection("Application documents") {
            ForEach(documents) { doc in
                HStack(spacing: Spacing.s) {
                    Image(systemName: doc.kind == "cv" ? "doc.text" : "envelope")
                        .foregroundStyle(SemanticColor.accent)
                        .frame(width: 20)
                    VStack(alignment: .leading, spacing: Spacing.xxs) {
                        Text(PositionFormatting.documentLabel(doc.kind)).lineLimit(1)
                        HStack(spacing: Spacing.xs) {
                            StatusBadge(documentStyle(doc.status))
                            if let pages = doc.pageCount {
                                Text("\(String(pages)) page\(pages == 1 ? "" : "s")")
                                    .font(TypeScale.caption)
                                    .foregroundStyle(SemanticColor.textSecondary)
                            }
                        }
                    }
                    Spacer(minLength: Spacing.s)
                    Button(doc.kind == "cv" ? "Open CV editor" : "Open cover letter") { onOpenDocument(doc) }
                        .fixedSize()
                }
            }
            HStack(spacing: Spacing.s) {
                if !documents.contains(where: { $0.kind == "cv" }) {
                    Button("Create tailored CV") { Task { await createDocument("cv") } }
                        .help("Copy the base CV for this position")
                }
                if !documents.contains(where: { $0.kind == "cover_letter" }) {
                    Button("Create cover letter") { Task { await createDocument("cover_letter") } }
                }
            }
            Text("Run /tailor \(String(d.row.id)) from your agent to adapt the CV to this posting. "
                + "Marking the position Applied freezes both documents as sent.")
                .font(TypeScale.caption)
                .foregroundStyle(SemanticColor.textSecondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func prepSection(_ d: PositionDetail) -> some View {
        let answers = PrepAnswer.decode(d.prepAnswersJson)
        return DrawerSection("Prepared application") {
            if let prepared = d.row.preparedAt {
                Text("Prepared \(DateFormatting.shortDateTime(prepared))")
                    .font(TypeScale.caption)
                    .foregroundStyle(SemanticColor.positive)
            }
            if !d.prepNote.isEmpty {
                Text(d.prepNote).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
            }
            if !answers.isEmpty {
                DisclosureGroup("\(String(answers.count)) drafted answer\(answers.count == 1 ? "" : "s")") {
                    VStack(alignment: .leading, spacing: Spacing.m) {
                        ForEach(Array(answers.enumerated()), id: \.offset) { _, a in
                            VStack(alignment: .leading, spacing: Spacing.xxs) {
                                Text(a.question).font(TypeScale.section)
                                Text(a.answer)
                                    .textSelection(.enabled)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                        }
                    }
                    .padding(.top, Spacing.s)
                }
            }
        }
    }

    private func skillsSection(_ d: PositionDetail) -> some View {
        DrawerSection("Skills") {
            FlowLayout(spacing: Spacing.xs) {
                ForEach(d.skills) { skill in SkillChip(skill: skill) }
            }
        }
    }

    private var notesSection: some View {
        DrawerSection("Notes") {
            TextEditor(text: $notes)
                .font(TypeScale.body)
                .focused($focus, equals: .notes)
                .frame(minHeight: 120)
                .scrollContentBackground(.hidden)
                .padding(Spacing.xs)
                .background(SemanticColor.surface, in: RoundedRectangle(cornerRadius: Radius.card))
                .overlay(RoundedRectangle(cornerRadius: Radius.card).strokeBorder(SemanticColor.separator))
            HStack {
                Text(notesDirty ? "Unsaved; saved when you leave the field" : "Interview prep, stories, questions to ask")
                    .font(TypeScale.caption)
                    .foregroundStyle(SemanticColor.textSecondary)
                Spacer()
                Button("Save notes") { Task { await saveNotes() } }
                    .disabled(!notesDirty)
                    .keyboardShortcut("s", modifiers: .command)
            }
        }
    }

    private func commentsSection(_ d: PositionDetail) -> some View {
        DrawerSection("Comments") {
            HStack(alignment: .bottom, spacing: Spacing.s) {
                TextField("Something to remember about this posting", text: $newComment, axis: .vertical)
                    .lineLimit(1...4)
                    .textFieldStyle(.roundedBorder)
                    .focused($focus, equals: .comment)
                Button("Add") { Task { await addComment() } }
                    .disabled(newComment.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
            ForEach(d.comments) { c in
                VStack(alignment: .leading, spacing: Spacing.xxs) {
                    HStack {
                        Text(DateFormatting.shortDateTime(c.createdAt))
                            .font(TypeScale.caption)
                            .foregroundStyle(SemanticColor.textSecondary)
                        Spacer()
                        Button {
                            Task { await deleteComment(c) }
                        } label: {
                            Image(systemName: "trash")
                        }
                        .buttonStyle(.borderless)
                        .help("Delete comment")
                        .accessibilityLabel("Delete comment")
                    }
                    Text(c.text).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                }
                .padding(Spacing.s)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(SemanticColor.surface, in: RoundedRectangle(cornerRadius: Radius.card))
            }
        }
    }

    private func descriptionSection(_ d: PositionDetail) -> some View {
        DrawerSection("Description") {
            if d.description.isEmpty {
                Text("No description yet. The next /scan fetches detail pages for positions with a URL.")
                    .font(TypeScale.caption)
                    .foregroundStyle(SemanticColor.textSecondary)
            } else {
                ScrollView {
                    Text(d.description)
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(Spacing.s)
                }
                .frame(minHeight: 160, maxHeight: 420)
                .background(SemanticColor.surface, in: RoundedRectangle(cornerRadius: Radius.card))
            }
        }
    }

    // MARK: helpers

    private func label(_ text: String) -> some View {
        Text(text)
            .font(TypeScale.secondary)
            .foregroundStyle(SemanticColor.textSecondary)
            .gridColumnAlignment(.trailing)
    }

    private func postingURL(_ d: PositionDetail) -> URL? {
        d.row.url.isEmpty ? nil : URL(string: d.row.url)
    }

    private func metaLine(_ d: PositionDetail) -> String {
        var parts = [StatusStyle.humanize(d.row.source), "first seen \(DateFormatting.short(d.row.firstSeenAt))"]
        if let posted = d.row.postedAt { parts.append("posted \(DateFormatting.short(posted))") }
        if !d.row.isOpen { parts.append("closed \(DateFormatting.short(d.closedAt))") }
        return parts.joined(separator: " · ")
    }

    private func documentStyle(_ status: String) -> StatusStyle {
        switch status {
        case "ok": StatusStyle(label: "Compiled", tone: .positive)
        case "error": StatusStyle(label: "Errors", tone: .negative)
        case "never": StatusStyle(label: "Not compiled", tone: .muted)
        default: StatusStyle(label: StatusStyle.humanize(status), tone: .muted)
        }
    }

    private func statusBinding(_ d: PositionDetail) -> Binding<String> {
        Binding(get: { state.value?.row.status ?? d.row.status },
                set: { new in
                    Task {
                        if await save(PositionPatch(status: new)), new == "not_interested" { focus = .passReason }
                    }
                })
    }

    private var notesDirty: Bool { state.value.map { $0.notes != notes } ?? false }

    // MARK: actions

    private func load() async {
        if state.value == nil { state = .loading }
        do {
            async let detail = core.getPosition(id: positionId)
            async let docs = core.positionDocuments(positionId: positionId)
            let loaded = try await detail
            documents = PositionFormatting.sortedDocuments((try? await docs) ?? [])
            apply(loaded, resetText: true)
        } catch {
            state = .failed(AppError(error))
        }
    }

    /// The data changed elsewhere (an agent, the extension): show the new state, keeping what the user is typing.
    /// A position deleted meanwhile shows "Position not found".
    private func refresh() async {
        guard state.value != nil else { return }
        do {
            async let detail = core.getPosition(id: positionId)
            async let docs = core.positionDocuments(positionId: positionId)
            let loaded = try await detail
            documents = PositionFormatting.sortedDocuments((try? await docs) ?? [])
            apply(loaded, resetText: false)
        } catch {
            state = .failed(AppError(error))
        }
    }

    /// Show `detail`; text fields keep what the user is typing unless `resetText`.
    private func apply(_ detail: PositionDetail, resetText: Bool) {
        let previous = state.value
        state = .loaded(detail)
        if resetText || previous?.notes == notes { notes = detail.notes }
        if resetText || previous?.nextAction == nextAction { nextAction = detail.nextAction }
        if resetText || previous?.contact == contact { contact = detail.contact }
        if resetText || previous?.passReason == passReason { passReason = detail.passReason }
    }

    @discardableResult
    private func save(_ patch: PositionPatch) async -> Bool {
        do {
            let updated = try await core.updatePosition(id: positionId, patch: patch)
            // A status change to applied snapshots documents; keep the documents list current.
            if patch.status != nil, let docs = try? await core.positionDocuments(positionId: positionId) {
                documents = PositionFormatting.sortedDocuments(docs)
            }
            apply(updated, resetText: false)
            onChanged(updated.row)
            actionError = nil
            await core.refreshStats()
            return true
        } catch {
            actionError = AppError(error)
            return false
        }
    }

    private func saveNotes() async {
        guard let d = state.value, d.notes != notes else { return }
        let text = notes
        if await save(PositionPatch(notes: text)) { notes = text }
    }

    private func saveNextAction() async {
        guard let d = state.value, d.nextAction != nextAction else { return }
        await save(PositionPatch(nextAction: nextAction))
    }

    private func saveContact() async {
        guard let d = state.value, d.contact != contact else { return }
        await save(PositionPatch(contact: contact))
    }

    private func savePassReason() async {
        guard let d = state.value, d.passReason != passReason else { return }
        await save(PositionPatch(passReason: passReason))
    }

    /// Closing the drawer or switching position: save what was typed but not committed.
    private func saveTextFieldsIfDirty() {
        guard let d = state.value else { return }
        let patch = PositionPatch(nextAction: d.nextAction != nextAction ? nextAction : nil,
                                  contact: d.contact != contact ? contact : nil,
                                  notes: d.notes != notes ? notes : nil,
                                  passReason: d.passReason != passReason ? passReason : nil)
        guard patch.notes != nil || patch.nextAction != nil || patch.contact != nil || patch.passReason != nil
        else { return }
        let core = core, id = positionId, onChanged = onChanged
        Task {
            do {
                let updated = try await core.updatePosition(id: id, patch: patch)
                onChanged(updated.row)
            } catch {
                core.report(error)
            }
        }
    }

    private func addComment() async {
        let text = newComment.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        do {
            _ = try await core.addComment(positionId: positionId, text: text)
            newComment = ""
            await reloadDetail()
        } catch {
            actionError = AppError(error)
        }
    }

    private func deleteComment(_ c: CommentRow) async {
        do {
            try await core.deleteComment(id: c.id)
            await reloadDetail()
        } catch {
            actionError = AppError(error)
        }
    }

    private func createDocument(_ kind: String) async {
        busy = true
        defer { busy = false }
        do {
            let doc = try await core.createPositionDocument(positionId: positionId, kind: kind)
            documents.removeAll { $0.id == doc.id }
            documents = PositionFormatting.sortedDocuments(documents + [doc])
            await reloadDetail()
            await core.refreshStats()
        } catch {
            actionError = AppError(error)
        }
    }

    private func deletePosition() async {
        busy = true
        defer { busy = false }
        do {
            try await core.deletePosition(id: positionId)
            state = .idle
            onDeleted(positionId)
            await core.refreshStats()
        } catch {
            actionError = AppError(error)
        }
    }

    /// Re-read the detail (comments, document flags) without discarding typed text.
    private func reloadDetail() async {
        do {
            let detail = try await core.getPosition(id: positionId)
            apply(detail, resetText: false)
            onChanged(detail.row)
        } catch {
            actionError = AppError(error)
        }
    }
}

// MARK: - pieces

/// Titled block of the drawer.
private struct DrawerSection<Content: View>: View {
    let title: String
    @ViewBuilder var content: Content

    init(_ title: String, @ViewBuilder content: () -> Content) {
        self.title = title
        self.content = content()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.s) {
            Text(title).font(TypeScale.section)
            content
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// A `YYYY-MM-DD` day: a date picker with a clear button when set, "Set" when empty; plain text when not editable.
private struct DayField: View {
    let day: String?
    let editable: Bool
    let onChange: (String?) -> Void

    var body: some View {
        let date = day.flatMap { DateFormatting.parseDay($0) }
        HStack(spacing: Spacing.s) {
            if !editable {
                Text(DateFormatting.short(day))
                    .foregroundStyle(day == nil ? SemanticColor.textTertiary : SemanticColor.textPrimary)
            } else if let date {
                DatePicker("", selection: Binding(get: { date }, set: { new in
                    let s = DateFormatting.dayString(new)
                    if s != day { onChange(s) }
                }), displayedComponents: .date)
                    .labelsHidden()
                    .datePickerStyle(.compact)
                    .fixedSize()
                Button {
                    onChange(nil)
                } label: {
                    Image(systemName: "xmark.circle.fill")
                }
                .buttonStyle(.borderless)
                .foregroundStyle(SemanticColor.textTertiary)
                .help("Clear the date")
                .accessibilityLabel("Clear the date")
            } else {
                Text("—").foregroundStyle(SemanticColor.textTertiary)
                Button("Set to today") { onChange(DateFormatting.dayString(.now)) }
                    .controlSize(.small)
            }
        }
    }
}

/// Skill name with its level colour; required skills are bold.
private struct SkillChip: View {
    let skill: PositionSkillRow

    var body: some View {
        let tone = PositionFormatting.skillLevelTone(skill.level)
        Text(skill.name)
            .font(skill.required ? TypeScale.badge.weight(.semibold) : TypeScale.badge)
            .foregroundStyle(tone == .muted ? SemanticColor.textPrimary : tone.foreground)
            .padding(.horizontal, Spacing.s)
            .padding(.vertical, Spacing.xxs + 1)
            .background(tone.background, in: Capsule())
            .help("\(StatusStyle.humanize(skill.level))\(skill.required ? ", required" : ", nice to have")")
    }
}

/// Wraps children onto as many lines as needed.
struct FlowLayout: Layout {
    var spacing: CGFloat = Spacing.xs

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let rows = arrange(width: proposal.width ?? .infinity, subviews: subviews)
        let height = rows.last.map { $0.y + $0.height } ?? 0
        let width = rows.map(\.width).max() ?? 0
        return CGSize(width: proposal.width ?? width, height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let rows = arrange(width: bounds.width, subviews: subviews)
        for row in rows {
            var x = bounds.minX
            for index in row.indices {
                let size = subviews[index].sizeThatFits(.unspecified)
                subviews[index].place(at: CGPoint(x: x, y: bounds.minY + row.y), proposal: ProposedViewSize(size))
                x += size.width + spacing
            }
        }
    }

    private struct Row {
        var indices: [Int] = []
        var y: CGFloat = 0
        var width: CGFloat = 0
        var height: CGFloat = 0
    }

    private func arrange(width: CGFloat, subviews: Subviews) -> [Row] {
        var rows: [Row] = []
        var current = Row()
        for index in subviews.indices {
            let size = subviews[index].sizeThatFits(.unspecified)
            let needed = current.indices.isEmpty ? size.width : current.width + spacing + size.width
            if needed > width && !current.indices.isEmpty {
                rows.append(current)
                current = Row(y: current.y + current.height + spacing)
            }
            current.width = current.indices.isEmpty ? size.width : current.width + spacing + size.width
            current.height = max(current.height, size.height)
            current.indices.append(index)
        }
        if !current.indices.isEmpty { rows.append(current) }
        return rows
    }
}

#Preview("Drawer") {
    PositionDrawer(positionId: 1)
        .environment(\.core, PreviewCore())
        .frame(width: 440, height: 900)
}

#Preview("Drawer, applied") {
    PositionDrawer(positionId: 3)
        .environment(\.core, PreviewCore())
        .frame(width: 440, height: 900)
}
