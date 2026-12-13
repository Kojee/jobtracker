using JobTracker.ViewModels.Positions;

namespace JobTracker.Tests;

public class PositionsViewModelTests
{
    private static (PositionsViewModel Vm, FakeCoreClient Core, FakeShell Shell) Make(bool empty = false)
    {
        var core = new FakeCoreClient(empty);
        var shell = new FakeShell();
        var vm = new PositionsViewModel(core, shell, () => DateFormatting.Parse(Fixtures.Now)!.Value) { SearchDebounce = TimeSpan.Zero };
        return (vm, core, shell);
    }

    [Fact]
    public async Task LoadsWithDefaultFiltersAndCounts()
    {
        var (vm, core, _) = Make();
        Assert.False(vm.HasLoadedOnce);
        Assert.Equal("", vm.CountText);

        await vm.LoadAsync();

        // Open only and hide applied: the fake keeps the new and the looking position (priority order).
        Assert.Equal([1L, 4L], vm.Rows.Select(r => r.Id));
        Assert.Equal(2, vm.HiddenCount);
        Assert.Equal("2 positions · 2 hidden", vm.CountText);
        Assert.True(vm.HasLoadedOnce);
        Assert.False(vm.IsLoading);
        Assert.False(vm.ShowEmpty);
        Assert.True(vm.ShowList);
        Assert.False(vm.ShowLoadingOverlay);
        Assert.Contains("ListPositions", core.Calls);
        Assert.Contains("CountPositions", core.Calls);
        Assert.False(vm.IsDrawerOpen);
    }

    [Fact]
    public async Task FiltersReloadFromTheCore()
    {
        var (vm, core, _) = Make();
        await vm.LoadAsync();

        vm.OpenOnly = false;
        await vm.PendingReload();
        Assert.Contains(5L, vm.Rows.Select(r => r.Id)); // rejected, closed: the fake does not count it as applied
        Assert.False(vm.Options.Filter.openOnly);
        Assert.False(vm.OpenOnlyChecked);

        vm.OpenOnlyChecked = true;
        Assert.True(vm.OpenOnly);

        vm.StatusFilterIndex = 3; // Applied
        await vm.PendingReload();
        Assert.Equal("applied", vm.Options.Status);
        Assert.Equal([2L], vm.Rows.Select(r => r.Id));
        Assert.False(vm.HideTogglesApply);
        Assert.Equal("Hide (off)", vm.HideButtonText);
        Assert.Equal(0, vm.HiddenCount); // the hide toggles do nothing with a status
        Assert.Equal("1 position", vm.CountText);

        vm.StatusFilterIndex = 0;
        vm.HideApplied = false;
        await vm.PendingReload();
        Assert.Equal("Hiding 1", vm.HideButtonText);
        Assert.Equal([1L, 2L, 3L, 4L], vm.Rows.Select(r => r.Id).Order());

        vm.SortIndex = 4; // Title
        await vm.PendingReload();
        Assert.Equal("title", vm.Options.Filter.sort);
        Assert.Equal(vm.Rows.Select(r => r.Title).Order(StringComparer.OrdinalIgnoreCase), vm.Rows.Select(r => r.Title));
    }

    [Fact]
    public async Task SearchIsDebounced()
    {
        var (vm, core, _) = Make();
        await vm.LoadAsync();
        vm.SearchDebounce = TimeSpan.FromMilliseconds(80);
        var before = core.Calls.Count(c => c == "ListPositions");

        vm.SearchText = "r";
        vm.SearchText = "re";
        vm.SearchText = "research";
        Assert.Equal(before, core.Calls.Count(c => c == "ListPositions"));
        await vm.PendingSearch;

        Assert.Equal(before + 1, core.Calls.Count(c => c == "ListPositions"));
        Assert.Equal("research", vm.Options.Filter.search);
        Assert.Equal([1L], vm.Rows.Select(r => r.Id));
    }

    [Fact]
    public async Task EmptyDatabaseAndNoMatchesHaveDifferentEmptyStates()
    {
        var (empty, _, _) = Make(empty: true);
        await empty.LoadAsync();
        Assert.True(empty.ShowEmpty);
        Assert.True(empty.IsDatabaseEmpty);
        Assert.Equal("No positions yet", empty.EmptyTitle);
        Assert.Contains("/scan", empty.EmptyMessage);

        var (vm, _, _) = Make();
        await vm.LoadAsync();
        vm.SearchText = "nothing like this";
        await vm.PendingSearch;
        Assert.True(vm.ShowEmpty);
        Assert.False(vm.ShowList);
        Assert.False(vm.IsDatabaseEmpty);
        Assert.Equal("No matches", vm.EmptyTitle);
    }

    [Fact]
    public async Task LoadFailureShowsInlineAndRetryClearsIt()
    {
        var (vm, core, _) = Make();
        core.FailNext = new AppError(AppErrorKind.Failed, "database is locked");
        await vm.LoadAsync();
        Assert.True(vm.HasLoadError);
        Assert.Equal("database is locked", vm.LoadErrorMessage);
        Assert.Equal("Something went wrong", vm.LoadErrorTitle);
        Assert.Empty(vm.Rows);

        await vm.ReloadCommand.ExecuteAsync(null);
        Assert.False(vm.HasLoadError);
        Assert.Equal(2, vm.Rows.Count);

        core.FailNext = new AppError(AppErrorKind.Failed, "again");
        await vm.ReloadAsync();
        Assert.Equal(2, vm.Rows.Count); // the previous rows stay
        vm.DismissLoadErrorCommand.Execute(null);
        Assert.False(vm.HasLoadError);
    }

    [Fact]
    public async Task SelectingARowOpensTheDrawerAndReloadKeepsTheSelection()
    {
        var (vm, _, _) = Make();
        await vm.LoadAsync();

        vm.SelectedItem = vm.Rows[1];
        await vm.Idle();
        Assert.True(vm.IsDrawerOpen);
        Assert.Equal(4L, vm.Drawer.PositionId);
        Assert.Equal("Solutions Architect", vm.Drawer.Title);

        var replaced = 0;
        vm.RowsReplaced += () => replaced++;
        await vm.ReloadAsync();
        Assert.Equal(1, replaced);
        Assert.Equal(4L, vm.SelectedRow?.Id);
        Assert.Same(vm.Rows[1], vm.SelectedItem);

        vm.CloseDrawerCommand.Execute(null);
        Assert.False(vm.IsDrawerOpen);
        vm.ToggleDrawerCommand.Execute(null);
        Assert.True(vm.IsDrawerOpen);
    }

    [Fact]
    public async Task ShowPositionOpensAHiddenPositionInTheDrawer()
    {
        var (vm, _, _) = Make();
        await vm.LoadAsync();

        await vm.ShowPositionAsync(2); // applied: hidden by the default filters
        Assert.Null(vm.SelectedItem);
        Assert.True(vm.IsDrawerOpen);
        Assert.Equal(2L, vm.Drawer.PositionId);
        Assert.Equal("Software Engineer, Developer Tools", vm.Drawer.Title);
        Assert.DoesNotContain(2L, vm.Rows.Select(r => r.Id));

        // A change in the drawer brings it into the list, selected, like the macOS replace().
        vm.Drawer.NextAction = "Follow up";
        await vm.Drawer.SaveNextActionCommand.ExecuteAsync(null);
        Assert.Equal(2L, vm.Rows[0].Id);
        Assert.Same(vm.Rows[0], vm.SelectedItem);

        await vm.ShowPositionAsync(4);
        Assert.Equal(4L, vm.SelectedRow?.Id);
    }

    [Fact]
    public async Task ShowPositionOfAMissingPositionShowsNotFound()
    {
        var (vm, _, _) = Make();
        await vm.LoadAsync();
        await vm.ShowPositionAsync(999);
        Assert.True(vm.Drawer.HasLoadError);
        Assert.Equal("Position not found", vm.Drawer.LoadErrorTitle);
        Assert.False(vm.Drawer.HasDetail);
    }

    [Fact]
    public async Task DrawerChangesUpdateTheRowInPlace()
    {
        var (vm, _, _) = Make();
        await vm.LoadAsync();
        vm.SelectedItem = vm.Rows[0];
        await vm.Idle();
        var row = vm.Rows[0];

        vm.Drawer.StatusIndex = 1; // looking
        await vm.Idle();
        Assert.Equal("looking", row.Status);
        Assert.Same(row, vm.Rows[0]);
    }

    [Fact]
    public async Task DeleteRemovesTheRowAfterConfirmation()
    {
        var (vm, core, shell) = Make();
        await vm.LoadAsync();

        shell.ConfirmAnswer = false;
        await vm.DeleteCommand.ExecuteAsync(vm.Rows[0]);
        Assert.Equal(2, vm.Rows.Count);
        Assert.Single(shell.Confirmations);
        Assert.Equal("Delete position", shell.Confirmations[0].ConfirmLabel);

        shell.ConfirmAnswer = true;
        await vm.DeleteCommand.ExecuteAsync(vm.Rows[0]);
        Assert.Equal([4L], vm.Rows.Select(r => r.Id));
        Assert.DoesNotContain(core.Positions, p => p.id == 1);
        Assert.Null(vm.SelectedItem);
        Assert.True(vm.Drawer.IsEmpty);
        Assert.Equal("1 position · 2 hidden", vm.CountText);
        Assert.Contains("RefreshStats", core.Calls);
    }

    [Fact]
    public async Task DeleteFailureShowsInTheDrawer()
    {
        var (vm, core, _) = Make();
        await vm.LoadAsync();
        vm.SelectedItem = vm.Rows[0];
        await vm.Idle();
        core.FailNext = new AppError(AppErrorKind.NotFound, "position 1");
        await vm.DeleteCommand.ExecuteAsync(null);
        Assert.True(vm.Drawer.HasActionError);
        Assert.Equal(2, vm.Rows.Count);
    }

    [Fact]
    public async Task OpenPostingAndCopyLinkUseTheShell()
    {
        var (vm, _, shell) = Make();
        await vm.LoadAsync();
        vm.OpenPostingCommand.Execute(vm.Rows[0]);
        Assert.Equal([vm.Rows[0].Url], shell.Opened);
        vm.SelectedItem = vm.Rows[1];
        vm.CopyLinkCommand.Execute(null);
        Assert.Equal([vm.Rows[1].Url], shell.Clipboard);
    }

    [Fact]
    public async Task NewPositionFormCreatesAndSelects()
    {
        var (vm, core, _) = Make();
        await vm.LoadAsync();
        PositionNewForm? form = null;
        vm.NewPositionRequested += f => form = f;
        vm.NewPositionCommand.Execute(null);
        Assert.NotNull(form);

        await form!.LoadAsync();
        Assert.Equal(["Anthropic", "Ecosia", "Mistral AI"], form.CompanyNames);
        Assert.False(form.CanSave);
        form.SelectedCompanyIndex = 1;
        form.Title = "  Platform Engineer ";
        form.Url = " https://jobs.ecosia.org/o/platform ";
        Assert.True(form.CanSave);

        var detail = await form.CreateAsync();
        Assert.NotNull(detail);
        Assert.Equal("Platform Engineer", detail!.row.title);
        Assert.Equal(3L, detail.row.companyId);
        Assert.Equal("https://jobs.ecosia.org/o/platform", detail.row.url);
        Assert.Contains("RefreshStats", core.Calls);

        await vm.AddCreatedAsync(detail);
        Assert.Equal(detail.row.id, vm.Rows[0].Id);
        Assert.Same(vm.Rows[0], vm.SelectedItem);
        Assert.Equal(detail.row.id, vm.Drawer.PositionId);
        Assert.Equal("3 positions · 2 hidden", vm.CountText);
    }

    [Fact]
    public async Task NewPositionFormShowsFailures()
    {
        var core = new FakeCoreClient();
        var form = new PositionNewForm(core);
        core.FailNext = new AppError(AppErrorKind.Failed, "no companies table");
        await form.LoadAsync();
        Assert.True(form.HasError);
        Assert.Equal("no companies table", form.ErrorText);

        await form.LoadAsync();
        Assert.False(form.HasError);
        form.SelectedCompanyIndex = 0;
        form.Title = "X";
        core.FailNext = new AppError(AppErrorKind.Invalid, "url: not a web address");
        Assert.Null(await form.CreateAsync());
        Assert.Equal("url: not a web address", form.ErrorText);
        Assert.False(form.IsBusy);

        var noCompanies = new PositionNewForm(new FakeCoreClient(empty: true));
        await noCompanies.LoadAsync();
        Assert.True(noCompanies.HasNoCompanies);
        Assert.Contains("Companies page", noCompanies.ErrorText);
    }

    [Fact]
    public async Task DetailOptionOpensTheDrawer()
    {
        var (vm, _, _) = Make();
        await vm.LoadAsync();
        Assert.False(await vm.ApplyDetailAsync(null));
        Assert.False(await vm.ApplyDetailAsync("nonsense"));
        Assert.False(vm.IsDrawerOpen);

        Assert.True(await vm.ApplyDetailAsync("first"));
        Assert.Equal(1L, vm.Drawer.PositionId);
        Assert.Same(vm.Rows[0], vm.SelectedItem);

        Assert.True(await vm.ApplyDetailAsync(" 3 "));
        Assert.Equal(3L, vm.Drawer.PositionId);
        Assert.Equal("Applied AI Engineer", vm.Drawer.Title);

        Assert.True(await vm.ApplyDetailAsync("prepared"));
        Assert.Equal(1L, vm.Drawer.PositionId);
        Assert.True(vm.Drawer.ShowPrep);
    }

    [Fact]
    public async Task SwitchingPositionSavesTypedText()
    {
        var (vm, core, _) = Make();
        await vm.LoadAsync();
        vm.SelectedItem = vm.Rows[0];
        await vm.Idle();
        vm.Drawer.Notes = "Ask about the team";

        vm.SelectedItem = vm.Rows[1];
        await vm.Idle();
        Assert.Equal(4L, vm.Drawer.PositionId);
        Assert.Equal("Ask about the team", core.Details[1].notes);
    }
}

internal static class PositionsTestExtensions
{
    /// <summary>Wait for the reload a filter change started.</summary>
    public static Task PendingReload(this PositionsViewModel vm) => vm.CurrentReload;

    /// <summary>Wait for the drawer load a selection started and the save a picker started.</summary>
    public static async Task Idle(this PositionsViewModel vm)
    {
        await vm.CurrentOpen;
        await vm.Drawer.Idle();
    }

    public static Task Idle(this PositionDrawerViewModel drawer) => drawer.CurrentSave;
}
