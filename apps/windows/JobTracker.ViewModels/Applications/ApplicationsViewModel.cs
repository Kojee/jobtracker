using System.Collections.ObjectModel;
using System.Globalization;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using JobTrackerCore;

namespace JobTracker.ViewModels.Applications;

/// <summary>One row of the applications list.</summary>
public sealed class ApplicationRowViewModel(ApplicationRow row)
{
    public ApplicationRow Row { get; } = row;
    public long Id => Row.id;
    public string CompanyName => Row.companyName;
    public string Title => Row.title;
    public string Status => Row.status;
    public string AppliedText => DateFormatting.Short(Row.appliedAt);
    public string InterviewedText => DateFormatting.Short(Row.interviewedAt);
    public string RejectedText => DateFormatting.Short(Row.rejectedAt);
    public bool AppliedMissing => string.IsNullOrEmpty(Row.appliedAt);
    public bool InterviewedMissing => string.IsNullOrEmpty(Row.interviewedAt);
    public bool RejectedMissing => string.IsNullOrEmpty(Row.rejectedAt);
    public string AutomationName =>
        $"{CompanyName}, {Title}, {StatusStyle.Position(Status).Label}, applied {AppliedText}";
}

/// <summary>
/// Applications (macOS ApplicationsView): counters, events per day (applied, interviewed, rejected stacked) over a
/// chosen range with toggleable series, and the list of applications oldest first with a search. Activating a row
/// shows the position on the Positions page.
/// </summary>
public sealed partial class ApplicationsViewModel : ObservableObject
{
    private readonly ICoreClient _core;
    private readonly IShell _shell;
    private List<ApplicationRow> _rows = [];
    private readonly HashSet<ApplicationEvent> _shown = [.. ApplicationEvents.All];

    public ApplicationsViewModel(ICoreClient core, IShell shell)
    {
        _core = core;
        _shell = shell;
        Chart = ApplicationsChartData.Empty;
    }

    /// <summary>"Now" (tests pin it); the chart and the 7-day counter end on its day in <see cref="TimeZone"/>.</summary>
    public Func<DateTimeOffset> Clock { get; init; } = () => DateTimeOffset.Now;
    public TimeZoneInfo TimeZone { get; init; } = TimeZoneInfo.Local;
    public CultureInfo Culture { get; init; } = CultureInfo.CurrentCulture;

    private DateOnly Today => DateOnly.FromDateTime(TimeZoneInfo.ConvertTime(Clock(), TimeZone).DateTime);

    /// <summary>Filtered and sorted rows. Bound once: contents are replaced.</summary>
    public ObservableCollection<ApplicationRowViewModel> Listed { get; } = [];

    public IReadOnlyList<ApplicationRow> Rows => _rows;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ShowsLoading))]
    public partial bool IsLoading { get; private set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasLoadError))]
    public partial string? LoadError { get; private set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsEmpty))]
    public partial bool IsLoaded { get; private set; }

    /// <summary>Company or title (TextBox, TwoWay).</summary>
    [ObservableProperty]
    public partial string Search { get; set; } = "";

    /// <summary>Index into <see cref="ApplicationsRanges.All"/>: 30 days, 90 days, all (ComboBox, TwoWay).</summary>
    [ObservableProperty]
    public partial int RangeIndex { get; set; }

    [ObservableProperty]
    public partial ApplicationsChartData Chart { get; private set; }

    [ObservableProperty]
    public partial ApplicationsStats Stats { get; private set; } = new(0, 0, 0, 0, 0);

    partial void OnSearchChanged(string value) => UpdateList();
    partial void OnRangeIndexChanged(int value) => UpdateChart();
    partial void OnStatsChanged(ApplicationsStats value) => OnPropertyChanged(string.Empty);

    public ApplicationsRange Range => RangeIndex >= 0 && RangeIndex < ApplicationsRanges.All.Count
        ? ApplicationsRanges.All[RangeIndex]
        : ApplicationsRange.Days30;

    public bool HasLoadError => LoadError is not null;
    public bool HasRows => _rows.Count > 0;
    public bool IsEmpty => IsLoaded && _rows.Count == 0;
    public bool ShowsLoading => IsLoading && _rows.Count == 0;
    public string CountText => _rows.Count.ToString(Culture);
    /// <summary>A search that matches nothing.</summary>
    public bool HasNoResults => _rows.Count > 0 && Listed.Count == 0 && Search.Trim().Length > 0;
    public string NoResultsText => $"No applications match “{Search.Trim()}”.";

    // ---- tiles

    public string AppliedText => Stats.Applied.ToString("N0", Culture);
    public string AppliedDetail => $"{Stats.AppliedLast7Days.ToString("N0", Culture)} in the last 7 days";
    public string InterviewingText => Stats.Interviewed.ToString("N0", Culture);
    public string OffersText => Stats.Offers.ToString("N0", Culture);
    public string RejectedText => Stats.Rejected.ToString("N0", Culture);
    public string ResponseRateText => Stats.ResponseRateText;

    // ---- legend

    public bool AppliedShown => _shown.Contains(ApplicationEvent.Applied);
    public bool InterviewedShown => _shown.Contains(ApplicationEvent.Interviewed);
    public bool RejectedShown => _shown.Contains(ApplicationEvent.Rejected);
    public bool AppliedHidden => !AppliedShown;
    public bool InterviewedHidden => !InterviewedShown;
    public bool RejectedHidden => !RejectedShown;
    public string AppliedLegendToolTip => LegendToolTip(ApplicationEvent.Applied);
    public string InterviewedLegendToolTip => LegendToolTip(ApplicationEvent.Interviewed);
    public string RejectedLegendToolTip => LegendToolTip(ApplicationEvent.Rejected);

    private string LegendToolTip(ApplicationEvent e) =>
        $"{(_shown.Contains(e) ? "Hide" : "Show")} {e.Label().ToLowerInvariant()}";

    /// <summary>Show or hide a series ("applied", "interviewed", "rejected"); the last visible one stays.</summary>
    [RelayCommand]
    private void ToggleSeries(string? key)
    {
        if (!Enum.TryParse<ApplicationEvent>(key, ignoreCase: true, out var e)) return;
        if (_shown.Contains(e))
        {
            if (_shown.Count > 1) _shown.Remove(e);
        }
        else
        {
            _shown.Add(e);
        }
        UpdateChart();
        OnPropertyChanged(string.Empty);
    }

    [RelayCommand]
    private void ShowPosition(ApplicationRowViewModel? row)
    {
        if (row is not null) _shell.ShowPosition(row.Id);
    }

    /// <summary>The data changed elsewhere. The overlay only shows on an empty list.</summary>
    public Task RefreshAsync() => LoadAsync();

    [RelayCommand]
    public async Task LoadAsync()
    {
        IsLoading = true;
        try
        {
            _rows = await _core.ApplicationsAsync();
            LoadError = null;
            IsLoaded = true;
        }
        catch (Exception e)
        {
            LoadError = AppError.From(e).Message;
        }
        finally
        {
            IsLoading = false;
        }
        Stats = ApplicationsStats.From(_rows, Today);
        UpdateList();
        UpdateChart();
        OnPropertyChanged(string.Empty);
    }

    private void UpdateList()
    {
        Listed.Clear();
        foreach (var row in ApplicationsBucketing.Filter(ApplicationsBucketing.SortedOldestFirst(_rows), Search))
        {
            Listed.Add(new ApplicationRowViewModel(row));
        }
        OnPropertyChanged(nameof(HasNoResults));
        OnPropertyChanged(nameof(NoResultsText));
    }

    private void UpdateChart() =>
        Chart = ApplicationsChartData.Build(ApplicationsBucketing.Buckets(_rows, Range, Today), _shown, Range, Culture);

    /// <summary>
    /// <c>--detail</c> values for screenshots: <c>range-90</c> and <c>range-all</c> pick the chart range;
    /// <c>search:TEXT</c> types a search. Unknown values are ignored.
    /// </summary>
    public void ShowDetail(string? detail)
    {
        var value = detail?.Trim() ?? "";
        if (value.Equals("range-90", StringComparison.OrdinalIgnoreCase)) RangeIndex = 1;
        else if (value.Equals("range-all", StringComparison.OrdinalIgnoreCase)) RangeIndex = 2;
        else if (value.StartsWith("search:", StringComparison.OrdinalIgnoreCase)) Search = value["search:".Length..];
    }
}
