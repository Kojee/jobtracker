import XCTest
@testable import JobTracker

final class ApplicationsStatsTests: XCTestCase {
    private let utc = TimeZone(identifier: "UTC")!
    private let rome = TimeZone(identifier: "Europe/Rome")!

    private func row(_ id: Int64, _ status: String, applied: String? = nil, interviewed: String? = nil,
                     rejected: String? = nil, company: String = "Acme", title: String = "Engineer") -> ApplicationRow {
        ApplicationRow(id: id, title: title, companyName: company, status: status, appliedAt: applied,
                       interviewedAt: interviewed, rejectedAt: rejected)
    }

    private func day(_ s: String, _ tz: TimeZone) -> Date { DateFormatting.parseDay(s, timeZone: tz)! }

    // MARK: bucketing

    func testThirtyDayRangeIsZeroFilledAndEndsToday() {
        let today = day("2026-11-03", utc).addingTimeInterval(15 * 3600)
        let buckets = ApplicationsBucketing.buckets([], range: .days30, today: today, timeZone: utc)
        XCTAssertEqual(buckets.count, 30)
        XCTAssertEqual(buckets.first?.key, "2026-10-05")
        XCTAssertEqual(buckets.last?.key, "2026-11-03")
        XCTAssertTrue(buckets.allSatisfy { $0.total == 0 })
    }

    func testEventsCountOnTheirOwnDayPerSeries() {
        let rows = [
            row(1, "applied", applied: "2026-11-01"),
            row(2, "rejected", applied: "2026-11-01", rejected: "2026-11-03"),
            row(3, "interviewed", applied: "2026-10-20", interviewed: "2026-11-03"),
            row(4, "interviewed", interviewed: "2026-11-02"), // no applied date: still an interview event
        ]
        let today = day("2026-11-03", utc)
        let buckets = ApplicationsBucketing.buckets(rows, range: .days30, today: today, timeZone: utc)
        let byKey = Dictionary(uniqueKeysWithValues: buckets.map { ($0.key, $0) })
        XCTAssertEqual(byKey["2026-11-01"]?.count(.applied), 2)
        XCTAssertEqual(byKey["2026-11-02"]?.count(.interviewed), 1)
        XCTAssertEqual(byKey["2026-11-03"]?.count(.rejected), 1)
        XCTAssertEqual(byKey["2026-11-03"]?.count(.interviewed), 1)
        XCTAssertEqual(byKey["2026-11-03"]?.total, 2)
        XCTAssertEqual(byKey["2026-10-20"]?.count(.applied), 1)
        XCTAssertEqual(buckets.reduce(0) { $0 + $1.total }, 6) // 3 applied, 2 interviewed, 1 rejected
    }

    func testEventsOutsideTheRangeAreDroppedAndAllStartsAtTheFirstEvent() {
        let rows = [row(1, "applied", applied: "2026-06-30"), row(2, "applied", applied: "2026-11-02")]
        let today = day("2026-11-03", utc)
        let last30 = ApplicationsBucketing.buckets(rows, range: .days30, today: today, timeZone: utc)
        XCTAssertEqual(last30.reduce(0) { $0 + $1.count(.applied) }, 1)
        let all = ApplicationsBucketing.buckets(rows, range: .all, today: today, timeZone: utc)
        XCTAssertEqual(all.first?.key, "2026-06-30")
        XCTAssertEqual(all.last?.key, "2026-11-03")
        XCTAssertEqual(all.count, 127)
        XCTAssertEqual(all.reduce(0) { $0 + $1.count(.applied) }, 2)
    }

    func testAllWithoutEventsIsJustToday() {
        let buckets = ApplicationsBucketing.buckets([], range: .all, today: day("2026-11-03", utc), timeZone: utc)
        XCTAssertEqual(buckets.map(\.key), ["2026-11-03"])
    }

    func testDaysDoNotShiftAcrossTimeZonesOrDaylightSaving() {
        // Europe/Rome leaves summer time on 2026-10-25: that day is 25 hours long.
        let rows = [row(1, "applied", applied: "2026-10-25"), row(2, "applied", applied: "2026-10-26")]
        let today = day("2026-10-27", rome).addingTimeInterval(23 * 3600 + 59 * 60) // 23:59 local
        let buckets = ApplicationsBucketing.buckets(rows, range: .days30, today: today, timeZone: rome)
        XCTAssertEqual(buckets.count, 30)
        XCTAssertEqual(Set(buckets.map(\.key)).count, 30, "one bucket per calendar day")
        XCTAssertEqual(buckets.last?.key, "2026-10-27")
        let byKey = Dictionary(uniqueKeysWithValues: buckets.map { ($0.key, $0) })
        XCTAssertEqual(byKey["2026-10-25"]?.count(.applied), 1)
        XCTAssertEqual(byKey["2026-10-26"]?.count(.applied), 1)
    }

    func testUnparsableDaysAreIgnored() {
        let rows = [row(1, "applied", applied: "yesterday"), row(2, "applied", applied: "")]
        let buckets = ApplicationsBucketing.buckets(rows, range: .days30, today: day("2026-11-03", utc), timeZone: utc)
        XCTAssertEqual(buckets.reduce(0) { $0 + $1.total }, 0)
    }

    // MARK: stats

    func testStatsCountStatusesAndResponseRate() {
        let rows = [
            row(1, "applied", applied: "2026-11-03"),
            row(2, "applied", applied: "2026-10-28"),
            row(3, "interviewed", applied: "2026-10-27", interviewed: "2026-11-01"),
            row(4, "offer", applied: "2026-10-01"),
            row(5, "rejected", applied: "2026-09-01", rejected: "2026-09-20"),
        ]
        let stats = ApplicationsStats(rows: rows, today: day("2026-11-03", utc), timeZone: utc)
        XCTAssertEqual(stats.applied, 5)
        XCTAssertEqual(stats.interviewed, 1)
        XCTAssertEqual(stats.offers, 1)
        XCTAssertEqual(stats.rejected, 1)
        // 2026-10-28 ... 2026-11-03 inclusive: ids 1 and 2; 10-27 is the 8th day back.
        XCTAssertEqual(stats.appliedLast7Days, 2)
        XCTAssertEqual(stats.responseRate ?? -1, 0.4, accuracy: 1e-9)
    }

    func testResponseRateIsNilWithoutApplications() {
        let stats = ApplicationsStats(rows: [], today: day("2026-11-03", utc), timeZone: utc)
        XCTAssertEqual(stats, ApplicationsStats(applied: 0, interviewed: 0, rejected: 0, offers: 0, appliedLast7Days: 0))
        XCTAssertNil(stats.responseRate)
    }

    // MARK: table

    func testSortedOldestApplicationFirstWithUndatedLast() {
        let rows = [
            row(5, "interviewed", interviewed: "2026-10-01"),
            row(3, "applied", applied: "2026-10-10"),
            row(1, "applied", applied: "2026-09-01"),
            row(2, "applied", applied: "2026-10-10"),
            row(4, "rejected", rejected: "2026-10-02"),
        ]
        XCTAssertEqual(ApplicationsBucketing.sortedOldestFirst(rows).map(\.id), [1, 2, 3, 4, 5])
    }

    func testSearchMatchesCompanyOrTitleIgnoringCaseAndAccents() {
        let rows = [
            row(1, "applied", company: "Société Générale", title: "Data Engineer"),
            row(2, "applied", company: "Stripe", title: "Backend Engineer"),
        ]
        XCTAssertEqual(ApplicationsBucketing.filter(rows, search: "societe").map(\.id), [1])
        XCTAssertEqual(ApplicationsBucketing.filter(rows, search: "BACKEND").map(\.id), [2])
        XCTAssertEqual(ApplicationsBucketing.filter(rows, search: "  ").map(\.id), [1, 2])
    }
}

final class ApplyQueueModelTests: XCTestCase {
    func testPrepAnswersDecodeLeniently() {
        let json = #"[{"question": "Why us?", "answer": "Because."}, {"question": "Notice"}, {}, {"answer": " x "}]"#
        XCTAssertEqual(ApplyPrepAnswer.decodeList(json), [
            ApplyPrepAnswer(question: "Why us?", answer: "Because."),
            ApplyPrepAnswer(question: "Notice", answer: ""),
            ApplyPrepAnswer(question: "", answer: "x"),
        ])
        XCTAssertEqual(ApplyPrepAnswer.decodeList("[]"), [])
        XCTAssertEqual(ApplyPrepAnswer.decodeList("null"), [])
        XCTAssertEqual(ApplyPrepAnswer.decodeList("not json"), [])
    }

    func testKeyboardSelectionClampsAndFollowsRemovals() {
        let ids: [Int64] = [10, 20, 30]
        XCTAssertEqual(ApplySelection.move(nil, by: 1, in: ids), 10)
        XCTAssertEqual(ApplySelection.move(10, by: 1, in: ids), 20)
        XCTAssertEqual(ApplySelection.move(30, by: 1, in: ids), 30)
        XCTAssertEqual(ApplySelection.move(10, by: -1, in: ids), 10)
        XCTAssertNil(ApplySelection.move(10, by: 1, in: []))
        XCTAssertEqual(ApplySelection.afterRemoving(20, from: ids), 30)
        XCTAssertEqual(ApplySelection.afterRemoving(30, from: ids), 20)
        XCTAssertNil(ApplySelection.afterRemoving(10, from: [10]))
    }
}
