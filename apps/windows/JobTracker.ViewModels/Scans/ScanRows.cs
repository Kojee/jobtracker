using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using JobTrackerCore;

namespace JobTracker.ViewModels.Scans;

/// <summary>One scan run in the runs list: when, how long, and the headline counts.</summary>
public sealed class ScanRunViewModel(ScanRunRow row)
{
    public ScanRunRow Row { get; } = row;
    public ScanSummary Summary { get; } = ScanSummary.Decode(row.summaryJson);

    public long Id => Row.id;
    public string Title => $"Run {Row.id}";
    public string StartedText => DateFormatting.ShortDateTime(Row.startedAt);
    public bool IsUnfinished => Row.finishedAt is null;
    public string? Duration => ScanSummary.Duration(Row);
    public string DurationText => Duration ?? "";
    public bool HasDuration => !IsUnfinished && Duration is not null;

    public string CompaniesText => Summary.Companies == 1 ? "1 company" : $"{Summary.Companies} companies";
    public string NewText => $"{Summary.NewPositionsAuto} new";
    public bool HasNew => Summary.NewPositionsAuto > 0;
    public string ReviewText => $"{Summary.NeedsReview} to review";
    public bool HasReview => Summary.NeedsReview > 0;
    public string ErrorsText => Summary.Errors == 1 ? "1 error" : $"{Summary.Errors} errors";
    public bool HasErrors => Summary.Errors > 0;

    /// <summary>"3 Nov 2026, 07:00 · took 4m 31s", or "started ..., not finished".</summary>
    public string TimesText => IsUnfinished
        ? $"started {StartedText}, not finished"
        : Duration is { } d ? $"{StartedText} · took {d}" : StartedText;

    public string AccessibleName =>
        $"{Title}, {TimesText}, {CompaniesText}"
        + (HasNew ? $", {NewText}" : "") + (HasReview ? $", {ReviewText}" : "") + (HasErrors ? $", {ErrorsText}" : "");
}

/// <summary>A summary tile: label, value, optional detail line and colour family (Muted = plain text).</summary>
public sealed record ScanMetric(string Label, string Value, string Detail = "", StatusTone Tone = StatusTone.Muted)
{
    public bool HasDetail => Detail.Length > 0;
}

/// <summary>The five tiles of a selected run.</summary>
public sealed record ScanRunMetrics(ScanMetric Companies, ScanMetric Auto, ScanMetric NeedsReview, ScanMetric Errors,
    ScanMetric NewPositions)
{
    public static ScanRunMetrics From(ScanSummary s) => new(
        new("Companies", s.Companies.ToString()),
        new("Parsed automatically", s.Auto.ToString()),
        new("Needs review", s.NeedsReview.ToString(), Tone: s.NeedsReview > 0 ? StatusTone.Attention : StatusTone.Muted),
        new("Errors", s.Errors.ToString(), Tone: s.Errors > 0 ? StatusTone.Negative : StatusTone.Muted),
        new("New positions (auto)", s.NewPositionsAuto.ToString(),
            Tone: s.NewPositionsAuto > 0 ? StatusTone.Positive : StatusTone.Muted));

    public static readonly ScanRunMetrics Empty = From(default);
}

/// <summary>What one run did for one company. The error, when there is one, can be expanded to its full text.</summary>
public sealed partial class SnapshotRowViewModel(SnapshotRow row, IShell shell) : ObservableObject
{
    public SnapshotRow Row { get; } = row;

    public long Id => Row.id;
    public string CompanyName => Row.companyName;
    public string AdapterText => Row.adapter.Length == 0 ? "—" : Row.adapter;
    public string StatusLabel => SnapshotStatusStyle.Style(Row.status).Label;
    public StatusTone StatusTone => SnapshotStatusStyle.Style(Row.status).Tone;

    public string FoundText => Row.jobsFound.ToString();
    public string KeptText => Row.jobsKept.ToString();
    public string NewText => Row.jobsNew.ToString();
    public bool HasFound => Row.jobsFound > 0;
    public bool HasKept => Row.jobsKept > 0;
    public bool HasNew => Row.jobsNew > 0;
    public bool HasNoNew => Row.jobsNew <= 0;
    /// <summary>Zero counts are dimmed.</summary>
    public double FoundOpacity => HasFound ? 1 : 0.45;
    public double KeptOpacity => HasKept ? 1 : 0.45;

    public string Error => Row.error;
    public bool HasError => Row.error.Length > 0;
    public string CreatedText => DateFormatting.ShortDateTime(Row.createdAt);
    public string RunToolTip => $"Run {Row.runId}";

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ErrorMaxLines), nameof(ExpandLabel))]
    public partial bool IsErrorExpanded { get; set; }

    /// <summary>Two lines collapsed; 0 (no limit) expanded.</summary>
    public int ErrorMaxLines => IsErrorExpanded ? 0 : 2;
    public string ExpandLabel => IsErrorExpanded ? "Show less" : "Show the full error";

    public string AccessibleName => $"{Row.companyName}, {StatusLabel}, {Row.jobsFound} found, {Row.jobsKept} kept, "
        + $"{Row.jobsNew} new" + (HasError ? $", error: {Row.error}" : "");

    [RelayCommand]
    private void ToggleError() => IsErrorExpanded = !IsErrorExpanded;

    [RelayCommand]
    private void CopyError()
    {
        if (HasError) shell.CopyToClipboard(Row.error);
    }
}

/// <summary>A browser-extension capture waiting for <c>/scan</c>.</summary>
public sealed partial class CaptureRowViewModel(CaptureRow row, ScansViewModel owner) : ObservableObject
{
    public CaptureRow Row { get; } = row;

    public long Id => Row.id;
    /// <summary>The page title, else its address.</summary>
    public string TitleText => Row.title.Length == 0 ? Row.url : Row.title;
    public string Url => Row.url;
    public string CompanyText => Row.companyName ?? "—";
    public bool HasCompany => Row.companyName is not null;
    public string CapturedText => DateFormatting.ShortDateTime(Row.createdAt);
    public bool CanOpen => Companies.CompanyFilter.IsWebAddress(Row.url);
    public string DeleteLabel => $"Delete capture {TitleText}";

    [RelayCommand]
    private void Open()
    {
        if (CanOpen) owner.Shell.Open(Row.url);
    }

    [RelayCommand]
    private void CopyUrl() => owner.Shell.CopyToClipboard(Row.url);

    [RelayCommand]
    private Task DeleteAsync() => owner.DeleteCaptureAsync(this);
}
