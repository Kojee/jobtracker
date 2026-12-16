import SwiftUI

/// The profile editor (ProfileView.vue): CV, preferences, projects, scan filters, application fields, saved answers.
/// Each group saves through `updateProfile` when its edit is committed (focus leaves the field, Enter, Save).
struct ProfileView: View {
    /// Opens a document in the editor. Package 19 sets it; until then a placeholder sheet shows the document id.
    var onOpenDocument: ((DocumentRow) -> Void)?

    @Environment(\.core) private var core

    @State private var state: LoadState<ProfileRow> = .idle
    @State private var preferences = ""
    @State private var projects = ""
    @State private var fields = ProfileApplicationFields()
    @State private var error: AppError?
    @State private var notice: String?
    @State private var noticeIsStale = false
    @State private var isUploading = false
    @State private var isOpeningEditor = false
    @State private var placeholderDocument: DocumentRow?

    var body: some View {
        VStack(spacing: 0) {
            header
            Divider()
            ScrollView {
                if let profile = state.value {
                    content(profile)
                } else if let loadError = state.error {
                    ErrorBanner(error: loadError, onRetry: { Task { await load() } })
                        .padding(Spacing.page)
                }
            }
            .loadingOverlay(state.isLoading, label: "Loading profile")
        }
        .navigationTitle("Profile")
        .task { await load() }
        .onChange(of: core.dataVersion) { _, _ in Task { await refresh() } }
        .sheet(item: $placeholderDocument) { ProfileDocumentPlaceholder(document: $0) }
    }

    // MARK: layout

    private var header: some View {
        VStack(alignment: .leading, spacing: Spacing.s) {
            HStack(alignment: .firstTextBaseline, spacing: Spacing.s) {
                Text("Profile").font(TypeScale.pageTitle)
                if let profile = state.value {
                    Text("v" + String(profile.version))
                        .font(TypeScale.badge)
                        .padding(.horizontal, Spacing.s - 2)
                        .padding(.vertical, Spacing.xxs)
                        .background(StatusTone.info.background, in: RoundedRectangle(cornerRadius: Radius.badge))
                        .foregroundStyle(StatusTone.info.foreground)
                        .help("Profile version: bumped when the structured profile, preferences or projects change")
                        .accessibilityIdentifier("profile-version")
                }
                Spacer()
                if let notice {
                    Label(notice, systemImage: noticeIsStale ? "exclamationmark.arrow.circlepath" : "checkmark.circle")
                        .font(TypeScale.secondary)
                        .foregroundStyle(noticeIsStale ? SemanticColor.warning : SemanticColor.positive)
                        .transition(.opacity)
                        .accessibilityIdentifier("profile-notice")
                }
            }
            if let error {
                ErrorBanner(error: error, onDismiss: { self.error = nil })
            }
        }
        .padding(.horizontal, Spacing.page)
        .padding(.vertical, Spacing.m)
    }

    private func content(_ profile: ProfileRow) -> some View {
        VStack(alignment: .leading, spacing: Spacing.l) {
            CVGroup(profile: profile, isUploading: isUploading, isOpeningEditor: isOpeningEditor,
                    onUpload: { url in Task { await upload(url) } },
                    onOpenEditor: { Task { await openBaseCv() } })

            ProfileGroup(title: "Preferences",
                         subtitle: "Free text: locations, seniority, salary floor, company types. /match uses it on "
                             + "top of the CV; saving bumps the profile version.") {
                ProfileTextEditor(
                    text: $preferences, saved: profile.preferences,
                    placeholder: "e.g. Senior backend or full-stack roles. Berlin, Dublin, remote-EU preferred. "
                        + "Salary floor 90k EUR. No management-only roles.",
                    minHeight: 90,
                    onCommit: { Task { await save(ProfilePatch(preferences: preferences), what: "Preferences") } })
            }

            ProfileGroup(title: "Projects",
                         subtitle: "Markdown: work that did not fit on the CV. /tailor and /match use it as evidence; "
                             + "name the employer when it was done at work.") {
                ProfileTextEditor(
                    text: $projects, saved: profile.projects,
                    placeholder: "## Expense splitter (personal, 2024)\n- Vue 3 + FastAPI, deployed on Fly.io\n"
                        + "- ~200 monthly users",
                    minHeight: 160, monospaced: true,
                    onCommit: { Task { await save(ProfilePatch(projects: projects), what: "Projects") } })
            }

            filtersGroup(profile)
            applicationFieldsGroup(profile)
            SavedAnswersSection()
        }
        .padding(Spacing.page)
        .frame(maxWidth: 900, alignment: .leading)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func filtersGroup(_ profile: ProfileRow) -> some View {
        ProfileGroup(title: "Scan filters",
                     subtitle: "Applied when /scan discovers positions: one is kept if its title contains any keyword "
                         + "and its location contains any location. They never apply to pages captured with the "
                         + "extension or to positions added by hand. Positions with an unknown location always pass.") {
            Grid(alignment: .topLeading, horizontalSpacing: Spacing.xl, verticalSpacing: Spacing.l) {
                GridRow {
                    FilterChipEditor(title: "Title keywords",
                                     help: "Only keep positions whose title contains one of these.",
                                     items: profile.filterKeywords, placeholder: "Add keyword") { list in
                        Task { await save(ProfilePatch(filterKeywords: list), what: "Filters") }
                    }
                    FilterChipEditor(title: "Locations",
                                     help: "Only keep positions whose location contains one of these.",
                                     items: profile.filterLocations, placeholder: "Add location") { list in
                        Task { await save(ProfilePatch(filterLocations: list), what: "Filters") }
                    }
                }
                GridRow {
                    FilterChipEditor(title: "Excluded title keywords",
                                     help: "Drop positions whose title contains one of these (e.g. “electrical”), "
                                         + "even when another keyword matches.",
                                     items: profile.filterExcludeKeywords, placeholder: "Add excluded keyword",
                                     tone: .negative) { list in
                        Task { await save(ProfilePatch(filterExcludeKeywords: list), what: "Filters") }
                    }
                    FilterChipEditor(title: "Excluded locations",
                                     help: "Drop positions whose location contains one of these (e.g. “Australia”), "
                                         + "even if it also says Remote.",
                                     items: profile.filterExcludeLocations, placeholder: "Add excluded location",
                                     tone: .negative) { list in
                        Task { await save(ProfilePatch(filterExcludeLocations: list), what: "Filters") }
                    }
                }
            }
        }
    }

    private func applicationFieldsGroup(_ profile: ProfileRow) -> some View {
        let saved = ProfileApplicationFields(json: profile.applicationFieldsJson)
        let dirty = !fields.isEquivalent(to: saved)
        return ProfileGroup(title: "Application fields",
                            subtitle: "Contact details the browser extension types into application forms (only "
                                + "into empty fields). Name and email fall back to the structured profile when blank.") {
            VStack(alignment: .leading, spacing: Spacing.m) {
                Grid(alignment: .leading, horizontalSpacing: Spacing.m, verticalSpacing: Spacing.s) {
                    ForEach(pairs(ProfileApplicationFields.fields), id: \.0.key) { left, right in
                        GridRow {
                            fieldCell(left)
                            if let right {
                                fieldCell(right)
                            } else {
                                Color.clear.gridCellUnsizedAxes([.horizontal, .vertical])
                            }
                        }
                    }
                }
                HStack(spacing: Spacing.s) {
                    Button("Save details") { Task { await saveFields() } }
                        .disabled(!dirty)
                    Button("Revert") { fields = saved }
                        .disabled(!dirty)
                    if dirty {
                        Text("Unsaved changes (Enter saves)")
                            .font(TypeScale.caption)
                            .foregroundStyle(SemanticColor.textSecondary)
                    }
                }
            }
        }
    }

    private func fieldCell(_ field: ProfileApplicationFields.Field) -> some View {
        VStack(alignment: .leading, spacing: Spacing.xxs) {
            Text(field.label).font(TypeScale.caption).foregroundStyle(SemanticColor.textSecondary)
            TextField(field.label, text: Binding(get: { fields[field.key] }, set: { fields[field.key] = $0 }))
                .textFieldStyle(.roundedBorder)
                .labelsHidden()
                .onSubmit { Task { await saveFields() } }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func pairs<T>(_ items: [T]) -> [(T, T?)] {
        stride(from: 0, to: items.count, by: 2).map { (items[$0], $0 + 1 < items.count ? items[$0 + 1] : nil) }
    }

    // MARK: data

    private func load() async {
        if state.value == nil { state = .loading }
        do {
            apply(try await core.profile(), resetDrafts: true)
        } catch {
            state = .failed(AppError(error))
        }
    }

    /// The data changed elsewhere: show it, keeping drafts the user has not saved.
    private func refresh() async {
        guard state.value != nil, let profile = try? await core.profile() else { return }
        apply(profile, resetDrafts: false)
    }

    /// Stores a fresh profile; drafts are reset to it on load, or when they had no unsaved edits.
    private func apply(_ profile: ProfileRow, resetDrafts: Bool) {
        let previous = state.value
        if resetDrafts || preferences == previous?.preferences { preferences = profile.preferences }
        if resetDrafts || projects == previous?.projects { projects = profile.projects }
        let fieldsClean = previous.map { fields.isEquivalent(to: ProfileApplicationFields(json: $0.applicationFieldsJson)) }
        if resetDrafts || fieldsClean == true {
            fields = ProfileApplicationFields(json: profile.applicationFieldsJson)
        }
        state = .loaded(profile)
    }

    private func save(_ patch: ProfilePatch, what: String) async {
        let before = state.value?.version
        do {
            let updated = try await core.updateProfile(patch: patch)
            // The saved group's draft now equals the stored value.
            if patch.preferences != nil { preferences = updated.preferences }
            if patch.projects != nil { projects = updated.projects }
            if patch.applicationFieldsJson != nil {
                fields = ProfileApplicationFields(json: updated.applicationFieldsJson)
            }
            apply(updated, resetDrafts: false)
            error = nil
            if let before, updated.version != before {
                show(ProfileNotice.versionChanged(what: what, version: updated.version), stale: true)
                await core.refreshStats()
            } else {
                show(what + " saved", stale: false)
            }
        } catch {
            self.error = AppError(error)
        }
    }

    private func saveFields() async {
        guard let profile = state.value,
              !fields.isEquivalent(to: ProfileApplicationFields(json: profile.applicationFieldsJson)) else { return }
        await save(ProfilePatch(applicationFieldsJson: fields.json()), what: "Application fields")
    }

    private func upload(_ url: URL) async {
        isUploading = true
        defer { isUploading = false }
        do {
            apply(try await core.uploadCv(path: url.path), resetDrafts: false)
            error = nil
            show("CV uploaded: run /profile in your agent", stale: true)
            await core.refreshStats()
        } catch {
            self.error = AppError(error)
        }
    }

    private func openBaseCv() async {
        isOpeningEditor = true
        defer { isOpeningEditor = false }
        do {
            guard let document = try await core.baseCv() else {
                error = AppError(kind: .notFound, message: "No base CV yet: upload a .tex CV first.")
                return
            }
            if let onOpenDocument { onOpenDocument(document) } else { core.openDocumentEditor(document.id) }
        } catch {
            self.error = AppError(error)
        }
    }

    private func show(_ message: String, stale: Bool) {
        withAnimation {
            notice = message
            noticeIsStale = stale
        }
    }
}

/// Texts of the header notice.
enum ProfileNotice {
    static func versionChanged(what: String, version: Int32) -> String {
        what + " saved · profile v" + String(version) + ": scores are stale, run /match"
    }
}

#Preview("Profile") {
    ProfileView().environment(\.core, PreviewCore()).frame(width: 900, height: 900)
}

#Preview("Fresh install") {
    ProfileView().environment(\.core, PreviewCore(empty: true)).frame(width: 900, height: 700)
}
