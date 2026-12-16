using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using JobTrackerCore;

namespace JobTracker.ViewModels.Skills;

/// <summary>
/// The Skills page (macOS SkillsView): the technologies the analysed postings ask for, most requested first, with the
/// level the user knows each one at. By default only the unknown ones: the point is what to learn next.
/// </summary>
public sealed partial class SkillsViewModel : ObservableObject
{
    private readonly ICoreClient _core;
    private SkillsSummary? _summary;
    private int _loadQuery;

    public SkillsViewModel(ICoreClient core)
    {
        _core = core;
    }

    // ---- state

    public ObservableCollection<SkillRowViewModel> Rows { get; } = [];

    /// <summary>"All categories" then the categories of the loaded skills (raw values in <see cref="_categoryValues"/>).</summary>
    public ObservableCollection<string> CategoryOptions { get; } = ["All categories"];
    private List<string> _categoryValues = [];

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ShowTilesLoading))]
    public partial bool IsLoading { get; set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasLoadError))]
    public partial string LoadError { get; set; } = "";

    public bool HasLoadError => LoadError.Length > 0;

    /// <summary>Count closed positions too (reloads).</summary>
    [ObservableProperty]
    public partial bool? IncludeClosed { get; set; } = false;

    partial void OnIncludeClosedChanged(bool? value) => _ = LoadAsync();

    [ObservableProperty]
    public partial string Search { get; set; } = "";

    [ObservableProperty]
    public partial bool UnknownOnly { get; set; } = true;

    /// <summary>Index into <see cref="CategoryOptions"/>; 0 (or -1 from the control) = every category.</summary>
    [ObservableProperty]
    public partial int CategoryIndex { get; set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(NameHeader), nameof(CategoryHeader), nameof(PositionsHeader), nameof(RequiredHeader),
        nameof(GoodFitHeader))]
    public partial SkillSortColumn SortColumn { get; set; } = SkillSortColumn.Positions;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(NameHeader), nameof(CategoryHeader), nameof(PositionsHeader), nameof(RequiredHeader),
        nameof(GoodFitHeader))]
    public partial bool SortDescending { get; set; } = true;

    partial void OnSearchChanged(string value) => Rebuild();
    partial void OnUnknownOnlyChanged(bool value) => Rebuild();
    partial void OnCategoryIndexChanged(int value) => Rebuild();
    partial void OnSortColumnChanged(SkillSortColumn value) => Rebuild();
    partial void OnSortDescendingChanged(bool value) => Rebuild();

    public SkillsQuery Query => new(Search, CategoryIndex > 0 && CategoryIndex <= _categoryValues.Count
        ? _categoryValues[CategoryIndex - 1]
        : null, UnknownOnly);

    // ---- computed

    public bool IsLoaded => _summary is not null;
    /// <summary>Nothing analysed yet: the page shows only the empty state.</summary>
    public bool IsEmptyAnalysis => _summary is { positionsAnalysed: 0 };
    public bool ShowAnalysis => _summary is { positionsAnalysed: > 0 };
    public bool ShowTilesLoading => IsLoading && _summary is null;
    public bool ShowNoMatch => ShowAnalysis && Rows.Count == 0;
    public bool ShowList => ShowAnalysis && Rows.Count > 0;

    public string PositionsAnalysedText => _summary?.positionsAnalysed.ToString() ?? "–";
    public string DistinctSkillsText => $"{_summary?.skills.Count ?? 0} distinct skills";
    public string GoodFitPositionsText => _summary?.goodFitPositions.ToString() ?? "–";
    public string GoodFitScoreText => _summary is { } s ? $"{s.goodFitScore}+" : "–";
    public bool HasBiggestGap => BiggestGap is not null;
    public string BiggestGapText => BiggestGap?.name ?? "";
    public string BiggestGapDetail => BiggestGap is { } gap
        ? $"in {SkillRowViewModel.Percent(gap.positions, _summary!.positionsAnalysed)} of positions"
        : "";

    private SkillRow? BiggestGap => _summary is { } s ? SkillsQuery.BiggestGap(s.skills) : null;

    public string CountText => Rows.Count == 1 ? "1 skill" : $"{Rows.Count} skills";
    public string NoMatchMessage => UnknownOnly ? "You may already know every requested skill in this selection." : "";

    public string NameHeader => Header("Skill", SkillSortColumn.Name);
    public string CategoryHeader => Header("Category", SkillSortColumn.Category);
    public string PositionsHeader => Header("Positions", SkillSortColumn.Positions);
    public string RequiredHeader => Header("Required", SkillSortColumn.Required);
    public string GoodFitHeader => Header("Good fit", SkillSortColumn.GoodFit);

    private string Header(string label, SkillSortColumn column) =>
        SortColumn == column ? $"{label} {(SortDescending ? "↓" : "↑")}" : label;

    // ---- loading

    /// <summary>The data changed elsewhere: reload without the loading overlay.</summary>
    public Task RefreshAsync() => LoadAsync(quiet: true);

    public async Task LoadAsync(bool quiet = false)
    {
        var query = ++_loadQuery;
        IsLoading = !quiet;
        try
        {
            var summary = await _core.SkillsAsync(IncludeClosed == true);
            if (query != _loadQuery) return;
            _summary = summary;
            LoadError = "";
            UpdateCategories();
        }
        catch (Exception e)
        {
            if (query != _loadQuery) return;
            LoadError = AppError.From(e).Message;
        }
        finally
        {
            if (query == _loadQuery) IsLoading = false;
        }
        Rebuild();
    }

    /// <summary>Replace the category list only when it changed, keeping the chosen category when it still exists.</summary>
    private void UpdateCategories()
    {
        var values = SkillsQuery.Categories(_summary?.skills ?? []);
        if (values.SequenceEqual(_categoryValues)) return;
        var current = Query.Category;
        _categoryValues = values;
        _rebuilding = true;
        try
        {
            while (CategoryOptions.Count > 1) CategoryOptions.RemoveAt(CategoryOptions.Count - 1);
            foreach (var c in values) CategoryOptions.Add(SkillsQuery.CategoryDisplay(c));
            CategoryIndex = current is null ? 0 : values.IndexOf(current) + 1;
        }
        finally
        {
            _rebuilding = false;
        }
    }

    private bool _rebuilding;

    private void Rebuild()
    {
        if (_rebuilding) return;
        var skills = _summary?.skills ?? [];
        var rows = Query.Apply(skills, SortColumn, SortDescending);
        var max = skills.Count == 0 ? 1u : Math.Max(1u, skills.Max(s => s.positions));
        Rows.Clear();
        var rank = 0;
        foreach (var row in rows)
        {
            Rows.Add(new SkillRowViewModel(this, row, ++rank, max, _summary!.positionsAnalysed, _summary.goodFitScore));
        }
        SummaryChanged();
    }

    /// <summary>Raise the computed properties (not the inputs: re-setting a TextBox's text would move its caret).</summary>
    private void SummaryChanged()
    {
        foreach (var name in (string[])[nameof(IsLoaded), nameof(IsEmptyAnalysis), nameof(ShowAnalysis), nameof(ShowTilesLoading),
                     nameof(ShowNoMatch), nameof(ShowList), nameof(PositionsAnalysedText), nameof(DistinctSkillsText),
                     nameof(GoodFitPositionsText), nameof(GoodFitScoreText), nameof(HasBiggestGap), nameof(BiggestGapText),
                     nameof(BiggestGapDetail), nameof(CountText), nameof(NoMatchMessage), nameof(Query)])
        {
            OnPropertyChanged(name);
        }
    }

    /// <summary>
    /// Apply a <c>--detail</c> value: <c>all</c> shows every level (the whole ranking), <c>closed</c> includes closed
    /// positions and every level, a category value (<c>infra</c>, <c>ai_ml</c>, ...) filters by it over every level.
    /// Unknown values are ignored.
    /// </summary>
    public async Task ApplyDetailAsync(string? detail)
    {
        var value = detail?.Trim().ToLowerInvariant();
        if (string.IsNullOrEmpty(value)) return;
        if (value == "all")
        {
            UnknownOnly = false;
        }
        else if (value == "closed")
        {
            UnknownOnly = false;
            IncludeClosed = true;
            await LoadAsync();
        }
        else if (_categoryValues.IndexOf(value) is var i and >= 0)
        {
            UnknownOnly = false;
            CategoryIndex = i + 1;
        }
    }

    // ---- commands

    [RelayCommand]
    private Task ReloadAsync() => LoadAsync();

    [RelayCommand]
    private void ClearFilters()
    {
        Search = "";
        CategoryIndex = 0;
        UnknownOnly = false;
    }

    /// <summary>Sort by a column ("Name", "Category", "Positions", "Required", "GoodFit"); again flips the direction.</summary>
    [RelayCommand]
    private void SortBy(string? column)
    {
        if (!Enum.TryParse<SkillSortColumn>(column, ignoreCase: true, out var value)) return;
        if (value == SortColumn)
        {
            SortDescending = !SortDescending;
            return;
        }
        SortDescending = value is not (SkillSortColumn.Name or SkillSortColumn.Category);
        SortColumn = value;
    }

    /// <summary>Store a level the user chose. The returned row has zero counts: keep ours, take only the level.</summary>
    internal async Task SetLevelAsync(SkillRowViewModel row, string level)
    {
        if (_summary is null || row.Level == level) return;
        try
        {
            var saved = await _core.SetSkillLevelAsync(row.Id, level);
            var skills = _summary.skills.Select(s => s.id == saved.id
                ? s with { level = saved.level, levelSetByUser = saved.levelSetByUser }
                : s).ToList();
            _summary = _summary with { skills = skills };
            row.Row = skills.First(s => s.id == saved.id);
            // With "Unknown only" a skill now known leaves the list, as on macOS.
            if (!Query.Filter([row.Row]).Any()) Rebuild();
            else SummaryChanged();
        }
        catch (Exception e)
        {
            row.ResetLevelIndex();
            _core.Report(e);
        }
    }
}
