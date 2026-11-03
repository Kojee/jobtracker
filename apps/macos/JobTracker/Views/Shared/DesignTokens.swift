import AppKit
import SwiftUI

/// Spacing scale (points). Use these instead of literals so screens line up.
enum Spacing {
    static let xxs: CGFloat = 2
    static let xs: CGFloat = 4
    static let s: CGFloat = 8
    static let m: CGFloat = 12
    static let l: CGFloat = 16
    static let xl: CGFloat = 24
    static let xxl: CGFloat = 32
    /// Padding around a page's content in the detail column.
    static let page: CGFloat = 20
}

enum Radius {
    static let badge: CGFloat = 4
    static let card: CGFloat = 8
    static let panel: CGFloat = 12
}

/// Type scale built on the system text styles, so Dynamic Type and the system font apply.
enum TypeScale {
    /// Page title in the detail column ("Positions").
    static let pageTitle = Font.title2.weight(.semibold)
    /// Section heading inside a page.
    static let section = Font.headline
    static let body = Font.body
    /// Secondary line under a title (company, location).
    static let secondary = Font.callout
    static let caption = Font.caption
    static let badge = Font.caption.weight(.medium)
    /// Big number on a summary tile.
    static let metric = Font.system(size: 34, weight: .semibold, design: .rounded).monospacedDigit()
    /// Source code, tokens, URLs.
    static let mono = Font.system(.body, design: .monospaced)
    static let monoSmall = Font.system(.caption, design: .monospaced)
}

/// Semantic colours from system colours: they follow light/dark mode and the user's accent colour.
enum SemanticColor {
    static let textPrimary = Color(nsColor: .labelColor)
    static let textSecondary = Color(nsColor: .secondaryLabelColor)
    static let textTertiary = Color(nsColor: .tertiaryLabelColor)
    static let background = Color(nsColor: .windowBackgroundColor)
    static let surface = Color(nsColor: .controlBackgroundColor)
    static let separator = Color(nsColor: .separatorColor)
    static let accent = Color.accentColor
    static let positive = Color(nsColor: .systemGreen)
    static let warning = Color(nsColor: .systemOrange)
    static let negative = Color(nsColor: .systemRed)
    static let info = Color(nsColor: .systemBlue)
}

/// The colour family of a badge. Statuses map to a tone; the tone decides the colours.
enum StatusTone: String, CaseIterable, Sendable {
    case info, progress, positive, attention, highlight, negative, muted

    var foreground: Color {
        switch self {
        case .info: Color(nsColor: .systemBlue)
        case .progress: Color(nsColor: .systemTeal)
        case .positive: Color(nsColor: .systemGreen)
        case .attention: Color(nsColor: .systemOrange)
        case .highlight: Color(nsColor: .systemPurple)
        case .negative: Color(nsColor: .systemRed)
        case .muted: Color(nsColor: .secondaryLabelColor)
        }
    }

    var background: Color { foreground.opacity(0.15) }
}

/// Label and tone for a status string coming from the core.
struct StatusStyle: Equatable, Sendable {
    let label: String
    let tone: StatusTone

    var foreground: Color { tone.foreground }
    var background: Color { tone.background }

    /// `PositionStatus` strings (types::domain): new, looking, applied, interviewed, offer, rejected, not_interested.
    /// Colours follow the old web UI (new blue, applied green, interviewed amber, offer purple, rejected red).
    static func position(_ status: String) -> StatusStyle {
        switch status {
        case "new": StatusStyle(label: "New", tone: .info)
        case "looking": StatusStyle(label: "Looking", tone: .progress)
        case "applied": StatusStyle(label: "Applied", tone: .positive)
        case "interviewed": StatusStyle(label: "Interviewed", tone: .attention)
        case "offer": StatusStyle(label: "Offer", tone: .highlight)
        case "rejected": StatusStyle(label: "Rejected", tone: .negative)
        case "not_interested": StatusStyle(label: "Not interested", tone: .muted)
        default: StatusStyle(label: humanize(status), tone: .muted)
        }
    }

    /// `ScrapeStatus` strings of a company: untested, ok, unscrapable, ...
    static func scrape(_ status: String) -> StatusStyle {
        switch status {
        case "ok": StatusStyle(label: "OK", tone: .positive)
        case "untested": StatusStyle(label: "Untested", tone: .info)
        case "unscrapable": StatusStyle(label: "Unscrapable", tone: .negative)
        case "paused": StatusStyle(label: "Paused", tone: .attention)
        default: StatusStyle(label: humanize(status), tone: .muted)
        }
    }

    /// Every `PositionStatus` value in workflow order (for pickers and filters).
    static let positionStatuses = ["new", "looking", "applied", "interviewed", "offer", "rejected", "not_interested"]

    /// "needs_review" -> "Needs review".
    static func humanize(_ raw: String) -> String {
        let words = raw.replacingOccurrences(of: "_", with: " ")
        guard let first = words.first else { return "Unknown" }
        return first.uppercased() + words.dropFirst()
    }
}
