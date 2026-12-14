using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using JobTrackerCore;

namespace JobTracker.ViewModels.Documents;

/// <summary>
/// State and actions of one document editor window (port of the macOS <c>DocumentEditorModel</c>): load, edit
/// (the text lives in the CodeMirror page behind <see cref="ISourceEditor"/>), dirty state, save (which compiles),
/// compile, compile errors with line numbers, the revisions list, restore and the diff against a revision.
/// </summary>
public sealed partial class DocumentEditorViewModel : ObservableObject
{
    private readonly ICoreClient _core;
    private readonly IShell _shell;

    public DocumentEditorViewModel(ICoreClient core, IShell shell, long documentId, ISourceEditor? editor = null)
    {
        _core = core;
        _shell = shell;
        DocumentId = documentId;
        Editor = editor ?? new EditorChannel();
        Editor.DirtyChanged += dirty => IsDirty = dirty;
        Editor.CursorLineChanged += line => CursorLine = line;
        Editor.SaveRequested += () => _ = SaveAsync();
        Editor.CompileRequested += () => _ = CompileAsync();
        Editor.CloseRequested += () => CloseRequested?.Invoke();
        Editor.ProblemReported += message => ActionError = new AppError(AppErrorKind.Failed, message);
    }

    public long DocumentId { get; }
    public ISourceEditor Editor { get; }

    /// <summary>Ctrl+W pressed inside the source editor: the window closes itself (asking about unsaved edits).</summary>
    public event Action? CloseRequested;

    // ---- state

    [ObservableProperty] public partial DocumentRow? Document { get; private set; }
    [ObservableProperty] public partial AppError? LoadError { get; private set; }
    /// <summary>Failure of the last action (save, compile, restore...), shown in a banner above the panes.</summary>
    [ObservableProperty] public partial AppError? ActionError { get; set; }
    [ObservableProperty] public partial string Title { get; private set; } = "Document";
    [ObservableProperty] public partial bool IsDirty { get; private set; }
    [ObservableProperty] public partial bool IsSaving { get; private set; }
    [ObservableProperty] public partial bool IsCompiling { get; private set; }
    [ObservableProperty] public partial int CursorLine { get; private set; } = 1;
    /// <summary>Optional note for the next save's revision.</summary>
    [ObservableProperty] public partial string Note { get; set; } = "";
    /// <summary>Bumped after each load, save, compile and restore so the preview re-reads the PDF written at the same path.</summary>
    [ObservableProperty] public partial int PdfReloadToken { get; private set; }
    /// <summary>Set by the window when the PDF exists but cannot be shown (copy failed, viewer failed).</summary>
    [ObservableProperty] public partial string? PreviewProblem { get; set; }
    [ObservableProperty] public partial IReadOnlyList<CompileErrorItem> Errors { get; private set; } = [];

    [ObservableProperty] public partial bool ShowRevisions { get; set; }
    public ObservableCollection<DocumentRevisionItem> Revisions { get; } = [];
    [ObservableProperty] public partial bool RevisionsLoading { get; private set; }
    [ObservableProperty] public partial DocumentRevisionItem? SelectedRevision { get; private set; }
    /// <summary>Diff from the selected revision to the current editor text.</summary>
    [ObservableProperty] public partial IReadOnlyList<DiffLine> DiffLines { get; private set; } = [];
    /// <summary>What the diff view shows: <see cref="DiffLines"/> with long unchanged runs collapsed.</summary>
    [ObservableProperty] public partial IReadOnlyList<DocumentDiffRow> DiffRows { get; private set; } = [];

    // ---- derived, for bindings

    public bool IsLoaded => Document is not null;
    public bool IsLoading => Document is null && LoadError is null;
    public bool HasLoadError => LoadError is not null;
    public string LoadErrorText => LoadError?.Message ?? "";
    public bool IsBusy => IsSaving || IsCompiling;
    public bool CanAct => Document is not null && !IsBusy;
    public bool IsCv => Document?.IsCv() ?? true;
    /// <summary>A cover letter is plain text: show the hint under the source.</summary>
    public bool ShowCoverLetterHint => Document is { } doc && !doc.IsCv();

    /// <summary>The window's title: the document name, with <c>*</c> in front while there are unsaved changes.</summary>
    public string WindowTitle => (IsDirty ? "*" : "") + Title;

    public bool HasActionError => ActionError is not null;
    public string ActionErrorTitle => ActionError?.Title ?? "";
    public string ActionErrorMessage => ActionError?.Message ?? "";

    public StatusStyle Status => DocumentNames.StatusStyle(Document?.status ?? DocumentNames.StatusNever, IsBusy);
    public string StatusLabel => Status.Label;
    public StatusTone StatusTone => Status.Tone;

    public bool HasPageCount => Document is { pageCount: not null, pdfPath: not null };
    public string PageCountText => Document?.pageCount is { } pages ? (pages == 1 ? "1 page" : $"{pages} pages") : "";
    /// <summary>A CV longer than one page is flagged (it usually should fit on one).</summary>
    public bool IsPageCountWarning => Document is { } doc && doc.IsCv() && doc.pageCount > 1;
    public string PageCountToolTip => IsPageCountWarning ? "A CV usually fits on one page" : "Pages in the compiled PDF";

    public bool HasErrors => Errors.Count > 0;
    public string ErrorCountText => Errors.Count == 1 ? "1 error" : $"{Errors.Count} errors";
    /// <summary>The error list under the source: when the last compile failed, even without a line number.</summary>
    public bool ShowErrorPanel => Document?.status == DocumentNames.StatusError || Errors.Count > 0;
    public bool ShowNoLineErrorHint => ShowErrorPanel && Errors.Count == 0;

    public string CursorText => $"Line {CursorLine}";
    public string SaveText => IsSaving ? "Saving…" : "Save";
    public string CompileToolTip => IsDirty
        ? "Compile the saved version (Ctrl+B); save to compile your edits"
        : "Compile again (Ctrl+B)";

    public string? PdfPath => Document?.pdfPath;
    public bool HasPdf => Document?.pdfPath is not null;
    /// <summary>The preview web view is visible: there is a PDF, it could be shown, and the revisions are not open.</summary>
    public bool ShowPdf => !ShowRevisions && HasPdf && PreviewProblem is null;
    /// <summary>The native "no PDF" panel replaces the preview.</summary>
    public bool ShowNoPdf => !ShowRevisions && Document is not null && !ShowPdf;
    /// <summary>The PDF is from an earlier compile: the last one failed.</summary>
    public bool ShowStalePdfNote => ShowPdf && Document?.status == DocumentNames.StatusError;
    public string NoPdfTitle => PreviewProblem is not null ? "Cannot show the PDF" : "No PDF yet";
    public string NoPdfMessage => PreviewProblem
        ?? (Document?.status == DocumentNames.StatusError
            ? "The document does not compile. Fix the errors listed below the source."
            : "Save or compile (Ctrl+B) to produce the PDF.");

    public bool HasSelectedRevision => SelectedRevision is not null;
    public bool ShowRevisionPlaceholder => SelectedRevision is null;
    public DiffStats DiffStats => LineDiff.Stats(DiffLines);
    public string AddedText => $"+{DiffStats.Added}";
    public string RemovedText => $"−{DiffStats.Removed}";
    public bool IsIdentical => SelectedRevision is not null && DiffStats.IsEmpty;
    public bool ShowDiff => SelectedRevision is not null && !DiffStats.IsEmpty;
    public bool CanRevealRevisionPdf => SelectedRevision is { IsSent: true, HasPdf: true };
    public bool ShowNoRevisions => Revisions.Count == 0 && !RevisionsLoading;

    private static readonly string[] Derived =
    [
        nameof(IsLoaded), nameof(IsLoading), nameof(HasLoadError), nameof(LoadErrorText), nameof(IsBusy), nameof(CanAct),
        nameof(IsCv), nameof(ShowCoverLetterHint), nameof(WindowTitle), nameof(HasActionError), nameof(ActionErrorTitle),
        nameof(ActionErrorMessage), nameof(Status), nameof(StatusLabel), nameof(StatusTone), nameof(HasPageCount),
        nameof(PageCountText), nameof(IsPageCountWarning), nameof(PageCountToolTip), nameof(HasErrors),
        nameof(ErrorCountText), nameof(ShowErrorPanel), nameof(ShowNoLineErrorHint), nameof(CursorText), nameof(SaveText),
        nameof(CompileToolTip), nameof(PdfPath), nameof(HasPdf), nameof(ShowPdf), nameof(ShowNoPdf),
        nameof(ShowStalePdfNote), nameof(NoPdfTitle), nameof(NoPdfMessage), nameof(HasSelectedRevision),
        nameof(ShowRevisionPlaceholder), nameof(DiffStats), nameof(AddedText), nameof(RemovedText), nameof(IsIdentical),
        nameof(ShowDiff), nameof(CanRevealRevisionPdf), nameof(ShowNoRevisions),
    ];

    private bool _raising;

    protected override void OnPropertyChanged(System.ComponentModel.PropertyChangedEventArgs e)
    {
        base.OnPropertyChanged(e);
        if (_raising || Array.IndexOf(Derived, e.PropertyName) >= 0) return;
        _raising = true;
        try
        {
            foreach (var name in Derived) base.OnPropertyChanged(new System.ComponentModel.PropertyChangedEventArgs(name));
        }
        finally
        {
            _raising = false;
        }
    }

    // ---- loading

    [RelayCommand]
    public async Task LoadAsync()
    {
        if (Document is not null) return;
        LoadError = null;
        try
        {
            var doc = await _core.GetDocumentAsync(DocumentId);
            PositionRow? position = null;
            if (doc.positionId is { } positionId)
            {
                try
                {
                    position = (await _core.GetPositionAsync(positionId)).row;
                }
                catch (AppError e)
                {
                    // Only the title needs it.
                    AppLog.Error($"document editor: position {positionId} of document {doc.id}", e);
                }
            }
            Title = DocumentNames.Title(doc, position);
            Apply(doc, resetText: true);
        }
        catch (AppError e)
        {
            LoadError = e;
        }
    }

    private void Apply(DocumentRow doc, bool resetText)
    {
        Document = doc;
        var errors = doc.Errors();
        Errors = errors.Select(e => new CompileErrorItem(e)).ToList();
        if (resetText) Editor.SetText(doc.source, doc.IsCv());
        Editor.SetErrorLines(errors.Where(e => e.Line is not null).Select(e => e.Line!.Value).ToList());
        PreviewProblem = null;
        PdfReloadToken++;
    }

    // ---- actions

    /// <summary>Save the editor text as a new revision (the core compiles it), then reload the PDF.</summary>
    [RelayCommand]
    public async Task SaveAsync()
    {
        if (Document is null || IsBusy) return;
        IsSaving = true;
        try
        {
            var text = await Editor.CurrentTextAsync();
            if (text is null)
            {
                ActionError = new AppError(AppErrorKind.Failed,
                    "Could not read the text from the source editor, so nothing was saved. Try again; if it keeps failing, copy your edits out before closing.");
                return;
            }
            var doc = await _core.SaveDocumentAsync(DocumentId, text, Note.Trim());
            Editor.MarkSaved(text);
            // The page re-reports within ~120 ms if the text changed during the compile.
            IsDirty = false;
            Note = "";
            Apply(doc, resetText: false);
            ActionError = null;
            if (ShowRevisions) await LoadRevisionsAsync();
        }
        catch (AppError e)
        {
            ActionError = e;
        }
        finally
        {
            IsSaving = false;
        }
    }

    /// <summary>Compile the saved source again (unsaved edits are not compiled; the tooltip says so).</summary>
    [RelayCommand]
    public async Task CompileAsync()
    {
        if (Document is null || IsBusy) return;
        IsCompiling = true;
        try
        {
            Apply(await _core.CompileDocumentAsync(DocumentId), resetText: false);
            ActionError = null;
        }
        catch (AppError e)
        {
            ActionError = e;
        }
        finally
        {
            IsCompiling = false;
        }
    }

    [RelayCommand]
    public void GoToError(CompileErrorItem? error)
    {
        if (error?.Line is { } line) Editor.GoToLine(line);
    }

    [RelayCommand]
    public void GoToFirstError() => GoToError(Errors.FirstOrDefault(e => e.HasLine));

    [RelayCommand]
    public void DismissError() => ActionError = null;

    [RelayCommand]
    public void RevealPdf()
    {
        if (Document?.pdfPath is { } path) _shell.RevealInFileExplorer(path);
    }

    [RelayCommand]
    public void OpenPdf()
    {
        if (Document?.pdfPath is { } path) _shell.Open(path);
    }

    [RelayCommand]
    public void RevealRevisionPdf()
    {
        if (SelectedRevision?.PdfPath is { } path) _shell.RevealInFileExplorer(path);
    }

    // ---- revisions

    partial void OnShowRevisionsChanged(bool value)
    {
        if (value)
        {
            _revisionsLoad = LoadRevisionsAsync();
        }
        else
        {
            SelectedRevision = null;
            DiffLines = [];
            DiffRows = [];
        }
    }

    private Task _revisionsLoad = Task.CompletedTask;

    public async Task LoadRevisionsAsync()
    {
        RevisionsLoading = true;
        try
        {
            var rows = await _core.ListRevisionsAsync(DocumentId);
            var selectedId = SelectedRevision?.Id;
            Revisions.Clear();
            foreach (var row in rows) Revisions.Add(new DocumentRevisionItem(row));
            OnPropertyChanged(nameof(Revisions));
            if (selectedId is { } id)
            {
                var again = Revisions.FirstOrDefault(r => r.Id == id);
                if (again is not null) await SelectRevisionAsync(again);
                else SelectedRevision = null;
            }
        }
        catch (AppError e)
        {
            ActionError = e;
        }
        finally
        {
            RevisionsLoading = false;
        }
    }

    /// <summary>Show the diff from <paramref name="revision"/> to the current text (null clears the selection).</summary>
    [RelayCommand]
    public async Task SelectRevisionAsync(DocumentRevisionItem? revision)
    {
        SelectedRevision = revision;
        if (revision is null)
        {
            DiffLines = [];
            DiffRows = [];
            return;
        }
        try
        {
            var old = await _core.RevisionSourceAsync(revision.Id);
            var current = await Editor.CurrentTextAsync() ?? Document?.source ?? "";
            // Another revision was picked while this one loaded.
            if (!ReferenceEquals(SelectedRevision, revision)) return;
            var lines = LineDiff.Diff(old, current);
            DiffLines = lines;
            DiffRows = LineDiff.Collapse(lines).Select(r => new DocumentDiffRow(r)).ToList();
        }
        catch (AppError e)
        {
            ActionError = e;
        }
    }

    /// <summary>Restore the selected revision as a new revision, after a confirmation (which warns about unsaved edits).</summary>
    [RelayCommand]
    public async Task RestoreSelectedRevisionAsync()
    {
        if (SelectedRevision is not { } revision || IsBusy) return;
        var message = $"The text from {revision.DateText} is saved as a new revision and replaces the text in the editor.";
        if (IsDirty) message += " Your unsaved edits are discarded.";
        if (!await _shell.ConfirmAsync("Restore this revision?", message, "Restore", destructive: IsDirty)) return;
        IsSaving = true;
        try
        {
            var doc = await _core.RestoreRevisionAsync(revision.Id);
            Apply(doc, resetText: true);
            SelectedRevision = null;
            DiffLines = [];
            DiffRows = [];
            ActionError = null;
            await LoadRevisionsAsync();
        }
        catch (AppError e)
        {
            ActionError = e;
        }
        finally
        {
            IsSaving = false;
        }
    }

    // ---- closing

    /// <summary>
    /// Act on the answer to "save the changes?": Save saves and allows closing only when the save worked; Discard
    /// allows closing; Cancel keeps the window. Returns whether the window may close.
    /// </summary>
    public async Task<bool> ResolveCloseAsync(DocumentCloseChoice choice)
    {
        switch (choice)
        {
            case DocumentCloseChoice.Save:
                await SaveAsync();
                return ActionError is null && !IsDirty;
            case DocumentCloseChoice.Discard:
                return true;
            default:
                return false;
        }
    }

    public string CloseQuestion => $"Save the changes to “{Title}”?";

    // ---- launch detail (snapshots)

    /// <summary>The <c>--detail</c> values this window understands.</summary>
    public static readonly IReadOnlyList<string> DetailValues = ["revisions", "errors"];

    /// <summary>
    /// Show a sub-state right after loading, for snapshots: <c>revisions</c> opens the revisions with the previous
    /// revision selected (its diff to the current text); <c>errors</c> moves the editor to the first compile error.
    /// Unknown values are ignored.
    /// </summary>
    public async Task ShowDetailAsync(string? detail)
    {
        switch (detail?.Trim().ToLowerInvariant())
        {
            case "revisions":
            case "revisions-oldest":
                if (ShowRevisions) await LoadRevisionsAsync();
                else ShowRevisions = true;
                await _revisionsLoad;
                var oldest = detail.Trim().EndsWith("oldest", StringComparison.OrdinalIgnoreCase);
                var pick = oldest ? Revisions.LastOrDefault()
                    : Revisions.Count > 1 ? Revisions[1] : Revisions.FirstOrDefault();
                if (pick is not null) await SelectRevisionAsync(pick);
                break;
            case "errors":
                ShowRevisions = false;
                GoToFirstError();
                break;
        }
    }
}
