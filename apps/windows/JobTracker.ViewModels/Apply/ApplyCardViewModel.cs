using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using JobTrackerCore;

namespace JobTracker.ViewModels.Apply;

/// <summary>
/// One prepared application in the queue: the row in the list and everything the detail pane shows (prep note,
/// documents, drafted answers, actions). The prep note, answers and documents arrive after the row
/// (<see cref="SetExtras"/>); until then <see cref="IsDetailLoading"/> is true.
/// </summary>
public sealed partial class ApplyCardViewModel : ObservableObject
{
    private readonly ApplyViewModel _owner;
    private readonly IShell _shell;

    public ApplyCardViewModel(PositionRow row, ApplyViewModel owner, IShell shell)
    {
        _owner = owner;
        _shell = shell;
        Row = row;
        Cv = new ApplyDocumentViewModel(ApplyDocumentKind.Cv, null, false, shell);
        CoverLetter = new ApplyDocumentViewModel(ApplyDocumentKind.CoverLetter, null, false, shell);
    }

    public long Id => Row.id;

    /// <summary>The queue row; replaced on reload (every derived property then changes).</summary>
    [ObservableProperty]
    public partial PositionRow Row { get; set; }

    /// <summary>Null until loaded.</summary>
    [ObservableProperty]
    public partial PositionDetail? Detail { get; private set; }

    /// <summary>Null until loaded.</summary>
    [ObservableProperty]
    public partial IReadOnlyList<DocumentRow>? Documents { get; private set; }

    [ObservableProperty] public partial ApplyDocumentViewModel Cv { get; private set; }
    [ObservableProperty] public partial ApplyDocumentViewModel CoverLetter { get; private set; }

    [ObservableProperty]
    public partial IReadOnlyList<ApplyAnswerViewModel> Answers { get; private set; } = [];

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanAct))]
    [NotifyCanExecuteChangedFor(nameof(MarkAppliedCommand), nameof(NotInterestedCommand))]
    public partial bool IsBusy { get; set; }

    /// <summary>The drafted answers are unfolded (bound TwoWay to the expander).</summary>
    [ObservableProperty]
    public partial bool IsAnswersExpanded { get; set; }

    partial void OnRowChanged(PositionRow value) => OnPropertyChanged(string.Empty);

    /// <summary>Show the loaded prep note, answers and documents.</summary>
    public void SetExtras(PositionDetail detail, IReadOnlyList<DocumentRow> documents)
    {
        Detail = detail;
        Documents = documents;
        Answers = ApplyPrepAnswer.DecodeList(detail.prepAnswersJson).Select(a => new ApplyAnswerViewModel(a, _shell)).ToList();
        Cv = Document(ApplyDocumentKind.Cv);
        CoverLetter = Document(ApplyDocumentKind.CoverLetter);
        OnPropertyChanged(string.Empty);
    }

    private ApplyDocumentViewModel Document(ApplyDocumentKind kind) =>
        new(kind, Documents?.FirstOrDefault(d => d.kind == kind.Raw()), Documents is not null, _shell);

    // ---- header

    public string CompanyName => Row.companyName;
    public string Title => Row.title;
    public bool IsClosed => !Row.isOpen;
    /// <summary>Tone of the "posting closed" badge.</summary>
    public StatusTone ClosedTone => StatusTone.Muted;
    /// <summary>Closed postings stay in the queue, dimmed.</summary>
    public double ContentOpacity => Row.isOpen ? 1 : 0.6;
    public string ScoreText => ApplyScore.Text(Row.matchScore);
    public StatusTone ScoreTone => ApplyScore.Tone(Row.matchScore);
    public string PriorityText => $"prio {Row.priority}";
    public string ScoreToolTip => Row.scoreStale
        ? "Match score (stale: the profile changed since scoring); priority adds freshness"
        : "Match score; priority adds a freshness bonus";
    public string ScoreAutomationName => $"Score {(Row.matchScore?.ToString() ?? "none")}, priority {Row.priority}";

    public string Location => Row.location;
    public bool HasLocation => Row.location.Length > 0;
    public string Salary => Row.salary;
    public bool HasSalary => Row.salary.Length > 0;

    /// <summary>"posted 3 days ago", "first seen today" (when the posting date is unknown), "posted —".</summary>
    public string PostedText
    {
        get
        {
            var source = Row.postedAt ?? Row.firstSeenAt;
            if (DateFormatting.Parse(source, _owner.TimeZone) is not { } date) return "posted —";
            var days = DateFormatting.DaysSince(date, _owner.Clock(), _owner.TimeZone);
            var age = days switch
            {
                0 => "today",
                1 => "yesterday",
                _ => $"{days} days ago",
            };
            return (Row.postedAt is null ? "first seen " : "posted ") + age;
        }
    }

    /// <summary>Second line of the list row: priority and which documents exist.</summary>
    public string ListCaption
    {
        get
        {
            var parts = new List<string> { PriorityText };
            if (Row.hasTailoredCv) parts.Add("CV");
            if (Row.hasCoverLetter) parts.Add("cover letter");
            return string.Join(" · ", parts);
        }
    }

    public string AutomationName => IsClosed ? $"{CompanyName}, {Title}, posting closed" : $"{CompanyName}, {Title}";

    // ---- prep note and answers

    public bool IsDetailLoading => Detail is null;
    public string PrepNote => Detail?.prepNote ?? "";
    public bool HasPrepNote => PrepNote.Length > 0;
    public bool HasAnswers => Answers.Count > 0;
    public string AnswersHeader => Answers.Count == 1 ? "1 drafted answer" : $"{Answers.Count} drafted answers";

    // ---- actions

    public bool CanAct => !IsBusy;
    public bool HasPostingUrl => Uri.TryCreate(Row.url, UriKind.Absolute, out _);
    public string PostingUrl => Row.url;

    [RelayCommand]
    private void OpenPosting()
    {
        if (HasPostingUrl) _shell.Open(Row.url);
    }

    [RelayCommand]
    private void ShowPosition() => _shell.ShowPosition(Row.id);

    [RelayCommand(CanExecute = nameof(CanAct))]
    private Task MarkAppliedAsync() => _owner.MarkAppliedAsync(this);

    [RelayCommand(CanExecute = nameof(CanAct))]
    private Task NotInterestedAsync() => _owner.SetStatusAsync(this, "not_interested");
}
