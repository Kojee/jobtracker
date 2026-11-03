import Foundation

/// One entry of `DocumentRow.errorsJson`: `[{"line": 12, "message": "Undefined control sequence."}]` (`line` may be
/// null when Tectonic did not name one).
struct CompileError: Codable, Hashable, Sendable {
    let line: Int?
    let message: String

    /// Lenient decode: an empty or malformed string gives no errors rather than failing the editor.
    static func decodeList(_ json: String) -> [CompileError] {
        let trimmed = json.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, let data = trimmed.data(using: .utf8) else { return [] }
        return (try? JSONDecoder().decode([CompileError].self, from: data)) ?? []
    }

    var label: String { line.map { "line \($0)" } ?? "error" }
}

/// `DocumentRow.kind` and `DocumentRow.status` strings (types::domain `DocumentKind`, `DocumentStatus`).
enum DocumentKindName {
    static let cv = "cv"
    static let coverLetter = "cover_letter"
}

extension DocumentRow {
    var isCv: Bool { kind == DocumentKindName.cv }
    var errors: [CompileError] { CompileError.decodeList(errorsJson) }
    var pdfURL: URL? { pdfPath.map { URL(fileURLWithPath: $0) } }
}

extension StatusStyle {
    /// `DocumentStatus` strings: never, ok, error.
    static func document(_ status: String, compiling: Bool = false) -> StatusStyle {
        if compiling { return StatusStyle(label: "Compiling…", tone: .progress) }
        switch status {
        case "ok": return StatusStyle(label: "Compiled", tone: .positive)
        case "error": return StatusStyle(label: "Compile error", tone: .negative)
        default: return StatusStyle(label: "Not compiled", tone: .muted)
        }
    }
}
