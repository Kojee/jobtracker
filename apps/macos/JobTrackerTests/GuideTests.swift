import XCTest
@testable import JobTracker

final class GuideTests: XCTestCase {
    // MARK: where the app sits

    func testAppLocation() {
        let home = "/Users/ada"
        func at(_ path: String) -> AppLocation { AppLocation.classify(bundlePath: path, home: home) }
        XCTAssertEqual(at("/Applications/JobTracker.app"), .applications)
        XCTAssertEqual(at("/Applications/Tools/JobTracker.app"), .applications)
        XCTAssertEqual(at("/Users/ada/Applications/JobTracker.app"), .applications)
        XCTAssertEqual(at("/Users/ada/Downloads/JobTracker.app"), .elsewhere)
        XCTAssertEqual(at("/Applications2/JobTracker.app"), .elsewhere)
        XCTAssertEqual(at("/Users/bob/Applications/JobTracker.app"), .elsewhere)
        XCTAssertEqual(
            at("/private/var/folders/x1/abc/T/AppTranslocation/7B1F-22/d/JobTracker.app"), .translocated)
    }

    // MARK: facts from the core's rows

    private func stats(companies: Int = 0, open: Int = 0, unscored: Int = 0, ready: Int = 0,
                       byStatus: [String: Int] = [:], scanned: Bool = false) -> CoreStats {
        CoreStats(companies: companies, companiesUnscrapable: 0, companiesUntested: 0, companiesMissingUrl: 0,
                  positionsOpen: open, positionsNew: 0, positionsUnscored: unscored, positionsSkillsPending: 0,
                  positionsReady: ready, positionsReadyClosed: 0, positionsStaleScore: 0, capturesPending: 0,
                  snapshotsNeedingReview: 0, profileNeedsExtraction: false, byStatus: byStatus,
                  lastScan: scanned ? .init(id: 1, startedAt: "2026-11-03T07:00:00.000000Z", finishedAt: nil) : nil)
    }

    private func profile(cv: String = "", extractedAt: String? = nil, needsExtraction: Bool = false,
                         preferences: String = "", excludeKeywords: [String] = []) -> ProfileRow {
        ProfileRow(cvFile: cv, cvUploadedAt: cv.isEmpty ? nil : "2026-10-01T08:00:00.000000Z", cvText: cv,
                   dataJson: "{}", preferences: preferences, projects: "", filterLocations: [], filterKeywords: [],
                   filterExcludeKeywords: excludeKeywords, filterExcludeLocations: [], applicationFieldsJson: "{}",
                   version: 1, profileExtractedAt: extractedAt, needsExtraction: needsExtraction)
    }

    private func facts(profile: ProfileRow? = nil, stats: CoreStats? = nil, running: Bool = true,
                       location: AppLocation = .applications, confirmed: Bool = false) -> GuideFacts {
        let server = ServerStatus(running: running, port: 47831, token: "t", mcpUrl: "http://127.0.0.1:47831/mcp")
        return GuideFacts(profile: profile, stats: stats, server: server, location: location,
                          agentConfirmed: confirmed)
    }

    func testFactsFromAnEmptyDataFolder() {
        let f = facts(profile: profile(), stats: stats())
        XCTAssertTrue(f.serverRunning)
        XCTAssertFalse(f.hasCV)
        XCTAssertFalse(f.profileExtracted)
        XCTAssertFalse(f.hasPreferences)
        XCTAssertFalse(f.hasScanFilters)
        XCTAssertFalse(f.agentEvidence)
        XCTAssertEqual([f.companies, f.positions, f.scored, f.prepared], [0, 0, 0, 0])
    }

    func testFactsReadTheProfile() {
        let pdf = facts(profile: profile(cv: "cv/Ada.PDF", preferences: " \n "))
        XCTAssertTrue(pdf.hasCV)
        XCTAssertFalse(pdf.cvIsLatex)
        XCTAssertFalse(pdf.hasPreferences, "whitespace is not a preference")

        let tex = facts(profile: profile(cv: "cv/base.tex", extractedAt: "2026-10-01T08:05:00.000000Z",
                                         preferences: "Remote", excludeKeywords: ["intern"]))
        XCTAssertTrue(tex.cvIsLatex)
        XCTAssertTrue(tex.profileExtracted)
        XCTAssertFalse(tex.profileStale)
        XCTAssertTrue(tex.hasPreferences)
        XCTAssertTrue(tex.hasScanFilters, "any of the four lists counts")
        XCTAssertTrue(tex.agentEvidence)

        let stale = facts(profile: profile(cv: "cv/base.tex", extractedAt: "2026-10-01T08:05:00.000000Z",
                                           needsExtraction: true))
        XCTAssertTrue(stale.profileStale)
        let never = facts(profile: profile(cv: "cv/base.tex", needsExtraction: true))
        XCTAssertFalse(never.profileStale, "never extracted is to do, not stale")
    }

    func testFactsReadTheStats() {
        let f = facts(stats: stats(companies: 3, open: 10, unscored: 4, ready: 2,
                                   byStatus: ["new": 9, "applied": 1, "rejected": 2, "not_interested": 5],
                                   scanned: true))
        XCTAssertEqual(f.companies, 3)
        XCTAssertEqual(f.positions, 17)
        XCTAssertEqual(f.scored, 6)
        XCTAssertEqual(f.prepared, 5, "the Apply queue plus applied and rejected")
        XCTAssertTrue(f.hasScanned)
        XCTAssertEqual(facts(stats: stats(open: 1, unscored: 3)).scored, 0, "never negative")
    }

    // MARK: the checklist

    func testFreshInstallStartsAtTheAgentStep() {
        let list = GuideChecklist(facts: facts(profile: profile(), stats: stats()))
        XCTAssertEqual(list.status(.location), .done)
        XCTAssertEqual(list.status(.server), .done)
        XCTAssertEqual(list.next, .agent)
        XCTAssertEqual(list.doneCount, 2)
        XCTAssertEqual(list.requiredCount, 10)
        XCTAssertFalse(list.isComplete)
        XCTAssertEqual(list.summary(.install), "Done")
        XCTAssertEqual(list.summary(.connect), "0 of 1")
        XCTAssertEqual(list.summary(.firstRun), "0 of 7")
    }

    func testWrongPlaceAndStoppedServerNeedAttentionFirst() {
        let list = GuideChecklist(facts: facts(running: false, location: .translocated))
        XCTAssertEqual(list.status(.location), .attention)
        XCTAssertEqual(list.status(.server), .attention)
        XCTAssertEqual(list.next, .location)
        XCTAssertFalse(list.isComplete(.install))
    }

    func testAgentStepIsDoneByTheUserOrByEvidence() {
        XCTAssertEqual(GuideChecklist(facts: facts()).status(.agent), .todo)
        XCTAssertEqual(GuideChecklist(facts: facts(confirmed: true)).status(.agent), .done)
        XCTAssertEqual(GuideChecklist(facts: facts(stats: stats(scanned: true))).status(.agent), .done)
    }

    func testOptionalStepIsNeverNext() {
        var f = GuideFacts()
        f.serverRunning = true
        f.agentConfirmed = true
        f.hasCV = true
        f.profileExtracted = true
        f.hasPreferences = true
        let list = GuideChecklist(facts: f)
        XCTAssertEqual(list.status(.scanFilters), .todo)
        XCTAssertEqual(list.next, .companies)
        XCTAssertFalse(GuideChecklist.required.contains(.scanFilters))
    }

    func testStaleProfileAndEmptyScanNeedAttention() {
        var f = GuideFacts()
        f.profileExtracted = true
        f.profileStale = true
        f.hasScanned = true
        let list = GuideChecklist(facts: f)
        XCTAssertEqual(list.status(.profile), .attention)
        XCTAssertEqual(list.status(.scan), .attention, "a scan ran and kept nothing")
        f.positions = 4
        XCTAssertEqual(GuideChecklist(facts: f).status(.scan), .done)
    }

    func testCompleteSetup() {
        let p = profile(cv: "cv/base.tex", extractedAt: "2026-10-01T08:05:00.000000Z", preferences: "Remote")
        let s = stats(companies: 2, open: 5, unscored: 1, ready: 1, byStatus: ["new": 5], scanned: true)
        let list = GuideChecklist(facts: facts(profile: p, stats: s))
        XCTAssertNil(list.next)
        XCTAssertTrue(list.isComplete)
        XCTAssertEqual(list.doneCount, list.requiredCount)
        XCTAssertEqual(list.summary(.firstRun), "Done")
    }

    func testEveryStepHasAGroupAndTheOrderFollowsTheInstallGuide() {
        XCTAssertEqual(GuideStep.allCases.map(\.group.rawValue), [1, 1, 2, 3, 3, 3, 3, 3, 3, 3, 3])
    }

    func testFreshInstallMeansNoCompaniesAndNoPositions() {
        XCTAssertTrue(GuideChecklist.isFreshInstall(stats()))
        XCTAssertFalse(GuideChecklist.isFreshInstall(stats(companies: 1)))
        XCTAssertFalse(GuideChecklist.isFreshInstall(stats(byStatus: ["new": 1])))
    }

    // MARK: sidebar

    func testSidebarShowsEveryPageOnceAndKeepsTheShortcuts() {
        let shown = SidebarItem.Section.allCases.flatMap(\.items)
        XCTAssertEqual(Set(shown), Set(SidebarItem.allCases))
        XCTAssertEqual(shown.count, SidebarItem.allCases.count)
        for section in SidebarItem.Section.allCases {
            XCTAssertTrue(section.items.allSatisfy { $0.section == section }, section.rawValue)
        }
        XCTAssertEqual(SidebarItem.positions.shortcut, "1")
        XCTAssertEqual(SidebarItem.connect.shortcut, "8", "unchanged by the guide")
        XCTAssertEqual(SidebarItem.guide.shortcut, "9")
    }

    // MARK: commands

    func testCommands() {
        XCTAssertEqual(ConnectSnippets.removeQuarantineCommand(appPath: "/Applications/JobTracker.app"),
                       "xattr -dr com.apple.quarantine /Applications/JobTracker.app")
        XCTAssertEqual(ConnectSnippets.removeQuarantineCommand(appPath: "/Users/ada/My Apps/JobTracker.app"),
                       "xattr -dr com.apple.quarantine '/Users/ada/My Apps/JobTracker.app'")
        XCTAssertEqual(
            ConnectSnippets.pluginReinstallCommands(pluginPath: "/Applications/JobTracker.app/Contents/Resources/plugin"),
            """
            claude plugin marketplace remove jobtracker
            claude plugin marketplace add /Applications/JobTracker.app/Contents/Resources/plugin
            claude plugin install jobtracker@jobtracker
            """)
        XCTAssertEqual(ConnectSnippets.pluginUpdateCommands.split(separator: "\n").count, 2)
    }
}
