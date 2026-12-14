using System.Text.Json;
using JobTrackerCore;

namespace JobTracker.ViewModels.Scans;

/// <summary>
/// <c>ScanRunRow.summaryJson</c> decoded: <c>{"companies", "auto", "needs_review", "errors", "new_positions_auto"}</c>.
/// Like the core (model::scans::count), a missing, null, negative or non-numeric counter reads as 0, and a run that
/// has not finished yet carries <c>{}</c>.
/// </summary>
public readonly record struct ScanSummary(int Companies = 0, int Auto = 0, int NeedsReview = 0, int Errors = 0,
    int NewPositionsAuto = 0)
{
    /// <summary>Decode a summary string; empty or malformed JSON gives an all-zero summary.</summary>
    public static ScanSummary Decode(string? json)
    {
        if (string.IsNullOrWhiteSpace(json)) return default;
        try
        {
            using var doc = JsonDocument.Parse(json);
            if (doc.RootElement.ValueKind != JsonValueKind.Object) return default;
            int Count(string key) =>
                doc.RootElement.TryGetProperty(key, out var v) && v.ValueKind == JsonValueKind.Number
                && v.TryGetInt64(out var n)
                    ? (int)Math.Clamp(n, 0, int.MaxValue)
                    : 0;
            return new ScanSummary(Count("companies"), Count("auto"), Count("needs_review"), Count("errors"),
                Count("new_positions_auto"));
        }
        catch (JsonException)
        {
            return default;
        }
    }

    /// <summary>Wall-clock length of a run ("4m 31s", "1h 5m"); null while it runs or when a date does not parse.</summary>
    public static string? Duration(ScanRunRow run)
    {
        if (DateFormatting.Parse(run.startedAt) is not { } start || DateFormatting.Parse(run.finishedAt) is not { } end
            || end < start)
        {
            return null;
        }
        var span = end - start;
        if (span.TotalHours >= 1) return $"{(int)span.TotalHours}h {span.Minutes}m";
        if (span.TotalMinutes >= 1) return $"{(int)span.TotalMinutes}m {span.Seconds}s";
        return $"{(int)span.TotalSeconds}s";
    }
}

/// <summary><c>SnapshotStatus</c> values (types::domain) and how the Scans page shows them.</summary>
public static class SnapshotStatusStyle
{
    public static readonly IReadOnlyList<string> All = ["needs_review", "auto", "legible", "illegible", "error", "superseded"];

    public static StatusStyle Style(string status) => status switch
    {
        "auto" => new("Auto", StatusTone.Positive),
        "legible" => new("Read by agent", StatusTone.Positive),
        "needs_review" => new("Needs review", StatusTone.Attention),
        "illegible" => new("Illegible", StatusTone.Negative),
        "error" => new("Error", StatusTone.Negative),
        "superseded" => new("Superseded", StatusTone.Muted),
        _ => new(StatusStyle.Humanize(status), StatusTone.Muted),
    };

    public static string Label(string status) => Style(status).Label;
}
