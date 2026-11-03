import Foundation

/// Any JSON value, decoded from the profile's `*_json` strings (structured profile, application fields).
enum ProfileJSON: Equatable, Codable, Sendable {
    case string(String)
    case int(Int64)
    case double(Double)
    case bool(Bool)
    case null
    case array([ProfileJSON])
    case object([String: ProfileJSON])

    init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        if c.decodeNil() {
            self = .null
        } else if let v = try? c.decode(Bool.self) {
            self = .bool(v)
        } else if let v = try? c.decode(Int64.self) {
            self = .int(v)
        } else if let v = try? c.decode(Double.self) {
            self = .double(v)
        } else if let v = try? c.decode(String.self) {
            self = .string(v)
        } else if let v = try? c.decode([ProfileJSON].self) {
            self = .array(v)
        } else {
            self = .object(try c.decode([String: ProfileJSON].self))
        }
    }

    func encode(to encoder: Encoder) throws {
        var c = encoder.singleValueContainer()
        switch self {
        case let .string(v): try c.encode(v)
        case let .int(v): try c.encode(v)
        case let .double(v): try c.encode(v)
        case let .bool(v): try c.encode(v)
        case .null: try c.encodeNil()
        case let .array(v): try c.encode(v)
        case let .object(v): try c.encode(v)
        }
    }

    /// Parse a JSON document; nil for empty or malformed input.
    static func parse(_ json: String) -> ProfileJSON? {
        let trimmed = json.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        return try? JSONDecoder().decode(ProfileJSON.self, from: Data(trimmed.utf8))
    }

    var isScalar: Bool {
        switch self {
        case .array, .object: false
        default: true
        }
    }

    /// True for null, "", [] and {}.
    var isEmpty: Bool {
        switch self {
        case .null: true
        case let .string(s): s.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        case let .array(a): a.isEmpty
        case let .object(o): o.isEmpty
        default: false
        }
    }

    /// Plain text for a scalar. Numbers are never locale-grouped ("12000", not "12,000").
    var displayText: String {
        switch self {
        case let .string(s): s
        case let .int(i): String(i)
        case let .double(d): d.rounded() == d && abs(d) < 1e15 ? String(Int64(d)) : String(d)
        case let .bool(b): b ? "yes" : "no"
        case .null: "—"
        case let .array(a): a.map(\.displayText).joined(separator: ", ")
        case .object: "{…}"
        }
    }
}

/// Order of the structured profile's keys as `/profile` writes them; unknown keys follow alphabetically.
enum StructuredProfileOrder {
    static let preferred = [
        "name", "headline", "location", "work_authorization", "years_experience", "seniority", "roles_held",
        "languages_programming", "frameworks_tools", "domains", "strengths", "experience", "projects", "education",
        "spoken_languages", "ideal_roles", "gaps_or_risks",
    ]
    /// Fields shown first inside one entry of a list (an experience item, a degree).
    static let entryPreferred = [
        "title", "role", "company", "employer", "degree", "institution", "school", "name", "location", "start", "end",
        "dates", "period", "years",
    ]

    static func sorted(_ object: [String: ProfileJSON], preferred: [String] = preferred) -> [(key: String, value: ProfileJSON)] {
        object.sorted { a, b in
            let ia = preferred.firstIndex(of: a.key) ?? Int.max
            let ib = preferred.firstIndex(of: b.key) ?? Int.max
            return ia != ib ? ia < ib : a.key < b.key
        }.map { (key: $0.key, value: $0.value) }
    }
}
