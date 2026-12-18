using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;

namespace JobTracker.ViewModels.Scans;

/// <summary>
/// The Scans page (macOS ScansView): what the agent's <c>/scan</c> did. The last runs with their summaries, the
/// pages of the selected run (or of every run) by snapshot status, and the browser-extension captures waiting for the
/// next <c>/scan</c>. Nothing here starts a scan: the page tells the user which command to type in their agent.
/// </summary>
public sealed partial class ScansViewModel : ObservableObject
{
    private readonly ICoreClient _core;
    private int _snapshotQuery;
    private bool _runsLoaded;

    public const uint RunLimit = 30;

    public ScansViewModel(ICoreClient core, IShell shell)
    {
        _core = core;
        Shell = shell;
        StatusOptions = new List<string> { "All statuses" };
        StatusOptions.AddRange(SnapshotStatusStyle.All.Select(SnapshotStatusStyle.Label));
    }

    internal IShell Shell { get; }

    // ---- runs

    public ObservableCollection<ScanRunViewModel> Runs { get; } = [];

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ShowEmpty), nameof(ShowContent))]
    public partial bool IsLoadingRuns { get; set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasRunsError))]
    public partial string RunsError { get; set; } = "";

    public bool HasRunsError => RunsError.Length > 0;

    /// <summary>No run recorded yet (after a successful load).</summary>
    public bool ShowEmpty => _runsLoaded && Runs.Count == 0;
    public bool ShowContent => !ShowEmpty;

    /// <summary>For <c>ListView.SelectedItem</c>: a <see cref="ScanRunViewModel"/>, or null for every run.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(SelectedRun), nameof(HasSelectedRun), nameof(HasNoSelectedRun), nameof(DetailTitle),
        nameof(DetailSubtitle), nameof(Metrics))]
    public partial object? SelectedItem { get; set; }

    public ScanRunViewModel? SelectedRun => SelectedItem as ScanRunViewModel;
    public bool HasSelectedRun => SelectedRun is not null;
    public bool HasNoSelectedRun => SelectedRun is null;
    public string DetailTitle => SelectedRun?.Title ?? "All runs";
    public string DetailSubtitle => SelectedRun?.TimesText ?? "Select a run to see its summary and only its pages.";
    public ScanRunMetrics Metrics => SelectedRun is { } run ? ScanRunMetrics.From(run.Summary) : ScanRunMetrics.Empty;

    partial void OnSelectedItemChanged(object? value) => _ = LoadSnapshotsAsync();

    // ---- snapshots

    /// <summary>"All statuses" then <see cref="SnapshotStatusStyle.All"/>.</summary>
    public List<string> StatusOptions { get; }

    /// <summary>Index into <see cref="StatusOptions"/>; 1 = "Needs review" by default: those pages wait for the agent.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(StatusFilter))]
    public partial int StatusIndex { get; set; } = 1;

    public string? StatusFilter => StatusIndex > 0 && StatusIndex <= SnapshotStatusStyle.All.Count
        ? SnapshotStatusStyle.All[StatusIndex - 1]
        : null;

    partial void OnStatusIndexChanged(int value) => _ = LoadSnapshotsAsync();

    public ObservableCollection<SnapshotRowViewModel> Snapshots { get; } = [];

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ShowSnapshotsEmpty), nameof(ShowSnapshotList))]
    public partial bool IsLoadingSnapshots { get; set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasSnapshotsError))]
    public partial string SnapshotsError { get; set; } = "";

    public bool HasSnapshotsError => SnapshotsError.Length > 0;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ShowSnapshotsEmpty), nameof(ShowSnapshotList), nameof(PageCountText))]
    public partial bool SnapshotsLoaded { get; set; }

    public bool ShowSnapshotsEmpty => SnapshotsLoaded && !HasSnapshotsError && Snapshots.Count == 0;
    public bool ShowSnapshotList => Snapshots.Count > 0;
    public string PageCountText => !SnapshotsLoaded ? "" : Snapshots.Count == 1 ? "1 page" : $"{Snapshots.Count} pages";

    public string SnapshotsEmptyTitle => StatusFilter == "needs_review" ? "Nothing to review" : "No pages";
    public string SnapshotsEmptyMessage => StatusFilter == "needs_review"
        ? "No saved page is waiting for the agent. /scan reads them and records their positions."
        : "No page matches this status.";
    /// <summary>"Show all statuses" while a status filter is on; empty hides the button.</summary>
    public string SnapshotsEmptyAction => StatusFilter is null ? "" : "Show all statuses";

    // ---- captures

    public ObservableCollection<CaptureRowViewModel> Captures { get; } = [];

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasCapturesError))]
    public partial string CapturesError { get; set; } = "";

    public bool HasCapturesError => CapturesError.Length > 0;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ShowCapturesEmpty))]
    public partial bool CapturesLoaded { get; set; }

    public bool ShowCapturesEmpty => CapturesLoaded && Captures.Count == 0;
    public bool ShowCaptureList => Captures.Count > 0;
    public string CapturesCountText => Captures.Count.ToString();

    // ---- agent guidance (copyable commands)

    public const string ScanCommandText = "/scan";
    public const string MatchCommandText = "/match";

    // ---- loading

    public async Task LoadAsync()
    {
        await LoadRunsAsync();
        await LoadSnapshotsAsync();
        await LoadCapturesAsync();
    }

    /// <summary>The data changed elsewhere (a scan ran, a capture arrived): reload without the loading overlays.</summary>
    public async Task RefreshAsync()
    {
        await LoadRunsAsync(quiet: true);
        await LoadSnapshotsAsync(quiet: true);
        await LoadCapturesAsync();
    }

    private async Task LoadRunsAsync(bool quiet = false)
    {
        IsLoadingRuns = !quiet;
        var selectedId = SelectedRun?.Id;
        var hadSelection = selectedId is not null || !_runsLoaded;
        try
        {
            var rows = await _core.ListScanRunsAsync(RunLimit);
            RunsError = "";
            // Rebuild without reacting to the selection changes this causes.
            _suppressSnapshotLoad = true;
            try
            {
                Runs.Clear();
                foreach (var row in rows) Runs.Add(new ScanRunViewModel(row));
                // Keep the selected run; on the first load select the latest one. "All runs" stays "All runs".
                SelectedItem = hadSelection
                    ? Runs.FirstOrDefault(r => r.Id == selectedId) ?? Runs.FirstOrDefault()
                    : null;
            }
            finally
            {
                _suppressSnapshotLoad = false;
            }
            _runsLoaded = true;
        }
        catch (Exception e)
        {
            RunsError = AppError.From(e).Message;
        }
        finally
        {
            IsLoadingRuns = false;
        }
        OnPropertyChanged(nameof(ShowEmpty));
        OnPropertyChanged(nameof(ShowContent));
    }

    private bool _suppressSnapshotLoad;

    /// <summary>Load the pages for the selected run and status. A newer query wins over an older one still running.</summary>
    public async Task LoadSnapshotsAsync(bool quiet = false)
    {
        // Wait for the runs: the first query should be the latest run's, not every run's.
        if (!_runsLoaded || _suppressSnapshotLoad) return;
        var query = ++_snapshotQuery;
        var runId = SelectedRun?.Id;
        var status = StatusFilter;
        IsLoadingSnapshots = !quiet;
        try
        {
            var rows = await _core.ListSnapshotsAsync(runId, status);
            if (query != _snapshotQuery) return;
            SnapshotsError = "";
            Snapshots.Clear();
            foreach (var row in rows) Snapshots.Add(new SnapshotRowViewModel(row, Shell));
            SnapshotsLoaded = true;
        }
        catch (Exception e)
        {
            if (query != _snapshotQuery) return;
            SnapshotsError = AppError.From(e).Message;
        }
        finally
        {
            if (query == _snapshotQuery) IsLoadingSnapshots = false;
        }
        OnPropertyChanged(nameof(ShowSnapshotsEmpty));
        OnPropertyChanged(nameof(ShowSnapshotList));
        OnPropertyChanged(nameof(PageCountText));
        OnPropertyChanged(nameof(SnapshotsEmptyTitle));
        OnPropertyChanged(nameof(SnapshotsEmptyMessage));
        OnPropertyChanged(nameof(SnapshotsEmptyAction));
    }

    private async Task LoadCapturesAsync()
    {
        try
        {
            var rows = await _core.ListCapturesAsync("pending");
            CapturesError = "";
            Captures.Clear();
            foreach (var row in rows) Captures.Add(new CaptureRowViewModel(row, this));
            CapturesLoaded = true;
        }
        catch (Exception e)
        {
            CapturesError = AppError.From(e).Message;
        }
        CapturesChanged();
    }

    private void CapturesChanged()
    {
        OnPropertyChanged(nameof(ShowCapturesEmpty));
        OnPropertyChanged(nameof(ShowCaptureList));
        OnPropertyChanged(nameof(CapturesCountText));
    }

    /// <summary>
    /// Apply a <c>--detail</c> value after loading: <c>all</c> shows every status; a snapshot status
    /// (<c>needs_review</c>, <c>auto</c>, <c>legible</c>, <c>illegible</c>, <c>error</c>, <c>superseded</c>) filters by
    /// it, and <c>error</c> also expands the first error; <c>all-runs</c> shows the pages of every run;
    /// <c>previous</c> selects the run before the latest. Unknown values are ignored.
    /// </summary>
    public async Task ApplyDetailAsync(string? detail)
    {
        var value = detail?.Trim().ToLowerInvariant();
        if (string.IsNullOrEmpty(value)) return;
        switch (value)
        {
            case "all":
                StatusIndex = 0;
                break;
            case "all-runs":
                StatusIndex = 0;
                SelectedItem = null;
                break;
            case "previous":
                StatusIndex = 0;
                SelectedItem = Runs.Skip(1).FirstOrDefault() ?? SelectedItem;
                break;
            default:
                var index = SnapshotStatusStyle.All.ToList().IndexOf(value);
                if (index < 0) return;
                if (value == "error") SelectedItem = null; // errors of any run
                StatusIndex = index + 1;
                break;
        }
        await LoadSnapshotsAsync();
        if (value == "error" && Snapshots.FirstOrDefault(s => s.HasError) is { } first) first.IsErrorExpanded = true;
    }

    // ---- commands

    [RelayCommand]
    private Task ReloadAsync() => LoadAsync();

    [RelayCommand]
    private Task ReloadSnapshotsAsync() => LoadSnapshotsAsync();

    [RelayCommand]
    private Task ReloadCapturesAsync() => LoadCapturesAsync();

    [RelayCommand]
    private void ShowAllRuns() => SelectedItem = null;

    [RelayCommand]
    private void ShowAllStatuses() => StatusIndex = 0;

    /// <summary>Copy an agent command ("/scan", "/match") to paste into the agent.</summary>
    [RelayCommand]
    private void CopyAgentCommand(string? command)
    {
        if (!string.IsNullOrWhiteSpace(command)) Shell.CopyToClipboard(command);
    }

    internal async Task DeleteCaptureAsync(CaptureRowViewModel capture)
    {
        try
        {
            await _core.DeleteCaptureAsync(capture.Id);
            Captures.Remove(capture);
            CapturesChanged();
            await _core.RefreshStatsAsync();
        }
        catch (Exception e)
        {
            _core.Report(e);
        }
    }
}
