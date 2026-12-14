using System.Globalization;
using JobTrackerCore;

namespace JobTracker.ViewModels.Applications;

/// <summary>The three events a position can carry, stacked bottom-up in this order in the chart.</summary>
public enum ApplicationEvent
{
    Applied,
    Interviewed,
    Rejected,
}

public static class ApplicationEvents
{
    public static readonly IReadOnlyList<ApplicationEvent> All =
        [ApplicationEvent.Applied, ApplicationEvent.Interviewed, ApplicationEvent.Rejected];

    public static string Label(this ApplicationEvent e) => e switch
    {
        ApplicationEvent.Applied => "Applied",
        ApplicationEvent.Interviewed => "Interviewed",
        _ => "Rejected",
    };

    /// <summary>The day of this event on a row, if any (unparsable days count as none).</summary>
    public static DateOnly? Day(this ApplicationEvent e, ApplicationRow row) => DateFormatting.ParseDay(e switch
    {
        ApplicationEvent.Applied => row.appliedAt,
        ApplicationEvent.Interviewed => row.interviewedAt,
        _ => row.rejectedAt,
    });
}

/// <summary>How far back the chart goes. The value is the number of days; <see cref="All"/> starts at the first event.</summary>
public enum ApplicationsRange
{
    Days30 = 30,
    Days90 = 90,
    All = 0,
}

public static class ApplicationsRanges
{
    /// <summary>In picker order (the index is <c>ApplicationsViewModel.RangeIndex</c>).</summary>
    public static readonly IReadOnlyList<ApplicationsRange> All = [ApplicationsRange.Days30, ApplicationsRange.Days90, ApplicationsRange.All];

    public static string Label(this ApplicationsRange range) => range switch
    {
        ApplicationsRange.Days30 => "30 days",
        ApplicationsRange.Days90 => "90 days",
        _ => "All",
    };
}

/// <summary>One day of the chart: counts per event.</summary>
public sealed record DayBucket(DateOnly Day, int Applied, int Interviewed, int Rejected)
{
    /// <summary><c>YYYY-MM-DD</c>, the identity.</summary>
    public string Key => DateFormatting.DayString(Day);
    public int Total => Applied + Interviewed + Rejected;

    public int Count(ApplicationEvent e) => e switch
    {
        ApplicationEvent.Applied => Applied,
        ApplicationEvent.Interviewed => Interviewed,
        _ => Rejected,
    };
}

/// <summary>Counters for the tiles, from the rows' current statuses.</summary>
public sealed record ApplicationsStats(int Applied, int Interviewed, int Rejected, int Offers, int AppliedLast7Days)
{
    /// <summary>(interviewed + offers) / applied, 0...1; null with no applications.</summary>
    public double? ResponseRate => Applied == 0 ? null : (double)(Interviewed + Offers) / Applied;

    /// <summary>"40%", or "–" without applications.</summary>
    public string ResponseRateText => ResponseRate is { } rate
        ? Math.Round(rate * 100, MidpointRounding.AwayFromZero).ToString(CultureInfo.CurrentCulture) + "%"
        : "–";

    /// <param name="today">The current calendar day (in the user's time zone).</param>
    public static ApplicationsStats From(IReadOnlyCollection<ApplicationRow> rows, DateOnly today)
    {
        var start = today.AddDays(-6);
        return new ApplicationsStats(
            Applied: rows.Count,
            Interviewed: rows.Count(r => r.status == "interviewed"),
            Rejected: rows.Count(r => r.status == "rejected"),
            Offers: rows.Count(r => r.status == "offer"),
            AppliedLast7Days: rows.Count(r => ApplicationEvent.Applied.Day(r) is { } d && d >= start && d <= today));
    }
}

public static class ApplicationsBucketing
{
    /// <summary>
    /// One bucket per calendar day from the range start to <paramref name="today"/> (both included), zero-filled.
    /// With <see cref="ApplicationsRange.All"/> the range starts at the earliest event (or today when there is none).
    /// Events outside the range are dropped; unparsable days are ignored.
    /// </summary>
    public static IReadOnlyList<DayBucket> Buckets(IEnumerable<ApplicationRow> rows, ApplicationsRange range, DateOnly today)
    {
        var counts = new Dictionary<(DateOnly, ApplicationEvent), int>();
        DateOnly? earliest = null;
        foreach (var row in rows)
        {
            foreach (var e in ApplicationEvents.All)
            {
                if (e.Day(row) is not { } day) continue;
                counts[(day, e)] = counts.GetValueOrDefault((day, e)) + 1;
                if (earliest is null || day < earliest) earliest = day;
            }
        }

        var start = range == ApplicationsRange.All
            ? (earliest is { } first && first < today ? first : today)
            : today.AddDays(-((int)range - 1));

        var buckets = new List<DayBucket>();
        for (var day = start; day <= today; day = day.AddDays(1))
        {
            buckets.Add(new DayBucket(day,
                counts.GetValueOrDefault((day, ApplicationEvent.Applied)),
                counts.GetValueOrDefault((day, ApplicationEvent.Interviewed)),
                counts.GetValueOrDefault((day, ApplicationEvent.Rejected))));
        }
        return buckets;
    }

    /// <summary>Oldest application first; rows without an applied date last, then by id (the core's order).</summary>
    public static List<ApplicationRow> SortedOldestFirst(IEnumerable<ApplicationRow> rows) =>
        rows.OrderBy(r => r.appliedAt is null)
            .ThenBy(r => r.appliedAt, StringComparer.Ordinal)
            .ThenBy(r => r.id)
            .ToList();

    /// <summary>Case- and accent-insensitive match on company or title; an empty query matches all.</summary>
    public static List<ApplicationRow> Filter(IEnumerable<ApplicationRow> rows, string? search)
    {
        var query = search?.Trim() ?? "";
        if (query.Length == 0) return rows.ToList();
        var compare = CultureInfo.InvariantCulture.CompareInfo;
        const CompareOptions options = CompareOptions.IgnoreCase | CompareOptions.IgnoreNonSpace;
        return rows.Where(r => compare.IndexOf(r.companyName, query, options) >= 0 || compare.IndexOf(r.title, query, options) >= 0)
            .ToList();
    }
}
