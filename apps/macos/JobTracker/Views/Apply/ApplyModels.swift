import Foundation

/// One drafted answer from `PositionDetail.prepAnswersJson` (`[{question, answer}]`, written by `/prep`).
struct ApplyPrepAnswer: Codable, Hashable, Sendable {
    var question: String
    var answer: String

    /// Lenient: invalid JSON, `null` or entries missing a field give fewer (or no) answers, never an error.
    static func decodeList(_ json: String) -> [ApplyPrepAnswer] {
        struct Loose: Decodable {
            var question: String?
            var answer: String?
        }
        guard let data = json.data(using: .utf8),
              let items = try? JSONDecoder().decode([Loose].self, from: data) else { return [] }
        return items.compactMap { item in
            let q = item.question?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            let a = item.answer?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            return q.isEmpty && a.isEmpty ? nil : ApplyPrepAnswer(question: q, answer: a)
        }
    }
}

/// Document kinds of a position, in display order.
enum ApplyDocumentKind: String, CaseIterable, Identifiable, Sendable {
    case cv
    case coverLetter = "cover_letter"

    var id: String { rawValue }

    var label: String {
        switch self {
        case .cv: "CV"
        case .coverLetter: "Cover letter"
        }
    }
}

enum ApplyDocumentStatus {
    /// Compile status of a document (`DocumentStatus`: never, ok, error).
    static func style(_ status: String) -> StatusStyle {
        switch status {
        case "ok": StatusStyle(label: "Compiled", tone: .positive)
        case "error": StatusStyle(label: "Error", tone: .negative)
        case "", "never": StatusStyle(label: "Not compiled", tone: .muted)
        default: StatusStyle(label: StatusStyle.humanize(status), tone: .muted)
        }
    }
}

/// Moving the keyboard selection through the queue.
enum ApplySelection {
    /// The id after (`delta` 1) or before (-1) `current`, clamped to the ends; the first id when nothing is selected.
    static func move(_ current: Int64?, by delta: Int, in ids: [Int64]) -> Int64? {
        guard !ids.isEmpty else { return nil }
        guard let current, let index = ids.firstIndex(of: current) else { return ids.first }
        return ids[min(max(index + delta, 0), ids.count - 1)]
    }

    /// What to select once `removed` left the queue: the next one, else the previous one, else nothing.
    static func afterRemoving(_ removed: Int64, from ids: [Int64]) -> Int64? {
        guard let index = ids.firstIndex(of: removed) else { return ids.first }
        let rest = ids.filter { $0 != removed }
        guard !rest.isEmpty else { return nil }
        return rest[min(index, rest.count - 1)]
    }
}
