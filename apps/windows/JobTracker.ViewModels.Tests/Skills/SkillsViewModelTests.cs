using JobTracker.ViewModels.Skills;
using JobTrackerCore;

namespace JobTracker.Tests;

public class SkillsViewModelTests
{
    private static SkillRow Skill(long id, string name, string category = "language", string[]? aliases = null,
        string level = "unknown", uint positions = 0, uint required = 0, uint goodFit = 0) =>
        new(id, name, category, [.. aliases ?? []], level, false, positions, required, goodFit);

    private static readonly List<SkillRow> Sample =
    [
        Skill(1, "Rust", level: "known", positions: 30, required: 20, goodFit: 12),
        Skill(2, "Kubernetes", category: "infra", aliases: ["k8s"], positions: 25, required: 5, goodFit: 15),
        Skill(3, "Terraform", category: "infra", level: "learning", positions: 25, required: 10, goodFit: 3),
        Skill(4, "Go", positions: 25, required: 12, goodFit: 2),
        Skill(5, "PyTorch", category: "ai_ml", aliases: ["torch"], positions: 8, required: 8, goodFit: 8),
    ];

    private static (SkillsViewModel Vm, FakeCoreClient Core) Make()
    {
        var core = new FakeCoreClient();
        return (new SkillsViewModel(core), core);
    }

    private static List<string> Names(IEnumerable<SkillRowViewModel> rows) => rows.Select(r => r.Name).ToList();

    // ---- query (ported from SourcesTests.swift)

    [Fact]
    public void DefaultQueryShowsUnknownOnlyByPositionsThenName()
    {
        Assert.Equal(["Go", "Kubernetes", "PyTorch"], new SkillsQuery().Apply(Sample).Select(s => s.name));
    }

    [Fact]
    public void AllLevelsSortedByPositionsDescWithNameTieBreak()
    {
        Assert.Equal(["Rust", "Go", "Kubernetes", "Terraform", "PyTorch"],
            new SkillsQuery(UnknownOnly: false).Apply(Sample).Select(s => s.name));
    }

    [Fact]
    public void SearchMatchesAliasesCaseInsensitively()
    {
        Assert.Equal([2L], new SkillsQuery("K8S", UnknownOnly: false).Apply(Sample).Select(s => s.id));
        Assert.Equal([5L], new SkillsQuery("torch").Apply(Sample).Select(s => s.id));
        Assert.Equal([1L], new SkillsQuery("  rust ", UnknownOnly: false).Apply(Sample).Select(s => s.id));
    }

    [Fact]
    public void CategoryFilter()
    {
        Assert.Equal(["Kubernetes", "Terraform"],
            new SkillsQuery(Category: "infra", UnknownOnly: false).Apply(Sample).Select(s => s.name));
        Assert.Equal(["Kubernetes"], new SkillsQuery(Category: "infra").Apply(Sample).Select(s => s.name));
    }

    [Fact]
    public void ColumnSortThenFallbacks()
    {
        var all = new SkillsQuery(UnknownOnly: false);
        Assert.Equal(["Kubernetes", "Rust", "PyTorch", "Terraform", "Go"],
            all.Apply(Sample, SkillSortColumn.GoodFit, descending: true).Select(s => s.name));
        Assert.Equal(["Kubernetes", "PyTorch", "Terraform", "Go", "Rust"],
            all.Apply(Sample, SkillSortColumn.Required, descending: false).Select(s => s.name));
        Assert.Equal(["Go", "Kubernetes", "PyTorch", "Rust", "Terraform"],
            all.Apply(Sample, SkillSortColumn.Name, descending: false).Select(s => s.name));
    }

    [Fact]
    public void CategoriesBiggestGapAndLabels()
    {
        Assert.Equal(["ai_ml", "infra", "language"], SkillsQuery.Categories(Sample));
        Assert.Equal("Go", SkillsQuery.BiggestGap(Sample)?.name);
        Assert.Null(SkillsQuery.BiggestGap([Skill(1, "Rust", level: "known", positions: 3)]));
        Assert.Equal("ai/ml", SkillsQuery.CategoryDisplay("ai_ml"));
        Assert.Equal(["unknown", "learning", "known"], SkillLevelOption.All);
        Assert.Equal("Don't know", SkillLevelOption.Label("unknown"));
        Assert.Equal("Know", SkillLevelOption.Label("known"));
        Assert.Equal("Expert level", SkillLevelOption.Label("expert_level"));
        Assert.Equal(StatusTone.Positive, SkillLevelOption.Tone("known"));
    }

    [Fact]
    public void PercentRoundsLikeTheMacApp()
    {
        Assert.Equal("0%", SkillRowViewModel.Percent(3, 0));
        Assert.Equal("50%", SkillRowViewModel.Percent(2, 4));
        Assert.Equal("33%", SkillRowViewModel.Percent(1, 3));
        Assert.Equal("67%", SkillRowViewModel.Percent(2, 3));
    }

    // ---- page

    [Fact]
    public async Task LoadShowsTilesAndTheUnknownSkillsRanked()
    {
        var (vm, core) = Make();
        await vm.LoadAsync();

        Assert.True(vm.ShowAnalysis);
        Assert.False(vm.IsEmptyAnalysis);
        Assert.False(vm.IsLoading);
        Assert.Equal("4", vm.PositionsAnalysedText);
        Assert.Equal("4 distinct skills", vm.DistinctSkillsText);
        Assert.Equal("3", vm.GoodFitPositionsText);
        Assert.Equal("70+", vm.GoodFitScoreText);
        Assert.True(vm.HasBiggestGap);
        Assert.Equal("Kubernetes", vm.BiggestGapText);
        Assert.Equal("in 50% of positions", vm.BiggestGapDetail);

        Assert.Equal(["Kubernetes", "PyTorch"], Names(vm.Rows));
        Assert.Equal("2 skills", vm.CountText);
        var k8s = vm.Rows[0];
        Assert.Equal("1", k8s.RankText);
        Assert.Equal("k8s", k8s.AliasesText);
        Assert.Equal("Also known as: k8s", k8s.NameToolTip);
        Assert.Equal("infra", k8s.CategoryDisplay);
        Assert.Equal(0, k8s.LevelIndex);
        Assert.Equal("Don't know", k8s.LevelLabel);
        Assert.False(k8s.IsLevelSetByUser);
        Assert.Equal(66.7, k8s.BarValue); // 2 of the top skill's 3
        Assert.Equal("50%", k8s.PercentText);
        Assert.Equal("Positions with match score 70+ asking for Kubernetes", k8s.GoodFitToolTip);
        Assert.Equal("ai/ml", vm.Rows[1].CategoryDisplay);

        Assert.Equal(["All categories", "ai/ml", "infra", "language"], vm.CategoryOptions);
        Assert.Equal("Positions ↓", vm.PositionsHeader);
        Assert.Contains("Skills", core.Calls);
    }

    [Fact]
    public async Task FiltersAndSort()
    {
        var (vm, _) = Make();
        await vm.LoadAsync();

        vm.CategoryIndex = vm.CategoryOptions.IndexOf("infra");
        Assert.Equal(["Kubernetes"], Names(vm.Rows));

        vm.UnknownOnly = false;
        Assert.Equal(["Kubernetes", "Terraform"], Names(vm.Rows));

        vm.CategoryIndex = 0;
        Assert.Equal(["Rust", "Kubernetes", "Terraform", "PyTorch"], Names(vm.Rows));
        Assert.Equal("4", vm.Rows[^1].RankText);

        vm.SortByCommand.Execute("Name");
        Assert.Equal(["Kubernetes", "PyTorch", "Rust", "Terraform"], Names(vm.Rows));
        Assert.Equal("Skill ↑", vm.NameHeader);
        vm.SortByCommand.Execute("Name");
        Assert.Equal("Terraform", vm.Rows[0].Name);

        vm.SortByCommand.Execute("Required");
        Assert.Equal("Rust", vm.Rows[0].Name);

        vm.Search = "TORCH";
        Assert.Equal(["PyTorch"], Names(vm.Rows));

        // The control reports -1 while its items change: every category.
        vm.Search = "";
        vm.CategoryIndex = -1;
        Assert.Equal(4, vm.Rows.Count);
    }

    [Fact]
    public async Task NoMatchOffersToClearFilters()
    {
        var (vm, _) = Make();
        await vm.LoadAsync();
        vm.Search = "cobol";
        Assert.True(vm.ShowNoMatch);
        Assert.False(vm.ShowList);
        Assert.StartsWith("You may already know", vm.NoMatchMessage);

        vm.ClearFiltersCommand.Execute(null);
        Assert.False(vm.UnknownOnly);
        Assert.Equal("", vm.Search);
        Assert.Equal(4, vm.Rows.Count);
        Assert.True(vm.ShowList);
    }

    [Fact]
    public async Task ChangingALevelKeepsTheCountsAndLeavesTheUnknownList()
    {
        var (vm, core) = Make();
        await vm.LoadAsync();

        vm.Rows[0].LevelIndex = SkillLevelOption.All.ToList().IndexOf("known");

        Assert.Contains("SetSkillLevel", core.Calls);
        Assert.Equal("known", core.SkillRows.Single(s => s.id == 2).level);
        Assert.Equal(["PyTorch"], Names(vm.Rows));
        Assert.Equal("PyTorch", vm.BiggestGapText);

        vm.UnknownOnly = false;
        var k8s = vm.Rows.Single(r => r.Name == "Kubernetes");
        Assert.Equal("known", k8s.Level);
        Assert.True(k8s.IsLevelSetByUser);
        Assert.Equal("Set by you: /skills keeps it", k8s.LevelToolTip);
        Assert.Equal("2", k8s.PositionsText);
        Assert.Equal(2, k8s.LevelIndex);
    }

    [Fact]
    public async Task ChangingALevelWithEveryLevelShownKeepsTheRow()
    {
        var (vm, core) = Make();
        await vm.LoadAsync();
        vm.UnknownOnly = false;
        var rust = vm.Rows.Single(r => r.Name == "Rust");
        rust.LevelIndex = 1;
        Assert.Same(rust, vm.Rows.Single(r => r.Name == "Rust"));
        Assert.Equal("learning", rust.Level);
        Assert.Equal("Learning", rust.LevelLabel);

        // Same level, or -1 from the control: no call.
        var calls = core.Calls.Count;
        rust.LevelIndex = 1;
        rust.LevelIndex = -1;
        Assert.Equal(calls, core.Calls.Count);
    }

    [Fact]
    public async Task LevelFailureRestoresTheSelectorAndReports()
    {
        var (vm, core) = Make();
        await vm.LoadAsync();
        var k8s = vm.Rows[0];
        core.FailNext = new AppError(AppErrorKind.NotFound, "skill 2");
        k8s.LevelIndex = 2;
        Assert.Equal("skill 2", core.LastError?.Message);
        Assert.Equal(0, k8s.LevelIndex);
        Assert.Equal("unknown", k8s.Level);
        Assert.Equal(2, vm.Rows.Count);
    }

    [Fact]
    public async Task IncludeClosedReloads()
    {
        var (vm, core) = Make();
        await vm.LoadAsync();
        vm.IncludeClosed = true;
        Assert.Equal(2, core.Calls.Count(c => c == "Skills"));
    }

    [Fact]
    public async Task LoadFailureIsShownInline()
    {
        var (vm, core) = Make();
        core.FailNext = new AppError(AppErrorKind.Failed, "database is locked");
        await vm.LoadAsync();
        Assert.True(vm.HasLoadError);
        Assert.False(vm.ShowAnalysis);
        Assert.False(vm.IsEmptyAnalysis);
        Assert.Equal("–", vm.PositionsAnalysedText);

        await vm.ReloadCommand.ExecuteAsync(null);
        Assert.False(vm.HasLoadError);
        Assert.True(vm.ShowAnalysis);
    }

    [Fact]
    public async Task DetailValues()
    {
        var (vm, core) = Make();
        await vm.LoadAsync();
        await vm.ApplyDetailAsync("infra");
        Assert.False(vm.UnknownOnly);
        Assert.Equal(["Kubernetes", "Terraform"], Names(vm.Rows));

        await vm.ApplyDetailAsync("closed");
        Assert.True(vm.IncludeClosed);
        Assert.True(core.Calls.Count(c => c == "Skills") >= 2);
        // The category survives the reload.
        Assert.Equal(["Kubernetes", "Terraform"], Names(vm.Rows));

        vm.CategoryIndex = 0;
        vm.UnknownOnly = true;
        await vm.ApplyDetailAsync("all");
        Assert.Equal(4, vm.Rows.Count);
    }

    [Fact]
    public async Task RealCoreFreshDatabaseHasNothingAnalysed()
    {
        await using var data = await TempData.OpenAsync();
        var vm = new SkillsViewModel(data.Core);
        await vm.LoadAsync();
        Assert.False(vm.HasLoadError);
        Assert.True(vm.IsEmptyAnalysis);
        Assert.False(vm.ShowAnalysis);
        Assert.False(vm.ShowNoMatch);
        Assert.Empty(vm.Rows);
        Assert.False(vm.HasBiggestGap);

        vm.IncludeClosed = true;
        await vm.LoadAsync();
        Assert.True(vm.IsEmptyAnalysis);
    }
}
