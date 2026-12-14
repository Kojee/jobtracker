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
