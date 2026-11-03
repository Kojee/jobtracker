import XCTest
@testable import JobTracker

final class PositionsTests: XCTestCase {
    // MARK: score band

    func testScoreBands() {
        XCTAssertEqual(ScoreBand(score: nil), .none)
        XCTAssertEqual(ScoreBand(score: 0), .low)
        XCTAssertEqual(ScoreBand(score: 44), .low)
        XCTAssertEqual(ScoreBand(score: 45), .worthALook)
        XCTAssertEqual(ScoreBand(score: 69), .worthALook)
        XCTAssertEqual(ScoreBand(score: 70), .strong)
        XCTAssertEqual(ScoreBand(score: 100), .strong)
        XCTAssertEqual(ScoreBand(score: 45).label, "Worth a look")
    }

    // MARK: options -> PositionFilter

    func testDefaultOptionsMapToOpenOnlyPrioritySort() {
        let f = PositionListOptions().filter
        XCTAssertTrue(f.openOnly)
        XCTAssertNil(f.status)
        XCTAssertNil(f.search)
        XCTAssertNil(f.sort, "priority is the core default, sent as nil")
        XCTAssertNil(f.limit)
        XCTAssertNil(f.offset)
        XCTAssertFalse(f.preparedOnly)
    }

    func testOptionsMapStatusSearchAndSort() {
        var o = PositionListOptions()
        o.status = "applied"
        o.openOnly = false
        o.search = "  rust berlin \n"
        o.sort = .firstSeen
        let f = o.filter
        XCTAssertEqual(f.status, "applied")
        XCTAssertFalse(f.openOnly)
        XCTAssertEqual(f.search, "rust berlin")
        XCTAssertEqual(f.sort, "first_seen")

        o.search = "   "
        XCTAssertNil(o.filter.search)
        XCTAssertEqual(PositionSort.allCases.map(\.rawValue), ["priority", "score", "first_seen", "company", "title"])
    }

    func testHideTogglesFilterOnTheClientUnlessAStatusIsPicked() {
        let rows = Fixtures.positions  // new, applied, interviewed, looking, rejected
        var o = PositionListOptions()
        XCTAssertEqual(rows.filter(o.includes).map(\.status), ["new", "looking"])

        var notInterested = Fixtures.positions[0]
        notInterested.status = "not_interested"
        XCTAssertFalse(o.includes(notInterested))
        var withApplicationDate = Fixtures.positions[3]
        withApplicationDate.appliedAt = "2026-10-01"
        XCTAssertFalse(o.includes(withApplicationDate), "an application date counts as applied")

        o.hideApplied = false
        XCTAssertEqual(rows.filter(o.includes).count, rows.count)
        XCTAssertFalse(o.includes(notInterested))

        o.hideApplied = true
        o.status = "applied"
        XCTAssertTrue(o.includes(rows[1]), "hide toggles are ignored while a status is selected")
        XCTAssertTrue(o.includes(notInterested))
        XCTAssertFalse(o.hideTogglesApply)
    }

    // MARK: prep answers

    func testPrepAnswersDecoding() {
        let json = #"[{"question":"Why us?","answer":"Agents."},{"question":"Notice","answer":""},"#
            + #"{"question":"  ","answer":"dropped"},{"answer":"no question"},{"question":"No answer"}]"#
        XCTAssertEqual(PrepAnswer.decode(json), [
            PrepAnswer(question: "Why us?", answer: "Agents."),
            PrepAnswer(question: "Notice", answer: ""),
            PrepAnswer(question: "No answer", answer: ""),
        ])
        XCTAssertEqual(PrepAnswer.decode("[]"), [])
        XCTAssertEqual(PrepAnswer.decode(""), [])
        XCTAssertEqual(PrepAnswer.decode("{not json"), [])
        XCTAssertEqual(PrepAnswer.decode(#"{"question":"x"}"#), [], "an object, not a list")
    }

    // MARK: freshness

    func testFreshnessPrefersPostedAtOverFirstSeen() throws {
        let now = try XCTUnwrap(DateFormatting.parse("2026-11-03T09:15:00Z"))
        let posted = Fixtures.positions[0]  // posted 2026-10-31
        XCTAssertTrue(PositionFormatting.freshness(posted, now: now).isPosted)
        XCTAssertTrue(PositionFormatting.isFresh(posted, now: now))

        let unposted = Fixtures.positions[3]  // first seen 2026-10-01
        XCTAssertFalse(PositionFormatting.freshness(unposted, now: now).isPosted)
        XCTAssertFalse(PositionFormatting.isFresh(unposted, now: now))
    }

    func testSkillLevelTones() {
        XCTAssertEqual(PositionFormatting.skillLevelTone("known"), .positive)
        XCTAssertEqual(PositionFormatting.skillLevelTone("learning"), .attention)
        XCTAssertEqual(PositionFormatting.skillLevelTone("unknown"), .muted)
    }

    func testDocumentsSortCvFirst() {
        func doc(_ id: Int64, _ kind: String) -> DocumentRow {
            DocumentRow(id: id, kind: kind, positionId: 1, isBase: false, source: "", status: "never", errorsJson: "[]",
                        pageCount: nil, compiledAt: nil, pdfPath: nil, sent: false, updatedAt: Fixtures.now)
        }
        let sorted = PositionFormatting.sortedDocuments([doc(5, "cover_letter"), doc(9, "cv")])
        XCTAssertEqual(sorted.map(\.kind), ["cv", "cover_letter"])
    }
}
