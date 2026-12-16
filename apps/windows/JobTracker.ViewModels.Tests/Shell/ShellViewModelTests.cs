using JobTracker.ViewModels;

namespace JobTracker.Tests;

public class ShellViewModelTests
{
    [Fact]
    public void PagesAreInSidebarOrderWithUniqueKeys()
    {
        Assert.Equal(Enum.GetValues<AppPage>(), AppPages.All.Select(p => p.Page));
        Assert.Equal(AppPages.All.Count, AppPages.All.Select(p => p.Key).Distinct().Count());
        Assert.Equal(AppPage.Apply, AppPages.FromKey(" Apply "));
        Assert.Null(AppPages.FromKey("nope"));
        Assert.Null(AppPages.FromKey(null));
        Assert.Equal(1, AppPage.Positions.Info().Number);
        Assert.Equal(8, AppPage.Connect.Info().Number);
        Assert.Equal(9, AppPage.Guide.Info().Number);
    }

    [Fact]
    public void EveryPageIsInOneSidebarGroup()
    {
        var shown = Enum.GetValues<AppPageGroup>().SelectMany(AppPages.InGroup).Select(p => p.Page).ToList();
        Assert.Equal(AppPages.All.Count, shown.Count);
        Assert.Equal(AppPages.All.Select(p => p.Page).Order(), shown.Order());
        Assert.Equal([AppPage.Guide, AppPage.Connect], AppPages.InGroup(AppPageGroup.Setup).Select(p => p.Page));
    }

    [Fact]
    public void AnEmptyDataFolderOpensOnTheGuide()
    {
        var empty = new CoreStats();
        var used = new CoreStats { Companies = 1 };
        Assert.Equal(AppPage.Guide, AppPages.Initial(null, "companies", empty));
        Assert.Equal(AppPage.Apply, AppPages.Initial("apply", "companies", empty));
        Assert.Equal(AppPage.Companies, AppPages.Initial(null, "companies", used));
        Assert.Equal(AppPage.Positions, AppPages.Initial(null, "", used));
        // The core did not open: nothing is known about the data folder.
        Assert.Equal(AppPage.Positions, AppPages.Initial(null, null, null));
    }

    [Fact]
    public void BadgesFollowTheStats()
    {
        var core = new FakeCoreClient();
        var shell = new ShellViewModel(core);
        int Badge(AppPage page) => shell.Entries.Single(e => e.Info.Page == page).Badge;

        Assert.Equal(1, Badge(AppPage.Positions));
        Assert.Equal(1, Badge(AppPage.Apply));
        Assert.Equal(1, Badge(AppPage.Scans));
        Assert.Equal(0, Badge(AppPage.Skills));
        Assert.False(shell.Entries.Single(e => e.Info.Page == AppPage.Skills).HasBadge);

        core.Stats = core.Stats! with { PositionsNew = 12, CapturesPending = 4 };
        Assert.Equal(12, Badge(AppPage.Positions));
        Assert.Equal(5, Badge(AppPage.Scans));
    }

    [Fact]
    public async Task ServerIndicatorAndErrorBanner()
    {
        var core = new FakeCoreClient();
        var shell = new ShellViewModel(core);
        Assert.True(shell.ServerRunning);
        Assert.Equal("Server on :47831", shell.ServerText);

        await core.StopServerAsync();
        Assert.False(shell.ServerRunning);
        Assert.Equal("Server off", shell.ServerText);

        Assert.False(shell.HasError);
        core.Report(new AppError(AppErrorKind.Invalid, "bad date"));
        Assert.True(shell.HasError);
        Assert.Equal("Invalid input", shell.ErrorTitle);
        Assert.Equal("bad date", shell.ErrorMessage);
        shell.DismissErrorCommand.Execute(null);
        Assert.False(shell.HasError);
    }

    [Fact]
    public void OpeningAndFailedStates()
    {
        var failed = new ShellViewModel(new FakeCoreClient(failing: new AppError(AppErrorKind.Failed, "database is locked")));
        Assert.False(failed.IsReady);
        Assert.True(failed.HasOpenError);
        Assert.False(failed.IsOpening);
        Assert.Contains("database is locked", failed.OpenErrorText);

        var ready = new ShellViewModel(new FakeCoreClient());
        Assert.True(ready.IsReady);
        Assert.False(ready.HasOpenError);
    }

    [Fact]
    public async Task FakeCoreFiltersLikeTheRealOne()
    {
        var core = new FakeCoreClient();
        Assert.Equal(5, (await core.ListPositionsAsync()).Count);
        Assert.Equal([1L, 4L], (await core.ListPositionsAsync(new JobTrackerCore.PositionFilter(hideApplied: true)))
            .Where(p => p.status != "rejected").Select(p => p.id).Order());
        Assert.Equal(2u, await core.CountPositionsAsync(new JobTrackerCore.PositionFilter(search: "anthropic")));
        Assert.Single(await core.ApplyQueueAsync());
        core.FailNext = new AppError(AppErrorKind.Failed, "disk full");
        await Assert.ThrowsAsync<AppError>(() => core.ListCompaniesAsync());
        Assert.Equal(3, (await core.ListCompaniesAsync()).Count);
    }
}
