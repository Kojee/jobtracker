import Foundation

/// Dates as the core sends them, and how the app shows them.
///
/// The core uses two string formats (CONTRACTS.md, rule 7):
/// - timestamps: RFC 3339 in UTC, usually with microseconds and a literal `Z` (`2025-10-01T12:34:56.920667Z`);
/// - calendar days (`applied_at`, `interviewed_at`, `rejected_at`): `YYYY-MM-DD`, no time zone.
///
/// Days are parsed as midnight in the given time zone (default: the user's), so displaying them in the same zone
/// never shifts the day.
enum DateFormatting {
    // MARK: parsing

    /// Parse an RFC 3339 timestamp with any number of fractional digits (or none), `Z` or a numeric offset.
    static func parseTimestamp(_ string: String) -> Date? {
        let s = string.trimmingCharacters(in: .whitespaces)
        // Split off the fractional seconds, which ISO8601DateFormatter handles only up to milliseconds.
        guard let tIndex = s.firstIndex(where: { $0 == "T" || $0 == "t" || $0 == " " }) else { return nil }
        var base = s
        var fraction = 0.0
        if let dot = s[tIndex...].firstIndex(of: ".") {
            let digitsEnd = s[s.index(after: dot)...].firstIndex(where: { !$0.isNumber }) ?? s.endIndex
            let digits = s[s.index(after: dot)..<digitsEnd]
            guard !digits.isEmpty, let value = Double("0." + digits) else { return nil }
            fraction = value
            base = String(s[..<dot]) + String(s[digitsEnd...])
        }
        base = base.replacingOccurrences(of: " ", with: "T")
        guard let date = timestampParser.date(from: base) else { return nil }
        return date.addingTimeInterval(fraction)
    }

    /// Parse a `YYYY-MM-DD` calendar day as midnight in `timeZone`.
    static func parseDay(_ string: String, timeZone: TimeZone = .current) -> Date? {
        let parts = string.trimmingCharacters(in: .whitespaces).split(separator: "-", omittingEmptySubsequences: false)
        guard parts.count == 3, parts[0].count == 4, parts[1].count == 2, parts[2].count == 2,
              let y = Int(parts[0]), let m = Int(parts[1]), let d = Int(parts[2]) else { return nil }
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = timeZone
        let components = DateComponents(year: y, month: m, day: d)
        guard components.isValidDate(in: calendar) else { return nil }
        return calendar.date(from: components)
    }

    /// Either format: a timestamp, else a day. Nil for nil, empty or unparsable input.
    static func parse(_ string: String?, timeZone: TimeZone = .current) -> Date? {
        guard let string, !string.isEmpty else { return nil }
        return parseTimestamp(string) ?? parseDay(string, timeZone: timeZone)
    }

    // MARK: formatting for the core

    /// `YYYY-MM-DD` of `date` in `timeZone`, the format `PositionPatch.appliedAt` expects.
    static func dayString(_ date: Date, timeZone: TimeZone = .current) -> String {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = timeZone
        let c = calendar.dateComponents([.year, .month, .day], from: date)
        return String(format: "%04d-%02d-%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0)
    }

    // MARK: display

    /// "3 Nov 2026" (locale-aware order). For days and timestamps alike.
    static func short(_ date: Date, locale: Locale = .current, timeZone: TimeZone = .current) -> String {
        date.formatted(Date.FormatStyle(date: .abbreviated, time: .omitted, locale: locale, timeZone: timeZone))
    }

    /// "3 Nov 2026 at 09:15".
    static func shortDateTime(_ date: Date, locale: Locale = .current, timeZone: TimeZone = .current) -> String {
        date.formatted(Date.FormatStyle(date: .abbreviated, time: .shortened, locale: locale, timeZone: timeZone))
    }

    /// "2 days ago", "in 3 hours".
    static func relative(_ date: Date, to now: Date = .now, locale: Locale = .current) -> String {
        let formatter = RelativeDateTimeFormatter()
        formatter.locale = locale
        formatter.unitsStyle = .full
        return formatter.localizedString(for: date, relativeTo: now)
    }

    /// Display a core date string (either format) as a short date; `placeholder` when missing or unparsable.
    static func short(_ string: String?, placeholder: String = "—") -> String {
        parse(string).map { short($0) } ?? placeholder
    }

    /// Display a core timestamp as date and time; `placeholder` when missing or unparsable.
    static func shortDateTime(_ string: String?, placeholder: String = "—") -> String {
        parse(string).map { shortDateTime($0) } ?? placeholder
    }

    /// Whole days from `date` to `now` (age of a posting), never negative.
    static func daysSince(_ date: Date, now: Date = .now, timeZone: TimeZone = .current) -> Int {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = timeZone
        let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: date),
                                           to: calendar.startOfDay(for: now)).day ?? 0
        return max(0, days)
    }

    private static let timestampParser: ISO8601DateFormatter = {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime]
        return f
    }()
}
