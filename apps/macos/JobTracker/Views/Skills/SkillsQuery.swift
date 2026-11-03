import Foundation

/// `SkillLevel` values (types::domain) with the labels the old Skills page used.
enum SkillLevelOption {
    static let all = ["unknown", "learning", "known"]

    static func label(_ level: String) -> String {
        switch level {
        case "unknown": "Don't know"
        case "learning": "Learning"
        case "known": "Know"
        default: StatusStyle.humanize(level)
        }
    }

    static func tone(_ level: String) -> StatusTone {
        switch level {
        case "known": .positive
        case "learning": .attention
        default: .muted
        }
    }
}

/// Filters and order of the Skills table. The default answers "what should I learn next": unknown skills only,
/// the most requested first.
struct SkillsQuery: Equatable {
    var search = ""
    /// A skill category, or nil for all.
    var category: String?
    var unknownOnly = true

    /// Skills passing the filters. Search matches the name and the aliases.
    func filter(_ skills: [SkillRow]) -> [SkillRow] {
        let q = search.trimmingCharacters(in: .whitespacesAndNewlines)
        return skills.filter { s in
            (!unknownOnly || s.level == "unknown")
                && (category == nil || s.category == category)
                && (q.isEmpty || ([s.name] + s.aliases).contains { $0.localizedCaseInsensitiveContains(q) })
        }
    }

    /// Filter, then sort with the table's comparators; ties fall back to positions (desc), then name.
    func apply(_ skills: [SkillRow], sortOrder: [KeyPathComparator<SkillRow>] = SkillsQuery.defaultSort)
        -> [SkillRow] {
        filter(skills).sorted { a, b in
            for comparator in sortOrder {
                switch comparator.compare(a, b) {
                case .orderedAscending: return true
                case .orderedDescending: return false
                case .orderedSame: continue
                }
            }
            if a.positions != b.positions { return a.positions > b.positions }
            return a.name.localizedCaseInsensitiveCompare(b.name) == .orderedAscending
        }
    }

    static let defaultSort = [KeyPathComparator(\SkillRow.positions, order: .reverse)]

    /// Distinct non-empty categories, alphabetical.
    static func categories(_ skills: [SkillRow]) -> [String] {
        Array(Set(skills.map(\.category).filter { !$0.isEmpty })).sorted()
    }

    /// The most requested skill the user does not know yet.
    static func biggestGap(_ skills: [SkillRow]) -> SkillRow? {
        skills.filter { $0.level == "unknown" }.max { a, b in
            a.positions != b.positions ? a.positions < b.positions
                : a.name.localizedCaseInsensitiveCompare(b.name) == .orderedDescending
        }
    }
}

extension SkillRow {
    /// "ai_ml" -> "ai/ml", as the old page showed categories.
    var categoryDisplay: String { category.replacingOccurrences(of: "_", with: "/") }
}
