using JobTracker.ViewModels.Positions;
using JobTrackerCore;

namespace JobTracker.Tests;

public class PositionDrawerViewModelTests
{
    private static async Task<(PositionDrawerViewModel Drawer, FakeCoreClient Core, FakeShell Shell, List<PositionRow> Changed)> Open(long id)
    {
        var core = new FakeCoreClient();
        var shell = new FakeShell();
        var drawer = new PositionDrawerViewModel(core, shell);
        var changed = new List<PositionRow>();
        drawer.Changed += changed.Add;
        await drawer.LoadAsync(id);
        return (drawer, core, shell, changed);
    }

    [Fact]
    public async Task ShowsEverySection()
    {
        var core = new FakeCoreClient();
        core.Details[1] = Fixtures.Detail(core.Positions[0]) with
        {
            prepAnswersJson = """[{"question":"Why us?","answer":"Agents."}]""",
            interviewedAt = "2026-11-01",
        };
        core.Documents[7] = Fixtures.BaseCv with { id = 7, kind = "cover_letter", positionId = 1, isBase = false, status = "never", pageCount = null };
        core.Documents[8] = Fixtures.BaseCv with { id = 8, kind = "cv", positionId = 1, isBase = false, pageCount = 2, sent = true };
        var drawer = new PositionDrawerViewModel(core, new FakeShell());
        Assert.True(drawer.IsEmpty);

        await drawer.LoadAsync(1);

        Assert.True(drawer.HasDetail);
        Assert.False(drawer.IsEmpty);
        Assert.False(drawer.ShowSpinner);
        Assert.Equal("Anthropic", drawer.CompanyName);
        Assert.Equal("Research Engineer, Agents", drawer.Title);
        Assert.Equal("new", drawer.Status);
        Assert.True(drawer.HasLocation);
        Assert.False(drawer.HasSalary);
        Assert.True(drawer.HasUrl);
        Assert.StartsWith("Scan · first seen ", drawer.MetaLine);
        Assert.Contains("posted", drawer.MetaLine);

        Assert.Equal(0, drawer.StatusIndex);
        Assert.Equal(7, drawer.StatusLabels.Count);
        Assert.Null(drawer.AppliedDate);
        Assert.False(drawer.HasAppliedDate);
        Assert.Equal(DateFormatting.Short("2026-11-01"), drawer.InterviewedText);
        Assert.Equal("—", drawer.RejectedText);

        Assert.Equal("88", drawer.ScoreText);
        Assert.Equal("Strong fit", drawer.ScoreBandLabel);
        Assert.Equal("Priority 93", drawer.PriorityText);
        Assert.True(drawer.HasMatchRationale);

        Assert.Equal(["Tailored CV", "Cover letter"], drawer.Documents.Select(d => d.Label));
        Assert.Equal("2 pages", drawer.Documents[0].PagesText);
        Assert.True(drawer.Documents[0].IsSent);
        Assert.Equal("Open CV editor", drawer.Documents[0].OpenLabel);
        Assert.Equal("Not compiled", drawer.Documents[1].StatusLabel);
        Assert.False(drawer.CanCreateCv);
        Assert.False(drawer.CanCreateCoverLetter);
        Assert.Contains("/tailor 1", drawer.DocumentsHint);

        Assert.True(drawer.ShowPrep);
        Assert.True(drawer.HasPreparedText);
        Assert.True(drawer.HasPrepNote);
        Assert.Equal("1 drafted answer", drawer.PrepAnswersHeader);
        Assert.Equal("Why us?", drawer.PrepAnswers[0].Question);

        Assert.Equal(["Rust", "Kubernetes"], drawer.Skills.Select(s => s.Name));
        Assert.Equal("Proficient, required", drawer.Skills[0].ToolTip);

        Assert.True(drawer.HasComments);
        Assert.Equal("Referral from a former colleague", drawer.Comments[0].Text);
        Assert.True(drawer.HasDescription);
        Assert.False(drawer.NotesDirty);
    }

    [Fact]
    public async Task PositionWithoutPrepOrDocuments()
    {
        var (drawer, _, _, _) = await Open(4);
        Assert.False(drawer.ShowPrep);
        Assert.True(drawer.CanCreateCv);
        Assert.True(drawer.CanCreateCoverLetter);
        Assert.Empty(drawer.Documents);
        Assert.Equal("–", drawer.ScoreText);
        Assert.Equal("Not scored", drawer.ScoreBandLabel);
    }

    [Fact]
    public async Task ChangingTheStatusSavesItAndReportsTheRow()
    {
        var (drawer, core, _, changed) = await Open(1);
        drawer.StatusIndex = 2; // applied
        await drawer.Idle();
        Assert.Equal("applied", core.Positions[0].status);
        Assert.Equal("applied", drawer.Status);
        Assert.Equal("applied", changed.Single().status);
        Assert.Contains("PositionDocuments", core.Calls.SkipWhile(c => c != "UpdatePosition"));
        Assert.Contains("RefreshStats", core.Calls);
    }

    [Fact]
    public async Task StatusFailureRevertsThePickerAndShowsTheError()
    {
        var (drawer, core, _, changed) = await Open(1);
        core.FailNext = new AppError(AppErrorKind.Invalid, "status: unknown value");
        drawer.StatusIndex = 3;
        await drawer.Idle();
        Assert.Equal(0, drawer.StatusIndex);
        Assert.True(drawer.HasActionError);
        Assert.Equal("Invalid input", drawer.ActionErrorTitle);
        Assert.Equal("status: unknown value", drawer.ActionErrorMessage);
        Assert.Empty(changed);
        drawer.DismissActionErrorCommand.Execute(null);
        Assert.False(drawer.HasActionError);
    }

    [Fact]
    public async Task AppliedDateSetsAndClears()
    {
        var (drawer, core, _, _) = await Open(4);
        drawer.AppliedDate = new DateTimeOffset(2026, 11, 2, 0, 0, 0, TimeSpan.Zero);
        await drawer.Idle();
        Assert.Equal("2026-11-02", core.Positions[3].appliedAt);
        Assert.True(drawer.HasAppliedDate);

        drawer.ClearAppliedDateCommand.Execute(null);
        await drawer.Idle();
        Assert.Null(core.Positions[3].appliedAt);
        Assert.Null(drawer.AppliedDate);

        drawer.SetAppliedTodayCommand.Execute(null);
        await drawer.Idle();
        Assert.Equal(DateFormatting.DayString(DateOnly.FromDateTime(DateTime.Now)), core.Positions[3].appliedAt);
    }

    [Fact]
    public async Task LoadingADetailDoesNotSave()
    {
        var (drawer, core, _, _) = await Open(2); // applied, with an application date
        Assert.NotNull(drawer.AppliedDate);
        Assert.Equal(2, drawer.StatusIndex);
        await drawer.LoadAsync(3);
        Assert.DoesNotContain("UpdatePosition", core.Calls);
    }

    [Fact]
    public async Task TextFieldsSaveOnCommitAndOnlyWhenChanged()
    {
        var (drawer, core, _, _) = await Open(1);
        await drawer.SaveNextActionCommand.ExecuteAsync(null);
        Assert.DoesNotContain("UpdatePosition", core.Calls);

        drawer.NextAction = "Follow up Friday";
        await drawer.SaveNextActionCommand.ExecuteAsync(null);
        drawer.Contact = "Jane, recruiter";
        await drawer.SaveContactCommand.ExecuteAsync(null);
        drawer.Notes = "Stories: billing migration";
        Assert.True(drawer.NotesDirty);
        Assert.StartsWith("Unsaved", drawer.NotesHint);
        await drawer.SaveNotesCommand.ExecuteAsync(null);

        Assert.Equal("Follow up Friday", core.Details[1].nextAction);
        Assert.Equal("Jane, recruiter", core.Details[1].contact);
        Assert.Equal("Stories: billing migration", core.Details[1].notes);
        Assert.False(drawer.NotesDirty);
        Assert.Equal(3, core.Calls.Count(c => c == "UpdatePosition"));
    }

    [Fact]
    public async Task TypedTextSurvivesOtherWrites()
    {
        var (drawer, _, _, _) = await Open(1);
        drawer.Notes = "half-typed";
        drawer.StatusIndex = 1;
        await drawer.Idle();
        Assert.Equal("half-typed", drawer.Notes);
        Assert.True(drawer.NotesDirty);
    }

    [Fact]
    public async Task SaveDirtySendsOnlyChangedFieldsAndReportsFailuresToTheBanner()
    {
        var (drawer, core, _, changed) = await Open(1);
        await drawer.SaveDirtyAsync();
        Assert.DoesNotContain("UpdatePosition", core.Calls);

        drawer.Contact = "Sam";
        await drawer.SaveDirtyAsync();
        Assert.Equal("Sam", core.Details[1].contact);
        Assert.Single(changed);

        drawer.Notes = "lost?";
        core.FailNext = new AppError(AppErrorKind.Failed, "disk full");
        await drawer.SaveDirtyAsync();
        Assert.Equal("disk full", core.LastError?.Message);
    }

    [Fact]
    public async Task CommentsAddAndDelete()
    {
        var (drawer, core, _, _) = await Open(1);
        Assert.False(drawer.CanAddComment);
        drawer.NewComment = "   ";
        Assert.False(drawer.CanAddComment);
        drawer.NewComment = "  Called the recruiter ";
        Assert.True(drawer.CanAddComment);
        await drawer.AddCommentCommand.ExecuteAsync(null);
        Assert.Equal("", drawer.NewComment);
        Assert.Equal(2, drawer.Comments.Count);
        Assert.Equal("Called the recruiter", drawer.Comments[1].Text);

        await drawer.DeleteCommentCommand.ExecuteAsync(drawer.Comments[1]);
        Assert.Single(drawer.Comments);

        core.FailNext = new AppError(AppErrorKind.Failed, "locked");
        drawer.NewComment = "x";
        await drawer.AddCommentCommand.ExecuteAsync(null);
        Assert.True(drawer.HasActionError);
        Assert.Equal("x", drawer.NewComment);
    }

    [Fact]
    public async Task CreateDocumentsAndOpenThem()
    {
        var (drawer, core, shell, changed) = await Open(4);
        await drawer.CreateCvCommand.ExecuteAsync(null);
        Assert.Equal(["cv"], drawer.Documents.Select(d => d.Document.kind));
        Assert.False(drawer.CanCreateCv);
        Assert.True(drawer.CanCreateCoverLetter);
        await drawer.CreateCoverLetterCommand.ExecuteAsync(null);
        Assert.Equal(["cv", "cover_letter"], drawer.Documents.Select(d => d.Document.kind));
        Assert.NotEmpty(changed);
        Assert.False(drawer.IsBusy);

        drawer.OpenDocumentCommand.Execute(drawer.Documents[1]);
        Assert.Equal([drawer.Documents[1].Id], shell.EditorsOpened);

        core.FailNext = new AppError(AppErrorKind.Failed, "no base CV");
        var (other, otherCore, _, _) = await Open(1);
        otherCore.FailNext = new AppError(AppErrorKind.Failed, "no base CV");
        await other.CreateCvCommand.ExecuteAsync(null);
        Assert.True(other.HasActionError);
        Assert.Equal("no base CV", other.ActionErrorMessage);
    }

    [Fact]
    public async Task LinksUseTheShell()
    {
        var (drawer, _, shell, _) = await Open(1);
        drawer.OpenPostingCommand.Execute(null);
        drawer.CopyLinkCommand.Execute(null);
        Assert.Equal([drawer.Url], shell.Opened);
        Assert.Equal([drawer.Url], shell.Clipboard);
    }

    [Fact]
    public async Task EditDetailsSendsOnlyChangesAndKeepsTheDialogOpenOnFailure()
    {
        var (drawer, core, _, changed) = await Open(1);
        PositionEditForm? form = null;
        drawer.EditRequested += f => form = f;
        drawer.EditDetailsCommand.Execute(null);
        Assert.NotNull(form);
        Assert.Equal("Research Engineer, Agents", form!.Title);
        Assert.False(form.HasChanges);
        Assert.True(await drawer.SaveEditAsync(form));
        Assert.DoesNotContain("UpdatePosition", core.Calls);

        form.Title = " Research Engineer, Agents (London) ";
        form.Salary = "£120k";
        var patch = form.ToPatch();
        Assert.Equal("Research Engineer, Agents (London)", patch.title);
        Assert.Equal("£120k", patch.salary);
        Assert.Null(patch.url);
        Assert.Null(patch.description);

        core.FailNext = new AppError(AppErrorKind.Invalid, "url: not a web address");
        Assert.False(await drawer.SaveEditAsync(form));
        Assert.Equal("url: not a web address", form.ErrorText);
        Assert.False(drawer.HasActionError);

        Assert.True(await drawer.SaveEditAsync(form));
        Assert.Equal("", form.ErrorText);
        Assert.Equal("Research Engineer, Agents (London)", drawer.Title);
        Assert.Equal("£120k", core.Positions[0].salary);
        Assert.Equal("Research Engineer, Agents (London)", changed.Last().title);

        form.Title = "  ";
        Assert.False(form.CanSave);
        Assert.False(await drawer.SaveEditAsync(form));
    }

    [Fact]
    public async Task DeleteAsksFirst()
    {
        var (drawer, core, shell, _) = await Open(1);
        var deleted = new List<long>();
        drawer.Deleted += deleted.Add;

        shell.ConfirmAnswer = false;
        await drawer.DeleteCommand.ExecuteAsync(null);
        Assert.Empty(deleted);
        Assert.Contains("Research Engineer, Agents", shell.Confirmations[0].Title);

        shell.ConfirmAnswer = true;
        await drawer.DeleteCommand.ExecuteAsync(null);
        Assert.Equal([1L], deleted);
        Assert.True(drawer.IsEmpty);
        Assert.False(drawer.HasDetail);
        Assert.DoesNotContain(core.Positions, p => p.id == 1);
    }

    [Fact]
    public async Task LoadFailureAndRetry()
    {
        var core = new FakeCoreClient();
        var drawer = new PositionDrawerViewModel(core, new FakeShell());
        core.FailNext = new AppError(AppErrorKind.Failed, "database is locked");
        await drawer.LoadAsync(1);
        Assert.True(drawer.HasLoadError);
        Assert.Equal("Could not load the position", drawer.LoadErrorTitle);
        Assert.False(drawer.HasDetail);
        await drawer.RetryCommand.ExecuteAsync(null);
        Assert.False(drawer.HasLoadError);
        Assert.True(drawer.HasDetail);
    }

    [Fact]
    public async Task ClearShowsNothing()
    {
        var (drawer, _, _, _) = await Open(1);
        drawer.Clear();
        Assert.True(drawer.IsEmpty);
        Assert.False(drawer.HasDetail);
        Assert.Equal("", drawer.Title);
        Assert.Equal(-1, drawer.StatusIndex);
        Assert.Empty(drawer.Documents);
    }
}

public class PositionDrawerPassReasonTests
{
    [Fact]
    public async Task TheReasonRowShowsForNotInterestedAndAQuickPickSavesAtOnce()
    {
        var core = new FakeCoreClient();
        var drawer = new PositionDrawerViewModel(core, new FakeShell());
        await drawer.LoadAsync(1);
        Assert.False(drawer.ShowPassReason);

        drawer.StatusIndex = StatusStyle.PositionStatuses.ToList().IndexOf("not_interested");
        await drawer.CurrentSave;
        Assert.True(drawer.ShowPassReason);
        Assert.Equal("", drawer.PassReasonText);

        var location = drawer.PassReasonPicks.Single(p => p.Label == "Location");
        location.IsOn = true;
        await drawer.CurrentSave;
        Assert.Equal("Location", core.Details[1].passReason);
        Assert.True(location.IsOn);

        drawer.PassReasonText = "Location: France-only remote";
        await drawer.SavePassReasonCommand.ExecuteAsync(null);
        Assert.Equal("Location: France-only remote", core.Details[1].passReason);
        Assert.True(location.IsOn);
    }

    [Fact]
    public async Task AnUnsavedReasonIsSavedWhenLeavingThePosition()
    {
        var core = new FakeCoreClient();
        var drawer = new PositionDrawerViewModel(core, new FakeShell());
        await drawer.LoadAsync(1);
        drawer.PassReasonText = "Too junior";

        await drawer.SaveDirtyAsync();

        Assert.Equal("Too junior", core.Details[1].passReason);
    }
}
