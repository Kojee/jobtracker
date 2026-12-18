import AppKit
import SwiftUI

/// "Get started": the steps of `INSTALL.md` as a checklist that ticks itself from what the core reports. The app
/// opens here while the data folder is empty; afterwards it stays in the sidebar and under Help → Get Started.
struct GuideView: View {
    /// Where the app bundle sits; a parameter so previews and tests can show the warnings.
    var location: AppLocation = .current
    var quarantined: Bool = Quarantine.isSet()

    @Environment(\.core) private var core
    @Environment(\.navigate) private var navigate
    @AppStorage(GuideSettings.agentConfirmedKey) private var agentConfirmed = false

    @State private var profile: ProfileRow?
    @State private var loadError: AppError?
    @State private var showConnect = false
    @State private var showExtension = false
    @State private var isStartingServer = false

    private var facts: GuideFacts {
        GuideFacts(profile: profile, stats: core.stats, server: core.serverStatus, location: location,
                   agentConfirmed: agentConfirmed)
    }

    private var appPath: String { Bundle.main.bundlePath }
    private var pluginPath: String { BundledFolder.plugin.resolve()?.path ?? "/path/to/plugin" }

    var body: some View {
        let checklist = GuideChecklist(facts: facts)
        ScrollView {
            VStack(alignment: .leading, spacing: Spacing.xl) {
                header(checklist)
                if let loadError {
                    ErrorBanner(error: loadError, onRetry: { Task { await reload() } })
                }
                needs
                install(checklist)
                connect(checklist)
                firstRun(checklist)
                chromeExtension
                reference
            }
            .frame(maxWidth: ConnectLayout.maxContentWidth, alignment: .leading)
            .padding(Spacing.page)
            .frame(maxWidth: .infinity, alignment: .top)
        }
        .navigationTitle("Get started")
        .task(id: core.dataVersion) { await reload() }
        // The steps happen in Terminal and in the agent: look again whenever the user comes back.
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            Task { await reload() }
        }
    }

    // MARK: header

    private func header(_ checklist: GuideChecklist) -> some View {
        VStack(alignment: .leading, spacing: Spacing.m) {
            VStack(alignment: .leading, spacing: Spacing.xs) {
                Text("Get started").font(TypeScale.pageTitle)
                Text("JobTracker keeps your job search on this Mac: companies, positions, CVs, applications. It has "
                    + "no AI of its own: your coding agent (Claude Code, or another MCP client) does the reading and "
                    + "scoring by calling the app's local server. Nothing leaves your Mac except the requests your "
                    + "agent and the careers-page scans make.")
                    .font(TypeScale.secondary)
                    .foregroundStyle(SemanticColor.textSecondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: Spacing.m) {
                ProgressView(value: Double(checklist.doneCount), total: Double(checklist.requiredCount))
                    .tint(checklist.isComplete ? SemanticColor.positive : SemanticColor.accent)
                    .frame(maxWidth: 260)
                Text(checklist.isComplete
                    ? "All \(checklist.requiredCount) steps done. You are set up."
                    : "\(checklist.doneCount) of \(checklist.requiredCount) steps done")
                    .font(TypeScale.secondary)
                    .foregroundStyle(checklist.isComplete ? SemanticColor.positive : SemanticColor.textSecondary)
                    .accessibilityIdentifier("guide-progress")
            }
        }
    }

    private var needs: some View {
        VStack(alignment: .leading, spacing: Spacing.s) {
            GuideSectionHeader(number: nil, title: "What you need")
            GuidePanel {
                need("terminal", "[Claude Code](https://claude.com/claude-code), or another MCP client that speaks "
                    + "streamable HTTP (Cursor, Claude Desktop through a bridge). This page follows Claude Code.")
                need("doc.text", "Your CV. A LaTeX file (.tex) is needed for tailored CVs (/tailor, /prep); .pdf, "
                    + ".txt and .docx are enough for the profile and for scoring positions.")
                need("puzzlepiece.extension", "Optional: Chrome, for the extension that fills application forms.")
            }
        }
    }

    /// One requirement. The text is a `LocalizedStringKey`, so a Markdown link in it is rendered.
    private func need(_ systemImage: String, _ text: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: Spacing.m) {
            Image(systemName: systemImage)
                .foregroundStyle(SemanticColor.textSecondary)
                .frame(width: 20)
            Text(LocalizedStringKey(text)).fixedSize(horizontal: false, vertical: true)
        }
    }

    // MARK: 1. install

    private func install(_ checklist: GuideChecklist) -> some View {
        VStack(alignment: .leading, spacing: Spacing.s) {
            GuideSectionHeader(number: 1, title: "Install the app", summary: checklist.summary(.install),
                               isDone: checklist.isComplete(.install))
            GuidePanel {
                GuideRow(status: checklist.status(.location), isNext: checklist.next == .location,
                         title: locationTitle, detail: locationDetail) {
                    if location != .applications {
                        Button("Show the app in Finder") {
                            NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: appPath)])
                        }
                    }
                }
                serverRow(checklist)
                if quarantined {
                    Divider()
                    GuideNote(text: "macOS still marks this app as downloaded. If compiling a CV fails, run this in "
                        + "Terminal and open the app again:")
                    CodeBlock(code: ConnectSnippets.removeQuarantineCommand(appPath: appPath))
                }
                Divider()
                HStack(alignment: .firstTextBaseline, spacing: Spacing.m) {
                    GuideNote(text: "Your data lives in \(core.dataDirectory). Back up that folder to back up "
                        + "everything.", systemImage: "externaldrive")
                    Spacer(minLength: Spacing.s)
                    Button("Reveal in Finder") {
                        NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: core.dataDirectory)])
                    }
                    .controlSize(.small)
                }
            }
        }
    }

    private var locationTitle: String {
        location == .applications ? "JobTracker is in Applications" : "Move JobTracker to Applications"
    }

    private var locationDetail: String? {
        switch location {
        case .applications:
            nil
        case .translocated:
            "macOS is running the app from a temporary copy, at a path that changes at every launch. Quit, drag "
                + "JobTracker.app into Applications with Finder, and open it from there. The plugin is installed "
                + "from a folder inside the app, so the app must not move afterwards."
        case .elsewhere:
            "Quit, drag JobTracker.app into Applications, and open it from there. The plugin is installed from a "
                + "folder inside the app, so the app must not move afterwards."
        }
    }

    @ViewBuilder
    private func serverRow(_ checklist: GuideChecklist) -> some View {
        let status = core.serverStatus
        if status?.running == true, let port = status?.port {
            GuideRow(status: .done, title: "The local server is running on port \(String(port))",
                     detail: "The toolbar shows a green dot while it runs. Keep the app open while you use your "
                         + "agent.")
        } else {
            GuideRow(status: .attention, isNext: checklist.next == .server, title: "Start the local server",
                     detail: "Your agent and the Chrome extension talk to the app through it. If it does not start, "
                         + "another program uses the port: change the port on the Connect page.") {
                Button(isStartingServer ? "Starting…" : "Start server") { startServer() }
                    .disabled(isStartingServer || !core.isReady)
                Button("Open Connect") { navigate(.connect) }
            }
        }
    }

    // MARK: 2. connect

    private func connect(_ checklist: GuideChecklist) -> some View {
        let done = checklist.status(.agent) == .done
        let values = ConnectValues(core.serverStatus)
        return VStack(alignment: .leading, spacing: Spacing.s) {
            GuideSectionHeader(number: 2, title: "Connect your agent", summary: checklist.summary(.connect),
                               isDone: done)
            if !done || showConnect {
                ClaudeCodeCard(values: values, revealToken: false)
            }
            GuidePanel {
                GuideRow(status: checklist.status(.agent), isNext: checklist.next == .agent,
                         title: done ? "Your agent is connected" : "Check that Claude Code lists jobtracker",
                         detail: agentDetail(done: done)) {
                    if !facts.agentEvidence {
                        Button(agentConfirmed ? "Mark as not done" : "Mark as done") { agentConfirmed.toggle() }
                    }
                    if done {
                        Button(showConnect ? "Hide the commands" : "Show the commands") { showConnect.toggle() }
                    }
                    Button("Other MCP clients") { navigate(.connect) }
                        .help("Cursor, Claude Desktop and plain HTTP are on the Connect page")
                }
                Divider()
                GuideNote(text: "The plugin adds six commands: /scan, /match, /skills, /profile, /tailor and /prep. "
                    + "Type the short name and pick the jobtracker: entry from the menu. In other clients they "
                    + "appear as MCP prompts with the same names.", systemImage: "text.bubble")
            }
        }
    }

    private func agentDetail(done: Bool) -> String {
        if facts.agentEvidence {
            return "It has already written to the tracker."
        }
        if done {
            return "Marked as done by you. Run /profile to see it work."
        }
        return "Restart Claude Code and run /mcp: it should list jobtracker as connected. The app cannot see an "
            + "agent until it runs a command, so tick this yourself; it also ticks once /profile or /scan has run."
    }

    // MARK: 3. first run

    private func firstRun(_ checklist: GuideChecklist) -> some View {
        VStack(alignment: .leading, spacing: Spacing.s) {
            GuideSectionHeader(number: 3, title: "First run", summary: checklist.summary(.firstRun),
                               isDone: checklist.isComplete(.firstRun))
            Text("Do these in order: each step feeds the next.")
                .font(TypeScale.secondary)
                .foregroundStyle(SemanticColor.textSecondary)
            GuidePanel {
                row(.uploadCV, checklist, title: "Upload your CV", detail: cvDetail) {
                    Button("Open Profile") { navigate(.profile) }
                }
                row(.profile, checklist, title: "Run /profile in your agent", detail: profileDetail) {
                    CopyButton(text: "/profile", label: "Copy /profile")
                    Button("Open Profile") { navigate(.profile) }
                }
                row(.preferences, checklist, title: "Write your preferences",
                    detail: "Profile → Preferences. Free text: where you want to work, where you may work without "
                        + "sponsorship, the seniority you are after, a salary floor, company types, and anything you "
                        + "rule out. /match scores against this, so a line here changes every score.") {
                    Button("Open Profile") { navigate(.profile) }
                }
                row(.scanFilters, checklist, title: "Set scan filters",
                    detail: "Profile → Scan filters. Title keywords and locations to keep or drop when positions "
                        + "are discovered. Empty means no filtering.") {
                    Button("Open Profile") { navigate(.profile) }
                }
                row(.companies, checklist, title: "Add companies", detail: companiesDetail) {
                    Button("Open Companies") { navigate(.companies) }
                }
                row(.scan, checklist, title: "Run /scan", detail: scanDetail) {
                    CopyButton(text: "/scan", label: "Copy /scan")
                    if facts.hasScanned { Button("Open Scans") { navigate(.scans) } }
                }
                row(.match, checklist, title: "Run /match", detail: matchDetail) {
                    CopyButton(text: "/match", label: "Copy /match")
                    if facts.positions > 0 { Button("Open Positions") { navigate(.positions) } }
                }
                row(.prepare, checklist, title: "Run /tailor or /prep",
                    detail: "/tailor <position id> adapts your CV to one posting. /prep prepares a batch (CV, cover "
                        + "letter, answers) and puts it in the Apply queue for you to review." + latexWarning) {
                    CopyButton(text: "/prep", label: "Copy /prep")
                    Button("Open Apply") { navigate(.apply) }
                }
                Divider()
                GuideNote(text: "The first time a CV is compiled, the app downloads about 55 MB of LaTeX packages. "
                    + "Allow a minute or two and a network connection; later compiles take a few seconds.",
                          systemImage: "arrow.down.circle")
            }
        }
    }

    private func row<Actions: View>(_ step: GuideStep, _ checklist: GuideChecklist, title: String, detail: String?,
                                    @ViewBuilder actions: @escaping () -> Actions) -> some View {
        GuideRow(status: checklist.status(step), isNext: checklist.next == step, isOptional: step.isOptional,
                 title: title, detail: detail, actions: actions)
    }

    private var cvDetail: String {
        guard facts.hasCV, let profile else {
            return "Profile → Upload CV. Accepts .tex, .pdf, .txt or .docx."
        }
        let name = (profile.cvFile as NSString).lastPathComponent
        return facts.cvIsLatex
            ? "\(name) uploaded. It is also the editable base CV."
            : "\(name) uploaded. It is not LaTeX: the profile and the scores work, tailored CVs need a .tex file."
    }

    private var profileDetail: String {
        if facts.profileStale {
            return "The CV changed after the profile was written: run /profile again."
        }
        return "It reads the CV and writes the structured profile. Check the result on the Profile page."
    }

    private var companiesDetail: String {
        facts.companies > 0
            ? "\(facts.companies) \(facts.companies == 1 ? "company" : "companies") so far. Add more on the "
                + "Companies page, each with its careers page URL."
            : "Companies → Add company, one per company, with its careers page URL."
    }

    private var scanDetail: String {
        if facts.positions > 0 {
            return "\(facts.positions) \(facts.positions == 1 ? "position" : "positions") stored. Run it again "
                + "whenever you want fresh postings."
        }
        if facts.hasScanned {
            return "The last scan kept no positions. Loosen the scan filters on the Profile page, or check the "
                + "careers URLs on the Companies page."
        }
        return "It fetches every careers page and stores the open positions."
    }

    private var matchDetail: String {
        facts.scored > 0
            ? "\(facts.scored) open \(facts.scored == 1 ? "position" : "positions") scored. 70 and above means "
                + "apply."
            : "It scores the positions from 0 to 100 with a short reason. 70 and above means apply."
    }

    private var latexWarning: String {
        facts.hasCV && !facts.cvIsLatex ? " Both need a LaTeX CV: upload a .tex file first." : ""
    }

    // MARK: 4. extension

    private var chromeExtension: some View {
        VStack(alignment: .leading, spacing: Spacing.s) {
            GuideSectionHeader(number: 4, title: "Chrome extension", summary: "Optional")
            if showExtension {
                ExtensionCard(values: ConnectValues(core.serverStatus), revealToken: false)
            }
            GuidePanel {
                GuideNote(text: "On an application form, click the extension icon and \"Autofill this form\". It "
                    + "uses Profile → Application fields and Saved answers, plus the CV and letter prepared for "
                    + "that position.", systemImage: "puzzlepiece.extension")
                HStack(spacing: Spacing.s) {
                    Button(showExtension ? "Hide the setup" : "Show the setup") { showExtension.toggle() }
                    Button("Open Profile") { navigate(.profile) }
                }
                .controlSize(.small)
            }
        }
    }

    // MARK: reference

    private var reference: some View {
        VStack(alignment: .leading, spacing: Spacing.s) {
            GuideSectionHeader(number: nil, title: "Later")
            GuidePanel {
                DisclosureGroup("Updating the app") {
                    VStack(alignment: .leading, spacing: Spacing.s) {
                        referenceText("1. Quit JobTracker and replace the app in Applications with the new one. "
                            + "Your data is not touched.")
                        referenceText("2. Allow the new app, as you did the first time:")
                        CodeBlock(code: ConnectSnippets.removeQuarantineCommand(appPath: appPath))
                        referenceText("3. Refresh the plugin, then restart Claude Code:")
                        CodeBlock(code: ConnectSnippets.pluginUpdateCommands)
                        referenceText("If the commands still behave like the old version, reinstall the plugin and "
                            + "enter the token again:")
                        CodeBlock(code: ConnectSnippets.pluginReinstallCommands(pluginPath: pluginPath))
                    }
                    .padding(.top, Spacing.s)
                }
                Divider()
                DisclosureGroup("If something does not work") {
                    VStack(alignment: .leading, spacing: Spacing.m) {
                        trouble("/mcp does not show jobtracker as connected.",
                                "Is the app running with the green dot? Does the token match the one on the "
                                    + "Connect page? Change it with:")
                        CodeBlock(code: ConnectSnippets.pluginConfigureCommand)
                        trouble("\"The local server did not start\".",
                                "Another program uses the port. Change the port on the Connect page, then update "
                                    + "the port in the plugin and in the extension's options.")
                        trouble("/match says the profile is empty.", "Upload a CV and run /profile first.")
                        trouble("A CV does not compile.",
                                "The editor lists the LaTeX errors with line numbers. A first compile that times "
                                    + "out usually means the package download was slow: compile again.")
                    }
                    .padding(.top, Spacing.s)
                }
                Divider()
                DisclosureGroup("Removing JobTracker") {
                    VStack(alignment: .leading, spacing: Spacing.s) {
                        referenceText("Delete JobTracker.app from Applications and, to remove your data too, "
                            + "\(core.dataDirectory). Remove the plugin with:")
                        CodeBlock(code: ConnectSnippets.pluginRemoveCommands)
                    }
                    .padding(.top, Spacing.s)
                }
            }
        }
    }

    private func referenceText(_ text: String) -> some View {
        Text(text)
            .font(TypeScale.secondary)
            .foregroundStyle(SemanticColor.textSecondary)
            .fixedSize(horizontal: false, vertical: true)
            .textSelection(.enabled)
    }

    private func trouble(_ problem: String, _ fix: String) -> some View {
        VStack(alignment: .leading, spacing: Spacing.xxs) {
            Text(problem).font(TypeScale.body.weight(.medium))
            referenceText(fix)
        }
    }

    // MARK: actions

    private func reload() async {
        guard core.isReady else { return }
        await core.refreshServerStatus()
        await core.refreshStats()
        do {
            profile = try await core.profile()
            loadError = nil
        } catch {
            loadError = AppError(error)
        }
    }

    private func startServer() {
        isStartingServer = true
        Task {
            do {
                _ = try await core.startServer()
            } catch {
                core.report(error)
            }
            await core.refreshServerStatus()
            isStartingServer = false
        }
    }
}

#Preview("In progress") {
    GuideView(location: .applications, quarantined: false)
        .environment(\.core, PreviewCore())
        .frame(width: 900, height: 1300)
}

#Preview("Fresh install, wrong place") {
    GuideView(location: .translocated, quarantined: true)
        .environment(\.core, PreviewCore(empty: true))
        .frame(width: 900, height: 1300)
}
