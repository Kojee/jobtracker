using System.Text.Json;
using JobTrackerCore;

namespace JobTracker.ViewModels.Positions;

/// <summary>Match score bands, as in the old web UI: 70+ strong, 45+ worth a look, below that weak.</summary>
public enum ScoreBand
{
    None,
    Low,
    WorthALook,
    Strong,
}

public static class ScoreBands
{
    public static ScoreBand Of(int? score) => score switch
    {
        null => ScoreBand.None,
        >= 70 => ScoreBand.Strong,
        >= 45 => ScoreBand.WorthALook,
        _ => ScoreBand.Low,
    };

    public static string Label(this ScoreBand band) => band switch
    {
        ScoreBand.Low => "Weak fit",
        ScoreBand.WorthALook => "Worth a look",
        ScoreBand.Strong => "Strong fit",
        _ => "Not scored",
    };

    public static StatusTone Tone(this ScoreBand band) => band switch
    {
        ScoreBand.Low => StatusTone.Negative,
        ScoreBand.WorthALook => StatusTone.Attention,
        ScoreBand.Strong => StatusTone.Positive,
        _ => StatusTone.Muted,
    };
}

/// <summary>Sort orders <c>PositionFilter.sort</c> accepts, in picker order.</summary>
public sealed record PositionSort(string Key, string Label)
{
    public static readonly IReadOnlyList<PositionSort> All =
    [
        new("priority", "Priority"),
        new("score", "Match score"),
        new("first_seen", "First seen"),
        new("company", "Company"),
        new("title", "Title"),
    ];
}

/// <summary>One drafted answer from <c>/prep</c> (<c>PositionDetail.prepAnswersJson</c>).</summary>
public sealed record PrepAnswer(string Question, string Answer)
{
    /// <summary>Lenient: missing or malformed JSON gives an empty list; entries without a question are dropped.</summary>
    public static IReadOnlyList<PrepAnswer> Decode(string? json)
    {
        if (string.IsNullOrWhiteSpace(json)) return [];
        try
        {
            using var doc = JsonDocument.Parse(json);
            if (doc.RootElement.ValueKind != JsonValueKind.Array) return [];
            var list = new List<PrepAnswer>();
            foreach (var item in doc.RootElement.EnumerateArray())
            {
                if (item.ValueKind != JsonValueKind.Object) continue;
                var question = Text(item, "question").Trim();
                if (question.Length == 0) continue;
                list.Add(new PrepAnswer(question, Text(item, "answer")));
            }
            return list;
        }
        catch (JsonException)
        {
            return [];
        }
    }

    private static string Text(JsonElement item, string name) =>
        item.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String ? value.GetString() ?? "" : "";
}

/// <summary>Pure helpers for the positions list and drawer.</summary>
public static class PositionFormatting
{
    /// <summary>The posting date when known, else the first-seen date; <c>IsPosted</c> says which.</summary>
    public static (DateTimeOffset? Date, bool IsPosted) Freshness(PositionRow row)
    {
        if (DateFormatting.Parse(row.postedAt) is { } posted) return (posted, true);
        return (DateFormatting.Parse(row.firstSeenAt), false);
    }

    /// <summary>Fresh postings (up to 3 days old) are highlighted, like the old "new" tag.</summary>
    public static bool IsFresh(PositionRow row, DateTimeOffset? now = null) =>
        Freshness(row).Date is { } date && DateFormatting.DaysSince(date, now) <= 3;

    public static string DocumentLabel(string kind) => kind switch
    {
        "cv" => "Tailored CV",
        "cover_letter" => "Cover letter",
        _ => StatusStyle.Humanize(kind),
    };

    /// <summary>CV first, then the cover letter, then anything else; by id within a kind.</summary>
    public static List<DocumentRow> SortedDocuments(IEnumerable<DocumentRow> documents)
    {
        static int Rank(string kind) => kind == "cv" ? 0 : kind == "cover_letter" ? 1 : 2;
        return documents.OrderBy(d => Rank(d.kind)).ThenBy(d => d.id).ToList();
    }

    /// <summary><c>SkillLevel</c> strings: unknown, learning, known.</summary>
    public static StatusTone SkillLevelTone(string level) => level switch
    {
        "known" => StatusTone.Positive,
        "learning" => StatusTone.Attention,
        _ => StatusTone.Muted,
    };

    /// <summary>A document's compile status.</summary>
    public static StatusStyle DocumentStatus(string status) => status switch
    {
        "ok" => new("Compiled", StatusTone.Positive),
        "error" => new("Errors", StatusTone.Negative),
        "never" => new("Not compiled", StatusTone.Muted),
        _ => new(StatusStyle.Humanize(status), StatusTone.Muted),
    };

    /// <summary>"Scan · first seen 1 Oct 2026 · posted 31 Oct 2026 · closed 2 Nov 2026".</summary>
    public static string MetaLine(PositionDetail d)
    {
        var parts = new List<string> { StatusStyle.Humanize(d.row.source), $"first seen {DateFormatting.Short(d.row.firstSeenAt)}" };
        if (d.row.postedAt is not null) parts.Add($"posted {DateFormatting.Short(d.row.postedAt)}");
        if (!d.row.isOpen) parts.Add($"closed {DateFormatting.Short(d.closedAt)}");
        return string.Join(" · ", parts);
    }

    public static string Plural(int count, string noun) => $"{count} {noun}{(count == 1 ? "" : "s")}";
}
