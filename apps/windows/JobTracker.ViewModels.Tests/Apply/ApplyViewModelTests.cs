using JobTracker.ViewModels.Apply;
using JobTrackerCore;

namespace JobTracker.Tests;

public class ApplyModelTests
{
    [Fact]
    public void PrepAnswersDecodeLeniently()
    {
        const string json = """[{"question": "Why us?", "answer": "Because."}, {"question": "Notice"}, {}, {"answer": " x "}, 3, {"question": 5}]""";
        Assert.Equal(
            [new ApplyPrepAnswer("Why us?", "Because."), new ApplyPrepAnswer("Notice", ""), new ApplyPrepAnswer("", "x")],
            ApplyPrepAnswer.DecodeList(json));
        Assert.Empty(ApplyPrepAnswer.DecodeList("[]"));
        Assert.Empty(ApplyPrepAnswer.DecodeList("null"));
        Assert.Empty(ApplyPrepAnswer.DecodeList("not json"));
        Assert.Empty(ApplyPrepAnswer.DecodeList("{\"question\": \"q\"}"));
        Assert.Empty(ApplyPrepAnswer.DecodeList(""));
    }

    [Fact]
    public void SelectionFollowsRemovals()
    {
        long[] ids = [10, 20, 30];
        Assert.Equal(30, ApplySelection.AfterRemoving(20, ids));
        Assert.Equal(20, ApplySelection.AfterRemoving(30, ids));
        Assert.Equal(20, ApplySelection.AfterRemoving(10, ids));
        Assert.Null(ApplySelection.AfterRemoving(10, [10]));
        Assert.Equal(10, ApplySelection.AfterRemoving(99, ids));
        Assert.Null(ApplySelection.AfterRemoving(99, []));
    }

    [Fact]
    public void DocumentStatusAndScoreStyles()
    {
        Assert.Equal(new StatusStyle("Compiled", StatusTone.Positive), ApplyDocumentStatus.Style("ok"));
        Assert.Equal(new StatusStyle("Error", StatusTone.Negative), ApplyDocumentStatus.Style("error"));
        Assert.Equal(new StatusStyle("Not compiled", StatusTone.Muted), ApplyDocumentStatus.Style("never"));
        Assert.Equal(new StatusStyle("Not compiled", StatusTone.Muted), ApplyDocumentStatus.Style(""));
        Assert.Equal("Out of date", ApplyDocumentStatus.Style("out_of_date").Label);

        Assert.Equal(StatusTone.Positive, ApplyScore.Tone(70));
        Assert.Equal(StatusTone.Attention, ApplyScore.Tone(69));
        Assert.Equal(StatusTone.Attention, ApplyScore.Tone(45));
        Assert.Equal(StatusTone.Negative, ApplyScore.Tone(44));
        Assert.Equal(StatusTone.Muted, ApplyScore.Tone(null));
        Assert.Equal("–", ApplyScore.Text(null));
        Assert.Equal("88", ApplyScore.Text(88));
    }
}

public class ApplyViewModelTests
{
    private static readonly DateTimeOffset Now = new(2026, 11, 3, 9, 15, 0, TimeSpan.Zero);

    /// <summary>The fixtures' queue (position 1) plus an open one without a posting date and a closed one, in the core's order.</summary>
    private static FakeCoreClient Core()
    {
        var core = new FakeCoreClient();
        var c = Fixtures.Companies;
        core.Positions.Add(Fixtures.Position(6, c[1], "ML Engineer", "", "looking", null, 40, null, prepared: Fixtures.Now)
            with { salary = "€90k" });
        core.Positions.Add(Fixtures.Position(7, c[2], "Platform Engineer", "Berlin", "new", 50, 50, "2026-10-01",
            prepared: Fixtures.Now, isOpen: false));
        return core;
    }

    private static ApplyViewModel Model(FakeCoreClient core, FakeShell shell) =>
        new(core, shell) { Clock = () => Now, TimeZone = TimeZoneInfo.Utc };

    [Fact]
    public async Task LoadsTheQueueSelectsTheFirstAndLoadsEachCardsExtras()
    {
        var core = Core();
        core.Details[1] = Fixtures.Detail(core.Positions[0]) with
        {
            prepAnswersJson = """[{"question": "Why us?", "answer": "Agents."}, {"question": "Notice", "answer": "1 month"}]""",
        };
        var vm = Model(core, new FakeShell());

        await vm.LoadAsync();

        Assert.Equal([1L, 6L, 7L], vm.Cards.Select(c => c.Id));
        Assert.Equal("3", vm.CountText);
        Assert.True(vm.HasCards);
        Assert.False(vm.IsEmpty);
        Assert.False(vm.IsLoading);
        Assert.Same(vm.Cards[0], vm.Selected);
        Assert.Same(vm.Cards[0], vm.SelectedItem);

        var first = vm.Cards[0];
        Assert.False(first.IsDetailLoading);
        Assert.Equal("Lead with the MCP server work.", first.PrepNote);
        Assert.True(first.HasPrepNote);
        Assert.Equal("2 drafted answers", first.AnswersHeader);
        Assert.Equal(["Why us?", "Notice"], first.Answers.Select(a => a.Question));
        Assert.All(vm.Cards, c => Assert.NotNull(c.Detail));
        Assert.Equal(["ApplyQueue", "GetPosition", "PositionDocuments"], core.Calls.Take(3));
    }

    [Fact]
    public async Task CardHeaderTexts()
    {
        var vm = Model(Core(), new FakeShell());
        await vm.LoadAsync();
        var (first, unscored, closed) = (vm.Cards[0], vm.Cards[1], vm.Cards[2]);

        Assert.Equal("Anthropic", first.CompanyName);
        Assert.Equal("Research Engineer, Agents", first.Title);
        Assert.Equal("88", first.ScoreText);
        Assert.Equal(StatusTone.Positive, first.ScoreTone);
        Assert.Equal("prio 93", first.PriorityText);
        Assert.Equal("posted 3 days ago", first.PostedText);
        Assert.Equal("London, UK", first.Location);
        Assert.False(first.HasSalary);
        Assert.Equal("prio 93 · CV · cover letter", first.ListCaption);
        Assert.Equal("Score 88, priority 93", first.ScoreAutomationName);
        Assert.False(first.IsClosed);
        Assert.Equal(1, first.ContentOpacity);
        Assert.True(first.HasPostingUrl);

        Assert.Equal("–", unscored.ScoreText);
        Assert.Equal(StatusTone.Muted, unscored.ScoreTone);
        Assert.Equal("first seen 33 days ago", unscored.PostedText);
        Assert.False(unscored.HasLocation);
        Assert.True(unscored.HasSalary);
        Assert.Equal("€90k", unscored.Salary);

        // A prepared position whose posting closed stays in the queue, dimmed and labelled.
        Assert.True(closed.IsClosed);
        Assert.Equal(0.6, closed.ContentOpacity);
        Assert.Equal("Ecosia, Platform Engineer, posting closed", closed.AutomationName);
    }

    [Fact]
    public async Task DocumentsShowStatusPagesAndActions()
    {
        var core = Core();
        var pdf = Path.GetTempFileName();
        try
        {
            core.Documents[20] = Fixtures.BaseCv with { id = 20, positionId = 1, isBase = false, pageCount = 2, pdfPath = pdf };
            core.Documents[21] = Fixtures.BaseCv with
            {
                id = 21, kind = "cover_letter", positionId = 1, isBase = false, status = "error", pageCount = null,
                source = "Dear team,", pdfPath = Path.Combine(Path.GetTempPath(), "missing-" + Guid.NewGuid() + ".pdf"),
            };
            var shell = new FakeShell();
            var vm = Model(core, shell);
            await vm.LoadAsync();

            var cv = vm.Cards[0].Cv;
            Assert.True(cv.HasDocument);
            Assert.False(cv.IsMissing);
            Assert.Equal("Compiled", cv.StatusLabel);
            Assert.Equal(StatusTone.Positive, cv.StatusTone);
            Assert.Equal("2 pages", cv.PagesText);
            Assert.True(cv.CanShowPdf);
            Assert.False(cv.IsCoverLetter);
            Assert.Equal("CV: Compiled, 2 pages", cv.AutomationName);
            cv.ShowPdfCommand.Execute(null);
            Assert.Equal([pdf], shell.Revealed);
            cv.OpenEditorCommand.Execute(null);
            Assert.Equal([20L], shell.EditorsOpened);

            var letter = vm.Cards[0].CoverLetter;
            Assert.Equal("Error", letter.StatusLabel);
            Assert.False(letter.HasPages);
            Assert.False(letter.CanShowPdf, "the PDF is not on disk");
            Assert.Equal("No compiled PDF", letter.ShowPdfToolTip);
            Assert.False(letter.ShowPdfCommand.CanExecute(null));
            Assert.True(letter.CopyTextCommand.CanExecute(null));
            Assert.True(letter.IsCoverLetter);
            Assert.Equal("Copy text", letter.CopyLabel);
            letter.CopyTextCommand.Execute(null);
            Assert.Equal(["Dear team,"], shell.Clipboard);
            Assert.Equal("Copied", letter.CopyLabel);

            // Position 6 has no documents: both say "none" once loaded.
            Assert.True(vm.Cards[1].Cv.IsMissing);
            Assert.True(vm.Cards[1].CoverLetter.IsMissing);
            Assert.Equal("Cover letter: none", vm.Cards[1].CoverLetter.AutomationName);
        }
        finally
        {
            File.Delete(pdf);
        }
    }

    [Fact]
    public async Task CopyAnswerOpenPostingAndShowPosition()
    {
        var core = Core();
        core.Details[1] = Fixtures.Detail(core.Positions[0]) with { prepAnswersJson = """[{"question": "Why us?", "answer": "Agents."}]""" };
        var shell = new FakeShell();
        var vm = Model(core, shell);
        await vm.LoadAsync();
        var card = vm.Cards[0];

        Assert.Equal("1 drafted answer", card.AnswersHeader);
        var answer = card.Answers.Single();
        Assert.Equal("Copy", answer.CopyLabel);
        answer.CopyCommand.Execute(null);
        Assert.Equal(["Agents."], shell.Clipboard);
        Assert.Equal("Copied", answer.CopyLabel);
        Assert.Equal("Copy the answer to: Why us?", answer.CopyAutomationName);

        card.OpenPostingCommand.Execute(null);
        Assert.Equal([card.PostingUrl], shell.Opened);
        card.ShowPositionCommand.Execute(null);
        Assert.Equal([1L], shell.PositionsShown);
    }

    [Fact]
    public async Task MarkAppliedAsksThenWritesRemovesSelectsTheNextAndReloads()
    {
        var core = Core();
        var shell = new FakeShell();
        var vm = Model(core, shell);
        await vm.LoadAsync();
        vm.Selected = vm.Cards[1];
        core.Calls.Clear();

        await vm.MarkSelectedAppliedCommand.ExecuteAsync(null);

        var (title, message, confirm) = Assert.Single(shell.Confirmations);
        Assert.Equal("Mark Mistral AI — ML Engineer as applied?", title);
        Assert.Equal(ApplyViewModel.MarkAppliedMessage, message);
        Assert.Equal("Mark as applied", confirm);
        Assert.Equal("applied", core.Positions.Single(p => p.id == 6).status);
        Assert.Equal(["UpdatePosition", "RefreshStats", "ApplyQueue"], core.Calls.Take(3));
        Assert.Equal([1L, 7L], vm.Cards.Select(c => c.Id));
        Assert.Equal(7, vm.Selected?.Id);
        Assert.Equal("2", vm.CountText);
        Assert.False(vm.IsBusy);
    }

    [Fact]
    public async Task DecliningTheConfirmationWritesNothing()
    {
        var core = Core();
        var shell = new FakeShell { ConfirmAnswer = false };
        var vm = Model(core, shell);
        await vm.LoadAsync();
        core.Calls.Clear();

        await vm.Cards[0].MarkAppliedCommand.ExecuteAsync(null);

        Assert.Single(shell.Confirmations);
        Assert.Empty(core.Calls);
        Assert.Equal(3, vm.Cards.Count);
    }

    [Fact]
    public async Task NotInterestedAsksWhyAndDropsTheCard()
    {
        var core = Core();
        var shell = new FakeShell { PassReasonAnswer = " Location: France-only remote " };
        var vm = Model(core, shell);
        await vm.LoadAsync();

        await vm.Cards[2].NotInterestedCommand.ExecuteAsync(null);

        Assert.Empty(shell.Confirmations);
        Assert.Single(shell.PassReasonsAsked);
        Assert.Equal("not_interested", core.Positions.Single(p => p.id == 7).status);
        Assert.Equal("Location: France-only remote", core.Details[7].passReason);
        Assert.Equal([1L, 6L], vm.Cards.Select(c => c.Id));
        Assert.Equal(6, vm.Selected?.Id); // as on macOS: the neighbour of the removed card
    }

    [Fact]
    public async Task CancellingTheReasonKeepsTheCardAndSkippingSavesNoReason()
    {
        var core = Core();
        var shell = new FakeShell { PassReasonAnswer = null };
        var vm = Model(core, shell);
        await vm.LoadAsync();

        await vm.Cards[2].NotInterestedCommand.ExecuteAsync(null);
        Assert.Equal(3, vm.Cards.Count);
        Assert.NotEqual("not_interested", core.Positions.Single(p => p.id == 7).status);

        shell.PassReasonAnswer = "";
        await vm.Cards[2].NotInterestedCommand.ExecuteAsync(null);
        Assert.Equal("not_interested", core.Positions.Single(p => p.id == 7).status);
        Assert.Equal("", core.Details[7].passReason);
    }

    [Fact]
    public async Task RemovingTheSelectedLastCardSelectsThePreviousOne()
    {
        var vm = Model(Core(), new FakeShell());
        await vm.LoadAsync();
        vm.Selected = vm.Cards[2];

        await vm.Cards[2].NotInterestedCommand.ExecuteAsync(null);

        Assert.Equal(6, vm.Selected?.Id);
    }

    [Fact]
    public async Task AFailedWriteIsShownAndTheCardStays()
    {
        var core = Core();
        var vm = Model(core, new FakeShell());
        await vm.LoadAsync();
        core.FailNext = new AppError(AppErrorKind.Failed, "database is locked");

        await vm.Cards[0].MarkAppliedCommand.ExecuteAsync(null);

        Assert.True(vm.HasWriteError);
        Assert.Equal("database is locked", vm.WriteError);
        Assert.Equal(3, vm.Cards.Count);
        Assert.Equal("new", core.Positions[0].status);
        Assert.False(vm.Cards[0].IsBusy);
        Assert.True(vm.Cards[0].CanAct);

        vm.DismissWriteErrorCommand.Execute(null);
        Assert.False(vm.HasWriteError);
    }

    [Fact]
    public async Task AFailedLoadShowsTheErrorAndARetryRecovers()
    {
        var core = Core();
        var vm = Model(core, new FakeShell());
        core.FailNext = new AppError(AppErrorKind.Unavailable, "The job tracker core is not open.");

        await vm.LoadAsync();

        Assert.True(vm.HasLoadError);
        Assert.Equal("The job tracker core is not open.", vm.LoadError);
        Assert.False(vm.IsEmpty, "a failed load is not an empty queue");
        Assert.False(vm.IsLoading);

        await vm.LoadCommand.ExecuteAsync(null);
        Assert.False(vm.HasLoadError);
        Assert.Equal(3, vm.Cards.Count);
    }

    [Fact]
    public async Task EmptyQueueShowsTheEmptyState()
    {
        var vm = Model(new FakeCoreClient(empty: true), new FakeShell());
        Assert.False(vm.IsEmpty, "not before loading");

        await vm.LoadAsync();

        Assert.True(vm.IsEmpty);
        Assert.False(vm.HasCards);
        Assert.False(vm.HasSelection);
        Assert.False(vm.MarkSelectedAppliedCommand.CanExecute(null));
    }

    [Fact]
    public async Task ReloadKeepsTheSelectionAndTheCardObjects()
    {
        var core = Core();
        var vm = Model(core, new FakeShell());
        await vm.LoadAsync();
        var card = vm.Cards[1];
        vm.SelectedItem = card;
        vm.SelectedItem = null; // the list clearing its selection while it refreshes

        core.Positions[^2] = core.Positions[^2] with { title = "ML Engineer II" };
        await vm.LoadAsync();

        Assert.Same(card, vm.Selected);
        Assert.Same(card, vm.Cards[1]);
        Assert.Equal("ML Engineer II", card.Title);
    }

    [Fact]
    public async Task DetailAnswersSelectsTheFirstCardWithAnswersAndUnfoldsThem()
    {
        var core = Core();
        core.Details[6] = Fixtures.Detail(core.Positions[^2]) with { prepAnswersJson = """[{"question": "Q", "answer": "A"}]""" };
        var vm = Model(core, new FakeShell());
        await vm.LoadAsync();

        vm.ShowDetail("nonsense");
        Assert.Equal(1, vm.Selected?.Id);

        vm.ShowDetail("answers");
        Assert.Equal(6, vm.Selected?.Id);
        Assert.True(vm.Selected!.IsAnswersExpanded);
    }

    [Fact]
    public async Task RealCoreMarkAppliedFreezesTheDocumentsAndLeavesTheQueue()
    {
        await using var data = await ApplyDemoData.OpenAsync();
        var vm = new ApplyViewModel(data.Core, new FakeShell());

        await vm.LoadAsync();

        Assert.True(vm.Cards.Count >= 2, "the demo data has prepared positions");
        // Open postings first; prepared positions whose posting closed are still in the queue, last.
        Assert.Contains(vm.Cards, c => c.IsClosed);
        Assert.Equal(vm.Cards.OrderBy(c => c.IsClosed).Select(c => c.Id), vm.Cards.Select(c => c.Id));
        Assert.All(vm.Cards, c => Assert.NotNull(c.Detail));
        Assert.Contains(vm.Cards, c => c.HasAnswers && c.HasPrepNote);
        var readyBefore = data.Core.Stats!.PositionsReady + data.Core.Stats.PositionsReadyClosed;
        Assert.Equal(vm.Cards.Count, readyBefore);

        var card = vm.Cards[0];
        var count = vm.Cards.Count;
        await vm.MarkSelectedAppliedCommand.ExecuteAsync(null);

        Assert.DoesNotContain(vm.Cards, c => c.Id == card.Id);
        Assert.Equal(count - 1, vm.Cards.Count);
        var position = await data.Core.GetPositionAsync(card.Id);
        Assert.Equal("applied", position.row.status);
        Assert.NotNull(position.row.appliedAt);
        var documents = await data.Core.PositionDocumentsAsync(card.Id);
        Assert.NotEmpty(documents);
        Assert.All(documents, d => Assert.True(d.sent, $"{d.kind} is frozen as sent"));
        Assert.Equal(readyBefore - 1, data.Core.Stats!.PositionsReady + data.Core.Stats.PositionsReadyClosed);
    }
}
