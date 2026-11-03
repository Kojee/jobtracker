import Foundation
import SwiftUI

// Pure helpers for the positions list and drawer (unit-tested in PositionsTests.swift).

/// Match score bands, as in the old web UI: 70+ strong, 45+ worth a look, below that weak.
enum ScoreBand: String, Equatable, Sendable {
    case none, low, worthALook, strong

    init(score: Int32?) {
        guard let score else { self = .none; return }
        switch score {
        case 70...: self = .strong
        case 45...: self = .worthALook
        default: self = .low
        }
    }

    var label: String {
        switch self {
        case .none: "Not scored"
        case .low: "Weak fit"
        case .worthALook: "Worth a look"
        case .strong: "Strong fit"
        }
    }

    var tone: StatusTone {
        switch self {
        case .none: .muted
        case .low: .negative
        case .worthALook: .attention
        case .strong: .positive
        }
    }
}

/// Sort orders `PositionFilter.sort` accepts.
enum PositionSort: String, CaseIterable, Identifiable, Sendable {
    case priority, score, firstSeen = "first_seen", company, title

    var id: String { rawValue }

    var label: String {
        switch self {
        case .priority: "Priority"
        case .score: "Match score"
        case .firstSeen: "First seen"
        case .company: "Company"
        case .title: "Title"
        }
    }
}

/// Everything the toolbar controls. `filter` is what the core is asked for; `hideApplied` / `hideNotInterested`
/// are applied on the client (`PositionFilter` does not expose the model's `hide_applied` / `hide_not_interested`).
struct PositionListOptions: Equatable, Sendable {
    /// Nil: all statuses.
    var status: String?
    var openOnly = true
    var hideApplied = true
    var hideNotInterested = true
    var search = ""
    var sort: PositionSort = .priority

    static let appliedStatuses: Set<String> = ["applied", "interviewed", "offer", "rejected"]

    /// The core query. Search is trimmed and dropped when empty; the default sort is sent as nil.
    var filter: PositionFilter {
        let query = search.trimmingCharacters(in: .whitespacesAndNewlines)
        return PositionFilter(status: status, companyId: nil, openOnly: openOnly, preparedOnly: false,
                              search: query.isEmpty ? nil : query,
                              sort: sort == .priority ? nil : sort.rawValue, limit: nil, offset: nil)
    }

    /// Client-side part of the filter, mirroring the model: ignored when a status is picked; "hide applied" also
    /// hides anything carrying an application date.
    func includes(_ row: PositionRow) -> Bool {
        guard status == nil else { return true }
        if hideApplied && (Self.appliedStatuses.contains(row.status) || row.appliedAt != nil) { return false }
        if hideNotInterested && row.status == "not_interested" { return false }
        return true
    }

    /// True when the hide toggles have any effect (they are disabled in the toolbar otherwise).
    var hideTogglesApply: Bool { status == nil }
}

/// One drafted answer from `/prep` (`PositionDetail.prepAnswersJson`).
struct PrepAnswer: Codable, Equatable, Hashable, Sendable {
    var question: String
    var answer: String

    /// Lenient decoding: missing or malformed JSON gives an empty list; entries without a question are dropped.
    static func decode(_ json: String) -> [PrepAnswer] {
        guard let data = json.data(using: .utf8),
              let items = try? JSONDecoder().decode([Lenient].self, from: data) else { return [] }
        return items.compactMap { item in
            let q = (item.question ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            guard !q.isEmpty else { return nil }
            return PrepAnswer(question: q, answer: item.answer ?? "")
        }
    }

    private struct Lenient: Decodable {
        var question: String?
        var answer: String?
    }
}

enum PositionFormatting {
    /// "Posted 3 days ago" from `postedAt`, else "first seen" from `firstSeenAt`.
    static func freshness(_ row: PositionRow, now: Date = .now) -> (date: Date?, isPosted: Bool) {
        if let posted = DateFormatting.parse(row.postedAt) { return (posted, true) }
        return (DateFormatting.parse(row.firstSeenAt), false)
    }

    /// Fresh postings (up to 3 days old) are highlighted, like the old "new" tag.
    static func isFresh(_ row: PositionRow, now: Date = .now) -> Bool {
        guard let date = freshness(row, now: now).date else { return false }
        return DateFormatting.daysSince(date, now: now) <= 3
    }

    /// Document kinds the core knows.
    static func documentLabel(_ kind: String) -> String {
        switch kind {
        case "cv": "Tailored CV"
        case "cover_letter": "Cover letter"
        default: StatusStyle.humanize(kind)
        }
    }

    /// CV first, then the cover letter, then anything else.
    static func sortedDocuments(_ docs: [DocumentRow]) -> [DocumentRow] {
        func rank(_ kind: String) -> Int { kind == "cv" ? 0 : kind == "cover_letter" ? 1 : 2 }
        return docs.sorted { (rank($0.kind), $0.id) < (rank($1.kind), $1.id) }
    }

    /// `SkillLevel` strings: unknown, learning, known.
    static func skillLevelTone(_ level: String) -> StatusTone {
        switch level {
        case "known": .positive
        case "learning": .attention
        default: .muted
        }
    }
}
