using JobTracker.ViewModels.Companies;

namespace JobTracker.Tests;

public class CompaniesViewModelTests
{
    private static (CompaniesViewModel Vm, FakeCoreClient Core, FakeShell Shell) Make(bool empty = false)
    {
        var core = new FakeCoreClient(empty);
        var shell = new FakeShell();
        var vm = new CompaniesViewModel(core, shell)
        {
            Now = () => DateTimeOffset.Parse(Fixtures.Now),
        };
        return (vm, core, shell);
    }

    private static List<string> Names(IEnumerable<CompanyRowViewModel> rows) => rows.Select(r => r.Name).ToList();

    // ---- filter helpers (ported from SourcesTests.swift)

    [Fact]
    public void FilterSearchesEveryTextFieldAndStatus()
    {
        var all = Fixtures.Companies;
        Assert.Equal(all.Count, CompanyFilter.Apply(all, "", null).Count);
        Assert.Equal(["Mistral AI"], CompanyFilter.Apply(all, "LEVER", null).Select(c => c.name));
        Assert.Equal(["Ecosia"], CompanyFilter.Apply(all, " cloudflare ", null).Select(c => c.name));
        Assert.Equal(["Ecosia"], CompanyFilter.Apply(all, "mondays", null).Select(c => c.name));
        Assert.Equal(2, CompanyFilter.Apply(all, "", "ok").Count);
        Assert.Empty(CompanyFilter.Apply(all, "", "paused"));
        Assert.Equal(["Ecosia"], CompanyFilter.ManualCheck(all).Select(c => c.name));
    }

    [Fact]
    public void UrlHelpers()
    {
        Assert.Equal("job-boards.greenhouse.io/anthropic", CompanyFilter.WithoutScheme(Fixtures.Companies[0].careersUrl));
        Assert.Equal("https://job-boards.greenhouse.io/anthropic", CompanyFilter.OpenableUrl(Fixtures.Companies[0]));
        Assert.Equal("https://x.example", CompanyFilter.OpenableUrl(Fixtures.Companies[0] with { careersUrl = "", website = "https://x.example" }));
        Assert.Null(CompanyFilter.OpenableUrl(Fixtures.Companies[0] with { careersUrl = "", website = "" }));
        Assert.False(CompanyFilter.IsWebAddress("jobs.example.com"));
        Assert.True(CompanyFilter.IsWebAddress(" https://jobs.example.com "));
    }

    // ---- loading and display

    [Fact]
    public async Task LoadsSortedByNameWithCounts()
    {
        var (vm, _, _) = Make();
        await vm.LoadAsync();

        Assert.True(vm.IsLoaded);
        Assert.False(vm.IsLoading);
        Assert.Equal(["Anthropic", "Ecosia", "Mistral AI"], Names(vm.Companies));
        Assert.Equal("3", vm.CountText);
        Assert.Equal("3 companies", vm.ShownCountText);
        Assert.Equal("Check manually (1)", vm.ManualModeLabel);
        Assert.True(vm.ShowList);
        Assert.False(vm.ShowEmptyAll);
        Assert.Equal("Name ↑", vm.NameHeader);

        var ecosia = vm.Companies[1];
        Assert.Equal("unscrapable", ecosia.ScrapeStatus);
        Assert.Equal("Cloudflare challenge", ecosia.ScrapeNoteText);
        Assert.Equal("—", ecosia.AdapterText);
        Assert.Equal("Never", ecosia.LastScannedText);
        Assert.True(ecosia.IsNeverScanned);
        Assert.False(ecosia.HasOpenPositions);
        Assert.True(ecosia.HasNotes);
        Assert.Equal("jobs.ecosia.org", ecosia.CareersUrlDisplay);
        var anthropic = vm.Companies[0];
        Assert.Equal("2", anthropic.OpenPositionsText);
        Assert.Equal("greenhouse", anthropic.AdapterText);
        Assert.Equal("—", anthropic.ScrapeNoteText);
    }

    [Fact]
    public async Task EmptyDatabaseShowsTheAddPrompt()
    {
        var (vm, _, _) = Make(empty: true);
        await vm.LoadAsync();
        Assert.True(vm.ShowEmptyAll);
        Assert.False(vm.ShowNoMatch);
        Assert.False(vm.ShowList);
        vm.IsManualMode = true;
        Assert.True(vm.ShowManualEmpty);
        Assert.False(vm.ShowEmptyAll);
    }

    [Fact]
    public async Task LoadFailureIsShownInlineAndRetryClearsIt()
    {
        var (vm, core, _) = Make();
        core.FailNext = new AppError(AppErrorKind.Failed, "database is locked");
        await vm.LoadAsync();
        Assert.True(vm.HasLoadError);
        Assert.Equal("database is locked", vm.LoadError);
        Assert.False(vm.ShowEmptyAll);
        Assert.Null(core.LastError);

        await vm.ReloadCommand.ExecuteAsync(null);
        Assert.False(vm.HasLoadError);
        Assert.Equal(3, vm.Companies.Count);
    }

    // ---- filters and sort

    [Fact]
    public async Task SearchAndStatusFilterAndClear()
    {
        var (vm, _, _) = Make();
        await vm.LoadAsync();

        vm.Search = "lever";
        Assert.Equal(["Mistral AI"], Names(vm.Companies));
        Assert.Equal("1 of 3 companies", vm.ShownCountText);

        vm.Search = "";
        vm.StatusIndex = 1 + CompanyScrapeStatus.All.ToList().IndexOf("ok");
        Assert.Equal(["Anthropic", "Mistral AI"], Names(vm.Companies));

        vm.StatusIndex = 1 + CompanyScrapeStatus.All.ToList().IndexOf("paused");
        Assert.Empty(vm.Companies);
        Assert.True(vm.ShowNoMatch);

        vm.ClearFiltersCommand.Execute(null);
        Assert.Equal(0, vm.StatusIndex);
        Assert.Equal(3, vm.Companies.Count);
        Assert.False(vm.ShowNoMatch);
    }

    [Fact]
    public async Task ColumnSortTogglesDirection()
    {
        var (vm, _, _) = Make();
        await vm.LoadAsync();

        vm.SortByCommand.Execute("Open");
        Assert.Equal(["Anthropic", "Mistral AI", "Ecosia"], Names(vm.Companies));
        Assert.Equal("Open ↓", vm.OpenHeader);
        Assert.Equal("Name", vm.NameHeader);

        vm.SortByCommand.Execute("Open");
        Assert.Equal(["Ecosia", "Mistral AI", "Anthropic"], Names(vm.Companies));

        vm.SortByCommand.Execute("Status");
        Assert.Equal(["Anthropic", "Mistral AI", "Ecosia"], Names(vm.Companies));

        vm.SortByCommand.Execute("LastScanned");
        Assert.Equal("Ecosia", vm.Companies[^1].Name);

        vm.SortByCommand.Execute("nonsense");
        Assert.Equal(CompanySortColumn.LastScanned, vm.SortColumn);
    }

    [Fact]
    public async Task SelectionSurvivesReloadAndFiltering()
    {
        var (vm, _, _) = Make();
        await vm.LoadAsync();
        vm.SelectedItem = vm.Companies.Single(c => c.Name == "Mistral AI");

        await vm.LoadAsync();
        Assert.Equal("Mistral AI", vm.Selected?.Name);
        vm.SortByCommand.Execute("Open");
        Assert.Equal("Mistral AI", vm.Selected?.Name);

        vm.Search = "anthropic";
        Assert.Null(vm.Selected);
        Assert.False(vm.HasSelection);
    }

    // ---- manual check

    [Fact]
    public async Task ManualModeListsUnscrapableAndMarksCheckedToday()
    {
        var (vm, core, _) = Make();
        await vm.LoadAsync();
        vm.ApplyDetail("manual");

        Assert.True(vm.IsManualMode);
        Assert.True(vm.ShowManualList);
        Assert.False(vm.ShowList);
        var ecosia = Assert.Single(vm.ManualCompanies);
        Assert.False(ecosia.IsCheckedToday);
        Assert.True(ecosia.IsNotCheckedToday);
        Assert.Equal("https://jobs.ecosia.org", ecosia.OpenableUrl);

        await ecosia.MarkCheckedCommand.ExecuteAsync(null);
        Assert.Contains("MarkCompanyChecked", core.Calls);
        Assert.True(ecosia.IsCheckedToday);
        Assert.StartsWith("Checked today", ecosia.CheckedText);
        // The full list shows the same state.
        Assert.True(vm.Companies.Single(c => c.Name == "Ecosia").IsCheckedToday);

        // Still checked after a reload (the date is stored).
        await vm.LoadAsync();
        Assert.True(vm.ManualCompanies.Single().IsCheckedToday);

        // The next day it shows when it was last checked instead.
        vm.Now = () => DateTimeOffset.Parse(Fixtures.Now).AddDays(3);
        await vm.LoadAsync();
        var row = vm.ManualCompanies.Single();
        Assert.False(row.IsCheckedToday);
        Assert.Equal("Last checked 3 days ago", row.LastCheckedText);
    }

    [Fact]
    public async Task ManualListFollowsTheSearch()
    {
        var (vm, _, _) = Make();
        await vm.LoadAsync();
        vm.IsManualMode = true;
        vm.Search = "anthropic";
        Assert.True(vm.ShowManualEmpty);
        Assert.Equal("No unscrapable company matches the search.", vm.ManualEmptyMessage);
    }

    [Fact]
    public async Task MarkCheckedFailureGoesToTheBanner()
    {
        var (vm, core, _) = Make();
        await vm.LoadAsync();
        var ecosia = vm.ManualCompanies.Single();
        core.FailNext = new AppError(AppErrorKind.NotFound, "company 3");
        await ecosia.MarkCheckedCommand.ExecuteAsync(null);
        Assert.Equal("company 3", core.LastError?.Message);
        Assert.False(ecosia.IsCheckedToday);
    }

    // ---- links

    [Fact]
    public async Task OpenAndCopyGoThroughTheShell()
    {
        var (vm, _, shell) = Make();
        await vm.LoadAsync();
        vm.Companies[0].OpenPageCommand.Execute(null);
        Assert.Equal(["https://job-boards.greenhouse.io/anthropic"], shell.Opened);
        vm.Companies[1].CopyScrapeNoteCommand.Execute(null);
        Assert.Equal(["Cloudflare challenge"], shell.Clipboard);
        vm.Companies[0].CopyScrapeNoteCommand.Execute(null); // no note: nothing copied
        Assert.Single(shell.Clipboard);
    }

    // ---- add / edit

    [Fact]
    public async Task AddThroughTheFormReloadsSelectsAndRefreshesStats()
    {
        var (vm, core, _) = Make();
        await vm.LoadAsync();
        CompanyFormViewModel? shown = null;
        vm.ShowForm = async form =>
        {
            shown = form;
            form.Name = "  Initech  ";
            form.CareersUrl = "https://initech.example/jobs";
            return await form.SaveAsync();
        };

        await vm.AddCommand.ExecuteAsync(null);

        Assert.NotNull(shown);
        Assert.False(shown!.IsEditing);
        Assert.Equal("Add company", shown.Title);
        Assert.Equal("Add", shown.PrimaryLabel);
        Assert.Equal(4, vm.Companies.Count);
        Assert.Equal("Initech", vm.Selected?.Name);
        Assert.Contains("RefreshStats", core.Calls);
    }

    [Fact]
    public async Task CancelledFormChangesNothing()
    {
        var (vm, core, _) = Make();
        await vm.LoadAsync();
        vm.ShowForm = _ => Task.FromResult(false);
        await vm.AddCommand.ExecuteAsync(null);
        Assert.DoesNotContain("CreateCompany", core.Calls);
        Assert.DoesNotContain("RefreshStats", core.Calls);
    }

    [Fact]
    public async Task EditPrefillsAndSavesStatusAndNotes()
    {
        var (vm, core, _) = Make();
        await vm.LoadAsync();
        vm.ShowForm = async form =>
        {
            Assert.True(form.IsEditing);
            Assert.Equal("Edit Ecosia", form.Title);
            Assert.Equal("Save", form.PrimaryLabel);
            Assert.Equal("https://jobs.ecosia.org", form.CareersUrl);
            Assert.Equal("Check manually on Mondays", form.Notes);
            Assert.Equal("Unscrapable", form.StatusLabels[form.StatusIndex]);
            form.StatusIndex = form.StatusValues.IndexOf("paused");
            form.Notes = "Hiring freeze";
            return await form.SaveAsync();
        };

        await vm.Companies.Single(c => c.Name == "Ecosia").EditCommand.ExecuteAsync(null);

        var saved = core.Companies.Single(c => c.id == 3);
        Assert.Equal("paused", saved.scrapeStatus);
        Assert.Equal("Hiring freeze", saved.notes);
        Assert.Equal("paused", vm.Companies.Single(c => c.Name == "Ecosia").ScrapeStatus);
    }

    [Fact]
    public void FormValidation()
    {
        var form = new CompanyFormViewModel(new FakeCoreClient());
        Assert.False(form.CanSave);
        Assert.False(form.HasNameError); // not flagged before typing

        form.Name = "Acme";
        Assert.True(form.CanSave);
        form.Name = "   ";
        Assert.True(form.HasNameError);
        Assert.False(form.CanSave);

        form.Name = "Acme";
        form.CareersUrl = "jobs.acme.example";
        Assert.True(form.HasCareersUrlError);
        Assert.False(form.CanSave);
        form.CareersUrl = "https://jobs.acme.example";
        Assert.False(form.HasCareersUrlError);
        form.Website = "ftp://acme.example";
        Assert.True(form.HasWebsiteError);
        form.Website = "";
        Assert.True(form.CanSave);
    }

    [Fact]
    public async Task FormSaveFailureStaysOpenWithTheMessage()
    {
        var core = new FakeCoreClient();
        var form = new CompanyFormViewModel(core) { Name = "Acme" };
        core.FailNext = new AppError(AppErrorKind.Invalid, "careers_url: not a URL");
        Assert.False(await form.SaveAsync());
        Assert.True(form.HasError);
        Assert.Equal("careers_url: not a URL", form.ErrorText);
        Assert.False(form.IsSaving);
        Assert.Null(form.Saved);

        Assert.True(await form.SaveAsync());
        Assert.False(form.HasError);
        Assert.Equal("Acme", form.Saved?.name);
    }

    [Fact]
    public async Task EmptyFormDoesNotSaveAndFlagsTheName()
    {
        var core = new FakeCoreClient();
        var form = new CompanyFormViewModel(core);
        Assert.False(await form.SaveAsync());
        Assert.True(form.HasNameError);
        Assert.DoesNotContain("CreateCompany", core.Calls);
    }

    [Fact]
    public void FormKeepsAnUnknownStatus()
    {
        var form = new CompanyFormViewModel(new FakeCoreClient(), Fixtures.Companies[0] with { scrapeStatus = "blocked" });
        Assert.Equal("blocked", form.StatusValues[form.StatusIndex]);
        Assert.Equal("Blocked", form.StatusLabels[form.StatusIndex]);
    }

    // ---- delete

    [Fact]
    public async Task DeleteAsksThenDeletesAndRefreshes()
    {
        var (vm, core, shell) = Make();
        await vm.LoadAsync();
        var anthropic = vm.Companies[0];
        vm.SelectedItem = anthropic;

        await anthropic.DeleteCommand.ExecuteAsync(null);

        var (title, message, confirm) = Assert.Single(shell.Confirmations);
        Assert.Equal("Delete Anthropic?", title);
        Assert.Contains("2 open positions", message);
        Assert.Equal("Delete company and positions", confirm);
        Assert.Equal(["Ecosia", "Mistral AI"], Names(vm.Companies));
        Assert.Null(vm.Selected);
        Assert.Contains("RefreshStats", core.Calls);
    }

    [Fact]
    public async Task DeclinedDeleteKeepsTheCompany()
    {
        var (vm, core, shell) = Make();
        await vm.LoadAsync();
        shell.ConfirmAnswer = false;
        vm.SelectedItem = vm.Companies[0];
        await vm.DeleteSelectedCommand.ExecuteAsync(null);
        Assert.DoesNotContain("DeleteCompany", core.Calls);
        Assert.Equal(3, vm.Companies.Count);
    }

    [Fact]
    public async Task DeleteFailureGoesToTheBanner()
    {
        var (vm, core, _) = Make();
        await vm.LoadAsync();
        core.FailNext = new AppError(AppErrorKind.Failed, "disk full");
        await vm.Companies[0].DeleteCommand.ExecuteAsync(null);
        Assert.Equal("disk full", core.LastError?.Message);
        Assert.Equal(3, vm.Companies.Count);
    }

    [Fact]
    public void DeleteMessageUsesTheSingular()
    {
        Assert.Contains("(1 open position,", CompaniesViewModel.DeleteMessage(Fixtures.Companies[1]));
    }

    [Fact]
    public async Task DetailPresetsTheStatusFilter()
    {
        var (vm, _, _) = Make();
        await vm.LoadAsync();
        vm.ApplyDetail("Unscrapable");
        Assert.Equal(["Ecosia"], Names(vm.Companies));
        vm.ApplyDetail("selected");
        Assert.Equal("Ecosia", vm.Selected?.Name);
        vm.ApplyDetail("nope");
        Assert.False(vm.IsManualMode);
    }

    // ---- real core

    [Fact]
    public async Task RealCoreCreateEditMarkCheckedDelete()
    {
        await using var data = await TempData.OpenAsync();
        var shell = new FakeShell();
        var vm = new CompaniesViewModel(data.Core, shell);
        await vm.LoadAsync();
        Assert.True(vm.ShowEmptyAll);

        vm.ShowForm = async form =>
        {
            form.Name = "Initech";
            form.CareersUrl = "https://initech.example/careers";
            form.Website = "https://initech.example";
            return await form.SaveAsync();
        };
        await vm.AddCommand.ExecuteAsync(null);
        var row = Assert.Single(vm.Companies);
        Assert.Equal("untested", row.ScrapeStatus);
        Assert.Equal(1, data.Core.Stats?.Companies);

        vm.ShowForm = async form =>
        {
            form.StatusIndex = form.StatusValues.IndexOf("unscrapable");
            form.Notes = "Login wall";
            return await form.SaveAsync();
        };
        await row.EditCommand.ExecuteAsync(null);
        row = Assert.Single(vm.ManualCompanies);
        Assert.Equal("Login wall", row.Notes);
        Assert.Equal(1, data.Core.Stats?.CompaniesUnscrapable);

        await row.MarkCheckedCommand.ExecuteAsync(null);
        Assert.True(row.IsCheckedToday);
        await vm.LoadAsync();
        Assert.True(vm.ManualCompanies.Single().IsCheckedToday);

        await vm.Companies.Single().DeleteCommand.ExecuteAsync(null);
        Assert.True(vm.ShowEmptyAll);
        Assert.Equal(0, data.Core.Stats?.Companies);
    }
}
