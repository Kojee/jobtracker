import Foundation

/// The three events a position can carry, stacked bottom-up in this order in the chart (ApplicationsView.vue).
enum ApplicationEvent: String, CaseIterable, Identifiable, Sendable {
    case applied, interviewed, rejected

    var id: String { rawValue }

    var label: String {
        switch self {
        case .applied: "Applied"
        case .interviewed: "Interviewed"
        case .rejected: "Rejected"
        }
    }

    /// The day string of this event on a row (`YYYY-MM-DD`), if any.
    func day(of row: ApplicationRow) -> String? {
        let value: String? = switch self {
        case .applied: row.appliedAt
        case .interviewed: row.interviewedAt
        case .rejected: row.rejectedAt
        }
        guard let value, !value.isEmpty else { return nil }
        return value
    }
}

/// How far back the chart goes.
enum ApplicationsRange: Int, CaseIterable, Identifiable, Sendable {
    case days30 = 30
    case days90 = 90
    /// From the first event to today.
    case all = 0

    var id: Int { rawValue }

    var label: String {
        switch self {
        case .days30: "30 days"
        case .days90: "90 days"
        case .all: "All"
        }
    }
}

/// One day of the chart: counts per event.
struct DayBucket: Identifiable, Equatable, Sendable {
    /// Midnight of the day in the bucketing calendar's time zone.
    let day: Date
    /// `YYYY-MM-DD`, the identity.
    let key: String
    var counts: [ApplicationEvent: Int]

    var id: String { key }
    var total: Int { counts.values.reduce(0, +) }
    func count(_ event: ApplicationEvent) -> Int { counts[event] ?? 0 }
}

/// Counters for the tiles, from the rows' current statuses.
struct ApplicationsStats: Equatable, Sendable {
    /// Every row: a position the user applied to (or that got an interview/rejection date).
    var applied: Int
    var interviewed: Int
    var rejected: Int
    var offers: Int
    /// Applications in the last 7 days (today included), by `appliedAt`.
    var appliedLast7Days: Int

    /// (interviewed + offer) / applied, 0...1; nil with no applications.
    var responseRate: Double? {
        applied == 0 ? nil : Double(interviewed + offers) / Double(applied)
    }

    init(applied: Int, interviewed: Int, rejected: Int, offers: Int, appliedLast7Days: Int) {
        self.applied = applied
        self.interviewed = interviewed
        self.rejected = rejected
        self.offers = offers
        self.appliedLast7Days = appliedLast7Days
    }

    init(rows: [ApplicationRow], today: Date = .now, timeZone: TimeZone = .current) {
        let calendar = ApplicationsStats.calendar(timeZone)
        let start = calendar.date(byAdding: .day, value: -6, to: calendar.startOfDay(for: today)) ?? today
        let end = calendar.startOfDay(for: today)
        let recent = rows.filter { row in
            guard let day = ApplicationEvent.applied.day(of: row),
                  let date = DateFormatting.parseDay(day, timeZone: timeZone) else { return false }
            return date >= start && date <= end
        }
        self.init(applied: rows.count,
                  interviewed: rows.filter { $0.status == "interviewed" }.count,
                  rejected: rows.filter { $0.status == "rejected" }.count,
                  offers: rows.filter { $0.status == "offer" }.count,
                  appliedLast7Days: recent.count)
    }

    static func calendar(_ timeZone: TimeZone) -> Calendar {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = timeZone
        return calendar
    }
}

enum ApplicationsBucketing {
    /// One bucket per calendar day from the range start to `today` (both included), zero-filled. With `.all` the
    /// range starts at the earliest event (or today when there is none). Events outside the range are dropped;
    /// unparsable days are ignored.
    static func buckets(_ rows: [ApplicationRow], range: ApplicationsRange, today: Date = .now,
                        timeZone: TimeZone = .current) -> [DayBucket] {
        let calendar = ApplicationsStats.calendar(timeZone)
        let end = calendar.startOfDay(for: today)

        var countsByKey: [String: [ApplicationEvent: Int]] = [:]
        var earliest: Date?
        for row in rows {
            for event in ApplicationEvent.allCases {
                guard let day = event.day(of: row), let date = DateFormatting.parseDay(day, timeZone: timeZone)
                else { continue }
                let key = DateFormatting.dayString(date, timeZone: timeZone)
                countsByKey[key, default: [:]][event, default: 0] += 1
                earliest = min(earliest ?? date, date)
            }
        }

        let start: Date
        switch range {
        case .all: start = min(earliest ?? end, end)
        default: start = calendar.date(byAdding: .day, value: -(range.rawValue - 1), to: end) ?? end
        }

        var out: [DayBucket] = []
        var day = start
        while day <= end {
            let key = DateFormatting.dayString(day, timeZone: timeZone)
            out.append(DayBucket(day: day, key: key, counts: countsByKey[key] ?? [:]))
            guard let next = calendar.date(byAdding: .day, value: 1, to: day) else { break }
            day = next
        }
        return out
    }

    /// Rows sorted oldest application first; rows without an applied date last, then by id (the old view's order).
    static func sortedOldestFirst(_ rows: [ApplicationRow]) -> [ApplicationRow] {
        rows.sorted { a, b in
            switch (a.appliedAt, b.appliedAt) {
            case let (x?, y?) where x != y: x < y
            case (.some, nil): true
            case (nil, .some): false
            default: a.id < b.id
            }
        }
    }

    /// Case- and diacritic-insensitive match on company or title; empty query matches all.
    static func filter(_ rows: [ApplicationRow], search: String) -> [ApplicationRow] {
        let query = search.trimmingCharacters(in: .whitespaces)
        guard !query.isEmpty else { return rows }
        return rows.filter {
            $0.companyName.localizedStandardContains(query) || $0.title.localizedStandardContains(query)
        }
    }
}
