import Foundation

// The generated bindings declare nothing Sendable or Identifiable (spikes/REPORT.md). `Core` is a thread-safe Rust
// object (UniFFI requires Send + Sync); the records are plain value types made of Strings and integers.

extension Core: @unchecked Sendable {}

extension AnswerRow: @unchecked Sendable, Identifiable {}
extension ApplicationRow: @unchecked Sendable, Identifiable {}
extension CaptureRow: @unchecked Sendable, Identifiable {}
extension CommentRow: @unchecked Sendable, Identifiable {}
extension CompanyRow: @unchecked Sendable, Identifiable {}
extension DocumentRow: @unchecked Sendable, Identifiable {}
extension PositionRow: @unchecked Sendable, Identifiable {}
extension RevisionRow: @unchecked Sendable, Identifiable {}
extension ScanRunRow: @unchecked Sendable, Identifiable {}
extension SkillRow: @unchecked Sendable, Identifiable {}
extension SnapshotRow: @unchecked Sendable, Identifiable {}

extension PositionDetail: @unchecked Sendable, Identifiable {
    public var id: Int64 { row.id }
}

extension PositionSkillRow: @unchecked Sendable, Identifiable {
    public var id: Int64 { skillId }
}

extension PositionFilter: @unchecked Sendable {}
extension PositionPatch: @unchecked Sendable {}
extension ProfilePatch: @unchecked Sendable {}
extension ProfileRow: @unchecked Sendable {}
extension ServerStatus: @unchecked Sendable {}
extension SkillsSummary: @unchecked Sendable {}

extension ServerStatus {
    /// `http://127.0.0.1:<port>`, the base of the extension API and `/health`.
    var baseURL: String { "http://127.0.0.1:\(port)" }
}
