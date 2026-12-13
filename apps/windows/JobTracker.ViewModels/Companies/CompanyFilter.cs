using System.Text.RegularExpressions;
using JobTrackerCore;

namespace JobTracker.ViewModels.Companies;

/// <summary>Every <c>ScrapeStatus</c> value of a company (types::domain), in the order filters and the form show them.</summary>
public static class CompanyScrapeStatus
{
    public static readonly IReadOnlyList<string> All = ["untested", "ok", "unscrapable", "paused"];
}

/// <summary>Columns of the Companies list that can be sorted.</summary>
public enum CompanySortColumn
{
    Name,
    Adapter,
    Status,
    LastScanned,
    Open,
}

/// <summary>What the Companies list shows: search over name, URLs, adapter and notes, plus a scrape status.</summary>
public static partial class CompanyFilter
{
    public static List<CompanyRow> Apply(IEnumerable<CompanyRow> companies, string? search, string? status)
    {
        var query = (search ?? "").Trim();
        return companies.Where(c =>
                (status is null || c.scrapeStatus == status)
                && (query.Length == 0
                    || new[] { c.name, c.careersUrl, c.website, c.adapter, c.scrapeNote, c.notes }
                        .Any(field => field.Contains(query, StringComparison.CurrentCultureIgnoreCase))))
            .ToList();
    }

    /// <summary>The companies a person has to look at by hand: unscrapable ones, by name.</summary>
    public static List<CompanyRow> ManualCheck(IEnumerable<CompanyRow> companies) =>
        companies.Where(c => c.scrapeStatus == "unscrapable")
            .OrderBy(c => c.name, StringComparer.CurrentCultureIgnoreCase)
            .ToList();

    /// <summary>Sort like the macOS table's column comparators; ties keep the name order.</summary>
    public static List<CompanyRow> Sort(IEnumerable<CompanyRow> companies, CompanySortColumn column, bool descending)
    {
        var byName = companies.OrderBy(c => c.name, StringComparer.CurrentCultureIgnoreCase).ToList();
        IOrderedEnumerable<CompanyRow> sorted = column switch
        {
            CompanySortColumn.Adapter => Order(byName, c => c.adapter, StringComparer.OrdinalIgnoreCase, descending),
            CompanySortColumn.Status => Order(byName, c => c.scrapeStatus, StringComparer.Ordinal, descending),
            // RFC 3339 strings sort chronologically; never scanned sorts first.
            CompanySortColumn.LastScanned => Order(byName, c => c.lastScannedAt ?? "", StringComparer.Ordinal, descending),
            CompanySortColumn.Open => descending
                ? byName.OrderByDescending(c => c.openPositions)
                : byName.OrderBy(c => c.openPositions),
            _ => Order(byName, c => c.name, StringComparer.CurrentCultureIgnoreCase, descending),
        };
        return sorted.ToList();
    }

    private static IOrderedEnumerable<CompanyRow> Order(IEnumerable<CompanyRow> rows, Func<CompanyRow, string> key,
        IComparer<string> comparer, bool descending) =>
        descending ? rows.OrderByDescending(key, comparer) : rows.OrderBy(key, comparer);

    /// <summary>A URL without the scheme, for display.</summary>
    public static string WithoutScheme(string url) => SchemePattern().Replace(url, "");

    /// <summary>Careers page, else website: the first one that is an absolute http(s) address.</summary>
    public static string? OpenableUrl(CompanyRow c) =>
        new[] { c.careersUrl, c.website }.FirstOrDefault(IsWebAddress);

    public static bool IsWebAddress(string? text) =>
        Uri.TryCreate(text?.Trim(), UriKind.Absolute, out var uri) && uri.Scheme is "http" or "https";

    [GeneratedRegex("^https?://", RegexOptions.IgnoreCase)]
    private static partial Regex SchemePattern();
}
