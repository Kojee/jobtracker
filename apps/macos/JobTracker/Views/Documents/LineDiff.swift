import Foundation

/// A line-based diff (longest common subsequence after trimming the common head and tail), shown in the revisions
/// panel as "what changed from that revision to the current text".
enum LineDiff {
    enum Kind: Equatable, Sendable {
        case same, added, removed
    }

    struct Line: Equatable, Sendable {
        let kind: Kind
        let text: String
    }

    /// What the panel renders: lines, and gaps standing for runs of unchanged lines.
    enum Row: Equatable, Sendable {
        case line(Line)
        case gap(Int)
    }

    struct Stats: Equatable, Sendable {
        var added = 0
        var removed = 0
    }

    static func lines(of text: String) -> [String] {
        var parts = text.components(separatedBy: "\n")
        if parts.last == "" { parts.removeLast() }
        return parts
    }

    /// Diff of `old` to `new`, line by line. Removed lines come before the added lines that replace them.
    static func diff(old: String, new: String) -> [Line] {
        diff(old: lines(of: old), new: lines(of: new))
    }

    static func diff(old a: [String], new b: [String]) -> [Line] {
        var head = 0
        while head < a.count, head < b.count, a[head] == b[head] { head += 1 }
        var tail = 0
        while tail < a.count - head, tail < b.count - head, a[a.count - 1 - tail] == b[b.count - 1 - tail] { tail += 1 }

        let midA = Array(a[head..<(a.count - tail)])
        let midB = Array(b[head..<(b.count - tail)])
        var out = a[..<head].map { Line(kind: .same, text: $0) }
        out += lcsDiff(midA, midB)
        out += a[(a.count - tail)...].map { Line(kind: .same, text: $0) }
        return out
    }

    /// Classic O(n·m) LCS table on the changed middle; CVs are a few hundred lines, so this stays small.
    private static func lcsDiff(_ a: [String], _ b: [String]) -> [Line] {
        if a.isEmpty { return b.map { Line(kind: .added, text: $0) } }
        if b.isEmpty { return a.map { Line(kind: .removed, text: $0) } }
        let n = a.count, m = b.count
        // table[i][j] = LCS length of a[i...] and b[j...]
        var table = [[Int32]](repeating: [Int32](repeating: 0, count: m + 1), count: n + 1)
        for i in stride(from: n - 1, through: 0, by: -1) {
            for j in stride(from: m - 1, through: 0, by: -1) {
                table[i][j] = a[i] == b[j] ? table[i + 1][j + 1] + 1 : max(table[i + 1][j], table[i][j + 1])
            }
        }
        var out: [Line] = []
        var i = 0, j = 0
        while i < n, j < m {
            if a[i] == b[j] {
                out.append(Line(kind: .same, text: a[i])); i += 1; j += 1
            } else if table[i + 1][j] >= table[i][j + 1] {
                out.append(Line(kind: .removed, text: a[i])); i += 1
            } else {
                out.append(Line(kind: .added, text: b[j])); j += 1
            }
        }
        while i < n { out.append(Line(kind: .removed, text: a[i])); i += 1 }
        while j < m { out.append(Line(kind: .added, text: b[j])); j += 1 }
        return out
    }

    static func stats(_ lines: [Line]) -> Stats {
        lines.reduce(into: Stats()) { s, l in
            if l.kind == .added { s.added += 1 } else if l.kind == .removed { s.removed += 1 }
        }
    }

    /// Collapse unchanged stretches, keeping `context` lines around each change. A gap shorter than three lines is
    /// not worth collapsing and is shown in full.
    static func collapse(_ lines: [Line], context: Int = 3) -> [Row] {
        var rows: [Row] = []
        var index = 0
        while index < lines.count {
            guard lines[index].kind == .same else {
                rows.append(.line(lines[index])); index += 1; continue
            }
            var end = index
            while end < lines.count, lines[end].kind == .same { end += 1 }
            let run = Array(lines[index..<end])
            let keepHead = index > 0 ? context : 0
            let keepTail = end < lines.count ? context : 0
            if run.count <= keepHead + keepTail + 2 {
                rows += run.map(Row.line)
            } else {
                rows += run.prefix(keepHead).map(Row.line)
                rows.append(.gap(run.count - keepHead - keepTail))
                rows += run.suffix(keepTail).map(Row.line)
            }
            index = end
        }
        return rows
    }
}
