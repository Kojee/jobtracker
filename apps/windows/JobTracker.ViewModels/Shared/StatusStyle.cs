namespace JobTracker;

/// <summary>The colour family of a badge. Statuses map to a tone; the app's theme decides the colours of a tone.</summary>
public enum StatusTone
{
    Info,
    Progress,
    Positive,
    Attention,
    Highlight,
    Negative,
    Muted,
}

/// <summary>Label and tone for a status string coming from the core.</summary>
public readonly record struct StatusStyle(string Label, StatusTone Tone)
{
    /// <summary>
    /// <c>PositionStatus</c> strings (types::domain): new, looking, applied, interviewed, offer, rejected,
    /// not_interested. Colours follow the macOS app (new blue, applied green, interviewed amber, offer purple,
    /// rejected red).
    /// </summary>
    public static StatusStyle Position(string status) => status switch
    {
        "new" => new("New", StatusTone.Info),
        "looking" => new("Looking", StatusTone.Progress),
        "applied" => new("Applied", StatusTone.Positive),
        "interviewed" => new("Interviewed", StatusTone.Attention),
        "offer" => new("Offer", StatusTone.Highlight),
        "rejected" => new("Rejected", StatusTone.Negative),
        "not_interested" => new("Not interested", StatusTone.Muted),
        _ => new(Humanize(status), StatusTone.Muted),
    };

    /// <summary><c>ScrapeStatus</c> strings of a company: untested, ok, unscrapable, ...</summary>
    public static StatusStyle Scrape(string status) => status switch
    {
        "ok" => new("OK", StatusTone.Positive),
        "untested" => new("Untested", StatusTone.Info),
        "unscrapable" => new("Unscrapable", StatusTone.Negative),
        "paused" => new("Paused", StatusTone.Attention),
        _ => new(Humanize(status), StatusTone.Muted),
    };

    /// <summary>Every <c>PositionStatus</c> value in workflow order (for pickers and filters).</summary>
    public static readonly IReadOnlyList<string> PositionStatuses =
        ["new", "looking", "applied", "interviewed", "offer", "rejected", "not_interested"];

    /// <summary>"needs_review" becomes "Needs review".</summary>
    public static string Humanize(string raw)
    {
        var words = raw.Replace('_', ' ').Trim();
        return words.Length == 0 ? "Unknown" : char.ToUpperInvariant(words[0]) + words[1..];
    }
}
