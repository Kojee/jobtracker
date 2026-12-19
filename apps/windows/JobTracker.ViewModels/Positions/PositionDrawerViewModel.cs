using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using JobTrackerCore;

namespace JobTracker.ViewModels.Positions;

/// <summary>A document of the position, in the drawer.</summary>
public sealed record PositionDocumentItem(DocumentRow Document)
{
    public long Id => Document.id;
    public string Label => PositionFormatting.DocumentLabel(Document.kind);
    /// <summary>Segoe Fluent Icons: a page for the CV, an envelope for the rest.</summary>
    public string Glyph => Document.kind == "cv" ? "" : "";
    public string StatusLabel => PositionFormatting.DocumentStatus(Document.status).Label;
    public StatusTone StatusTone => PositionFormatting.DocumentStatus(Document.status).Tone;
    public string PagesText => Document.pageCount is { } pages ? PositionFormatting.Plural(pages, "page") : "";
    public bool HasPages => Document.pageCount is not null;
    public string SentText => Document.sent ? "Sent" : "";
    public bool IsSent => Document.sent;
    public string OpenLabel => Document.kind == "cv" ? "Open CV editor" : "Open cover letter";
}

public sealed record PositionCommentItem(CommentRow Comment)
{
    public long Id => Comment.id;
    public string Text => Comment.text;
    public string DateText => DateFormatting.ShortDateTime(Comment.createdAt);
}

public sealed record PositionSkillItem(PositionSkillRow Skill)
{
    public string Name => Skill.name;
    public StatusTone Tone => PositionFormatting.SkillLevelTone(Skill.level);
    public string ToolTip => $"{StatusStyle.Humanize(Skill.level)}{(Skill.required ? ", required" : ", nice to have")}";
}

/// <summary>
/// The details of one position (macOS PositionDrawer): tracking fields, match, documents, prepared application,
/// skills, notes, comments, description, and the edit/delete actions. One instance lives as long as the page;
/// <see cref="LoadAsync"/> switches it to another position. Writes go through <c>UpdatePosition</c> and report the
/// new row with <see cref="Changed"/> so the list updates in place.
/// </summary>
public sealed partial class PositionDrawerViewModel : ObservableObject
{
    private readonly ICoreClient _core;
    private readonly IShell _shell;
    private int _generation;
    /// <summary>Set while the view model itself writes TwoWay-bound inputs, so their setters do not save.</summary>
    private bool _applying;

    public PositionDrawerViewModel(ICoreClient core, IShell shell)
    {
        _core = core;
        _shell = shell;
        PassReasonPicks = PassReason.QuickPicks
            .Select(p => new PassReasonPick(p, () => PassReasonText, text =>
            {
                PassReasonText = text;
                // A quick pick (not typing) saves at once.
                CurrentSave = SavePassReasonAsync();
            }))
            .ToList();
    }

    /// <summary>The row after a write (status, dates, edits, comments, documents).</summary>
    public event Action<PositionRow>? Changed;
    /// <summary>The position was deleted.</summary>
    public event Action<long>? Deleted;

    /// <summary>The save started by the status picker or the date picker, if any (tests await it).</summary>
    public Task CurrentSave { get; private set; } = Task.CompletedTask;

    /// <summary>Raised by "Edit details…": the page shows the dialog and calls <see cref="SaveEditAsync"/>.</summary>
    public event Action<PositionEditForm>? EditRequested;

    // ---- state

    /// <summary>The position shown (or being loaded); null when nothing is selected.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsEmpty))]
    public partial long? PositionId { get; private set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasDetail), nameof(IsEmpty), nameof(ShowSpinner))]
    public partial PositionDetail? Detail { get; private set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ShowSpinner))]
    public partial bool IsLoading { get; private set; }

    /// <summary>A write in progress (create document, delete): the drawer's inputs are disabled.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsIdle))]
    public partial bool IsBusy { get; private set; }

    public bool IsIdle => !IsBusy;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasLoadError), nameof(LoadErrorTitle), nameof(LoadErrorMessage), nameof(ShowSpinner))]
    public partial AppError? LoadError { get; private set; }

    public bool HasDetail => Detail is not null && LoadError is null;
    public bool IsEmpty => PositionId is null;
    public bool ShowSpinner => IsLoading && Detail is null && LoadError is null;
    public bool HasLoadError => LoadError is not null;
    public string LoadErrorTitle => LoadError?.Kind == AppErrorKind.NotFound ? "Position not found" : "Could not load the position";
    public string LoadErrorMessage => LoadError?.Message ?? "";

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasActionError), nameof(ActionErrorTitle), nameof(ActionErrorMessage))]
    public partial AppError? ActionError { get; private set; }

    public bool HasActionError => ActionError is not null;
    public string ActionErrorTitle => ActionError?.Title ?? "";
    public string ActionErrorMessage => ActionError?.Message ?? "";

    [RelayCommand]
    private void DismissActionError() => ActionError = null;

    // ---- header

    public string CompanyName => Detail?.row.companyName ?? "";
    public string Title => Detail?.row.title ?? "";
    public string Status => Detail?.row.status ?? "new";
    public bool IsClosed => Detail is { row.isOpen: false };
    public string Location => Detail?.row.location ?? "";
    public bool HasLocation => Location.Length > 0;
    public string Salary => Detail?.row.salary ?? "";
    public bool HasSalary => Salary.Length > 0;
    public string Url => Detail?.row.url ?? "";
    public bool HasUrl => !string.IsNullOrWhiteSpace(Url);
    public string MetaLine => Detail is { } d ? PositionFormatting.MetaLine(d) : "";

    // ---- tracking

    /// <summary>Labels of <see cref="StatusStyle.PositionStatuses"/>, in order, for the status picker.</summary>
    public IReadOnlyList<string> StatusLabels { get; } = StatusStyle.PositionStatuses.Select(s => StatusStyle.Position(s).Label).ToList();

    /// <summary>Index in <see cref="StatusLabels"/>; setting it saves the new status.</summary>
    [ObservableProperty]
    public partial int StatusIndex { get; set; } = -1;

    partial void OnStatusIndexChanged(int value)
    {
        if (_applying || Detail is null || value < 0 || value >= StatusStyle.PositionStatuses.Count) return;
        var status = StatusStyle.PositionStatuses[value];
        if (status != Detail.row.status) CurrentSave = SaveStatusAsync(status);
    }

    /// <summary>The application day for the date picker; setting it saves <c>applied_at</c>, null clears it.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasAppliedDate))]
    public partial DateTimeOffset? AppliedDate { get; set; }

    public bool HasAppliedDate => AppliedDate is not null;

    partial void OnAppliedDateChanged(DateTimeOffset? value)
    {
        if (_applying || Detail is null) return;
        var day = value is { } date ? DateFormatting.DayString(DateOnly.FromDateTime(date.Date)) : "";
        if (day != (Detail.row.appliedAt ?? "")) CurrentSave = SaveAsync(new PositionPatch(appliedAt: day));
    }

    [RelayCommand]
    private void ClearAppliedDate() => AppliedDate = null;

    [RelayCommand]
    private void SetAppliedToday() => AppliedDate = DateTimeOffset.Now.Date;

    public string InterviewedText => DateFormatting.Short(Detail?.interviewedAt);
    public string RejectedText => DateFormatting.Short(Detail?.rejectedAt);

    [ObservableProperty]
    public partial string NextAction { get; set; } = "";

    [ObservableProperty]
    public partial string Contact { get; set; } = "";

    /// <summary>The reason row shows for Not interested positions; /match reads the reason.</summary>
    public bool ShowPassReason => Detail?.row.status == "not_interested";

    /// <summary>Why the user passed on it; saved when the box loses focus or a quick pick is toggled.</summary>
    [ObservableProperty]
    public partial string PassReasonText { get; set; } = "";

    partial void OnPassReasonTextChanged(string value)
    {
        foreach (var pick in PassReasonPicks ?? []) pick.Refresh();
    }

    public IReadOnlyList<PassReasonPick> PassReasonPicks { get; }

    // ---- match

    public string ScoreText => Detail?.row.matchScore?.ToString() ?? "–";
    public StatusTone ScoreTone => ScoreBands.Of(Detail?.row.matchScore).Tone();
    public string ScoreBandLabel => ScoreBands.Of(Detail?.row.matchScore).Label();
    public bool IsScoreStale => Detail?.row.scoreStale == true;
    public string PriorityText => Detail is { } d ? $"Priority {d.row.priority}" : "";
    public string MatchRationale => Detail?.matchRationale ?? "";
    public bool HasMatchRationale => MatchRationale.Length > 0;

    // ---- documents

    public ObservableCollection<PositionDocumentItem> Documents { get; } = [];

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanCreateCv), nameof(CanCreateCoverLetter))]
    public partial int DocumentsVersion { get; private set; }

    public bool CanCreateCv => Detail is not null && Documents.All(d => d.Document.kind != "cv");
    public bool CanCreateCoverLetter => Detail is not null && Documents.All(d => d.Document.kind != "cover_letter");
    public string DocumentsHint => Detail is { } d
        ? $"Run /tailor {d.row.id} from your agent to adapt the CV to this posting. Marking the position Applied freezes both documents as sent."
        : "";

    // ---- prepared application

    public IReadOnlyList<PrepAnswer> PrepAnswers => PrepAnswer.Decode(Detail?.prepAnswersJson);
    public bool ShowPrep => Detail is { } d && (d.row.preparedAt is not null || d.prepNote.Length > 0 || PrepAnswers.Count > 0);
    public string PreparedText => Detail?.row.preparedAt is { } at ? $"Prepared {DateFormatting.ShortDateTime(at)}" : "";
    public bool HasPreparedText => PreparedText.Length > 0;
    public string PrepNote => Detail?.prepNote ?? "";
    public bool HasPrepNote => PrepNote.Length > 0;
    public bool HasPrepAnswers => PrepAnswers.Count > 0;
    public string PrepAnswersHeader => $"{PositionFormatting.Plural(PrepAnswers.Count, "drafted answer")}";

    // ---- skills

    public IReadOnlyList<PositionSkillItem> Skills => Detail?.skills.Select(s => new PositionSkillItem(s)).ToList() ?? [];
    public bool HasSkills => Detail is { skills.Count: > 0 };

    // ---- notes

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(NotesDirty), nameof(NotesHint))]
    [NotifyCanExecuteChangedFor(nameof(SaveNotesCommand))]
    public partial string Notes { get; set; } = "";

    public bool NotesDirty => Detail is not null && Detail.notes != Notes;
    public string NotesHint => NotesDirty ? "Unsaved; saved when you leave the field" : "Interview prep, stories, questions to ask";

    // ---- comments

    public IReadOnlyList<PositionCommentItem> Comments => Detail?.comments.Select(c => new PositionCommentItem(c)).ToList() ?? [];
    public bool HasComments => Detail is { comments.Count: > 0 };

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanAddComment))]
    [NotifyCanExecuteChangedFor(nameof(AddCommentCommand))]
    public partial string NewComment { get; set; } = "";

    public bool CanAddComment => NewComment.Trim().Length > 0;

    // ---- description

    public string Description => Detail?.description ?? "";
    public bool HasDescription => Description.Length > 0;

    // ---- loading

    /// <summary>Show nothing (no selection, or the position was deleted).</summary>
    public void Clear()
    {
        _generation++;
        PositionId = null;
        Detail = null;
        LoadError = null;
        ActionError = null;
        IsLoading = false;
        _applying = true;
        Documents.Clear();
        DocumentsVersion++;
        Notes = NextAction = Contact = NewComment = PassReasonText = "";
        StatusIndex = -1;
        AppliedDate = null;
        _applying = false;
        OnPropertyChanged(string.Empty);
        SaveNotesCommand.NotifyCanExecuteChanged();
    }

    /// <summary>Show a position: its detail and documents. A failure to list the documents leaves the list empty.</summary>
    public async Task LoadAsync(long id)
    {
        var generation = ++_generation;
        if (PositionId != id)
        {
            Detail = null;
            NewComment = "";
            _applying = true;
            Documents.Clear();
            DocumentsVersion++;
            _applying = false;
        }
        PositionId = id;
        LoadError = null;
        ActionError = null;
        IsLoading = true;
        try
        {
            var detail = await _core.GetPositionAsync(id);
            List<DocumentRow> documents;
            try
            {
                documents = await _core.PositionDocumentsAsync(id);
            }
            catch (AppError)
            {
                documents = [];
            }
            if (generation != _generation) return;
            SetDocuments(documents);
            Apply(detail, resetText: true);
        }
        catch (Exception e)
        {
            if (generation != _generation) return;
            LoadError = AppError.From(e);
        }
        finally
        {
            if (generation == _generation) IsLoading = false;
        }
    }

    [RelayCommand]
    private async Task RetryAsync()
    {
        if (PositionId is { } id) await LoadAsync(id);
    }

    /// <summary>
    /// The data changed elsewhere: show the shown position's new state, keeping what the user is typing. A position
    /// deleted meanwhile shows "Position not found".
    /// </summary>
    public async Task RefreshAsync()
    {
        if (PositionId is not { } id || Detail is null) return;
        var generation = _generation;
        try
        {
            var detail = await _core.GetPositionAsync(id);
            List<DocumentRow> documents;
            try
            {
                documents = await _core.PositionDocumentsAsync(id);
            }
            catch (AppError)
            {
                documents = [];
            }
            if (generation != _generation || PositionId != id) return;
            SetDocuments(documents);
            Apply(detail, resetText: false);
        }
        catch (Exception e)
        {
            if (generation != _generation || PositionId != id) return;
            LoadError = AppError.From(e);
        }
    }

    /// <summary>Show <paramref name="detail"/>; text fields keep what the user is typing unless <paramref name="resetText"/>.</summary>
    private void Apply(PositionDetail detail, bool resetText)
    {
        var previous = Detail;
        _applying = true;
        try
        {
            var keepNotes = !resetText && previous is not null && previous.notes != Notes;
            var keepNext = !resetText && previous is not null && previous.nextAction != NextAction;
            var keepContact = !resetText && previous is not null && previous.contact != Contact;
            var keepReason = !resetText && previous is not null && previous.passReason != PassReasonText;
            Detail = detail;
            if (!keepNotes) Notes = detail.notes;
            if (!keepNext) NextAction = detail.nextAction;
            if (!keepContact) Contact = detail.contact;
            if (!keepReason) PassReasonText = detail.passReason;
            StatusIndex = IndexOfStatus(detail.row.status);
            AppliedDate = DateFormatting.ParseDay(detail.row.appliedAt) is { } day
                ? new DateTimeOffset(day.ToDateTime(TimeOnly.MinValue), TimeZoneInfo.Local.GetUtcOffset(day.ToDateTime(TimeOnly.MinValue)))
                : null;
        }
        finally
        {
            _applying = false;
        }
        // Everything derived from the detail.
        OnPropertyChanged(string.Empty);
        SaveNotesCommand.NotifyCanExecuteChanged();
    }

    private static int IndexOfStatus(string status)
    {
        for (var i = 0; i < StatusStyle.PositionStatuses.Count; i++)
        {
            if (StatusStyle.PositionStatuses[i] == status) return i;
        }
        return -1;
    }

    private void SetDocuments(IEnumerable<DocumentRow> documents)
    {
        // Sort (and so materialize) before clearing: the input may be a query over Documents itself.
        var sorted = PositionFormatting.SortedDocuments(documents);
        Documents.Clear();
        foreach (var doc in sorted) Documents.Add(new PositionDocumentItem(doc));
        DocumentsVersion++;
    }

    // ---- writes

    /// <summary>Patch the position; true when saved. Failures show in the drawer and revert the inputs.</summary>
    public async Task<bool> SaveAsync(PositionPatch patch)
    {
        if (PositionId is not { } id) return false;
        var generation = _generation;
        try
        {
            var updated = await _core.UpdatePositionAsync(id, patch);
            if (generation != _generation) return true;
            // A status change to applied snapshots the documents as sent: keep the list current.
            if (patch.status is not null)
            {
                try
                {
                    SetDocuments(await _core.PositionDocumentsAsync(id));
                }
                catch (AppError)
                {
                    // The documents list stays as it was.
                }
            }
            Apply(updated, resetText: false);
            ActionError = null;
            Changed?.Invoke(updated.row);
            await _core.RefreshStatsAsync();
            return true;
        }
        catch (Exception e)
        {
            if (generation != _generation) return false;
            ActionError = AppError.From(e);
            if (Detail is { } d) Apply(d, resetText: false);
            return false;
        }
    }

    private Task<bool> SaveStatusAsync(string status) => SaveAsync(new PositionPatch(status: status));

    [RelayCommand(CanExecute = nameof(NotesDirty))]
    private async Task SaveNotesAsync()
    {
        if (Detail is not { } d || d.notes == Notes) return;
        await SaveAsync(new PositionPatch(notes: Notes));
    }

    [RelayCommand]
    private async Task SaveNextActionAsync()
    {
        if (Detail is not { } d || d.nextAction == NextAction) return;
        await SaveAsync(new PositionPatch(nextAction: NextAction));
    }

    [RelayCommand]
    private async Task SaveContactAsync()
    {
        if (Detail is not { } d || d.contact == Contact) return;
        await SaveAsync(new PositionPatch(contact: Contact));
    }

    [RelayCommand]
    private async Task SavePassReasonAsync()
    {
        if (Detail is not { } d || d.passReason == PassReasonText) return;
        await SaveAsync(new PositionPatch(passReason: PassReasonText));
    }

    /// <summary>
    /// Leaving the position (another selection, the page): save what was typed but not committed. Failures go to the
    /// window's banner, since the drawer is about to show something else.
    /// </summary>
    public async Task SaveDirtyAsync()
    {
        if (PositionId is not { } id || Detail is not { } d) return;
        var patch = new PositionPatch(
            nextAction: d.nextAction != NextAction ? NextAction : null,
            contact: d.contact != Contact ? Contact : null,
            notes: d.notes != Notes ? Notes : null,
            passReason: d.passReason != PassReasonText ? PassReasonText : null);
        if (patch.notes is null && patch.nextAction is null && patch.contact is null && patch.passReason is null) return;
        try
        {
            var updated = await _core.UpdatePositionAsync(id, patch);
            if (PositionId == id) Apply(updated, resetText: false);
            Changed?.Invoke(updated.row);
        }
        catch (Exception e)
        {
            _core.Report(e);
        }
    }

    [RelayCommand(CanExecute = nameof(CanAddComment))]
    private async Task AddCommentAsync()
    {
        var text = NewComment.Trim();
        if (text.Length == 0 || PositionId is not { } id) return;
        try
        {
            await _core.AddCommentAsync(id, text);
            NewComment = "";
            await ReloadDetailAsync();
        }
        catch (Exception e)
        {
            ActionError = AppError.From(e);
        }
    }

    [RelayCommand]
    private async Task DeleteCommentAsync(PositionCommentItem? comment)
    {
        if (comment is null) return;
        try
        {
            await _core.DeleteCommentAsync(comment.Id);
            await ReloadDetailAsync();
        }
        catch (Exception e)
        {
            ActionError = AppError.From(e);
        }
    }

    [RelayCommand]
    private Task CreateCvAsync() => CreateDocumentAsync("cv");

    [RelayCommand]
    private Task CreateCoverLetterAsync() => CreateDocumentAsync("cover_letter");

    private async Task CreateDocumentAsync(string kind)
    {
        if (PositionId is not { } id) return;
        IsBusy = true;
        try
        {
            var doc = await _core.CreatePositionDocumentAsync(id, kind);
            SetDocuments(Documents.Select(d => d.Document).Where(d => d.id != doc.id).Append(doc));
            await ReloadDetailAsync();
            await _core.RefreshStatsAsync();
        }
        catch (Exception e)
        {
            ActionError = AppError.From(e);
        }
        finally
        {
            IsBusy = false;
        }
    }

    [RelayCommand]
    private void OpenDocument(PositionDocumentItem? document)
    {
        if (document is not null) _shell.OpenDocumentEditor(document.Id);
    }

    [RelayCommand]
    private void OpenPosting()
    {
        if (HasUrl) _shell.Open(Url);
    }

    [RelayCommand]
    private void CopyLink()
    {
        if (HasUrl) _shell.CopyToClipboard(Url);
    }

    [RelayCommand]
    private void EditDetails()
    {
        if (Detail is { } d) EditRequested?.Invoke(new PositionEditForm(d));
    }

    /// <summary>Save the edit dialog; false (and the form's error) keeps the dialog open.</summary>
    public async Task<bool> SaveEditAsync(PositionEditForm form)
    {
        if (!form.CanSave) return false;
        if (!form.HasChanges) return true;
        form.IsBusy = true;
        try
        {
            var saved = await SaveAsync(form.ToPatch());
            form.ErrorText = saved ? "" : ActionErrorMessage;
            if (!saved) ActionError = null;
            return saved;
        }
        finally
        {
            form.IsBusy = false;
        }
    }

    [RelayCommand]
    private async Task DeleteAsync()
    {
        if (PositionId is not { } id || Detail is not { } d) return;
        var confirmed = await _shell.ConfirmAsync($"Delete “{d.row.title}”?",
            "Its comments, skills and documents are hidden with it, and scans will not bring it back. "
                + "Adding the posting’s URL again restores it.",
            "Delete position", destructive: true);
        if (!confirmed) return;
        IsBusy = true;
        try
        {
            await _core.DeletePositionAsync(id);
            Clear();
            Deleted?.Invoke(id);
            await _core.RefreshStatsAsync();
        }
        catch (Exception e)
        {
            ActionError = AppError.From(e);
        }
        finally
        {
            IsBusy = false;
        }
    }

    /// <summary>Re-read the detail (comments, document flags) without discarding typed text.</summary>
    private async Task ReloadDetailAsync()
    {
        if (PositionId is not { } id) return;
        try
        {
            var detail = await _core.GetPositionAsync(id);
            if (PositionId != id) return;
            Apply(detail, resetText: false);
            Changed?.Invoke(detail.row);
        }
        catch (Exception e)
        {
            ActionError = AppError.From(e);
        }
    }
}
