import XCTest
@testable import JobTracker

final class StatusStyleTests: XCTestCase {
    func testEveryPositionStatusHasItsOwnLabelAndTone() {
        let expected: [String: (String, StatusTone)] = [
            "new": ("New", .info),
            "looking": ("Looking", .progress),
            "applied": ("Applied", .positive),
            "interviewed": ("Interviewed", .attention),
            "offer": ("Offer", .highlight),
            "rejected": ("Rejected", .negative),
            "not_interested": ("Not interested", .muted),
        ]
        XCTAssertEqual(Set(StatusStyle.positionStatuses), Set(expected.keys))
        for status in StatusStyle.positionStatuses {
            let style = StatusStyle.position(status)
            XCTAssertEqual(style.label, expected[status]?.0, status)
            XCTAssertEqual(style.tone, expected[status]?.1, status)
        }
        // Statuses a user acts on are distinguishable from each other.
        let tones = ["new", "looking", "applied", "interviewed", "offer", "rejected"].map { StatusStyle.position($0).tone }
        XCTAssertEqual(Set(tones).count, tones.count)
    }

    func testUnknownStatusFallsBackToMutedHumanizedLabel() {
        let style = StatusStyle.position("on_hold")
        XCTAssertEqual(style.label, "On hold")
        XCTAssertEqual(style.tone, .muted)
        XCTAssertEqual(StatusStyle.position("").label, "Unknown")
    }

    func testScrapeStatuses() {
        XCTAssertEqual(StatusStyle.scrape("ok").tone, .positive)
        XCTAssertEqual(StatusStyle.scrape("unscrapable").tone, .negative)
        XCTAssertEqual(StatusStyle.scrape("untested").tone, .info)
    }

    func testBadgeColoursComeFromTheTone() {
        let style = StatusStyle.position("applied")
        XCTAssertEqual(style.foreground, StatusTone.positive.foreground)
        XCTAssertEqual(style.background, StatusTone.positive.background)
    }
}
