using JobTracker.ViewModels.Profile;

namespace JobTracker.Tests;

public class ProfileViewModelTests
{
    private static async Task<(ProfileViewModel Vm, FakeCoreClient Core, FakeShell Shell)> Loaded(
        Action<FakeCoreClient>? setup = null)
    {
        var core = new FakeCoreClient();
        setup?.Invoke(core);
        var shell = new FakeShell();
        var vm = new ProfileViewModel(core, shell);
        await vm.LoadAsync();
        return (vm, core, shell);
    }

    private static AppError Failure => new(AppErrorKind.Failed, "disk full");

    // ---- loading and derived state

    [Fact]
    public async Task LoadShowsTheProfile()
    {
        var (vm, _, _) = await Loaded(c => c.CurrentProfile = Fixtures.FilledProfile);
        Assert.True(vm.HasProfile);
        Assert.False(vm.IsLoading);
        Assert.False(vm.HasLoadError);
        Assert.Equal("v7", vm.VersionText);
        Assert.True(vm.HasCv);
        Assert.Equal("base.tex", vm.CvFileName);
        Assert.StartsWith("uploaded ", vm.CvDetails);
        Assert.Contains("16 characters extracted", vm.CvDetails);
        Assert.True(vm.ShowExtractionBanner);
        Assert.Contains("CV changed", vm.ExtractionMessage);
        Assert.StartsWith("Structured profile (v7), extracted ", vm.StructuredLabel);
        Assert.True(vm.HasStructuredProfile);
        Assert.Equal("Name", vm.StructuredNodes[0].Label);
        Assert.False(vm.IsStructuredExpanded);

        Assert.Equal(Fixtures.Profile.preferences, vm.Preferences.Text);
        Assert.False(vm.Preferences.IsDirty);
        Assert.Equal(Fixtures.FilledProfile.projects, vm.Projects.Text);
        Assert.Equal(["engineer"], vm.Filters[0].Chips.Select(c => c.Text));
        Assert.Equal(["London", "Remote"], vm.Filters[1].Chips.Select(c => c.Text));
        Assert.Equal(["intern"], vm.Filters[2].Chips.Select(c => c.Text));
        Assert.True(vm.Filters[2].Chips[0].IsNegative);
        Assert.Equal(["Australia"], vm.Filters[3].Chips.Select(c => c.Text));
        Assert.False(vm.Filters[0].IsEmpty);
        Assert.Equal(11, vm.Fields.Count);
        Assert.Equal("Alex", vm.Fields.Single(f => f.Key == "first_name").Value);
        Assert.Equal("", vm.Fields.Single(f => f.Key == "phone").Value);
        Assert.False(vm.IsFieldsDirty);
        Assert.Equal(2, vm.Answers.Answers.Count);
    }

    [Fact]
    public async Task FreshInstallShowsUploadPrompt()
    {
        var (vm, _, _) = await Loaded(c =>
        {
            c.CurrentProfile = Fixtures.Profile with
            {
                cvFile = "", cvUploadedAt = null, cvText = "", dataJson = "{}", profileExtractedAt = null,
                filterLocations = [], filterKeywords = [], filterExcludeKeywords = [], version = 0,
            };
            c.Answers.Clear();
        });
        Assert.True(vm.HasNoCv);
        Assert.False(vm.HasCv);
        Assert.True(vm.ShowExtractionBanner);
        Assert.StartsWith("Upload a CV", vm.ExtractionMessage);
        Assert.Equal("Structured profile (v0)", vm.StructuredLabel);
        Assert.True(vm.HasNoStructuredProfile);
        Assert.All(vm.Filters, f => Assert.True(f.IsEmpty));
        Assert.True(vm.Answers.IsEmpty);
    }

    [Fact]
    public async Task UpToDateExtractionHidesTheBanner()
    {
        var (vm, _, _) = await Loaded();
        Assert.False(vm.ShowExtractionBanner);
    }

    [Fact]
    public async Task LoadFailureShowsRetryThenRecovers()
    {
        var core = new FakeCoreClient { FailNext = Failure };
        var vm = new ProfileViewModel(core, new FakeShell());
        await vm.LoadAsync();
        Assert.True(vm.HasLoadError);
        Assert.Equal("disk full", vm.LoadError);
        Assert.False(vm.HasProfile);

        await vm.RetryCommand.ExecuteAsync(null);
        Assert.False(vm.HasLoadError);
        Assert.True(vm.HasProfile);
    }

    [Fact]
    public async Task ReloadFailureKeepsThePageAndShowsTheBanner()
    {
        var (vm, core, _) = await Loaded();
        core.FailNext = Failure;
        await vm.LoadAsync();
        Assert.True(vm.HasProfile);
        Assert.False(vm.HasLoadError);
        Assert.True(vm.HasError);
        Assert.Equal("disk full", vm.ErrorMessage);
        vm.DismissErrorCommand.Execute(null);
        Assert.False(vm.HasError);
    }

    // ---- preferences and projects

    [Fact]
    public async Task CommitSavesOnlyWhenDirty()
    {
        var (vm, core, _) = await Loaded();
        await vm.Preferences.CommitAsync();
        Assert.DoesNotContain("UpdateProfile", core.Calls);
        Assert.False(vm.Preferences.SaveCommand.CanExecute(null));

        vm.Preferences.Text = "Remote only";
        Assert.True(vm.Preferences.IsDirty);
        Assert.True(vm.Preferences.SaveCommand.CanExecute(null));
        await vm.Preferences.CommitAsync();

        Assert.Equal("Remote only", core.CurrentProfile.preferences);
        Assert.False(vm.Preferences.IsDirty);
        Assert.Equal("v8", vm.VersionText);
        Assert.True(vm.HasStaleNotice);
        Assert.Equal(ProfileNotice.VersionChanged("Preferences", 8), vm.Notice);
        Assert.Contains("RefreshStats", core.Calls);
    }

    [Fact]
    public async Task RevertRestoresTheStoredText()
    {
        var (vm, _, _) = await Loaded();
        vm.Projects.Text = "draft";
        vm.Projects.RevertCommand.Execute(null);
        Assert.Equal("", vm.Projects.Text);
        Assert.False(vm.Projects.IsDirty);
    }

    [Fact]
    public async Task FailedSaveKeepsTheDraftAndShowsTheError()
    {
        var (vm, core, _) = await Loaded();
        vm.Projects.Text = "## New project";
        core.FailNext = Failure;
        await vm.Projects.SaveCommand.ExecuteAsync(null);
        Assert.True(vm.HasError);
        Assert.Equal("Something went wrong", vm.ErrorTitle);
        Assert.Equal("## New project", vm.Projects.Text);
        Assert.True(vm.Projects.IsDirty);
        Assert.False(vm.HasNotice);
    }

    [Fact]
    public async Task SavingOneSectionKeepsAnotherSectionsDraft()
    {
        var (vm, _, _) = await Loaded();
        vm.Projects.Text = "unsaved projects";
        vm.Fields.Single(f => f.Key == "city").Value = "Berlin";
        vm.Preferences.Text = "new prefs";
        await vm.Preferences.CommitAsync();
        Assert.Equal("unsaved projects", vm.Projects.Text);
        Assert.True(vm.Projects.IsDirty);
        Assert.Equal("Berlin", vm.Fields.Single(f => f.Key == "city").Value);
        Assert.True(vm.IsFieldsDirty);
    }

    [Fact]
    public async Task LoadResetsDrafts()
    {
        var (vm, _, _) = await Loaded();
        vm.Projects.Text = "draft";
        await vm.LoadAsync();
        Assert.Equal("", vm.Projects.Text);
    }

    // ---- filters

    [Fact]
    public async Task AddingChipsTrimsSplitsAndSkipsDuplicates()
    {
        var (vm, core, _) = await Loaded();
        var locations = vm.Filters[1];
        locations.Draft = " remote, Berlin ,, ";
        await locations.AddCommand.ExecuteAsync(null);
        Assert.Equal(["London", "Remote", "Berlin"], core.CurrentProfile.filterLocations);
        Assert.Equal(["London", "Remote", "Berlin"], locations.Chips.Select(c => c.Text));
        Assert.Equal("", locations.Draft);
        // (The fake bumps the version on every save; the real core does not for filters, see ProfileRealCoreTests.)
        Assert.StartsWith("Filters saved", vm.Notice);

        var calls = core.Calls.Count(c => c == "UpdateProfile");
        locations.Draft = "LONDON";
        await locations.AddCommand.ExecuteAsync(null);
        Assert.Equal(calls, core.Calls.Count(c => c == "UpdateProfile"));
        Assert.Equal("", locations.Draft);
    }

    [Fact]
    public async Task RemovingAChipSavesTheList()
    {
        var (vm, core, _) = await Loaded();
        await vm.Filters[1].Chips[0].RemoveCommand.ExecuteAsync(null);
        Assert.Equal(["Remote"], core.CurrentProfile.filterLocations);
        Assert.Equal(["Remote"], vm.Filters[1].Chips.Select(c => c.Text));
        Assert.Equal("Remove Remote", vm.Filters[1].Chips[0].RemoveLabel);

        await vm.Filters[0].Chips[0].RemoveCommand.ExecuteAsync(null);
        Assert.True(vm.Filters[0].IsEmpty);
        Assert.Empty(core.CurrentProfile.filterKeywords);
    }

    [Fact]
    public async Task FailedFilterSaveKeepsTheStoredChips()
    {
        var (vm, core, _) = await Loaded();
        core.FailNext = Failure;
        vm.Filters[3].Draft = "Australia";
        await vm.Filters[3].AddCommand.ExecuteAsync(null);
        Assert.True(vm.HasError);
        Assert.Empty(vm.Filters[3].Chips);
        Assert.Empty(core.CurrentProfile.filterExcludeLocations);
    }

    // ---- application fields

    [Fact]
    public async Task FieldsTrackDirtySaveAndRevert()
    {
        var (vm, core, _) = await Loaded(c => c.CurrentProfile = Fixtures.FilledProfile);
        var email = vm.Fields.Single(f => f.Key == "email");
        email.Value = "alex@example.com   ";
        Assert.False(vm.IsFieldsDirty);
        Assert.False(vm.SaveFieldsCommand.CanExecute(null));

        email.Value = "new@example.com";
        Assert.True(vm.IsFieldsDirty);
        vm.RevertFieldsCommand.Execute(null);
        Assert.Equal("alex@example.com", email.Value);
        Assert.False(vm.IsFieldsDirty);

        vm.Fields.Single(f => f.Key == "phone").Value = " +49 30 1234 ";
        await vm.SaveFieldsCommand.ExecuteAsync(null);
        var saved = ProfileApplicationFields.FromJson(core.CurrentProfile.applicationFieldsJson);
        Assert.Equal("+49 30 1234", saved["phone"]);
        Assert.Equal("Alex", saved["first_name"]);
        Assert.Equal("+49 30 1234", vm.Fields.Single(f => f.Key == "phone").Value);
        Assert.False(vm.IsFieldsDirty);
        Assert.Contains("Application fields saved", vm.Notice);
    }

    [Fact]
    public async Task FieldsKeepUnknownKeysWhenSaved()
    {
        var (vm, core, _) = await Loaded(c =>
            c.CurrentProfile = Fixtures.Profile with { applicationFieldsJson = """{"pronouns": "they/them", "email": 1}""" });
        Assert.Equal("1", vm.Fields.Single(f => f.Key == "email").Value);
        vm.Fields.Single(f => f.Key == "city").Value = "Rome";
        await vm.SaveFieldsCommand.ExecuteAsync(null);
        Assert.Contains("\"pronouns\":\"they/them\"", core.CurrentProfile.applicationFieldsJson);
        Assert.Contains("\"email\":\"1\"", core.CurrentProfile.applicationFieldsJson);
    }

    [Fact]
    public async Task FailedFieldSaveKeepsTheDrafts()
    {
        var (vm, core, _) = await Loaded();
        vm.Fields[0].Value = "Ada";
        core.FailNext = Failure;
        await vm.SaveFieldsCommand.ExecuteAsync(null);
        Assert.True(vm.HasError);
        Assert.True(vm.IsFieldsDirty);
        Assert.Equal("Ada", vm.Fields[0].Value);
    }

    // ---- CV

    [Fact]
    public async Task UploadCvAsksForAFileAndAsksToRunProfile()
    {
        var (vm, core, shell) = await Loaded();
        await vm.UploadCvCommand.ExecuteAsync(null);
        Assert.DoesNotContain("UploadCv", core.Calls);

        shell.FileToPick = @"C:\Users\ada\cv-2026.tex";
        await vm.UploadCvCommand.ExecuteAsync(null);
        Assert.Equal("cv-2026.tex", vm.CvFileName.Split('\\').Last());
        Assert.True(vm.ShowExtractionBanner);
        Assert.True(vm.HasStaleNotice);
        Assert.Equal("CV uploaded: run /profile in your agent", vm.Notice);
        Assert.Contains("RefreshStats", core.Calls);
    }

    [Fact]
    public async Task UploadFailureShowsTheError()
    {
        var (vm, core, shell) = await Loaded();
        shell.FileToPick = "/tmp/cv.docx";
        core.FailNext = new AppError(AppErrorKind.Invalid, "unsupported file");
        await vm.UploadCvCommand.ExecuteAsync(null);
        Assert.Equal("Invalid input", vm.ErrorTitle);
        Assert.Equal("unsupported file", vm.ErrorMessage);
        Assert.Equal("base.tex", vm.CvFileName);
    }

    [Fact]
    public async Task OpenBaseCvOpensTheEditorOrExplains()
    {
        var (vm, core, shell) = await Loaded();
        await vm.OpenBaseCvCommand.ExecuteAsync(null);
        Assert.Equal([Fixtures.BaseCv.id], shell.EditorsOpened);

        core.Documents.Clear();
        await vm.OpenBaseCvCommand.ExecuteAsync(null);
        Assert.Equal("Not found", vm.ErrorTitle);
        Assert.Contains("upload a .tex CV", vm.ErrorMessage);

        core.FailNext = Failure;
        await vm.OpenBaseCvCommand.ExecuteAsync(null);
        Assert.Equal("disk full", vm.ErrorMessage);
        Assert.Single(shell.EditorsOpened);
    }

    // ---- leaving and Ctrl+S

    [Fact]
    public async Task LeavingCommitsTextsWithoutAsking()
    {
        var (vm, core, shell) = await Loaded();
        vm.Preferences.Text = "p";
        vm.Projects.Text = "q";
        await vm.LeaveAsync();
        Assert.Empty(shell.Confirmations);
        Assert.Equal(("p", "q"), (core.CurrentProfile.preferences, core.CurrentProfile.projects));
    }

    [Fact]
    public async Task LeavingWithNothingPendingDoesNothing()
    {
        var (vm, core, shell) = await Loaded();
        var calls = core.Calls.Count;
        await vm.LeaveAsync();
        Assert.Empty(shell.Confirmations);
        Assert.Equal(calls, core.Calls.Count);
    }

    [Fact]
    public async Task LeavingWithUnsavedFieldsAndAnswersAsksAndSaves()
    {
        var (vm, core, shell) = await Loaded();
        vm.Fields[0].Value = "Ada";
        vm.Answers.NewQuestion = "Salary?";
        vm.Answers.NewAnswer = "90k";
        await vm.LeaveAsync();
        var (title, message, confirm) = Assert.Single(shell.Confirmations);
        Assert.Equal("Save", confirm);
        Assert.Contains("application fields", message);
        Assert.Contains("the new answer", message);
        Assert.Equal("Ada", ProfileApplicationFields.FromJson(core.CurrentProfile.applicationFieldsJson)["first_name"]);
        Assert.Contains(core.Answers, a => a.question == "Salary?");
    }

    [Fact]
    public async Task LeavingAndDecliningDiscards()
    {
        var (vm, core, shell) = await Loaded();
        shell.ConfirmAnswer = false;
        vm.Fields[0].Value = "Ada";
        vm.Answers.Answers[0].EditCommand.Execute(null);
        vm.Answers.Answers[0].DraftAnswer = "Two months";
        await vm.LeaveAsync();
        Assert.Single(shell.Confirmations);
        Assert.Contains("“Notice period”", shell.Confirmations[0].Message);
        Assert.False(vm.IsFieldsDirty);
        Assert.False(vm.Answers.Answers[0].IsEditing);
        Assert.Equal("{}", core.CurrentProfile.applicationFieldsJson);
        Assert.Equal("One month", core.Answers[0].answer);
    }

    [Fact]
    public async Task SaveAllSavesEveryDirtySection()
    {
        var (vm, core, _) = await Loaded();
        vm.Preferences.Text = "p";
        vm.Fields[1].Value = "Lovelace";
        await vm.SaveAllCommand.ExecuteAsync(null);
        Assert.Equal("p", core.CurrentProfile.preferences);
        Assert.False(vm.IsFieldsDirty);
        Assert.Equal(2, core.Calls.Count(c => c == "UpdateProfile"));
    }
}

public class SavedAnswersViewModelTests
{
    private static async Task<(SavedAnswersViewModel Vm, FakeCoreClient Core, FakeShell Shell, List<string> Notices)> Loaded()
    {
        var core = new FakeCoreClient();
        var shell = new FakeShell();
        var notices = new List<string>();
        var vm = new SavedAnswersViewModel(core, shell, notices.Add);
        await vm.LoadAsync();
        return (vm, core, shell, notices);
    }

    [Fact]
    public async Task LoadsTheAnswers()
    {
        var (vm, _, _, _) = await Loaded();
        Assert.True(vm.IsLoaded);
        Assert.False(vm.IsEmpty);
        Assert.Equal(["Notice period", "Do you need visa sponsorship?"], vm.Answers.Select(a => a.Question));
        Assert.All(vm.Answers, a => Assert.True(a.IsNotEditing));
    }

    [Fact]
    public async Task LoadFailureShowsRetry()
    {
        var core = new FakeCoreClient { FailNext = new AppError(AppErrorKind.Failed, "locked") };
        var vm = new SavedAnswersViewModel(core, new FakeShell());
        await vm.LoadAsync();
        Assert.True(vm.HasLoadError);
        Assert.Equal("locked", vm.LoadError);
        await vm.RetryCommand.ExecuteAsync(null);
        Assert.False(vm.HasLoadError);
        Assert.Equal(2, vm.Answers.Count);
    }

    [Fact]
    public async Task AddNeedsBothTextsAndTrims()
    {
        var (vm, core, _, _) = await Loaded();
        Assert.False(vm.AddCommand.CanExecute(null));
        vm.NewQuestion = "  Salary expectations? ";
        Assert.False(vm.AddCommand.CanExecute(null));
        vm.NewAnswer = "   ";
        Assert.False(vm.AddCommand.CanExecute(null));
        vm.NewAnswer = " 90k EUR\n";
        Assert.True(vm.AddCommand.CanExecute(null));
        await vm.AddCommand.ExecuteAsync(null);
        Assert.Equal(("Salary expectations?", "90k EUR"), (core.Answers[^1].question, core.Answers[^1].answer));
        Assert.Equal(3, vm.Answers.Count);
        Assert.Equal(("", ""), (vm.NewQuestion, vm.NewAnswer));
    }

    [Fact]
    public async Task AddFailureKeepsTheDraft()
    {
        var (vm, core, _, _) = await Loaded();
        vm.NewQuestion = "Q";
        vm.NewAnswer = "A";
        core.FailNext = new AppError(AppErrorKind.Invalid, "question: too long");
        await vm.AddCommand.ExecuteAsync(null);
        Assert.True(vm.HasError);
        Assert.Equal("question: too long", vm.Error);
        Assert.Equal("Q", vm.NewQuestion);
        vm.DismissErrorCommand.Execute(null);
        Assert.False(vm.HasError);
    }

    [Fact]
    public async Task EditSaveAndCancel()
    {
        var (vm, core, _, _) = await Loaded();
        var row = vm.Answers[0];
        row.EditCommand.Execute(null);
        Assert.True(row.IsEditing);
        Assert.Equal(("Notice period", "One month"), (row.DraftQuestion, row.DraftAnswer));

        vm.Answers[1].EditCommand.Execute(null);
        Assert.False(row.IsEditing);
        Assert.True(vm.Answers[1].IsEditing);
        vm.Answers[1].CancelCommand.Execute(null);
        Assert.False(vm.Answers[1].IsEditing);

        row.EditCommand.Execute(null);
        row.DraftAnswer = "";
        Assert.False(row.SaveCommand.CanExecute(null));
        row.DraftAnswer = " Three months ";
        await row.SaveCommand.ExecuteAsync(null);
        Assert.Equal("Three months", core.Answers[0].answer);
        Assert.Equal(1, core.Answers[0].id);
        Assert.Equal("Three months", vm.Answers[0].Answer);
        Assert.False(vm.Answers[0].IsEditing);
    }

    [Fact]
    public async Task EditFailureStaysInEditMode()
    {
        var (vm, core, _, _) = await Loaded();
        var row = vm.Answers[0];
        row.EditCommand.Execute(null);
        row.DraftAnswer = "x";
        core.FailNext = new AppError(AppErrorKind.NotFound, "answer 1 not found");
        await row.SaveCommand.ExecuteAsync(null);
        Assert.True(row.IsEditing);
        Assert.Equal("answer 1 not found", vm.Error);
    }

    [Fact]
    public async Task DeleteAsksFirst()
    {
        var (vm, core, shell, _) = await Loaded();
        shell.ConfirmAnswer = false;
        await vm.Answers[0].DeleteCommand.ExecuteAsync(null);
        Assert.Equal(2, core.Answers.Count);
        Assert.Equal("Delete the answer to “Notice period”?", shell.Confirmations[0].Title);

        shell.ConfirmAnswer = true;
        await vm.Answers[0].DeleteCommand.ExecuteAsync(null);
        Assert.Single(core.Answers);
        Assert.Single(vm.Answers);

        core.FailNext = new AppError(AppErrorKind.Failed, "locked");
        await vm.Answers[0].DeleteCommand.ExecuteAsync(null);
        Assert.Equal("locked", vm.Error);
        Assert.Single(vm.Answers);
    }

    [Fact]
    public async Task DeletingTheLastAnswerShowsTheEmptyText()
    {
        var (vm, _, _, _) = await Loaded();
        await vm.Answers[0].DeleteCommand.ExecuteAsync(null);
        await vm.Answers[0].DeleteCommand.ExecuteAsync(null);
        Assert.True(vm.IsEmpty);
    }

    [Fact]
    public async Task CopyPutsTheAnswerOnTheClipboard()
    {
        var (vm, _, shell, notices) = await Loaded();
        vm.Answers[1].CopyCommand.Execute(null);
        Assert.Equal(["No"], shell.Clipboard);
        Assert.Equal(["Answer copied"], notices);
    }

    [Fact]
    public async Task ReloadKeepsAnEditInProgress()
    {
        var (vm, _, _, _) = await Loaded();
        vm.Answers[1].EditCommand.Execute(null);
        vm.Answers[1].DraftAnswer = "Yes, from 2027";
        await vm.LoadAsync();
        Assert.True(vm.Answers[1].IsEditing);
        Assert.Equal("Yes, from 2027", vm.Answers[1].DraftAnswer);
    }

    [Fact]
    public async Task EditFirstIsTheScreenshotState()
    {
        var (vm, _, _, _) = await Loaded();
        vm.EditFirst();
        Assert.True(vm.Answers[0].IsEditing);
    }
}

/// <summary>The page's saves against the real core: version bumps, notices, stored JSON, answers.</summary>
public class ProfileRealCoreTests
{
    [Fact]
    public async Task SavesAgainstTheRealCore()
    {
        await using var data = await TempData.OpenAsync();
        var shell = new FakeShell();
        var vm = new ProfileViewModel(data.Core, shell);
        await vm.LoadAsync();
        Assert.Equal("v0", vm.VersionText);
        Assert.True(vm.HasNoCv);
        Assert.True(vm.HasNoStructuredProfile);
        Assert.True(vm.Answers.IsEmpty);

        // Preferences bump the version: the notice says scores are stale.
        vm.Preferences.Text = "Remote, EU";
        await vm.Preferences.CommitAsync();
        Assert.Equal("v1", vm.VersionText);
        Assert.Equal(ProfileNotice.VersionChanged("Preferences", 1), vm.Notice);

        // Filters do not.
        vm.Filters[0].Draft = "engineer, Developer, ENGINEER";
        await vm.Filters[0].AddCommand.ExecuteAsync(null);
        Assert.Equal("v1", vm.VersionText);
        Assert.Equal("Filters saved", vm.Notice);
        Assert.False(vm.HasStaleNotice);
        Assert.Equal(["engineer", "Developer"], (await data.Core.ProfileAsync()).filterKeywords);

        // Application fields round-trip through the core.
        vm.Fields.Single(f => f.Key == "linkedin").Value = "https://linkedin.com/in/ada";
        await vm.SaveFieldsCommand.ExecuteAsync(null);
        var stored = await data.Core.ProfileAsync();
        Assert.Equal("https://linkedin.com/in/ada", ProfileApplicationFields.FromJson(stored.applicationFieldsJson)["linkedin"]);
        Assert.False(vm.IsFieldsDirty);
        Assert.Equal("Application fields saved", vm.Notice);

        // A fresh view model shows what was stored.
        var again = new ProfileViewModel(data.Core, shell);
        await again.LoadAsync();
        Assert.Equal("Remote, EU", again.Preferences.Text);
        Assert.Equal(["engineer", "Developer"], again.Filters[0].Chips.Select(c => c.Text));
        Assert.Equal("https://linkedin.com/in/ada", again.Fields.Single(f => f.Key == "linkedin").Value);

        // Saved answers: add, edit, delete.
        again.Answers.NewQuestion = "Notice period";
        again.Answers.NewAnswer = "One month";
        await again.Answers.AddCommand.ExecuteAsync(null);
        var row = Assert.Single(again.Answers.Answers);
        row.EditCommand.Execute(null);
        row.DraftAnswer = "Two months";
        await row.SaveCommand.ExecuteAsync(null);
        Assert.Equal("Two months", Assert.Single(await data.Core.ListAnswersAsync()).answer);
        await again.Answers.Answers[0].DeleteCommand.ExecuteAsync(null);
        Assert.Empty(await data.Core.ListAnswersAsync());
        Assert.True(again.Answers.IsEmpty);
    }

    [Fact]
    public async Task OpenBaseCvOpensTheCoresBaseDocument()
    {
        await using var data = await TempData.OpenAsync();
        var shell = new FakeShell();
        var vm = new ProfileViewModel(data.Core, shell);
        await vm.LoadAsync();
        await vm.OpenBaseCvCommand.ExecuteAsync(null);
        var expected = await data.Core.BaseCvAsync();
        Assert.Equal(expected is null ? [] : [expected.id], shell.EditorsOpened);
        Assert.Equal(expected is null, vm.HasError);
    }
}
