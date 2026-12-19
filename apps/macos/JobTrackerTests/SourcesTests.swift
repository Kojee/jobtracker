import XCTest
@testable import JobTracker

/// Package 20: scan summary decoding, skills filtering and ordering, company filters.
final class SourcesTests: XCTestCase {
    // MARK: scan summary

    func testSummaryDecodesEveryCounter() {
        let s = ScanSummary.decode(#"{"companies":84,"auto":61,"needs_review":19,"errors":4,"new_positions_auto":7}"#)
        XCTAssertEqual(s, ScanSummary(companies: 84, auto: 61, needsReview: 19, errors: 4, newPositionsAuto: 7))
    }

    func testSummaryOfUnfinishedRunIsZero() {
        XCTAssertEqual(ScanSummary.decode("{}"), ScanSummary())
    }

    func testSummaryToleratesMissingNullWrongTypedAndExtraKeys() {
        let s = ScanSummary.decode(#"{"companies":3,"auto":null,"errors":"two","needs_review":-1,"extra":[1]}"#)
        XCTAssertEqual(s, ScanSummary(companies: 3))
    }

    func testMalformedSummaryIsZero() {
        XCTAssertEqual(ScanSummary.decode(""), ScanSummary())
        XCTAssertEqual(ScanSummary.decode("not json"), ScanSummary())
        XCTAssertEqual(ScanSummary.decode("[1,2]"), ScanSummary())
    }

    func testRunRowSummaryAndDuration() {
        let run = ScanRunRow(id: 1, startedAt: "2026-11-03T07:00:00.000000Z",
                             finishedAt: "2026-11-03T07:04:31.500000Z",
                             summaryJson: #"{"companies":2,"new_positions_auto":1}"#,
                             status: "finished", total: 2, done: 2, failed: 0, error: "")
        XCTAssertEqual(run.summary.companies, 2)
        XCTAssertEqual(run.summary.newPositionsAuto, 1)
        XCTAssertNotNil(run.durationText)
        let running = ScanRunRow(id: 2, startedAt: "2026-11-03T07:00:00Z", finishedAt: nil, summaryJson: "{}",
                                 status: "running", total: 5, done: 1, failed: 0, error: "")
        XCTAssertNil(running.durationText)
    }

    func testRunDisplay() {
        var run = RunRow(id: 3, kind: "scan", status: "running", total: 84, done: 31, failed: 1,
                         startedAt: "2026-11-04T07:00:00Z", finishedAt: nil, cancelRequested: false, error: "",
                         summaryJson: "{}")
        XCTAssertEqual(RunDisplay.title(run), "Scanning careers pages: 31 of 84")
        XCTAssertEqual(RunDisplay.fraction(run) ?? -1, 31.0 / 84.0, accuracy: 0.0001)
        XCTAssertEqual(RunDisplay.detail(run), "1 page failed")
        run.cancelRequested = true
        XCTAssertEqual(RunDisplay.title(run), "Scanning careers pages: 31 of 84 · stopping")
        run.kind = "details"
        run.failed = 2
        run.total = 0
        XCTAssertEqual(RunDisplay.title(run), "Fetching descriptions · stopping")
        XCTAssertNil(RunDisplay.fraction(run))
        XCTAssertEqual(RunDisplay.detail(run), "2 downloads failed")
        XCTAssertEqual(RunDisplay.badge("interrupted")?.label, "Interrupted")
        XCTAssertEqual(RunDisplay.badge("cancelled")?.label, "Stopped")
        XCTAssertNil(RunDisplay.badge("finished"))
        XCTAssertFalse(RunDisplay.badgeHelp("running").isEmpty)
    }

    func testSnapshotStatusesHaveLabels() {
        XCTAssertEqual(SnapshotStatusStyle.label("needs_review"), "Needs review")
        XCTAssertEqual(SnapshotStatusStyle.style("error").tone, .negative)
        XCTAssertEqual(SnapshotStatusStyle.style("auto").tone, .positive)
        XCTAssertEqual(SnapshotStatusStyle.all.first, "needs_review")
    }

    // MARK: skills

    private func skill(_ id: Int64, _ name: String, category: String = "language", aliases: [String] = [],
                       level: String = "unknown", positions: UInt32, required: UInt32 = 0,
                       goodFit: UInt32 = 0) -> SkillRow {
        SkillRow(id: id, name: name, category: category, aliases: aliases, level: level, levelSetByUser: false,
                 positions: positions, required: required, goodFit: goodFit)
    }

    private lazy var sample: [SkillRow] = [
        skill(1, "Rust", level: "known", positions: 30, required: 20, goodFit: 12),
        skill(2, "Kubernetes", category: "infra", aliases: ["k8s"], positions: 25, required: 5, goodFit: 15),
        skill(3, "Terraform", category: "infra", level: "learning", positions: 25, required: 10, goodFit: 3),
        skill(4, "Go", positions: 25, required: 12, goodFit: 2),
        skill(5, "PyTorch", category: "ai_ml", aliases: ["torch"], positions: 8, required: 8, goodFit: 8),
    ]

    func testDefaultQueryShowsUnknownOnlyByPositionsThenName() {
        let rows = SkillsQuery().apply(sample)
        XCTAssertEqual(rows.map(\.name), ["Go", "Kubernetes", "PyTorch"])
    }

    func testAllLevelsSortedByPositionsDescWithNameTieBreak() {
        let rows = SkillsQuery(unknownOnly: false).apply(sample)
        XCTAssertEqual(rows.map(\.name), ["Rust", "Go", "Kubernetes", "Terraform", "PyTorch"])
    }

    func testSearchMatchesAliasesCaseInsensitively() {
        XCTAssertEqual(SkillsQuery(search: "K8S", unknownOnly: false).apply(sample).map(\.id), [2])
        XCTAssertEqual(SkillsQuery(search: "torch").apply(sample).map(\.id), [5])
        XCTAssertEqual(SkillsQuery(search: "  rust ", unknownOnly: false).apply(sample).map(\.id), [1])
    }

    func testCategoryFilter() {
        XCTAssertEqual(SkillsQuery(category: "infra", unknownOnly: false).apply(sample).map(\.name),
                       ["Kubernetes", "Terraform"])
        XCTAssertEqual(SkillsQuery(category: "infra").apply(sample).map(\.name), ["Kubernetes"])
    }

    func testColumnSortThenFallbacks() {
        let byGoodFit = SkillsQuery(unknownOnly: false)
            .apply(sample, sortOrder: [KeyPathComparator(\SkillRow.goodFit, order: .reverse)])
        XCTAssertEqual(byGoodFit.map(\.name), ["Kubernetes", "Rust", "PyTorch", "Terraform", "Go"])
        let byRequiredAsc = SkillsQuery(unknownOnly: false)
            .apply(sample, sortOrder: [KeyPathComparator(\SkillRow.required)])
        XCTAssertEqual(byRequiredAsc.map(\.name), ["Kubernetes", "PyTorch", "Terraform", "Go", "Rust"])
    }

    func testCategoriesAndBiggestGap() {
        XCTAssertEqual(SkillsQuery.categories(sample), ["ai_ml", "infra", "language"])
        XCTAssertEqual(SkillsQuery.biggestGap(sample)?.name, "Go")
        XCTAssertNil(SkillsQuery.biggestGap([skill(1, "Rust", level: "known", positions: 3)]))
    }

    func testLevelLabels() {
        XCTAssertEqual(SkillLevelOption.all, ["unknown", "learning", "known"])
        XCTAssertEqual(SkillLevelOption.label("unknown"), "Don't know")
        XCTAssertEqual(SkillLevelOption.label("known"), "Know")
        XCTAssertEqual(SkillLevelOption.label("expert_level"), "Expert level")
    }

    // MARK: companies

    func testCompanyFilterSearchAndStatus() {
        let all = Fixtures.companies
        XCTAssertEqual(CompanyFilter().apply(all).count, all.count)
        XCTAssertEqual(CompanyFilter(search: "LEVER").apply(all).map(\.name), ["Mistral AI"])
        XCTAssertEqual(CompanyFilter(search: "cloudflare").apply(all).map(\.name), ["Ecosia"])
        XCTAssertEqual(CompanyFilter(status: "ok").apply(all).count, 2)
        XCTAssertEqual(CompanyFilter(status: "paused").apply(all).count, 0)
        XCTAssertEqual(CompanyFilter.manualCheck(all).map(\.name), ["Ecosia"])
    }

    func testCareersUrlDisplayDropsScheme() {
        XCTAssertEqual(Fixtures.companies[0].careersUrlDisplay, "job-boards.greenhouse.io/anthropic")
    }
}
