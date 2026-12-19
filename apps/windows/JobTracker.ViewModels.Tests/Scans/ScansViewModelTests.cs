using JobTracker.ViewModels.Scans;
using JobTrackerCore;

namespace JobTracker.Tests;

public class ScansViewModelTests
{
    private static (ScansViewModel Vm, FakeCoreClient Core, FakeShell Shell) Make(bool empty = false)
    {
        var core = new FakeCoreClient(empty);
        var shell = new FakeShell();
        return (new ScansViewModel(core, shell), core, shell);
    }

    // ---- summary (ported from SourcesTests.swift)

    [Fact]
    public void SummaryDecodesEveryCounter()
    {
        Assert.Equal(new ScanSummary(84, 61, 19, 4, 7),
            ScanSummary.Decode("""{"companies":84,"auto":61,"needs_review":19,"errors":4,"new_positions_auto":7}"""));
    }

    [Fact]
    public void SummaryToleratesUnfinishedMalformedAndOddValues()
    {
        Assert.Equal(default, ScanSummary.Decode("{}"));
        Assert.Equal(default, ScanSummary.Decode(""));
        Assert.Equal(default, ScanSummary.Decode(null));
        Assert.Equal(default, ScanSummary.Decode("not json"));
        Assert.Equal(default, ScanSummary.Decode("[1,2]"));
        Assert.Equal(new ScanSummary(Companies: 3),
            ScanSummary.Decode("""{"companies":3,"auto":null,"errors":"two","needs_review":-1,"extra":[1]}"""));
    }

    [Fact]
    public void RunDurationAndTexts()
    {
        var run = new ScanRunViewModel(new ScanRunRow(1, "2026-11-03T07:00:00.000000Z", "2026-11-03T07:04:31.500000Z",
            """{"companies":1,"new_positions_auto":1}""", "finished", 1, 1, 0, ""));
        Assert.Equal("4m 31s", run.Duration);
        Assert.True(run.HasDuration);
        Assert.Equal("1 company", run.CompaniesText);
        Assert.True(run.HasNew);
        Assert.False(run.HasReview);
        Assert.Contains("took 4m 31s", run.TimesText);

        var interrupted = new ScanRunViewModel(Run(2, "2026-11-03T07:00:00Z", null, "interrupted"));
        Assert.Null(interrupted.Duration);
        Assert.True(interrupted.IsUnfinished);
        Assert.False(interrupted.HasDuration);
        Assert.Equal("Interrupted", interrupted.BadgeLabel);
        Assert.EndsWith("not finished", interrupted.TimesText);

        var running = new ScanRunViewModel(Run(5, "2026-11-03T07:00:00Z", null, "running") with { total = 84, done = 31 });
        Assert.Equal("31 of 84 companies", running.CompaniesText);
        Assert.Contains("31 of 84 companies so far", running.TimesText);
        Assert.Equal(StatusTone.Progress, running.BadgeTone);
        var metrics = ScanRunMetrics.Running(running.Row with { failed = 2 });
        Assert.Equal("31 of 84", metrics.Companies.Value);
        Assert.Equal("—", metrics.NewPositions.Value);
        Assert.Equal(StatusTone.Negative, metrics.Errors.Tone);

        Assert.Equal("1h 5m", ScanSummary.Duration(Run(3, "2026-11-03T07:00:00Z", "2026-11-03T08:05:10Z")));
        Assert.Null(ScanSummary.Duration(Run(4, "2026-11-03T07:00:00Z", "2026-11-03T06:00:00Z")));
    }

    private static ScanRunRow Run(long id, string started, string? finished, string status = "finished") =>
        new(id, started, finished, "{}", status, 0, 0, 0, "");

    [Fact]
    public void RunDisplayTexts()
    {
        var run = Fixtures.RunningScan;
        Assert.Equal("Scanning careers pages: 31 of 84", RunDisplay.Title(run));
        Assert.Equal(31.0 / 84.0, RunDisplay.Fraction(run)!.Value, 4);
        Assert.Equal("1 page failed", RunDisplay.Detail(run));
        var stopping = run with { kind = "details", total = 0, failed = 2, cancelRequested = true };
        Assert.Equal("Fetching descriptions · stopping", RunDisplay.Title(stopping));
        Assert.Null(RunDisplay.Fraction(stopping));
        Assert.Equal("2 downloads failed", RunDisplay.Detail(stopping));
        Assert.Null(RunDisplay.Badge("finished"));
        Assert.Equal("Stopped", RunDisplay.Badge("cancelled")?.Label);
    }

    [Fact]
    public async Task ScanNowStartsARunShowsItsProgressAndStops()
    {
        var (vm, core, _) = Make();
        await vm.LoadAsync();
        Assert.False(vm.HasActiveRuns);
        Assert.True(vm.ScanNowCommand.CanExecute(null));

        await vm.ScanNowCommand.ExecuteAsync(null);
        var active = Assert.Single(vm.ActiveRuns);
        Assert.Equal("scan", active.Kind);
        Assert.True(vm.IsScanning);
        Assert.False(vm.ScanNowCommand.CanExecute(null));
        Assert.True(vm.FetchDescriptionsCommand.CanExecute(null));
        Assert.Equal(100.0 * 31 / 84, active.Progress, 3);

        // Progress reported by the core moves the same row.
        core.Active[0] = core.Active[0] with { done = 60 };
        await vm.RefreshAsync();
        Assert.Same(active, Assert.Single(vm.ActiveRuns));
        Assert.Equal(100.0 * 60 / 84, active.Progress, 3);

        await active.StopCommand.ExecuteAsync(null);
        Assert.False(active.CanStop);
        Assert.EndsWith("stopping", active.Title);

        // The run ended: the banner goes and the button comes back.
        core.Active.Clear();
        await vm.RefreshAsync();
        Assert.False(vm.HasActiveRuns);
        Assert.True(vm.ScanNowCommand.CanExecute(null));
    }

    [Fact]
    public async Task FetchDescriptionsStartsADetailsRunAndAStartErrorShows()
    {
        var (vm, core, _) = Make();
        await vm.LoadAsync();
        await vm.FetchDescriptionsCommand.ExecuteAsync(null);
        Assert.True(vm.IsFetchingDetails);
        Assert.False(vm.IsScanning);

        core.FailNext = new AppError(AppErrorKind.Failed, "boom");
        await vm.ScanNowCommand.ExecuteAsync(null);
        Assert.True(vm.HasActionError);
        vm.DismissActionErrorCommand.Execute(null);
        Assert.False(vm.HasActionError);
    }

    [Fact]
    public void SnapshotStatusesHaveLabelsAndTones()
    {
        Assert.Equal("Needs review", SnapshotStatusStyle.Label("needs_review"));
        Assert.Equal("Read by agent", SnapshotStatusStyle.Label("legible"));
        Assert.Equal(StatusTone.Negative, SnapshotStatusStyle.Style("error").Tone);
        Assert.Equal(StatusTone.Positive, SnapshotStatusStyle.Style("auto").Tone);
        Assert.Equal("Something new", SnapshotStatusStyle.Label("something_new"));
        Assert.Equal("needs_review", SnapshotStatusStyle.All[0]);
    }

    // ---- page

    [Fact]
    public async Task LoadSelectsTheLatestRunAndShowsItsPagesToReview()
    {
        var (vm, core, _) = Make();
        await vm.LoadAsync();

        Assert.Equal([12L, 11L], vm.Runs.Select(r => r.Id));
        Assert.Equal(12, vm.SelectedRun?.Id);
        Assert.Equal("Run 12", vm.DetailTitle);
        Assert.Contains("took 4m 31s", vm.DetailSubtitle);
        Assert.Equal("needs_review", vm.StatusFilter);
        Assert.Equal("Needs review", vm.StatusOptions[vm.StatusIndex]);
        var page = Assert.Single(vm.Snapshots);
        Assert.Equal(303, page.Id);
        Assert.Equal("Needs review", page.StatusLabel);
        Assert.Equal(StatusTone.Attention, page.StatusTone);
        Assert.Equal("—", page.AdapterText);
        Assert.Equal("1 page", vm.PageCountText);
        // One query for the latest run, none for "every run" first.
        Assert.Equal(1, core.Calls.Count(c => c == "ListSnapshots"));

        Assert.Equal("84", vm.Metrics.Companies.Value);
        Assert.Equal("19", vm.Metrics.NeedsReview.Value);
        Assert.Equal(StatusTone.Attention, vm.Metrics.NeedsReview.Tone);
        Assert.Equal(StatusTone.Negative, vm.Metrics.Errors.Tone);
        Assert.Equal(StatusTone.Positive, vm.Metrics.NewPositions.Tone);
        Assert.Equal(StatusTone.Muted, vm.Metrics.Companies.Tone);

        var run = vm.Runs[0];
        Assert.Equal("84 companies", run.CompaniesText);
        Assert.Equal("7 new", run.NewText);
        Assert.Equal("19 to review", run.ReviewText);
        Assert.Equal("4 errors", run.ErrorsText);
    }

    [Fact]
    public async Task StatusFilterAndAllRuns()
    {
        var (vm, _, _) = Make();
        await vm.LoadAsync();

        vm.StatusIndex = 0;
        Assert.Null(vm.StatusFilter);
        Assert.Equal(4, vm.Snapshots.Count);
        Assert.Equal("4 pages", vm.PageCountText);

        vm.StatusIndex = 1 + SnapshotStatusStyle.All.ToList().IndexOf("error");
        var error = Assert.Single(vm.Snapshots);
        Assert.True(error.HasError);
        Assert.Contains("Cloudflare", error.Error);

        vm.ShowAllRunsCommand.Execute(null);
        Assert.Null(vm.SelectedRun);
        Assert.True(vm.HasNoSelectedRun);
        Assert.Equal("All runs", vm.DetailTitle);
        Assert.Equal("0", vm.Metrics.Companies.Value);
        Assert.Single(vm.Snapshots);
    }

    [Fact]
    public async Task EmptyFilterOffersAllStatuses()
    {
        var (vm, _, _) = Make();
        await vm.LoadAsync();
        vm.StatusIndex = 1 + SnapshotStatusStyle.All.ToList().IndexOf("superseded");
        Assert.True(vm.ShowSnapshotsEmpty);
        Assert.False(vm.ShowSnapshotList);
        Assert.Equal("No pages", vm.SnapshotsEmptyTitle);
        Assert.Equal("Show all statuses", vm.SnapshotsEmptyAction);

        vm.ShowAllStatusesCommand.Execute(null);
        Assert.Equal(0, vm.StatusIndex);
        Assert.Equal(4, vm.Snapshots.Count);
        Assert.Equal("", vm.SnapshotsEmptyAction);

        // Run 11 has no saved pages: with "needs review" that reads "Nothing to review".
        vm.StatusIndex = 1;
        vm.SelectedItem = vm.Runs[1];
        Assert.True(vm.ShowSnapshotsEmpty);
        Assert.Equal("Nothing to review", vm.SnapshotsEmptyTitle);
    }

    [Fact]
    public async Task ErrorExpandsAndCopies()
    {
        var (vm, _, shell) = Make();
        await vm.LoadAsync();
        await vm.ApplyDetailAsync("error");
        var error = Assert.Single(vm.Snapshots);
        Assert.True(error.IsErrorExpanded);
        Assert.Equal(0, error.ErrorMaxLines);
        error.ToggleErrorCommand.Execute(null);
        Assert.Equal(2, error.ErrorMaxLines);
        Assert.Equal("Show the full error", error.ExpandLabel);
        error.CopyErrorCommand.Execute(null);
        Assert.Equal([error.Error], shell.Clipboard);
    }

    [Fact]
    public async Task DetailValues()
    {
        var (vm, _, _) = Make();
        await vm.LoadAsync();
        await vm.ApplyDetailAsync("previous");
        Assert.Equal(11, vm.SelectedRun?.Id);
        Assert.Null(vm.StatusFilter);
        await vm.ApplyDetailAsync("all-runs");
        Assert.Null(vm.SelectedRun);
        await vm.ApplyDetailAsync("auto");
        Assert.Equal("auto", vm.StatusFilter);
        Assert.Equal(2, vm.Snapshots.Count);
        await vm.ApplyDetailAsync("unknown-value");
        Assert.Equal("auto", vm.StatusFilter);
    }

    [Fact]
    public async Task ReloadKeepsTheSelectionOrAllRuns()
    {
        var (vm, _, _) = Make();
        await vm.LoadAsync();
        vm.SelectedItem = vm.Runs[1];
        await vm.ReloadCommand.ExecuteAsync(null);
        Assert.Equal(11, vm.SelectedRun?.Id);

        vm.ShowAllRunsCommand.Execute(null);
        await vm.ReloadCommand.ExecuteAsync(null);
        Assert.Null(vm.SelectedRun);
    }

    [Fact]
    public async Task RunsFailureIsShownInline()
    {
        var (vm, core, _) = Make();
        core.FailNext = new AppError(AppErrorKind.Failed, "database is locked");
        await vm.LoadAsync();
        Assert.True(vm.HasRunsError);
        Assert.Equal("database is locked", vm.RunsError);
        Assert.False(vm.ShowEmpty);
        Assert.Empty(vm.Snapshots);
        Assert.DoesNotContain("ListSnapshots", core.Calls);
        // Captures still loaded.
        Assert.Equal(2, vm.Captures.Count);

        await vm.ReloadCommand.ExecuteAsync(null);
        Assert.False(vm.HasRunsError);
        Assert.Single(vm.Snapshots);
    }

    [Fact]
    public async Task SnapshotFailureIsShownInline()
    {
        var (vm, core, _) = Make();
        await vm.LoadAsync();
        core.FailNext = new AppError(AppErrorKind.Failed, "snapshot table missing");
        vm.StatusIndex = 0;
        Assert.True(vm.HasSnapshotsError);
        Assert.False(vm.ShowSnapshotsEmpty);
        await vm.ReloadSnapshotsCommand.ExecuteAsync(null);
        Assert.False(vm.HasSnapshotsError);
        Assert.Equal(4, vm.Snapshots.Count);
    }

    // ---- captures

    [Fact]
    public async Task PendingCapturesShowAndDelete()
    {
        var (vm, core, shell) = Make();
        await vm.LoadAsync();
        Assert.Equal("2", vm.CapturesCountText);
        Assert.True(vm.ShowCaptureList);
        var untitled = vm.Captures.Single(c => c.Id == 42);
        Assert.Equal("https://www.linkedin.com/jobs/view/4012345678", untitled.TitleText);
        Assert.Equal("—", untitled.CompanyText);
        Assert.False(untitled.HasCompany);
        Assert.Equal("Ecosia", vm.Captures.Single(c => c.Id == 41).CompanyText);

        untitled.OpenCommand.Execute(null);
        Assert.Equal([untitled.Url], shell.Opened);

        await untitled.DeleteCommand.ExecuteAsync(null);
        Assert.Contains("DeleteCapture", core.Calls);
        Assert.Contains("RefreshStats", core.Calls);
        Assert.Equal("1", vm.CapturesCountText);

        core.FailNext = new AppError(AppErrorKind.NotFound, "capture 41");
        await vm.Captures[0].DeleteCommand.ExecuteAsync(null);
        Assert.Equal("capture 41", core.LastError?.Message);
        Assert.Single(vm.Captures);

        await vm.Captures[0].DeleteCommand.ExecuteAsync(null);
        Assert.True(vm.ShowCapturesEmpty);
        Assert.False(vm.ShowCaptureList);
    }

    [Fact]
    public async Task AgentCommandsAreCopied()
    {
        var (vm, _, shell) = Make();
        await vm.LoadAsync();
        vm.CopyAgentCommandCommand.Execute(ScansViewModel.ScanCommandText);
        vm.CopyAgentCommandCommand.Execute(ScansViewModel.MatchCommandText);
        vm.CopyAgentCommandCommand.Execute(" ");
        Assert.Equal(["/scan", "/match"], shell.Clipboard);
    }

    // ---- real core

    [Fact]
    public async Task RealCoreFreshDatabaseHasNoScansAndNoCaptures()
    {
        await using var data = await TempData.OpenAsync();
        var vm = new ScansViewModel(data.Core, new FakeShell());
        await vm.LoadAsync();
        Assert.False(vm.HasRunsError);
        Assert.True(vm.ShowEmpty);
        Assert.False(vm.ShowContent);
        Assert.Null(vm.SelectedRun);
        Assert.False(vm.HasCapturesError);
        Assert.True(vm.ShowCapturesEmpty);
        Assert.Equal("0", vm.CapturesCountText);
    }
}
