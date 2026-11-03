import Foundation

/// Every `ScrapeStatus` value of a company (types::domain), in the order the filter and the edit sheet show them.
enum CompanyScrapeStatus {
    static let all = ["untested", "ok", "unscrapable", "paused"]
}

/// What the Companies table shows: search over name, URLs, adapter and notes, plus a scrape status.
struct CompanyFilter: Equatable {
    var search = ""
    /// A `ScrapeStatus` value, or nil for every company.
    var status: String?

    func apply(_ companies: [CompanyRow]) -> [CompanyRow] {
        let query = search.trimmingCharacters(in: .whitespacesAndNewlines)
        return companies.filter { c in
            (status == nil || c.scrapeStatus == status)
                && (query.isEmpty || [c.name, c.careersUrl, c.website, c.adapter, c.scrapeNote, c.notes]
                    .contains { $0.localizedCaseInsensitiveContains(query) })
        }
    }

    /// The companies a person has to look at by hand: unscrapable ones, by name.
    static func manualCheck(_ companies: [CompanyRow]) -> [CompanyRow] {
        companies.filter { $0.scrapeStatus == "unscrapable" }
            .sorted { $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedAscending }
    }
}

extension CompanyRow {
    /// Careers URL without the scheme, for display.
    var careersUrlDisplay: String {
        careersUrl.replacingOccurrences(of: #"^https?://"#, with: "", options: .regularExpression)
    }

    /// Sort key for the "Last scanned" column (RFC 3339 strings sort chronologically; never scanned sorts first).
    var lastScannedSortKey: String { lastScannedAt ?? "" }

    /// Sort key for the status column.
    var scrapeStatusSortKey: String { scrapeStatus }

    /// Careers page, else website, as a URL to open.
    var openableURL: URL? {
        [careersUrl, website].lazy.filter { !$0.isEmpty }.compactMap(URL.init(string:)).first
    }
}
