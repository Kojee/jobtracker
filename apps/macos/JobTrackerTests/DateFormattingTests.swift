import XCTest
@testable import JobTracker

final class DateFormattingTests: XCTestCase {
    private let utc = TimeZone(identifier: "UTC")!
    private let rome = TimeZone(identifier: "Europe/Rome")!

    private func utcDate(_ y: Int, _ mo: Int, _ d: Int, _ h: Int = 0, _ mi: Int = 0, _ s: Int = 0) -> Date {
        var c = Calendar(identifier: .gregorian)
        c.timeZone = utc
        return c.date(from: DateComponents(year: y, month: mo, day: d, hour: h, minute: mi, second: s))!
    }

    func testParsesCoreTimestampWithMicroseconds() throws {
        let date = try XCTUnwrap(DateFormatting.parseTimestamp("2025-10-01T12:34:56.920667Z"))
        XCTAssertEqual(date.timeIntervalSince1970, utcDate(2025, 10, 1, 12, 34, 56).timeIntervalSince1970 + 0.920667,
                       accuracy: 1e-5)
    }

    func testParsesTimestampWithoutFractionAndWithOffset() throws {
        XCTAssertEqual(DateFormatting.parseTimestamp("2025-10-01T12:34:56Z"), utcDate(2025, 10, 1, 12, 34, 56))
        XCTAssertEqual(DateFormatting.parseTimestamp("2025-10-01T14:34:56+02:00"), utcDate(2025, 10, 1, 12, 34, 56))
        let ms = try XCTUnwrap(DateFormatting.parseTimestamp("2025-10-01T14:34:56.5+02:00"))
        XCTAssertEqual(ms.timeIntervalSince1970, utcDate(2025, 10, 1, 12, 34, 56).timeIntervalSince1970 + 0.5,
                       accuracy: 1e-6)
    }

    func testRejectsGarbageTimestamps() {
        XCTAssertNil(DateFormatting.parseTimestamp(""))
        XCTAssertNil(DateFormatting.parseTimestamp("yesterday"))
        XCTAssertNil(DateFormatting.parseTimestamp("2025-10-01"))
        XCTAssertNil(DateFormatting.parseTimestamp("2025-10-01T12:34:56.Z"))
    }

    func testParsesDayAsLocalMidnight() throws {
        let day = try XCTUnwrap(DateFormatting.parseDay("2026-03-29", timeZone: rome))
        var c = Calendar(identifier: .gregorian)
        c.timeZone = rome
        let parts = c.dateComponents([.year, .month, .day, .hour, .minute], from: day)
        XCTAssertEqual([parts.year, parts.month, parts.day, parts.hour, parts.minute], [2026, 3, 29, 0, 0])
    }

    func testRejectsInvalidDays() {
        XCTAssertNil(DateFormatting.parseDay("2026-02-30"))
        XCTAssertNil(DateFormatting.parseDay("2026-2-3"))
        XCTAssertNil(DateFormatting.parseDay("03/11/2026"))
        XCTAssertNil(DateFormatting.parseDay("2026-13-01"))
    }

    func testDayRoundTripsInAnyTimeZone() throws {
        for tz in [utc, rome, TimeZone(identifier: "America/Los_Angeles")!, TimeZone(identifier: "Pacific/Auckland")!] {
            let day = try XCTUnwrap(DateFormatting.parseDay("2026-11-03", timeZone: tz))
            XCTAssertEqual(DateFormatting.dayString(day, timeZone: tz), "2026-11-03", "\(tz.identifier)")
        }
    }

    func testParseAcceptsEitherFormat() {
        XCTAssertNotNil(DateFormatting.parse("2026-11-03T09:15:00.000000Z"))
        XCTAssertNotNil(DateFormatting.parse("2026-11-03"))
        XCTAssertNil(DateFormatting.parse(nil))
        XCTAssertNil(DateFormatting.parse(""))
        XCTAssertNil(DateFormatting.parse("soon"))
    }

    func testShortDisplay() {
        let locale = Locale(identifier: "en_GB")
        let date = utcDate(2026, 11, 3, 9, 15)
        XCTAssertEqual(DateFormatting.short(date, locale: locale, timeZone: utc), "3 Nov 2026")
        XCTAssertTrue(DateFormatting.shortDateTime(date, locale: locale, timeZone: utc).contains("9:15"))
        XCTAssertEqual(DateFormatting.short(nil as String?), "—")
        XCTAssertEqual(DateFormatting.short("not a date", placeholder: "n/a"), "n/a")
    }

    func testDaysSince() {
        let now = utcDate(2026, 11, 3, 9)
        XCTAssertEqual(DateFormatting.daysSince(utcDate(2026, 10, 31, 23), now: now, timeZone: utc), 3)
        XCTAssertEqual(DateFormatting.daysSince(utcDate(2026, 11, 5), now: now, timeZone: utc), 0)
    }
}
