using CommunityToolkit.Mvvm.ComponentModel;
using JobTrackerCore;

namespace JobTracker.ViewModels.Positions;

/// <summary>One line of the positions list: the record plus every string and flag its template shows.</summary>
/// <summary>Which columns the positions list shows. The page narrows it when the drawer leaves little room.</summary>
public sealed partial class PositionListLayout : ObservableObject
{
    /// <summary>Below this list width the priority, location and posted columns are hidden.</summary>
    public const double CompactBelow = 760;

    /// <summary>Priority, location and posted: shown when the list is wide enough.</summary>
    [ObservableProperty]
    public partial bool ShowSecondaryColumns { get; set; } = true;

    public void Fit(double listWidth)
    {
        if (listWidth > 0) ShowSecondaryColumns = listWidth >= CompactBelow;
    }
}

public sealed partial class PositionRowViewModel : ObservableObject
{
    private readonly Func<DateTimeOffset> _clock;

    public PositionRowViewModel(PositionRow row, Func<DateTimeOffset>? clock = null, PositionListLayout? layout = null)
    {
        _clock = clock ?? (() => DateTimeOffset.Now);
        Layout = layout ?? new PositionListLayout();
        Row = row;
    }

    /// <summary>Shared by every row of one list: which columns fit.</summary>
    public PositionListLayout Layout { get; }

    /// <summary>The record; replacing it refreshes every derived property.</summary>
    [ObservableProperty]
    public partial PositionRow Row { get; set; }

    partial void OnRowChanged(PositionRow value) => OnPropertyChanged(string.Empty);

    public long Id => Row.id;
    public string Title => Row.title;
    public string CompanyName => Row.companyName;
    public string Location => Row.location;
    public string Url => Row.url;
    public bool HasUrl => !string.IsNullOrWhiteSpace(Row.url);
    public string Status => Row.status;
    public bool IsClosed => !Row.isOpen;
    /// <summary>Closed postings are dimmed.</summary>
    public double TitleOpacity => Row.isOpen ? 1 : 0.6;
    public string TitleToolTip => Row.isOpen ? Row.title : $"{Row.title} (no longer listed)";

    public string PriorityText => Row.priority.ToString();

    public string ScoreText => Row.matchScore?.ToString() ?? "–";
    public StatusTone ScoreTone => ScoreBands.Of(Row.matchScore).Tone();
    public double ScoreOpacity => Row.scoreStale ? 0.6 : 1;
    public string ScoreToolTip => ScoreBands.Of(Row.matchScore).Label() + (Row.scoreStale ? " (scored against an older profile)" : "");

    public string FreshnessText => PositionFormatting.Freshness(Row).Date is { } date ? DateFormatting.Relative(date, _clock()) : "—";
    public bool IsFresh => PositionFormatting.IsFresh(Row, _clock());
    public string FreshnessToolTip => PositionFormatting.Freshness(Row) is ({ } date, var posted)
        ? (posted ? "Posted " : "First seen ") + DateFormatting.Short(date)
        : "No date";

    public bool HasTailoredCv => Row.hasTailoredCv;
    public bool HasCoverLetter => Row.hasCoverLetter;
    public double CvOpacity => Row.hasTailoredCv ? 1 : 0.25;
    public double CoverLetterOpacity => Row.hasCoverLetter ? 1 : 0.25;
    public string DocumentsToolTip => (Row.hasTailoredCv, Row.hasCoverLetter) switch
    {
        (true, true) => "Tailored CV and cover letter",
        (true, false) => "Tailored CV, no cover letter",
        (false, true) => "Cover letter, no tailored CV",
        _ => "No tailored CV or cover letter",
    };

    /// <summary>What a screen reader says for the row.</summary>
    public string AccessibleName =>
        $"{Row.title} at {Row.companyName}, {StatusStyle.Position(Row.status).Label}, score {ScoreText}{(Row.isOpen ? "" : ", closed")}";
}
