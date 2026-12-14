using System.Globalization;

namespace JobTracker;

/// <summary>
/// Dates as the core sends them, and how the app shows them.
///
/// The core uses two string formats (CONTRACTS.md, rule 7):
/// timestamps are RFC 3339 in UTC, usually with microseconds and a literal <c>Z</c>
/// (<c>2025-10-01T12:34:56.920667Z</c>); calendar days (<c>applied_at</c>, <c>interviewed_at</c>,
/// <c>rejected_at</c>) are <c>YYYY-MM-DD</c> with no time zone.
///
/// Days are parsed as midnight in the given time zone (default: the user's), so displaying them in the same zone
/// never shifts the day.
/// </summary>
public static class DateFormatting
{
    // ---- parsing

    /// <summary>Parse an RFC 3339 timestamp with any number of fractional digits (or none), <c>Z</c> or a numeric offset.</summary>
    public static DateTimeOffset? ParseTimestamp(string? text)
    {
        if (string.IsNullOrWhiteSpace(text)) return null;
        var s = text.Trim();
        var t = s.IndexOfAny(['T', 't', ' ']);
        if (t != 10) return null;
        // .NET parses at most 7 fractional digits: cut the rest.
        var dot = s.IndexOf('.', t);
        if (dot > 0)
        {
            var end = dot + 1;
            while (end < s.Length && char.IsAsciiDigit(s[end])) end++;
            if (end == dot + 1) return null;
            if (end - dot - 1 > 7) s = s[..(dot + 8)] + s[end..];
        }
        s = s[..10] + "T" + s[11..];
        return DateTimeOffset.TryParse(s, CultureInfo.InvariantCulture,
            DateTimeStyles.AssumeUniversal | DateTimeStyles.AdjustToUniversal, out var value)
            && (s.EndsWith('Z') || s.EndsWith('z') || s.LastIndexOfAny(['+', '-']) > t)
            ? value
            : null;
    }

    /// <summary>Parse a <c>YYYY-MM-DD</c> calendar day.</summary>
    public static DateOnly? ParseDay(string? text) =>
        text is not null && DateOnly.TryParseExact(text.Trim(), "yyyy-MM-dd", CultureInfo.InvariantCulture,
            DateTimeStyles.None, out var day)
            ? day
            : null;

    /// <summary>
    /// Either format as a point in time: a timestamp, else a day at midnight in <paramref name="timeZone"/>.
    /// Null for null, empty or unparsable input.
    /// </summary>
    public static DateTimeOffset? Parse(string? text, TimeZoneInfo? timeZone = null)
    {
        if (ParseTimestamp(text) is { } timestamp) return timestamp;
        if (ParseDay(text) is not { } day) return null;
        timeZone ??= TimeZoneInfo.Local;
        var midnight = day.ToDateTime(TimeOnly.MinValue, DateTimeKind.Unspecified);
        return new DateTimeOffset(midnight, timeZone.GetUtcOffset(midnight));
    }

    /// <summary>The calendar day of a core date string (either format) in <paramref name="timeZone"/>.</summary>
    public static DateOnly? ParseAsDay(string? text, TimeZoneInfo? timeZone = null)
    {
        if (ParseDay(text) is { } day) return day;
        if (ParseTimestamp(text) is not { } timestamp) return null;
        return DateOnly.FromDateTime(TimeZoneInfo.ConvertTime(timestamp, timeZone ?? TimeZoneInfo.Local).DateTime);
    }

    // ---- formatting for the core

    /// <summary><c>YYYY-MM-DD</c>, the format <c>PositionPatch.appliedAt</c> expects.</summary>
    public static string DayString(DateOnly day) => day.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture);

    /// <summary><c>YYYY-MM-DD</c> of <paramref name="date"/> in <paramref name="timeZone"/>.</summary>
    public static string DayString(DateTimeOffset date, TimeZoneInfo? timeZone = null) =>
        DayString(DateOnly.FromDateTime(TimeZoneInfo.ConvertTime(date, timeZone ?? TimeZoneInfo.Local).DateTime));

    // ---- display

    /// <summary>"3 Nov 2026" (the culture decides the order). For days and timestamps alike.</summary>
    public static string Short(DateTimeOffset date, CultureInfo? culture = null, TimeZoneInfo? timeZone = null)
    {
        culture ??= CultureInfo.CurrentCulture;
        var local = TimeZoneInfo.ConvertTime(date, timeZone ?? TimeZoneInfo.Local);
        return local.ToString(MediumDatePattern(culture), culture);
    }

    public static string Short(DateOnly day, CultureInfo? culture = null)
    {
        culture ??= CultureInfo.CurrentCulture;
        return day.ToString(MediumDatePattern(culture), culture);
    }

    /// <summary>"3 Nov 2026, 09:15".</summary>
    public static string ShortDateTime(DateTimeOffset date, CultureInfo? culture = null, TimeZoneInfo? timeZone = null)
    {
        culture ??= CultureInfo.CurrentCulture;
        var local = TimeZoneInfo.ConvertTime(date, timeZone ?? TimeZoneInfo.Local);
        return $"{local.ToString(MediumDatePattern(culture), culture)}, {local.ToString(culture.DateTimeFormat.ShortTimePattern, culture)}";
    }

    /// <summary>Display a core date string (either format) as a short date; <paramref name="placeholder"/> when missing or unparsable.</summary>
    public static string Short(string? text, string placeholder = "—")
    {
        if (ParseDay(text) is { } day) return Short(day);
        return ParseTimestamp(text) is { } date ? Short(date) : placeholder;
    }

    /// <summary>Display a core timestamp as date and time; <paramref name="placeholder"/> when missing or unparsable.</summary>
    public static string ShortDateTime(string? text, string placeholder = "—") =>
        Parse(text) is { } date ? ShortDateTime(date) : placeholder;

    /// <summary>"2 days ago", "in 3 hours", "just now".</summary>
    public static string Relative(DateTimeOffset date, DateTimeOffset? now = null)
    {
        var delta = (now ?? DateTimeOffset.Now) - date;
        var future = delta < TimeSpan.Zero;
        var span = delta.Duration();
        if (span < TimeSpan.FromSeconds(45)) return "just now";
        var (count, unit) = span switch
        {
            { TotalMinutes: < 59.5 } => ((int)Math.Round(span.TotalMinutes), "minute"),
            { TotalHours: < 23.5 } => ((int)Math.Round(span.TotalHours), "hour"),
            { TotalDays: < 29.5 } => ((int)Math.Round(span.TotalDays), "day"),
            { TotalDays: < 364.5 } => ((int)Math.Round(span.TotalDays / 30.44), "month"),
            _ => ((int)Math.Round(span.TotalDays / 365.25), "year"),
        };
        count = Math.Max(1, count);
        var text = $"{count} {unit}{(count == 1 ? "" : "s")}";
        return future ? $"in {text}" : $"{text} ago";
    }

    /// <summary>Relative display of a core date string; <paramref name="placeholder"/> when missing or unparsable.</summary>
    public static string Relative(string? text, string placeholder = "—", DateTimeOffset? now = null) =>
        Parse(text) is { } date ? Relative(date, now) : placeholder;

    /// <summary>Whole days from <paramref name="date"/> to <paramref name="now"/> (age of a posting), never negative.</summary>
    public static int DaysSince(DateTimeOffset date, DateTimeOffset? now = null, TimeZoneInfo? timeZone = null)
    {
        timeZone ??= TimeZoneInfo.Local;
        var from = DateOnly.FromDateTime(TimeZoneInfo.ConvertTime(date, timeZone).DateTime);
        var to = DateOnly.FromDateTime(TimeZoneInfo.ConvertTime(now ?? DateTimeOffset.Now, timeZone).DateTime);
        return Math.Max(0, to.DayNumber - from.DayNumber);
    }

    /// <summary>Day, abbreviated month and year in the culture's order ("3 Nov 2026", "Nov 3, 2026").</summary>
    private static string MediumDatePattern(CultureInfo culture)
    {
        var pattern = culture.DateTimeFormat.ShortDatePattern;
        var monthFirst = pattern.IndexOf('M') < pattern.IndexOf('d');
        var yearFirst = pattern.IndexOf('y') < pattern.IndexOf('M');
        if (yearFirst) return "yyyy MMM d";
        return monthFirst ? "MMM d, yyyy" : "d MMM yyyy";
    }
}
