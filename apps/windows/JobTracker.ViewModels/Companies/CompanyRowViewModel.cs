using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using JobTrackerCore;

namespace JobTracker.ViewModels.Companies;

/// <summary>One company in the list and in the manual-check list: display strings and its row actions.</summary>
public sealed partial class CompanyRowViewModel : ObservableObject
{
    private readonly CompaniesViewModel _owner;

    public CompanyRowViewModel(CompaniesViewModel owner, CompanyRow row)
    {
        _owner = owner;
        Row = row;
    }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(Name), nameof(Notes), nameof(HasNotes), nameof(CareersUrl), nameof(CareersUrlDisplay),
        nameof(HasCareersUrl), nameof(IsMissingUrl), nameof(AdapterText), nameof(HasAdapter), nameof(ScrapeStatus),
        nameof(ScrapeNote), nameof(ScrapeNoteText), nameof(HasScrapeNote), nameof(LastScannedText), nameof(IsNeverScanned),
        nameof(OpenPositionsText), nameof(HasOpenPositions), nameof(OpenableUrl), nameof(OpenableUrlDisplay),
        nameof(HasOpenableUrl), nameof(IsUnscrapable), nameof(IsCheckedToday), nameof(IsNotCheckedToday),
        nameof(CheckedText), nameof(LastCheckedText), nameof(HasLastChecked), nameof(EditLabel), nameof(DeleteLabel),
        nameof(MarkCheckedToolTip))]
    public partial CompanyRow Row { get; set; }

    public long Id => Row.id;
    public string Name => Row.name;
    public string Notes => Row.notes;
    public bool HasNotes => Row.notes.Length > 0;

    public string CareersUrl => Row.careersUrl;
    public string CareersUrlDisplay => CompanyFilter.WithoutScheme(Row.careersUrl);
    public bool HasCareersUrl => Row.careersUrl.Length > 0;
    public bool IsMissingUrl => Row.careersUrl.Length == 0;

    public string AdapterText => Row.adapter.Length == 0 ? "—" : Row.adapter;
    public bool HasAdapter => Row.adapter.Length > 0;

    /// <summary>For <c>StatusBadge ScrapeStatus</c>.</summary>
    public string ScrapeStatus => Row.scrapeStatus;
    public string ScrapeNote => Row.scrapeNote;
    public string ScrapeNoteText => Row.scrapeNote.Length == 0 ? "—" : Row.scrapeNote;
    public bool HasScrapeNote => Row.scrapeNote.Length > 0;

    public string LastScannedText => DateFormatting.ShortDateTime(Row.lastScannedAt, "Never");
    public bool IsNeverScanned => Row.lastScannedAt is null;

    public string OpenPositionsText => Row.openPositions.ToString();
    public bool HasOpenPositions => Row.openPositions > 0;

    /// <summary>Careers page, else website.</summary>
    public string? OpenableUrl => CompanyFilter.OpenableUrl(Row);
    public string OpenableUrlDisplay => OpenableUrl is { } url ? CompanyFilter.WithoutScheme(url) : "";
    public bool HasOpenableUrl => OpenableUrl is not null;

    public bool IsUnscrapable => Row.scrapeStatus == "unscrapable";

    /// <summary>Marked as checked by hand on today's date (local time).</summary>
    public bool IsCheckedToday =>
        DateFormatting.ParseAsDay(Row.lastCheckedManuallyAt) is { } day
        && day == DateOnly.FromDateTime(_owner.Now().LocalDateTime);

    public bool IsNotCheckedToday => !IsCheckedToday;

    public string CheckedText => IsCheckedToday ? $"Checked today, {TimeOfCheck()}" : "";

    /// <summary>"Last checked 3 days ago" for an earlier check.</summary>
    public string LastCheckedText => Row.lastCheckedManuallyAt is { } at && !IsCheckedToday
        ? $"Last checked {DateFormatting.Relative(at, now: _owner.Now())}"
        : "";

    public bool HasLastChecked => LastCheckedText.Length > 0;

    public string EditLabel => $"Edit {Row.name}";
    public string DeleteLabel => $"Delete {Row.name} and its positions";
    public string MarkCheckedToolTip => $"Record that you looked at {Row.name}'s careers page today";

    private string TimeOfCheck() =>
        DateFormatting.ParseTimestamp(Row.lastCheckedManuallyAt) is { } t
            ? t.ToLocalTime().ToString("t", System.Globalization.CultureInfo.CurrentCulture)
            : "";

    [RelayCommand]
    private Task EditAsync() => _owner.EditAsync(this);

    [RelayCommand]
    private Task DeleteAsync() => _owner.DeleteAsync(this);

    [RelayCommand]
    private Task MarkCheckedAsync() => _owner.MarkCheckedAsync(this);

    [RelayCommand]
    private void OpenPage()
    {
        if (OpenableUrl is { } url) _owner.Shell.Open(url);
    }

    [RelayCommand]
    private void CopyScrapeNote()
    {
        if (HasScrapeNote) _owner.Shell.CopyToClipboard(Row.scrapeNote);
    }
}
