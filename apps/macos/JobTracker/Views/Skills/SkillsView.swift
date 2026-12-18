import SwiftUI

/// The skills ranking (SkillsView.vue): technologies the analysed postings ask for, most requested first, with the
/// level you know each one at. By default only the unknown ones: the point is what to learn next.
struct SkillsView: View {
    @Environment(\.core) private var core

    @State private var state: LoadState<SkillsSummary> = .idle
    @State private var includeClosed = false
    @State private var query = SkillsQuery()
    @State private var sortOrder = SkillsQuery.defaultSort
    @State private var selection: SkillRow.ID?

    private var summary: SkillsSummary? { state.value }
    private var skills: [SkillRow] { summary?.skills ?? [] }
    private var rows: [SkillRow] { query.apply(skills, sortOrder: sortOrder) }
    private var maxPositions: UInt32 { max(1, skills.map(\.positions).max() ?? 1) }

    var body: some View {
        // The table is the page's root so it gets the remaining height; header and footnote sit in safe-area insets
        // (a Table in a VStack can push the whole window content past its bounds).
        content
            .safeAreaInset(edge: .top, spacing: 0) {
                VStack(alignment: .leading, spacing: Spacing.m) {
                    HStack(alignment: .firstTextBaseline) {
                        Text("Skills in demand").font(TypeScale.pageTitle)
                        Spacer()
                        Toggle("Include closed positions", isOn: $includeClosed)
                            .toggleStyle(.checkbox)
                    }
                    if let error = state.error {
                        ErrorBanner(error: error, onRetry: { Task { await reload() } })
                    }
                    if !isEmptyAnalysis {
                        tiles
                        filters
                    }
                }
                .padding([.horizontal, .top], Spacing.page)
                .padding(.bottom, Spacing.m)
            }
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if !isEmptyAnalysis {
                    Text("\"You\" starts as a guess from your profile and projects made by /skills; a level you set "
                         + "here (marked with a lock) is kept across future /skills runs.")
                        .font(TypeScale.caption)
                        .foregroundStyle(SemanticColor.textSecondary)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, Spacing.page)
                        .padding(.vertical, Spacing.s)
                        .background(SemanticColor.background)
                }
            }
            .navigationTitle("Skills")
            .task(id: includeClosed) { await reload() }
            .onChange(of: core.dataVersion) { _, _ in Task { await reload() } }
    }

    private var isEmptyAnalysis: Bool { summary.map { $0.positionsAnalysed == 0 } ?? false }

    @ViewBuilder
    private var content: some View {
        if isEmptyAnalysis {
            EmptyState(title: "No positions analysed yet", systemImage: "graduationcap",
                       message: "Run /skills in your agent to extract the technologies each scanned job "
                           + "description asks for.")
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else {
            table
                .padding(.horizontal, Spacing.page)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    // MARK: tiles and filters

    private var tiles: some View {
        HStack(spacing: Spacing.m) {
            SourcesMetricTile(label: "Positions analysed", value: summary.map { String($0.positionsAnalysed) } ?? "–",
                              detail: "\(String(skills.count)) distinct skills")
            SourcesMetricTile(label: "Good-fit positions", value: summary.map { String($0.goodFitPositions) } ?? "–",
                              detail: "match score at or above the threshold")
            SourcesMetricTile(label: "Good-fit score", value: summary.map { "\(String($0.goodFitScore))+" } ?? "–",
                              detail: "threshold for \"good fit\"")
            if let gap = SkillsQuery.biggestGap(skills) {
                SourcesMetricTile(label: "Biggest gap", value: gap.name, detail: "in \(percent(gap.positions)) of positions")
            }
        }
        .loadingOverlay(state.isLoading && summary == nil)
    }

    private var filters: some View {
        HStack(spacing: Spacing.m) {
            TextField("Search name or alias", text: $query.search)
                .textFieldStyle(.roundedBorder)
                .frame(maxWidth: 240)
            Picker("Category", selection: $query.category) {
                Text("All categories").tag(String?.none)
                Divider()
                ForEach(SkillsQuery.categories(skills), id: \.self) { c in
                    Text(c.replacingOccurrences(of: "_", with: "/")).tag(Optional(c))
                }
            }
            .fixedSize()
            Toggle("Unknown only", isOn: $query.unknownOnly)
                .toggleStyle(.switch)
                .controlSize(.small)
                .help("Show only the skills you marked (or /skills guessed) as \"Don't know\"")
            Spacer()
            Text(rows.count == 1 ? "1 skill" : "\(String(rows.count)) skills")
                .font(TypeScale.secondary)
                .foregroundStyle(SemanticColor.textSecondary)
        }
    }

    // MARK: table

    @ViewBuilder
    private var table: some View {
        if summary != nil && rows.isEmpty {
            EmptyState(title: "No skills match these filters", systemImage: "line.3.horizontal.decrease.circle",
                       message: query.unknownOnly ? "You may already know every requested skill in this selection."
                           : nil,
                       actionTitle: "Clear filters") { query = SkillsQuery(unknownOnly: false) }
                .frame(maxHeight: .infinity)
        } else {
            Table(rows, selection: $selection, sortOrder: $sortOrder) {
                TableColumn("#") { s in
                    Text(String((rows.firstIndex { $0.id == s.id } ?? 0) + 1))
                        .monospacedDigit()
                        .foregroundStyle(SemanticColor.textTertiary)
                }
                .width(28)
                TableColumn("Skill", value: \.name, comparator: .localizedStandard) { s in
                    HStack(spacing: Spacing.xs) {
                        Text(s.name).fontWeight(.medium)
                        if !s.aliases.isEmpty {
                            Image(systemName: "text.badge.plus")
                                .font(TypeScale.caption)
                                .foregroundStyle(SemanticColor.textTertiary)
                                .accessibilityLabel("Also known as \(s.aliases.joined(separator: ", "))")
                        }
                    }
                    .help(s.aliases.isEmpty ? s.name : "Also known as: \(s.aliases.joined(separator: ", "))")
                }
                .width(min: 120, ideal: 180)
                TableColumn("Category", value: \.category) { s in
                    if !s.category.isEmpty {
                        StatusBadge(StatusStyle(label: s.categoryDisplay, tone: .muted))
                    }
                }
                .width(min: 70, ideal: 100)
                TableColumn("You") { s in
                    SkillLevelCell(skill: s) { level in Task { await setLevel(s, level) } }
                }
                .width(min: 130, ideal: 140)
                TableColumn("Positions", value: \.positions) { s in
                    DemandCell(positions: s.positions, maxPositions: maxPositions, percent: percent(s.positions))
                }
                .width(min: 120, ideal: 200)
                TableColumn("Required", value: \.required) { s in
                    number(s.required)
                        .help("Positions listing \(s.name) as a requirement, not a nice-to-have")
                }
                .width(min: 56, ideal: 64)
                TableColumn("Good fit", value: \.goodFit) { s in
                    number(s.goodFit)
                        .help("Positions with match score \(String(summary?.goodFitScore ?? 0))+ asking for \(s.name)")
                }
                .width(min: 56, ideal: 64)
            }
            .frame(minWidth: 0, maxWidth: .infinity, minHeight: 0, maxHeight: .infinity)
            .loadingOverlay(state.isLoading)
        }
    }

    private func number(_ n: UInt32) -> some View {
        Text(String(n))
            .monospacedDigit()
            .foregroundStyle(n == 0 ? SemanticColor.textTertiary : SemanticColor.textPrimary)
            .frame(maxWidth: .infinity, alignment: .trailing)
    }

    private func percent(_ n: UInt32) -> String {
        guard let total = summary?.positionsAnalysed, total > 0 else { return "0%" }
        return "\(Int((Double(n) / Double(total) * 100).rounded()))%"
    }

    // MARK: actions

    private func reload() async {
        if state.value == nil { state = .loading }
        do {
            state = .loaded(try await core.skills(includeClosed: includeClosed))
        } catch is CancellationError {
        } catch {
            state = .failed(AppError(error))
        }
    }

    private func setLevel(_ skill: SkillRow, _ level: String) async {
        guard skill.level != level, var current = summary else { return }
        do {
            let saved = try await core.setSkillLevel(id: skill.id, level: level)
            // The returned row carries zero counts; keep ours and take only the level.
            if let i = current.skills.firstIndex(where: { $0.id == skill.id }) {
                current.skills[i].level = saved.level
                current.skills[i].levelSetByUser = saved.levelSetByUser
                state = .loaded(current)
            }
        } catch {
            core.report(error)
        }
    }
}

/// Level menu; a lock when the level was set by the user (so /skills never overwrites it).
private struct SkillLevelCell: View {
    let skill: SkillRow
    var onChange: (String) -> Void

    var body: some View {
        HStack(spacing: Spacing.xs) {
            Picker("Level", selection: Binding(get: { skill.level }, set: onChange)) {
                ForEach(options, id: \.self) { level in
                    Text(SkillLevelOption.label(level)).tag(level)
                }
            }
            .labelsHidden()
            .pickerStyle(.menu)
            .fixedSize()
            .foregroundStyle(SkillLevelOption.tone(skill.level).foreground)
            Image(systemName: "lock.fill")
                .font(TypeScale.caption)
                .foregroundStyle(SemanticColor.textTertiary)
                .opacity(skill.levelSetByUser ? 1 : 0)
                .help("Set by you: /skills keeps it")
                .accessibilityHidden(!skill.levelSetByUser)
        }
        .help(skill.levelSetByUser ? "Set by you" : "Guessed from your profile by /skills")
    }

    /// The three levels, plus the current value if the core ever sends another one.
    private var options: [String] {
        SkillLevelOption.all.contains(skill.level) ? SkillLevelOption.all : SkillLevelOption.all + [skill.level]
    }
}

/// Bar proportional to the most requested skill, with the count and the share of analysed positions.
private struct DemandCell: View {
    let positions: UInt32
    let maxPositions: UInt32
    let percent: String

    var body: some View {
        HStack(spacing: Spacing.s) {
            GeometryReader { geo in
                ZStack(alignment: .leading) {
                    Capsule().fill(SemanticColor.separator.opacity(0.5))
                    Capsule().fill(SemanticColor.accent)
                        .frame(width: geo.size.width * CGFloat(positions) / CGFloat(max(1, maxPositions)))
                }
            }
            .frame(height: 6)
            Text(String(positions))
                .monospacedDigit()
                .frame(minWidth: 26, alignment: .trailing)
            Text(percent)
                .font(TypeScale.caption)
                .monospacedDigit()
                .foregroundStyle(SemanticColor.textSecondary)
                .frame(minWidth: 32, alignment: .trailing)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(String(positions)) positions, \(percent)")
    }
}

#Preview { SkillsView().environment(\.core, PreviewCore()).frame(width: 1000, height: 650) }

#Preview("Not analysed") {
    SkillsView().environment(\.core, PreviewCore(empty: true)).frame(width: 900, height: 500)
}
