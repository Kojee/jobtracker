using JobTracker.ViewModels.Documents;
using JobTrackerCore;

namespace JobTracker.Tests.Documents;

public class DocumentModelsTests
{
    [Fact]
    public void DecodesLinesAndNullLines()
    {
        var errors = CompileError.DecodeList(
            """[{"line": 12, "message": "Undefined control sequence."}, {"line": null, "message": "Emergency stop."}]""");
        Assert.Equal([new CompileError(12, "Undefined control sequence."), new CompileError(null, "Emergency stop.")], errors);
        Assert.Equal(["line 12", "error"], errors.Select(e => e.Label));
    }

    [Fact]
    public void MissingLineKeyIsNull() =>
        Assert.Equal([new CompileError(null, "oops")], CompileError.DecodeList("""[{"message": "oops"}]"""));

    [Theory]
    [InlineData(null)]
    [InlineData("")]
    [InlineData("  ")]
    [InlineData("[]")]
    [InlineData("not json")]
    [InlineData("""{"line": 1}""")]
    [InlineData("""[{"line": 1}]""")]
    [InlineData("""[1, 2]""")]
    public void EmptyOrMalformedGivesNoErrors(string? json) => Assert.Empty(CompileError.DecodeList(json));

    [Fact]
    public void DocumentRowHelpers()
    {
        var doc = Fixtures.DocumentCvWithErrors;
        Assert.True(doc.IsCv());
        Assert.Equal([3], doc.Errors().Where(e => e.Line is not null).Select(e => e.Line!.Value));
        Assert.Equal(StatusTone.Negative, DocumentNames.StatusStyle("error").Tone);
        Assert.Equal("Compiled", DocumentNames.StatusStyle("ok").Label);
        Assert.Equal("Not compiled", DocumentNames.StatusStyle("never").Label);
        Assert.Equal(StatusTone.Progress, DocumentNames.StatusStyle("ok", compiling: true).Tone);
    }

    [Fact]
    public void Titles()
    {
        Assert.Equal("Base CV", DocumentNames.Title(Fixtures.BaseCv, null));
        var letter = Fixtures.BaseCv with { id = 9, kind = "cover_letter", isBase = false, positionId = 1 };
        Assert.Equal("Cover letter · Anthropic — Research Engineer, Agents", DocumentNames.Title(letter, Fixtures.Positions[0]));
        Assert.Equal("Cover letter", DocumentNames.Title(letter, null));
    }

    [Fact]
    public void RevisionItems()
    {
        var sent = new DocumentRevisionItem(Fixtures.DocumentRevisions[1] with { pdfPath = "C:/sent.pdf" });
        Assert.True(sent.IsSent);
        Assert.True(sent.HasPdf);
        Assert.Contains("sent", sent.AccessibleName);
        Assert.Contains("applied to Initech", sent.AccessibleName);
        Assert.False(new DocumentRevisionItem(Fixtures.DocumentRevisions[0] with { note = "" }).HasNote);
    }
}

public class DocumentEditorViewModelTests
{
    private const long ErrorDocId = 3;

    private static (DocumentEditorViewModel Model, FakeCoreClient Core, FakeShell Shell, FakeEditorPage Page) Make(
        long documentId = 1, Action<FakeCoreClient>? setup = null)
    {
        var core = new FakeCoreClient();
        core.Documents[Fixtures.DocumentCvWithErrors.id] = Fixtures.DocumentCvWithErrors;
        setup?.Invoke(core);
        var shell = new FakeShell();
        var channel = new EditorChannel(TimeSpan.FromMilliseconds(200));
        var page = new FakeEditorPage(channel);
        return (new DocumentEditorViewModel(core, shell, documentId, channel), core, shell, page);
    }

    [Fact]
    public async Task LoadPutsTheSourceInTheEditor()
    {
        var (model, _, _, page) = Make();
        Assert.True(model.IsLoading);
        await model.LoadAsync();
        Assert.False(model.IsLoading);
        Assert.True(model.IsLoaded);
        Assert.Equal("Base CV", model.Title);
        Assert.Equal("Base CV", model.WindowTitle);
        Assert.Equal(Fixtures.BaseCv.source, page.Text);
        Assert.True(page.Latex);
        Assert.False(model.IsDirty);
        Assert.Equal("Compiled", model.StatusLabel);
        Assert.Equal(StatusTone.Positive, model.StatusTone);
        Assert.False(model.ShowErrorPanel);
        Assert.False(model.ShowCoverLetterHint);
        Assert.Equal(1, model.PdfReloadToken);
        // The base CV fixture has no PDF yet.
        Assert.False(model.HasPdf);
        Assert.True(model.ShowNoPdf);
        Assert.Equal("No PDF yet", model.NoPdfTitle);
        Assert.Contains("Ctrl+B", model.NoPdfMessage);
    }

    [Fact]
    public async Task LoadFailureIsShownWithRetry()
    {
        var (model, core, _, _) = Make(documentId: 404);
        await model.LoadAsync();
        Assert.True(model.HasLoadError);
        Assert.False(model.IsLoading);
        Assert.Contains("404", model.LoadErrorText);

        core.Documents[404] = Fixtures.BaseCv with { id = 404 };
        await model.LoadCommand.ExecuteAsync(null);
        Assert.False(model.HasLoadError);
        Assert.True(model.IsLoaded);
    }

    [Fact]
    public async Task ACoverLetterOfAPositionIsTitledAfterIt()
    {
        var letter = Fixtures.BaseCv with { id = 9, kind = "cover_letter", isBase = false, positionId = 1, source = "Dear team," };
        var (model, _, _, page) = Make(9, core => core.Documents[9] = letter);
        await model.LoadAsync();
        Assert.Equal("Cover letter · Anthropic — Research Engineer, Agents", model.Title);
        Assert.False(page.Latex);
        Assert.True(model.ShowCoverLetterHint);
        Assert.False(model.IsCv);
    }

    [Fact]
    public async Task AMissingPositionOnlyShortensTheTitle()
    {
        var letter = Fixtures.BaseCv with { id = 9, kind = "cv", isBase = false, positionId = 999 };
        var (model, _, _, _) = Make(9, core => core.Documents[9] = letter);
        await model.LoadAsync();
        Assert.Equal("CV", model.Title);
        Assert.False(model.HasLoadError);
    }

    [Fact]
    public async Task CompileErrorsAreListedAndMarkedInTheEditor()
    {
        var (model, _, _, page) = Make(ErrorDocId);
        await model.LoadAsync();
        Assert.True(model.ShowErrorPanel);
        Assert.False(model.ShowNoLineErrorHint);
        Assert.Equal(2, model.Errors.Count);
        Assert.Equal("2 errors", model.ErrorCountText);
        Assert.Equal([3], page.ErrorLines);
        Assert.Equal("Compile error", model.StatusLabel);
        Assert.Equal("Go to line 3", model.Errors[0].ToolTip);
        Assert.False(model.Errors[1].HasLine);

        model.GoToFirstErrorCommand.Execute(null);
        Assert.Equal(3, page.FocusedLine);
        model.GoToErrorCommand.Execute(model.Errors[1]);
        Assert.Equal(3, page.FocusedLine);
        Assert.Equal("The document does not compile. Fix the errors listed below the source.", model.NoPdfMessage);
    }

    [Fact]
    public async Task AFailedCompileWithoutLineNumbersStillShowsThePanel()
    {
        var doc = Fixtures.DocumentCvWithErrors with { errorsJson = "[]" };
        var (model, _, _, _) = Make(ErrorDocId, core => core.Documents[ErrorDocId] = doc);
        await model.LoadAsync();
        Assert.True(model.ShowErrorPanel);
        Assert.True(model.ShowNoLineErrorHint);
        Assert.False(model.HasErrors);
    }

    [Fact]
    public async Task EditingMarksDirtyAndSavingSavesTheEditorText()
    {
        var (model, core, _, page) = Make();
        await model.LoadAsync();
        var changes = new List<string?>();
        model.PropertyChanged += (_, e) => changes.Add(e.PropertyName);

        page.Type(Fixtures.BaseCv.source + "% edited\n");
        Assert.True(model.IsDirty);
        Assert.Equal("*Base CV", model.WindowTitle);
        Assert.Contains(nameof(model.WindowTitle), changes);
        Assert.Contains("save to compile", model.CompileToolTip);

        model.Note = "  tweak  ";
        await model.SaveCommand.ExecuteAsync(null);
        Assert.Equal(Fixtures.BaseCv.source + "% edited\n", core.Documents[1].source);
        Assert.Equal("tweak", core.Revisions[1][0].note);
        Assert.False(model.IsDirty);
        Assert.Equal("Base CV", model.WindowTitle);
        Assert.Equal("", model.Note);
        Assert.Equal(2, model.PdfReloadToken);
        Assert.Null(model.ActionError);
        Assert.Contains("markSaved", page.Commands);
        // The editor keeps the text (no reset, the undo history survives).
        Assert.Equal(1, page.Commands.Count(c => c == "setText"));
    }

    [Fact]
    public async Task CtrlSInTheEditorSaves()
    {
        var (model, core, _, page) = Make();
        await model.LoadAsync();
        page.Type("changed");
        page.PressSave();
        // SaveAsync runs from the message handler; with the fake core it completes synchronously.
        await Task.Yield();
        Assert.Contains("SaveDocument", core.Calls);
        Assert.Equal("changed", core.Documents[1].source);
    }

    [Fact]
    public async Task SaveFailureKeepsTheEditsAndShowsTheError()
    {
        var (model, core, _, page) = Make();
        await model.LoadAsync();
        page.Type("changed");
        core.FailNext = new AppError(AppErrorKind.Failed, "disk full");
        await model.SaveAsync();
        Assert.True(model.IsDirty);
        Assert.True(model.HasActionError);
        Assert.Equal("disk full", model.ActionErrorMessage);
        Assert.Equal("Something went wrong", model.ActionErrorTitle);
        Assert.False(model.IsSaving);
        model.DismissErrorCommand.Execute(null);
        Assert.False(model.HasActionError);
    }

    [Fact]
    public async Task ASilentEditorPreventsSavingInsteadOfLosingEdits()
    {
        var (model, core, _, page) = Make();
        await model.LoadAsync();
        page.Type("changed");
        page.Answers = false;
        await model.SaveAsync();
        Assert.DoesNotContain("SaveDocument", core.Calls);
        Assert.True(model.IsDirty);
        Assert.Contains("nothing was saved", model.ActionErrorMessage);
    }

    [Fact]
    public async Task CompileReloadsThePdfAndUpdatesTheStatus()
    {
        var compiled = Fixtures.BaseCv with { pdfPath = "C:/data/documents/1/cv.pdf", pageCount = 2 };
        var (model, core, shell, _) = Make();
        await model.LoadAsync();
        core.Documents[1] = compiled;
        await model.CompileCommand.ExecuteAsync(null);
        Assert.Contains("CompileDocument", core.Calls);
        Assert.Equal(2, model.PdfReloadToken);
        Assert.True(model.HasPdf);
        Assert.True(model.ShowPdf);
        Assert.False(model.ShowNoPdf);
        Assert.True(model.HasPageCount);
        Assert.Equal("2 pages", model.PageCountText);
        Assert.True(model.IsPageCountWarning);
        Assert.Equal("A CV usually fits on one page", model.PageCountToolTip);

        model.RevealPdfCommand.Execute(null);
        model.OpenPdfCommand.Execute(null);
        Assert.Equal(["C:/data/documents/1/cv.pdf"], shell.Revealed);
        Assert.Equal(["C:/data/documents/1/cv.pdf"], shell.Opened);

        model.PreviewProblem = "The PDF could not be read.";
        Assert.False(model.ShowPdf);
        Assert.True(model.ShowNoPdf);
        Assert.Equal("Cannot show the PDF", model.NoPdfTitle);
        Assert.Equal("The PDF could not be read.", model.NoPdfMessage);
        // The next compile tries again.
        await model.CompileAsync();
        Assert.Null(model.PreviewProblem);
    }

    [Fact]
    public async Task AFailedCompileKeepsShowingTheLastPdfWithANote()
    {
        var failing = Fixtures.DocumentCvWithErrors with { pdfPath = "C:/cv.pdf" };
        var (model, _, _, _) = Make(ErrorDocId, core => core.Documents[ErrorDocId] = failing);
        await model.LoadAsync();
        Assert.True(model.ShowPdf);
        Assert.True(model.ShowStalePdfNote);
    }

    [Fact]
    public async Task BusyBlocksOverlappingActions()
    {
        var (model, core, _, _) = Make();
        await model.LoadAsync();
        Assert.True(model.CanAct);
        var gate = new TaskCompletionSource();
        var slow = new SlowEditor(gate.Task);
        var busy = new DocumentEditorViewModel(core, new FakeShell(), 1, slow);
        await busy.LoadAsync();
        var save = busy.SaveAsync();
        Assert.True(busy.IsSaving);
        Assert.True(busy.IsBusy);
        Assert.False(busy.CanAct);
        Assert.Equal("Saving…", busy.SaveText);
        Assert.Equal("Compiling…", busy.StatusLabel);
        await busy.CompileAsync();
        Assert.DoesNotContain("CompileDocument", core.Calls);
        gate.SetResult();
        await save;
        Assert.False(busy.IsBusy);
        Assert.Equal("Save", busy.SaveText);
    }

    [Fact]
    public async Task CursorLineIsShown()
    {
        var (model, _, _, page) = Make();
        await model.LoadAsync();
        Assert.Equal("Line 1", model.CursorText);
        page.MoveCursor(7);
        Assert.Equal("Line 7", model.CursorText);
    }

    private static void SeedRevisions(FakeCoreClient core)
    {
        core.Revisions[1] = [.. Fixtures.DocumentRevisions];
        core.RevisionSources[13] = Fixtures.BaseCv.source;
        core.RevisionSources[12] = Fixtures.DocumentRevisionSource;
    }

    [Fact]
    public async Task RevisionsLoadWhenShownAndDiffAgainstTheCurrentText()
    {
        var (model, core, _, page) = Make(setup: SeedRevisions);
        await model.LoadAsync();
        Assert.True(model.ShowNoPdf);
        model.ShowRevisions = true;
        await Task.Yield();
        Assert.Equal([13, 12, 11], model.Revisions.Select(r => r.Id));
        Assert.False(model.ShowNoPdf);
        Assert.False(model.ShowPdf);
        Assert.True(model.ShowRevisionPlaceholder);

        await model.SelectRevisionCommand.ExecuteAsync(model.Revisions[0]);
        Assert.True(model.IsIdentical);
        Assert.False(model.ShowDiff);

        page.Type(Fixtures.BaseCv.source.Replace("Alex Example", "Alex Q. Example"));
        await model.SelectRevisionAsync(model.Revisions[0]);
        Assert.True(model.ShowDiff);
        Assert.Equal(new DiffStats(1, 1), model.DiffStats);
        Assert.Equal("+1", model.AddedText);
        Assert.Equal("−1", model.RemovedText);
        Assert.Contains(model.DiffRows, r => r.Kind == DocumentDiffRowKind.Added && r.Text == "Alex Q. Example");

        await model.SelectRevisionAsync(model.Revisions[1]);
        Assert.False(model.CanRevealRevisionPdf);
        Assert.True(model.DiffStats.Removed > 0);

        model.ShowRevisions = false;
        Assert.Null(model.SelectedRevision);
        Assert.Empty(model.DiffRows);
        Assert.True(model.ShowNoPdf);
    }

    [Fact]
    public async Task NoRevisionsShowsTheEmptyState()
    {
        var (model, _, _, _) = Make();
        await model.LoadAsync();
        model.ShowRevisions = true;
        await Task.Yield();
        Assert.Empty(model.Revisions);
        Assert.True(model.ShowNoRevisions);
    }

    [Fact]
    public async Task SavingWithRevisionsOpenRefreshesTheList()
    {
        var (model, core, _, page) = Make(setup: SeedRevisions);
        await model.LoadAsync();
        model.ShowRevisions = true;
        await Task.Yield();
        await model.SelectRevisionAsync(model.Revisions[1]);
        page.Type("new text");
        await model.SaveAsync();
        Assert.Equal(4, model.Revisions.Count);
        // The selection survives the reload and its diff now compares with the saved text.
        Assert.Equal(12, model.SelectedRevision?.Id);
        Assert.Contains(model.DiffRows, r => r.Text == "new text");
    }

    [Fact]
    public async Task RestoreAsksThenReplacesTheText()
    {
        var (model, core, shell, page) = Make(setup: SeedRevisions);
        await model.LoadAsync();
        model.ShowRevisions = true;
        await Task.Yield();
        await model.SelectRevisionAsync(model.Revisions[1]);

        shell.ConfirmAnswer = false;
        await model.RestoreSelectedRevisionCommand.ExecuteAsync(null);
        Assert.DoesNotContain("RestoreRevision", core.Calls);
        Assert.Single(shell.Confirmations);
        Assert.DoesNotContain("unsaved", shell.Confirmations[0].Message);

        page.Type("unsaved stuff");
        shell.ConfirmAnswer = true;
        await model.RestoreSelectedRevisionAsync();
        Assert.Contains("unsaved edits are discarded", shell.Confirmations[1].Message);
        Assert.Equal("Restore", shell.Confirmations[1].ConfirmLabel);
        Assert.Contains("RestoreRevision", core.Calls);
        Assert.Equal(Fixtures.DocumentRevisionSource, page.Text);
        Assert.False(model.IsDirty);
        Assert.Null(model.SelectedRevision);
        Assert.Contains("ListRevisions", core.Calls.Skip(core.Calls.IndexOf("RestoreRevision")));
    }

    [Fact]
    public async Task RevealTheSentPdfOfARevision()
    {
        var (model, core, shell, _) = Make(setup: c =>
        {
            SeedRevisions(c);
            c.Revisions[1][1] = c.Revisions[1][1] with { pdfPath = "C:/sent/cv.pdf" };
        });
        await model.LoadAsync();
        model.ShowRevisions = true;
        await Task.Yield();
        await model.SelectRevisionAsync(model.Revisions[1]);
        Assert.True(model.CanRevealRevisionPdf);
        model.RevealRevisionPdfCommand.Execute(null);
        Assert.Equal(["C:/sent/cv.pdf"], shell.Revealed);
    }

    [Theory]
    [InlineData(DocumentCloseChoice.Discard, true, false)]
    [InlineData(DocumentCloseChoice.Cancel, false, false)]
    [InlineData(DocumentCloseChoice.Save, true, true)]
    public async Task ClosingWithUnsavedChanges(DocumentCloseChoice choice, bool mayClose, bool saved)
    {
        var (model, core, _, page) = Make();
        await model.LoadAsync();
        page.Type("edit");
        Assert.Equal("Save the changes to “Base CV”?", model.CloseQuestion);
        Assert.Equal(mayClose, await model.ResolveCloseAsync(choice));
        Assert.Equal(saved, core.Calls.Contains("SaveDocument"));
    }

    [Fact]
    public async Task ClosingStaysOpenWhenTheSaveFails()
    {
        var (model, core, _, page) = Make();
        await model.LoadAsync();
        page.Type("edit");
        core.FailNext = new AppError(AppErrorKind.Failed, "nope");
        Assert.False(await model.ResolveCloseAsync(DocumentCloseChoice.Save));
        Assert.True(model.IsDirty);
    }

    [Fact]
    public async Task DetailRevisionsSelectsThePreviousRevision()
    {
        var (model, _, _, _) = Make(setup: SeedRevisions);
        await model.LoadAsync();
        await model.ShowDetailAsync("revisions");
        Assert.True(model.ShowRevisions);
        Assert.Equal(12, model.SelectedRevision?.Id);
        Assert.True(model.ShowDiff);
        Assert.Equal(3, model.Revisions.Count);
        Assert.Contains("revisions", DocumentEditorViewModel.DetailValues);
    }

    [Fact]
    public async Task DetailErrorsGoesToTheFirstError()
    {
        var (model, _, _, page) = Make(ErrorDocId);
        await model.LoadAsync();
        await model.ShowDetailAsync(" Errors ");
        Assert.Equal(3, page.FocusedLine);
        Assert.True(model.ShowErrorPanel);
        await model.ShowDetailAsync("unknown");
        await model.ShowDetailAsync(null);
    }

    [Fact]
    public void CtrlWInTheEditorAsksTheWindowToClose()
    {
        var (model, _, _, _) = Make();
        var closes = 0;
        model.CloseRequested += () => closes++;
        ((EditorChannel)model.Editor).Receive("""{"type":"close"}""");
        Assert.Equal(1, closes);
    }

    [Fact]
    public void EditorProblemsShowInTheBanner()
    {
        var (model, _, _, _) = Make();
        ((EditorChannel)model.Editor).ReportFailure("The editor page did not load.");
        Assert.Equal("The editor page did not load.", model.ActionErrorMessage);
    }

    /// <summary>An editor whose text arrives only when the gate opens, to hold a save in flight.</summary>
    private sealed class SlowEditor(Task gate) : ISourceEditor
    {
        public event Action<bool>? DirtyChanged { add { } remove { } }
        public event Action<int>? CursorLineChanged { add { } remove { } }
        public event Action? SaveRequested { add { } remove { } }
        public event Action? CompileRequested { add { } remove { } }
        public event Action? CloseRequested { add { } remove { } }
        public event Action<string>? ProblemReported { add { } remove { } }
        public bool IsReady => true;
        public void SetText(string text, bool latex) { }
        public void MarkSaved(string text) { }
        public void SetErrorLines(IReadOnlyList<int> lines) { }
        public void GoToLine(int line) { }
        public void Focus() { }

        public async Task<string?> CurrentTextAsync()
        {
            await gate;
            return "text";
        }

        public Task<bool> ReplaceFirstAsync(string find, string replacement) => Task.FromResult(false);
    }
}

/// <summary>The view model against the real core in a temp folder (with or without a LaTeX engine on this machine).</summary>
public class DocumentEditorCoreTests
{
    [Fact]
    public async Task SaveRevisionsDiffAndRestoreAgainstTheRealCore()
    {
        await using var data = await TempData.OpenAsync();
        var tex = Path.Combine(data.Directory, "base.tex");
        File.WriteAllText(tex, "\\documentclass{article}\n\\begin{document}\nAlex Example\n\\end{document}\n");
        await data.Core.UploadCvAsync(tex);
        var baseCv = await data.Core.BaseCvAsync();
        Assert.NotNull(baseCv);

        var channel = new EditorChannel();
        var page = new FakeEditorPage(channel);
        var model = new DocumentEditorViewModel(data.Core, new FakeShell(), baseCv.id, channel);
        await model.LoadAsync();
        Assert.Equal("Base CV", model.Title);
        Assert.Contains("Alex Example", page.Text);

        page.Type(page.Text.Replace("Alex Example", "Alex Q. Example"));
        model.Note = "middle initial";
        await model.SaveAsync();
        Assert.Null(model.ActionError);
        Assert.False(model.IsDirty);
        Assert.Contains("Alex Q. Example", (await data.Core.GetDocumentAsync(baseCv.id)).source);
        // With an engine there is a PDF to preview; without one the failure is a compile error, not an exception.
        if (model.Document!.status == "ok")
        {
            Assert.True(model.HasPdf);
            Assert.True(File.Exists(model.PdfPath));
            Assert.True(model.ShowPdf);
        }
        else
        {
            Assert.Equal("error", model.Document.status);
            Assert.True(model.ShowErrorPanel);
        }

        await model.ShowDetailAsync("revisions");
        Assert.True(model.Revisions.Count >= 2);
        Assert.Equal("middle initial", model.Revisions[0].Note);
        Assert.Equal(new DiffStats(1, 1), model.DiffStats);

        await model.RestoreSelectedRevisionAsync();
        Assert.Null(model.ActionError);
        Assert.Contains("Alex Example", page.Text);
        Assert.DoesNotContain("Alex Q. Example", page.Text);
        Assert.Contains("restored", model.Revisions[0].Note);
    }
}
