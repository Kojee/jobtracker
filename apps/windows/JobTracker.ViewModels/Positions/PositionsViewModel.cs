using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using JobTrackerCore;

namespace JobTracker.ViewModels.Positions;

/// <summary>
/// The Positions page (macOS PositionsView): every scanned, captured and manual position, filtered and sorted by the
/// core (<see cref="PositionListOptions.Filter"/>), with the selected one's details in <see cref="Drawer"/>.
/// The search box is debounced; every other filter reloads at once. Reloads keep the selection, and the drawer
/// stays on its position even when the new filters hide it (as on macOS, where the inspector is keyed by id).
/// </summary>
public sealed partial class PositionsViewModel : ObservableObject
{
    private readonly ICoreClient _core;
    private readonly IShell _shell;
    private readonly Func<DateTimeOffset> _clock;
    private int _generation;
    private CancellationTokenSource? _searchDelay;
    private object? _selectedItem;
    private bool _replacingRows;

    public PositionsViewModel(ICoreClient core, IShell shell, Func<DateTimeOffset>? clock = null)
    {
        _core = core;
        _shell = shell;
        _clock = clock ?? (() => DateTimeOffset.Now);
        Drawer = new PositionDrawerViewModel(core, shell);
        Drawer.Changed += OnRowChanged;
        Drawer.Deleted += OnRowDeleted;
    }

    public PositionDrawerViewModel Drawer { get; }

    /// <summary>Which columns of the list fit; every row shares it.</summary>
    public PositionListLayout ListLayout { get; } = new();

    /// <summary>How long typing in the search box waits before querying. Tests set it to zero.</summary>
    public TimeSpan SearchDebounce { get; set; } = TimeSpan.FromMilliseconds(300);

    /// <summary>The debounced search reload in flight, if any (tests await it).</summary>
    public Task PendingSearch { get; private set; } = Task.CompletedTask;

    /// <summary>The last reload started by a filter change (tests await it).</summary>
    public Task CurrentReload { get; private set; } = Task.CompletedTask;

    /// <summary>The drawer load started by a selection (tests await it).</summary>
    public Task CurrentOpen { get; private set; } = Task.CompletedTask;

    /// <summary>Raised after the rows were replaced and the selection restored (the page scrolls to it).</summary>
    public event Action? RowsReplaced;

    // ---- list state

    /// <summary>The rows shown. Replaced as a whole on every reload (bind OneWay).</summary>
    [ObservableProperty]
    public partial ObservableCollection<PositionRowViewModel> Rows { get; private set; } = [];

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ShowLoadingOverlay), nameof(ShowEmpty), nameof(ShowList))]
    public partial bool IsLoading { get; private set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ShowLoadingOverlay), nameof(ShowEmpty), nameof(ShowList))]
    public partial bool HasLoadedOnce { get; private set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasLoadError), nameof(LoadErrorTitle), nameof(LoadErrorMessage))]
    public partial AppError? LoadError { get; private set; }

    public bool HasLoadError => LoadError is not null;
    public string LoadErrorTitle => LoadError?.Title ?? "";
    public string LoadErrorMessage => LoadError?.Message ?? "";

    [RelayCommand]
    private void DismissLoadError() => LoadError = null;

    /// <summary>Positions the hide toggles remove from the current query.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CountText))]
    public partial int HiddenCount { get; private set; }

    /// <summary>True when the database has no position at all (decides the empty state's wording).</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(EmptyTitle), nameof(EmptyMessage))]
    public partial bool IsDatabaseEmpty { get; private set; }

    public int ShownCount => Rows.Count;
    /// <summary>"18 positions · 22 hidden".</summary>
    public string CountText => HasLoadedOnce
        ? PositionFormatting.Plural(ShownCount, "position") + (HiddenCount > 0 ? $" · {HiddenCount} hidden" : "")
        : "";

    public bool ShowLoadingOverlay => IsLoading && !HasLoadedOnce;
    public bool ShowEmpty => HasLoadedOnce && Rows.Count == 0;
    public bool ShowList => !ShowEmpty;
    public string EmptyTitle => IsDatabaseEmpty ? "No positions yet" : "No matches";
    public string EmptyMessage => IsDatabaseEmpty
        ? "Run /scan from your agent to fetch the careers pages, or add one by hand."
        : "No positions match these filters.";

    // ---- toolbar

    public PositionListOptions Options { get; private set; } = PositionListOptions.Default;

    /// <summary>"All statuses" then every status label; index 0 is all.</summary>
    public IReadOnlyList<string> StatusFilterLabels { get; } =
        ["All statuses", .. StatusStyle.PositionStatuses.Select(s => StatusStyle.Position(s).Label)];

    public IReadOnlyList<string> SortLabels { get; } = PositionSort.All.Select(s => s.Label).ToList();

    [ObservableProperty]
    public partial int StatusFilterIndex { get; set; }

    partial void OnStatusFilterIndexChanged(int value)
    {
        var status = value >= 1 && value <= StatusStyle.PositionStatuses.Count ? StatusStyle.PositionStatuses[value - 1] : null;
        SetOptions(Options with { Status = status });
    }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(OpenOnlyChecked))]
    public partial bool OpenOnly { get; set; } = true;

    partial void OnOpenOnlyChanged(bool value) => SetOptions(Options with { OpenOnly = value });

    /// <summary><see cref="OpenOnly"/> for a ToggleButton (IsChecked is nullable).</summary>
    public bool? OpenOnlyChecked
    {
        get => OpenOnly;
        set => OpenOnly = value == true;
    }

    [ObservableProperty]
    public partial bool HideApplied { get; set; } = true;

    partial void OnHideAppliedChanged(bool value) => SetOptions(Options with { HideApplied = value });

    [ObservableProperty]
    public partial bool HideNotInterested { get; set; } = true;

    partial void OnHideNotInterestedChanged(bool value) => SetOptions(Options with { HideNotInterested = value });

    public bool HideTogglesApply => Options.HideTogglesApply;
    public string HideButtonText => !Options.HideTogglesApply
        ? "Hide (off)"
        : (HideApplied, HideNotInterested) switch
        {
            (true, true) => "Hiding 2",
            (true, false) or (false, true) => "Hiding 1",
            _ => "Hide",
        };
    public string HideToolTip => Options.HideTogglesApply
        ? "Hide applied / not interested positions"
        : "Hide applied / not interested: ignored while a status is selected";

    [ObservableProperty]
    public partial int SortIndex { get; set; }

    partial void OnSortIndexChanged(int value)
    {
        var sort = value >= 0 && value < PositionSort.All.Count ? PositionSort.All[value].Key : "priority";
        SetOptions(Options with { Sort = sort });
    }

    /// <summary>The search box. The query runs <see cref="SearchDebounce"/> after the last keystroke.</summary>
    [ObservableProperty]
    public partial string SearchText { get; set; } = "";

    partial void OnSearchTextChanged(string value)
    {
        _searchDelay?.Cancel();
        if (value == Options.Search) return;
        var cts = _searchDelay = new CancellationTokenSource();
        PendingSearch = DebounceSearchAsync(value, cts.Token);
    }

    private async Task DebounceSearchAsync(string value, CancellationToken token)
    {
        try
        {
            if (SearchDebounce > TimeSpan.Zero) await Task.Delay(SearchDebounce, token);
        }
        catch (TaskCanceledException)
        {
            return;
        }
        if (token.IsCancellationRequested) return;
        Options = Options with { Search = value };
        await ReloadAsync();
    }

    private void SetOptions(PositionListOptions options)
    {
        if (options == Options) return;
        Options = options;
        OnPropertyChanged(nameof(HideTogglesApply));
        OnPropertyChanged(nameof(HideButtonText));
        OnPropertyChanged(nameof(HideToolTip));
        CurrentReload = ReloadAsync();
    }

    // ---- selection and drawer

    /// <summary>The ListView's selected row. Selecting a row opens its drawer.</summary>
    public object? SelectedItem
    {
        get => _selectedItem;
        set
        {
            // Replacing the rows makes the ListView clear its selection: keep ours.
            if (_replacingRows || ReferenceEquals(value, _selectedItem)) return;
            _selectedItem = value;
            OnPropertyChanged();
            if (value is PositionRowViewModel row) CurrentOpen = OpenAsync(row.Id);
        }
    }

    public PositionRowViewModel? SelectedRow => _selectedItem as PositionRowViewModel;

    [ObservableProperty]
    public partial bool IsDrawerOpen { get; set; }

    [RelayCommand]
    private void ToggleDrawer() => IsDrawerOpen = !IsDrawerOpen;

    [RelayCommand]
    private void CloseDrawer() => IsDrawerOpen = false;

    /// <summary>Show a position's drawer (selection, navigation from another page, <c>--detail</c>).</summary>
    public async Task OpenAsync(long id)
    {
        IsDrawerOpen = true;
        if (Drawer.PositionId == id && (Drawer.HasDetail || Drawer.IsLoading)) return;
        await Drawer.SaveDirtyAsync();
        await Drawer.LoadAsync(id);
    }

    /// <summary>
    /// <c>IShell.ShowPosition</c>: select the position and open its drawer. When the filters hide it the list stays
    /// as it is and only the drawer shows it, like the macOS inspector.
    /// </summary>
    public async Task ShowPositionAsync(long id)
    {
        SetSelected(Rows.FirstOrDefault(r => r.Id == id));
        await OpenAsync(id);
    }

    private void SetSelected(PositionRowViewModel? row)
    {
        if (ReferenceEquals(row, _selectedItem)) return;
        _selectedItem = row;
        OnPropertyChanged(nameof(SelectedItem));
    }

    // ---- loading

    /// <summary>First load (the page calls it on navigation). Later loads keep selection and filters.</summary>
    public Task LoadAsync() => ReloadAsync();

    /// <summary>The data changed elsewhere: reload the list and the open drawer, keeping the selection and unsaved text.</summary>
    public async Task RefreshAsync()
    {
        await ReloadAsync();
        await Drawer.RefreshAsync();
    }

    [RelayCommand]
    public async Task ReloadAsync()
    {
        var generation = ++_generation;
        var options = Options;
        IsLoading = true;
        try
        {
            var rows = await _core.ListPositionsAsync(options.Filter);
            var hidden = 0;
            if (options.Hides) hidden = (int)await _core.CountPositionsAsync(options.FilterWithoutHiding) - rows.Count;
            var databaseEmpty = rows.Count == 0 && await _core.CountPositionsAsync(new PositionFilter()) == 0;
            if (generation != _generation) return;
            ReplaceRows(rows);
            HiddenCount = Math.Max(0, hidden);
            IsDatabaseEmpty = databaseEmpty;
            LoadError = null;
        }
        catch (Exception e)
        {
            if (generation != _generation) return;
            LoadError = AppError.From(e);
        }
        finally
        {
            if (generation == _generation)
            {
                HasLoadedOnce = true;
                IsLoading = false;
                OnListChanged();
            }
        }
    }

    private void ReplaceRows(IEnumerable<PositionRow> rows)
    {
        var selectedId = SelectedRow?.Id ?? Drawer.PositionId;
        var list = new ObservableCollection<PositionRowViewModel>(rows.Select(r => new PositionRowViewModel(r, _clock, ListLayout)));
        _replacingRows = true;
        try
        {
            Rows = list;
        }
        finally
        {
            _replacingRows = false;
        }
        // The previous row object is gone from the list: always tell the ListView which one is selected now.
        _selectedItem = selectedId is { } id ? list.FirstOrDefault(r => r.Id == id) : null;
        OnPropertyChanged(nameof(SelectedItem));
        RowsReplaced?.Invoke();
    }

    private void OnListChanged()
    {
        OnPropertyChanged(nameof(ShownCount));
        OnPropertyChanged(nameof(CountText));
        OnPropertyChanged(nameof(ShowEmpty));
        OnPropertyChanged(nameof(ShowList));
    }

    // ---- rows changed by the drawer or the forms

    private void OnRowChanged(PositionRow row)
    {
        var existing = Rows.FirstOrDefault(r => r.Id == row.id);
        if (existing is not null)
        {
            existing.Row = row;
        }
        else
        {
            // Not listed (shown through ShowPosition while the filters hide it): first in the list, as on macOS.
            var added = new PositionRowViewModel(row, _clock, ListLayout);
            Rows.Insert(0, added);
            OnListChanged();
            if (SelectedRow is null && Drawer.PositionId == row.id) SetSelected(added);
        }
    }

    private void OnRowDeleted(long id)
    {
        var row = Rows.FirstOrDefault(r => r.Id == id);
        if (row is not null)
        {
            Rows.Remove(row);
            OnListChanged();
        }
        if (SelectedRow?.Id == id) SetSelected(null);
    }

    /// <summary>A position created with the "New position" form: first in the list, selected, drawer open.</summary>
    public async Task AddCreatedAsync(PositionDetail detail)
    {
        var row = new PositionRowViewModel(detail.row, _clock, ListLayout);
        Rows.Insert(0, row);
        OnListChanged();
        SetSelected(row);
        await OpenAsync(detail.row.id);
    }

    // ---- commands for the page

    /// <summary>Raised by "New position" (toolbar, empty state, Ctrl+N): the page shows the dialog.</summary>
    public event Action<PositionNewForm>? NewPositionRequested;

    [RelayCommand]
    private void NewPosition() => NewPositionRequested?.Invoke(new PositionNewForm(_core));

    /// <summary>Double-click or "Open posting" on a row: the posting in the browser.</summary>
    [RelayCommand]
    private void OpenPosting(PositionRowViewModel? row)
    {
        row ??= SelectedRow;
        if (row is { HasUrl: true }) _shell.Open(row.Url);
    }

    [RelayCommand]
    private void CopyLink(PositionRowViewModel? row)
    {
        row ??= SelectedRow;
        if (row is { HasUrl: true }) _shell.CopyToClipboard(row.Url);
    }

    /// <summary>Delete (key or context menu): the selected row's drawer asks for confirmation and deletes.</summary>
    [RelayCommand]
    private async Task DeleteAsync(PositionRowViewModel? row)
    {
        row ??= SelectedRow;
        if (row is null) return;
        if (Drawer.PositionId != row.Id || !Drawer.HasDetail)
        {
            SetSelected(row);
            await OpenAsync(row.Id);
        }
        if (Drawer.PositionId == row.Id && Drawer.HasDetail) await Drawer.DeleteCommand.ExecuteAsync(null);
    }

    /// <summary>
    /// <c>--detail</c>: <c>first</c> opens the first listed position, <c>prepared</c> the first prepared one, a number
    /// that position id. Returns false for values this page does not know.
    /// </summary>
    public async Task<bool> ApplyDetailAsync(string? detail)
    {
        var value = detail?.Trim().ToLowerInvariant();
        switch (value)
        {
            case null or "":
                return false;
            case "first":
                if (Rows.FirstOrDefault() is not { } first) return false;
                await ShowPositionAsync(first.Id);
                return true;
            case "prepared":
                if (Rows.FirstOrDefault(r => r.Row.preparedAt is not null) is not { } prepared) return false;
                await ShowPositionAsync(prepared.Id);
                return true;
            default:
                if (!long.TryParse(value, out var id)) return false;
                await ShowPositionAsync(id);
                return true;
        }
    }
}
