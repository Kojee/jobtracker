using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using JobTrackerCore;

namespace JobTracker.ViewModels.Companies;

/// <summary>
/// The Companies page (macOS CompaniesView): every company with its careers page, scrape status, adapter, notes and
/// open positions; search, status filter and column sort; add, edit, delete; and the "Check manually" mode listing
/// the unscrapable companies with a "Mark checked" action. Scans themselves run from the agent (<c>/scan</c>).
/// </summary>
public sealed partial class CompaniesViewModel : ObservableObject
{
    private readonly ICoreClient _core;
    private List<CompanyRow> _all = [];

    public CompaniesViewModel(ICoreClient core, IShell shell)
    {
        _core = core;
        Shell = shell;
        StatusOptions = new List<string> { "All statuses" };
        StatusOptions.AddRange(CompanyScrapeStatus.All.Select(s => StatusStyle.Scrape(s).Label));
    }

    internal IShell Shell { get; }

    /// <summary>The clock for "checked today" (tests replace it).</summary>
    public Func<DateTimeOffset> Now { get; set; } = () => DateTimeOffset.Now;

    /// <summary>
    /// Shows the add/edit form; true when the form saved. The page sets it to a <c>ContentDialog</c>; the dialog
    /// calls <see cref="CompanyFormViewModel.SaveAsync"/> itself and stays open while that fails.
    /// </summary>
    public Func<CompanyFormViewModel, Task<bool>>? ShowForm { get; set; }

    // ---- state

    /// <summary>The list the page shows (filtered and sorted).</summary>
    public ObservableCollection<CompanyRowViewModel> Companies { get; } = [];

    /// <summary>The "Check manually" list: unscrapable companies matching the search, by name.</summary>
    public ObservableCollection<CompanyRowViewModel> ManualCompanies { get; } = [];

    /// <summary>"All statuses" then one label per <see cref="CompanyScrapeStatus.All"/>.</summary>
    public List<string> StatusOptions { get; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ShowEmptyAll), nameof(ShowNoMatch), nameof(ShowList), nameof(ShowManualEmpty),
        nameof(ShowManualList))]
    public partial bool IsLoading { get; set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasLoadError))]
    public partial string LoadError { get; set; } = "";

    public bool HasLoadError => LoadError.Length > 0;

    /// <summary>True once a load succeeded (empty states only make sense then).</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ShowEmptyAll), nameof(ShowNoMatch), nameof(ShowList), nameof(ShowManualEmpty),
        nameof(ShowManualList))]
    public partial bool IsLoaded { get; set; }

    [ObservableProperty]
    public partial string Search { get; set; } = "";

    /// <summary>Index into <see cref="StatusOptions"/>: 0 = every status.</summary>
    [ObservableProperty]
    public partial int StatusIndex { get; set; }

    /// <summary>The "Check manually" mode instead of the full list.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsAllMode), nameof(ShowEmptyAll), nameof(ShowNoMatch), nameof(ShowList),
        nameof(ShowManualEmpty), nameof(ShowManualList))]
    public partial bool IsManualMode { get; set; }

    public bool IsAllMode => !IsManualMode;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(NameHeader), nameof(AdapterHeader), nameof(StatusHeader), nameof(LastScannedHeader),
        nameof(OpenHeader))]
    public partial CompanySortColumn SortColumn { get; set; } = CompanySortColumn.Name;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(NameHeader), nameof(AdapterHeader), nameof(StatusHeader), nameof(LastScannedHeader),
        nameof(OpenHeader))]
    public partial bool SortDescending { get; set; }

    /// <summary>The selected row, for <c>ListView.SelectedItem</c> (a <see cref="CompanyRowViewModel"/> or null).</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasSelection))]
    public partial object? SelectedItem { get; set; }

    public CompanyRowViewModel? Selected => SelectedItem as CompanyRowViewModel;
    public bool HasSelection => Selected is not null;

    // ---- computed text

    public int TotalCount => _all.Count;
    public string CountText => _all.Count.ToString();
    public int ManualCount => CompanyFilter.ManualCheck(_all).Count;
    public string ManualModeLabel => $"Check manually ({ManualCount})";
    public string ShownCountText => Companies.Count == _all.Count
        ? Plural(_all.Count, "company", "companies")
        : $"{Companies.Count} of {_all.Count} companies";

    public string NameHeader => Header("Name", CompanySortColumn.Name);
    public string AdapterHeader => Header("Adapter", CompanySortColumn.Adapter);
    public string StatusHeader => Header("Status", CompanySortColumn.Status);
    public string LastScannedHeader => Header("Last scanned", CompanySortColumn.LastScanned);
    public string OpenHeader => Header("Open", CompanySortColumn.Open);

    public bool ShowEmptyAll => IsAllMode && IsLoaded && _all.Count == 0;
    public bool ShowNoMatch => IsAllMode && IsLoaded && _all.Count > 0 && Companies.Count == 0;
    public bool ShowList => IsAllMode && Companies.Count > 0;
    public bool ShowManualEmpty => IsManualMode && IsLoaded && ManualCompanies.Count == 0;
    public bool ShowManualList => IsManualMode && ManualCompanies.Count > 0;

    public string ManualEmptyMessage => Search.Trim().Length > 0
        ? "No unscrapable company matches the search."
        : "Every company's careers page can be read by /scan.";




    private string Header(string label, CompanySortColumn column) =>
        SortColumn == column ? $"{label} {(SortDescending ? "↓" : "↑")}" : label;

    private static string Plural(int n, string one, string many) => n == 1 ? $"1 {one}" : $"{n} {many}";

    partial void OnSearchChanged(string value) => Refilter();
    partial void OnStatusIndexChanged(int value) => Refilter();
    partial void OnIsManualModeChanged(bool value) => Refilter();
    partial void OnSortColumnChanged(CompanySortColumn value) => Refilter();
    partial void OnSortDescendingChanged(bool value) => Refilter();
    partial void OnSelectedItemChanged(object? value) => OnPropertyChanged(nameof(Selected));

    // ---- loading

    /// <summary>The data changed elsewhere: reload without the loading overlay.</summary>
    public Task RefreshAsync() => LoadAsync(quiet: true);

    public async Task LoadAsync(bool quiet = false)
    {
        IsLoading = !quiet;
        try
        {
            _all = await _core.ListCompaniesAsync();
            LoadError = "";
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
        Refilter();
    }

    /// <summary>
    /// Apply a <c>--detail</c> value: <c>manual</c> opens the "Check manually" mode; a scrape status
    /// (<c>untested</c>, <c>ok</c>, <c>unscrapable</c>, <c>paused</c>) presets the status filter; <c>selected</c>
    /// selects the first row. Unknown values are ignored.
    /// </summary>
    public void ApplyDetail(string? detail)
    {
        var value = detail?.Trim().ToLowerInvariant();
        if (string.IsNullOrEmpty(value)) return;
        if (value == "manual") IsManualMode = true;
        else if (value == "selected") SelectedItem = Companies.FirstOrDefault();
        else if (CompanyScrapeStatus.All.ToList().IndexOf(value) is var i and >= 0) StatusIndex = i + 1;
    }

    private string? StatusFilter => StatusIndex > 0 && StatusIndex <= CompanyScrapeStatus.All.Count
        ? CompanyScrapeStatus.All[StatusIndex - 1]
        : null;

    /// <summary>Rebuild both lists from the loaded rows, keeping the selection by id.</summary>
    private void Refilter()
    {
        var selectedId = Selected?.Id;
        var rows = CompanyFilter.Sort(CompanyFilter.Apply(_all, Search, StatusFilter), SortColumn, SortDescending);
        Replace(Companies, rows);
        Replace(ManualCompanies, CompanyFilter.ManualCheck(CompanyFilter.Apply(_all, Search, null)));
        SelectedItem = selectedId is { } id ? Companies.FirstOrDefault(c => c.Id == id) : null;
        OnPropertyChanged(nameof(TotalCount));
        OnPropertyChanged(nameof(CountText));
        OnPropertyChanged(nameof(ManualCount));
        OnPropertyChanged(nameof(ManualModeLabel));
        OnPropertyChanged(nameof(ShownCountText));
        OnPropertyChanged(nameof(ShowEmptyAll));
        OnPropertyChanged(nameof(ShowNoMatch));
        OnPropertyChanged(nameof(ShowList));
        OnPropertyChanged(nameof(ShowManualEmpty));
        OnPropertyChanged(nameof(ShowManualList));
        OnPropertyChanged(nameof(ManualEmptyMessage));
    }

    private void Replace(ObservableCollection<CompanyRowViewModel> target, List<CompanyRow> rows)
    {
        target.Clear();
        foreach (var row in rows) target.Add(new CompanyRowViewModel(this, row));
    }

    // ---- commands

    [RelayCommand]
    private Task ReloadAsync() => LoadAsync();

    [RelayCommand]
    private void ClearFilters()
    {
        Search = "";
        StatusIndex = 0;
    }

    /// <summary>Sort by a column ("Name", "Adapter", "Status", "LastScanned", "Open"); again flips the direction.</summary>
    [RelayCommand]
    private void SortBy(string? column)
    {
        if (!Enum.TryParse<CompanySortColumn>(column, ignoreCase: true, out var value)) return;
        if (value == SortColumn)
        {
            SortDescending = !SortDescending;
            return;
        }
        // Numbers and dates read best newest/largest first, text A to Z.
        var descending = value is CompanySortColumn.LastScanned or CompanySortColumn.Open;
        SortDescending = descending;
        SortColumn = value;
    }

    [RelayCommand]
    private async Task AddAsync()
    {
        if (ShowForm is null) return;
        var form = new CompanyFormViewModel(_core);
        if (await ShowForm(form) && form.Saved is { } saved) await AfterSaveAsync(saved.id);
    }

    [RelayCommand]
    private Task EditSelectedAsync() => Selected is { } row ? EditAsync(row) : Task.CompletedTask;

    [RelayCommand]
    private Task DeleteSelectedAsync() => Selected is { } row ? DeleteAsync(row) : Task.CompletedTask;

    internal async Task EditAsync(CompanyRowViewModel row)
    {
        if (ShowForm is null) return;
        var form = new CompanyFormViewModel(_core, row.Row);
        if (await ShowForm(form) && form.Saved is { } saved) await AfterSaveAsync(saved.id);
    }

    private async Task AfterSaveAsync(long id)
    {
        await LoadAsync();
        SelectedItem = Companies.FirstOrDefault(c => c.Id == id) ?? SelectedItem;
        await _core.RefreshStatsAsync();
    }

    public static string DeleteMessage(CompanyRow c)
    {
        var open = c.openPositions == 1 ? "1 open position" : $"{c.openPositions} open positions";
        return $"This also deletes every position of {c.name} ({open}, plus closed ones), with their comments, "
            + "documents and scores. Adding a company with the same name restores them.";
    }

    internal async Task DeleteAsync(CompanyRowViewModel row)
    {
        var c = row.Row;
        if (!await Shell.ConfirmAsync($"Delete {c.name}?", DeleteMessage(c), "Delete company and positions",
                destructive: true))
        {
            return;
        }
        try
        {
            await _core.DeleteCompanyAsync(c.id);
            if (Selected?.Id == c.id) SelectedItem = null;
            await LoadAsync();
            await _core.RefreshStatsAsync();
        }
        catch (Exception e)
        {
            _core.Report(e);
        }
    }

    internal async Task MarkCheckedAsync(CompanyRowViewModel row)
    {
        try
        {
            var saved = await _core.MarkCompanyCheckedAsync(row.Id);
            var i = _all.FindIndex(c => c.id == saved.id);
            if (i >= 0) _all[i] = saved;
            // Update the visible rows in place, so the list does not jump.
            foreach (var r in Companies.Concat(ManualCompanies).Where(r => r.Id == saved.id)) r.Row = saved;
        }
        catch (Exception e)
        {
            _core.Report(e);
        }
    }
}
