using System.Globalization;

namespace JobTracker.ViewModels.Applications;

/// <summary>
/// One day's stacked bar, as fractions of the chart height (<see cref="ApplicationsChartData.AxisMax"/> = 1).
/// Hidden series are 0. <see cref="EmptyFraction"/> is the space above the bar.
/// </summary>
public sealed record ApplicationsChartBar(
    DayBucket Bucket,
    double AppliedFraction,
    double InterviewedFraction,
    double RejectedFraction,
    int VisibleTotal,
    string ToolTip)
{
    public double EmptyFraction => Math.Max(0, 1 - AppliedFraction - InterviewedFraction - RejectedFraction);
}

/// <summary>A value on the vertical axis; <see cref="Fraction"/> is its height (0 at the baseline, 1 at the top).</summary>
public sealed record ApplicationsAxisTick(int Value, string Label, double Fraction);

/// <summary>A date under the bars: starts at bar <see cref="Index"/> and may use <see cref="Span"/> bars of width.</summary>
public sealed record ApplicationsAxisLabel(int Index, int Span, string Text);

/// <summary>
/// Everything the chart control draws, already scaled: bars as fractions, axis ticks and date labels. All maths
/// lives here (unit-tested); the control only lays these numbers out.
/// </summary>
public sealed class ApplicationsChartData
{
    /// <summary>How many gridline steps the vertical axis aims for.</summary>
    public const int DesiredTicks = 4;
    /// <summary>How many date labels the horizontal axis aims for.</summary>
    public const int DesiredDateLabels = 8;

    public required IReadOnlyList<ApplicationsChartBar> Bars { get; init; }
    /// <summary>The largest stacked total of the visible series.</summary>
    public required int MaxTotal { get; init; }
    /// <summary>The value at the top of the chart: a multiple of <see cref="TickStep"/>, at least <see cref="MaxTotal"/>.</summary>
    public required int AxisMax { get; init; }
    public required int TickStep { get; init; }
    /// <summary>Bottom to top, 0 first, <see cref="AxisMax"/> last.</summary>
    public required IReadOnlyList<ApplicationsAxisTick> Ticks { get; init; }
    public required IReadOnlyList<ApplicationsAxisLabel> DateLabels { get; init; }
    /// <summary>The chart as text for screen readers: "Applications per day, last 30 days".</summary>
    public required string AccessibleName { get; init; }
    /// <summary>Totals over the range, every series: "5 applied, 2 interviewed, 1 rejected".</summary>
    public required string Summary { get; init; }

    /// <summary>Number of gridline intervals (<see cref="AxisMax"/> / <see cref="TickStep"/>).</summary>
    public int Intervals => AxisMax / TickStep;

    public static readonly ApplicationsChartData Empty = Build([], ApplicationEvents.All, ApplicationsRange.Days30, CultureInfo.InvariantCulture);

    public static ApplicationsChartData Build(IReadOnlyList<DayBucket> buckets, IReadOnlyCollection<ApplicationEvent> shown,
        ApplicationsRange range, CultureInfo? culture = null)
    {
        culture ??= CultureInfo.CurrentCulture;
        int Visible(DayBucket b, ApplicationEvent e) => shown.Contains(e) ? b.Count(e) : 0;
        int VisibleTotal(DayBucket b) => ApplicationEvents.All.Sum(e => Visible(b, e));

        var maxTotal = buckets.Count == 0 ? 0 : buckets.Max(VisibleTotal);
        var (axisMax, step) = Axis(maxTotal);

        var bars = buckets.Select(b => new ApplicationsChartBar(
            b,
            (double)Visible(b, ApplicationEvent.Applied) / axisMax,
            (double)Visible(b, ApplicationEvent.Interviewed) / axisMax,
            (double)Visible(b, ApplicationEvent.Rejected) / axisMax,
            VisibleTotal(b),
            ToolTip(b, shown, culture))).ToList();

        var ticks = Enumerable.Range(0, axisMax / step + 1)
            .Select(i => new ApplicationsAxisTick(i * step, (i * step).ToString(culture), (double)(i * step) / axisMax))
            .ToList();

        var totals = ApplicationEvents.All.Select(e => $"{buckets.Sum(b => b.Count(e))} {e.Label().ToLowerInvariant()}");
        var span = range == ApplicationsRange.All
            ? buckets.Count > 0 ? $"since {DateFormatting.Short(buckets[0].Day, culture)}" : "all time"
            : $"last {(int)range} days";

        return new ApplicationsChartData
        {
            Bars = bars,
            MaxTotal = maxTotal,
            AxisMax = axisMax,
            TickStep = step,
            Ticks = ticks,
            DateLabels = BuildDateLabels(buckets, culture),
            AccessibleName = $"Applications per day, {span}",
            Summary = string.Join(", ", totals),
        };
    }

    /// <summary>
    /// A "nice" step (1, 2 or 5 times a power of ten, at least 1) giving about <see cref="DesiredTicks"/> intervals,
    /// and the top of the axis: the first multiple of the step at or above <paramref name="max"/>. An empty chart
    /// gets 0...4 so the gridlines still show.
    /// </summary>
    public static (int AxisMax, int Step) Axis(int max)
    {
        if (max <= 0) return (DesiredTicks, 1);
        var raw = (double)max / DesiredTicks;
        var magnitude = Math.Pow(10, Math.Floor(Math.Log10(raw)));
        var normalized = raw / magnitude;
        var nice = normalized <= 1 ? 1 : normalized <= 2 ? 2 : normalized <= 5 ? 5 : 10;
        var step = Math.Max(1, (int)Math.Round(nice * magnitude));
        var axisMax = (max + step - 1) / step * step;
        return (axisMax, step);
    }

    /// <summary>About <see cref="DesiredDateLabels"/> dates, evenly spaced from the first day; each spans the bars up to the next.</summary>
    public static IReadOnlyList<ApplicationsAxisLabel> BuildDateLabels(IReadOnlyList<DayBucket> buckets, CultureInfo culture)
    {
        if (buckets.Count == 0) return [];
        var stride = Math.Max(1, (buckets.Count + DesiredDateLabels - 1) / DesiredDateLabels);
        var labels = new List<ApplicationsAxisLabel>();
        for (var i = 0; i < buckets.Count; i += stride)
        {
            labels.Add(new ApplicationsAxisLabel(i, Math.Min(stride, buckets.Count - i), DayMonth(buckets[i].Day, culture)));
        }
        return labels;
    }

    /// <summary>"3 Nov" or "Nov 3", in the culture's order.</summary>
    public static string DayMonth(DateOnly day, CultureInfo culture)
    {
        var pattern = culture.DateTimeFormat.ShortDatePattern;
        var monthFirst = pattern.IndexOf('M') < pattern.IndexOf('d');
        return day.ToString(monthFirst ? "MMM d" : "d MMM", culture);
    }

    /// <summary>"Tue 3 Nov" and one line per visible series: "2 applied".</summary>
    public static string ToolTip(DayBucket bucket, IReadOnlyCollection<ApplicationEvent> shown, CultureInfo culture)
    {
        var lines = new List<string> { $"{bucket.Day.ToString("ddd", culture)} {DayMonth(bucket.Day, culture)}" };
        lines.AddRange(ApplicationEvents.All.Where(shown.Contains).Select(e => $"{bucket.Count(e)} {e.Label().ToLowerInvariant()}"));
        return string.Join("\n", lines);
    }
}
