using JobTracker.ViewModels.Connect;
using JobTracker.ViewModels.Guide;

namespace JobTracker.Tests;

public sealed class GuideViewModelTests : IDisposable
{
    private const string PluginDir = @"C:\Users\Ada Lovelace\AppData\Local\JobTracker\plugin";
    private readonly string _dir = Path.Combine(Path.GetTempPath(), "jobtracker-tests", Guid.NewGuid().ToString("N"));

    private string SettingsPath => Path.Combine(_dir, "settings.json");

    public void Dispose()
    {
        if (Directory.Exists(_dir)) Directory.Delete(_dir, recursive: true);
    }

    private (GuideViewModel Vm, FakeCoreClient Core, FakeShell Shell) Make(bool empty = false, bool packaged = false)
    {
        var core = new FakeCoreClient(empty);
        if (empty)
        {
            core.Stats = new CoreStats();
            core.CurrentProfile = Fixtures.Profile with
            {
                cvFile = "", preferences = "", filterKeywords = [], filterLocations = [], filterExcludeKeywords = [],
                profileExtractedAt = null,
            };
        }
        var shell = new FakeShell();
        var vm = new GuideViewModel(core, shell, new AppInfo { PluginDirectory = PluginDir, IsPackaged = packaged },
            AppSettings.Load(SettingsPath));
        return (vm, core, shell);
    }

    private static GuideRowViewModel Row(GuideViewModel vm, GuideStep step) =>
        vm.InstallRows.Concat(vm.ConnectRows).Concat(vm.FirstRunRows).Single(r => r.Step == step);

    private static GuideAction Action(GuideRowViewModel row, string label) => row.Actions.Single(a => a.Label == label);

    [Fact]
    public void EveryStepHasOneRowInItsGroupAndInOrder()
    {
        var (vm, _, _) = Make();
        var rows = vm.InstallRows.Concat(vm.ConnectRows).Concat(vm.FirstRunRows).ToList();
        Assert.Equal(GuideChecklist.Steps, rows.Select(r => r.Step));
        Assert.All(vm.InstallRows, r => Assert.Equal(GuideGroup.Install, GuideChecklist.Group(r.Step)));
        Assert.All(vm.ConnectRows, r => Assert.Equal(GuideGroup.Connect, GuideChecklist.Group(r.Step)));
        Assert.All(vm.FirstRunRows, r => Assert.Equal(GuideGroup.FirstRun, GuideChecklist.Group(r.Step)));
        Assert.All(rows, r => Assert.False(string.IsNullOrEmpty(r.Title) || string.IsNullOrEmpty(r.Detail), r.Step.ToString()));
    }

    [Fact]
    public async Task AUsedDataFolderTicksItsSteps()
    {
        var (vm, _, _) = Make();
        await vm.LoadAsync();

        Assert.True(vm.IsComplete);
        Assert.Equal("All 9 steps done. You are set up.", vm.ProgressText);
        Assert.Equal(vm.RequiredCount, vm.DoneCount);
        Assert.Equal("Done", vm.FirstRunSummary);
        Assert.Equal(StatusTone.Positive, vm.FirstRunTone);
        Assert.Equal("base.tex uploaded. It is also the editable base CV.", Row(vm, GuideStep.UploadCv).Detail);
        Assert.StartsWith("3 companies so far.", Row(vm, GuideStep.Companies).Detail);
        Assert.Equal("The local server is running on port 47831", Row(vm, GuideStep.Server).Title);
        Assert.Equal("Upload your CV, done", Row(vm, GuideStep.UploadCv).AccessibleTitle);
        Assert.DoesNotContain(vm.FirstRunRows, r => r.HasBadge);

        // An agent has written to the tracker: nothing to tick by hand, and the commands are folded away.
        var agent = Row(vm, GuideStep.Agent);
        Assert.Equal("It has already written to the tracker.", agent.Detail);
        Assert.False(Action(agent, "Mark as done").IsVisible);
        Assert.False(vm.ShowCommands);
        Action(agent, "Show the commands").Command.Execute(null);
        Assert.True(vm.ShowCommands);
        Assert.True(Action(agent, "Hide the commands").IsVisible);
    }

    [Fact]
    public async Task AFreshInstallPointsAtTheAgentAndRemembersTheTick()
    {
        var (vm, core, _) = Make(empty: true);
        core.CurrentProfile = core.CurrentProfile with { cvFile = @"cv\Ada.pdf" };
        var row = Row(vm, GuideStep.Agent);
        Assert.Equal("Next", row.BadgeLabel);
        Assert.Equal(StatusTone.Info, row.BadgeTone);
        Assert.Equal("Optional", Row(vm, GuideStep.ScanFilters).BadgeLabel);
        Assert.Equal("", Row(vm, GuideStep.Companies).BadgeLabel);
        Assert.True(vm.ShowCommands);
        Assert.False(Action(row, "Show the commands").IsVisible);

        Action(row, "Mark as done").Command.Execute(null);
        Assert.Equal("Your agent is connected", row.Title);
        Assert.True(row.IsDone);
        Assert.Equal("Mark as not done", row.Actions[0].Label);
        Assert.False(vm.ShowCommands);
        Assert.Equal("Next", Row(vm, GuideStep.UploadCv).BadgeLabel);
        Assert.True(AppSettings.Load(SettingsPath).GuideAgentConfirmed);

        await vm.LoadAsync();
        Assert.StartsWith("Ada.pdf uploaded. It is not LaTeX", Row(vm, GuideStep.UploadCv).Detail);
        Assert.EndsWith("upload a .tex file first.", Row(vm, GuideStep.Prepare).Detail);
    }

    [Fact]
    public async Task StartingTheServerTicksTheStep()
    {
        var (vm, core, shell) = Make();
        await core.StopServerAsync();
        await vm.LoadAsync();
        var row = Row(vm, GuideStep.Server);
        Assert.Equal("Needs attention", row.BadgeLabel);
        Assert.Equal("0 of 1", vm.InstallSummary);
        Assert.True(row.Actions.All(a => a.IsVisible));

        Action(row, "Open Connect").Command.Execute(null);
        Assert.Equal([AppPage.Connect], shell.Navigations);
        Action(row, "Start server").Command.Execute(null);
        Assert.True(row.IsDone);
        Assert.True(row.Actions.All(a => !a.IsVisible));
        Assert.Equal("Done", vm.InstallSummary);
    }

    [Fact]
    public async Task FollowsTheCoreOnlyWhileShown()
    {
        var (vm, core, _) = Make();
        await vm.LoadAsync();
        core.ServerStatus = Fixtures.ServerStatus with { running = false };
        Assert.True(Row(vm, GuideStep.Server).NeedsAttention);
        vm.Unload();
        core.ServerStatus = Fixtures.ServerStatus;
        Assert.True(Row(vm, GuideStep.Server).NeedsAttention);
    }

    [Fact]
    public async Task AFailedReadIsShownAndCanBeRetried()
    {
        var (vm, core, _) = Make();
        core.FailNext = new AppError(AppErrorKind.Failed, "disk full");
        await vm.LoadAsync();
        Assert.True(vm.HasLoadError);
        Assert.Equal("disk full", vm.LoadError);
        Assert.False(vm.IsLoading);
        await vm.RetryCommand.ExecuteAsync(null);
        Assert.False(vm.HasLoadError);
        Assert.True(vm.IsComplete);
    }

    [Fact]
    public void ButtonsCopyAndNavigate()
    {
        var (vm, core, shell) = Make();
        Action(Row(vm, GuideStep.Scan), "Copy /scan").Command.Execute(null);
        Assert.Equal("Copied /scan", vm.Connect.CopyFeedback);
        vm.ReinstallPlugin.CopyCommand.Execute(null);
        Assert.Equal(["/scan", $"claude plugin marketplace remove jobtracker\nclaude plugin marketplace add \"{PluginDir}\"\n"
            + "claude plugin install jobtracker@jobtracker"], shell.Clipboard);
        Assert.Equal(2, ConnectSnippets.PluginUpdateCommands.Split('\n').Length);

        Action(Row(vm, GuideStep.Prepare), "Open Apply").Command.Execute(null);
        vm.OpenProfileCommand.Execute(null);
        Assert.Equal([AppPage.Apply, AppPage.Profile], shell.Navigations);
        vm.ShowDataFolderCommand.Execute(null);
        Assert.Equal([core.DataDirectory], shell.Revealed);
    }

    [Fact]
    public void TheUpdateTextFollowsHowTheAppWasInstalled()
    {
        Assert.Contains("JobTracker-Setup", Make().Vm.UpdateText);
        Assert.DoesNotContain("JobTracker-Setup", Make(packaged: true).Vm.UpdateText);
    }

    [Fact]
    public async Task ARealEmptyCoreStartsTheGuide()
    {
        await using var data = await TempData.OpenAsync();
        Assert.Equal(AppPage.Guide, AppPages.Initial(null, "positions", data.Core.Stats));
        var vm = new GuideViewModel(data.Core, new FakeShell(), new AppInfo(), AppSettings.Load(SettingsPath));
        await vm.LoadAsync();
        Assert.False(vm.HasLoadError);
        Assert.Equal(0, vm.DoneCount); // the tests never start the server
        Assert.Equal(GuideStep.Server, vm.Checklist.Next);

        await data.Core.CreateCompanyAsync("Acme", "https://jobs.acme.test", "");
        await vm.LoadAsync();
        Assert.True(Row(vm, GuideStep.Companies).IsDone);
        Assert.StartsWith("1 company so far.", Row(vm, GuideStep.Companies).Detail);
        vm.Unload();
    }
}
