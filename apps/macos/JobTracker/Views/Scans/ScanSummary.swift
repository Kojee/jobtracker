import Foundation

/// `ScanRunRow.summaryJson` decoded: `{"companies", "auto", "needs_review", "errors", "new_positions_auto"}`.
/// Like the core (model::scans::count), a missing, null, negative or non-numeric counter reads as 0, and a run that has
/// not finished yet carries `{}`.
struct ScanSummary: Equatable, Decodable {
    var companies = 0
    var auto = 0
    var needsReview = 0
    var errors = 0
    var newPositionsAuto = 0

    init(companies: Int = 0, auto: Int = 0, needsReview: Int = 0, errors: Int = 0, newPositionsAuto: Int = 0) {
        self.companies = companies
        self.auto = auto
        self.needsReview = needsReview
        self.errors = errors
        self.newPositionsAuto = newPositionsAuto
    }

    private enum CodingKeys: String, CodingKey {
        case companies, auto, errors
        case needsReview = "needs_review"
        case newPositionsAuto = "new_positions_auto"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        func count(_ key: CodingKeys) -> Int {
            guard let value = try? c.decodeIfPresent(Int.self, forKey: key) else { return 0 }
            return max(0, value)
        }
        companies = count(.companies)
        auto = count(.auto)
        needsReview = count(.needsReview)
        errors = count(.errors)
        newPositionsAuto = count(.newPositionsAuto)
    }

    /// Decode a summary string; empty or malformed JSON gives an all-zero summary.
    static func decode(_ json: String) -> ScanSummary {
        guard let data = json.data(using: .utf8),
              let summary = try? JSONDecoder().decode(ScanSummary.self, from: data) else { return ScanSummary() }
        return summary
    }
}

extension ScanRunRow {
    var summary: ScanSummary { ScanSummary.decode(summaryJson) }

    /// Wall-clock length of the run ("4m 31s"), nil while it is running or when a date does not parse.
    var durationText: String? {
        guard let start = DateFormatting.parse(startedAt), let end = DateFormatting.parse(finishedAt),
              end >= start else { return nil }
        let formatter = DateComponentsFormatter()
        formatter.allowedUnits = end.timeIntervalSince(start) >= 3600 ? [.hour, .minute] : [.minute, .second]
        formatter.unitsStyle = .abbreviated
        return formatter.string(from: start, to: end)
    }
}

/// `SnapshotStatus` values (types::domain) and how the Scans page shows them.
enum SnapshotStatusStyle {
    static let all = ["needs_review", "auto", "legible", "illegible", "error", "superseded"]

    static func style(_ status: String) -> StatusStyle {
        switch status {
        case "auto": StatusStyle(label: "Auto", tone: .positive)
        case "legible": StatusStyle(label: "Read by agent", tone: .positive)
        case "needs_review": StatusStyle(label: "Needs review", tone: .attention)
        case "illegible": StatusStyle(label: "Illegible", tone: .negative)
        case "error": StatusStyle(label: "Error", tone: .negative)
        case "superseded": StatusStyle(label: "Superseded", tone: .muted)
        default: StatusStyle(label: StatusStyle.humanize(status), tone: .muted)
        }
    }

    static func label(_ status: String) -> String { style(status).label }
}

/// How the Scans page shows a background run (`RunRow`) and a scan's status (`ScanRunRow.status`).
enum RunDisplay {
    /// "Scanning careers pages: 31 of 84" / "Fetching descriptions: 10 of 50", with "stopping" once Stop was asked.
    static func title(_ run: RunRow) -> String {
        let what = run.kind == "details" ? "Fetching descriptions" : "Scanning careers pages"
        let count = run.total > 0 ? ": \(String(run.done)) of \(String(run.total))" : ""
        return run.cancelRequested ? "\(what)\(count) · stopping" : "\(what)\(count)"
    }

    /// 0...1, nil when there is nothing to count (the bar then spins).
    static func fraction(_ run: RunRow) -> Double? {
        guard run.total > 0 else { return nil }
        return min(1, Double(run.done) / Double(run.total))
    }

    /// "1 failed" and similar, or "" when nothing failed.
    static func detail(_ run: RunRow) -> String {
        guard run.failed > 0 else { return "" }
        let noun = run.kind == "details" ? "download" : "page"
        return run.failed == 1 ? "1 \(noun) failed" : "\(String(run.failed)) \(noun)s failed"
    }

    /// Badge of a scan in the runs list; nil for a plain finished run.
    static func badge(_ status: String) -> StatusStyle? {
        switch status {
        case "running": StatusStyle(label: "Running", tone: .progress)
        case "cancelled": StatusStyle(label: "Stopped", tone: .muted)
        case "failed": StatusStyle(label: "Failed", tone: .negative)
        case "interrupted": StatusStyle(label: "Interrupted", tone: .muted)
        default: nil
        }
    }

    static func badgeHelp(_ status: String) -> String {
        switch status {
        case "running": "Still fetching pages"
        case "cancelled": "Stopped before every company was fetched; what was fetched is saved"
        case "failed": "Stopped by an error"
        case "interrupted": "The app quit while this scan ran; what was fetched is saved"
        default: ""
        }
    }
}
