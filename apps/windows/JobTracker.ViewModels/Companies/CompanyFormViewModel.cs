using CommunityToolkit.Mvvm.ComponentModel;
using JobTrackerCore;

namespace JobTracker.ViewModels.Companies;

/// <summary>
/// The add/edit company form (macOS CompanyEditSheet): name, careers URL, website; when editing also scrape status
/// and notes. Validates as you type; <see cref="SaveAsync"/> writes and keeps the dialog open on failure.
/// </summary>
public sealed partial class CompanyFormViewModel : ObservableObject
{
    private readonly ICoreClient _core;

    public CompanyFormViewModel(ICoreClient core, CompanyRow? editing = null)
    {
        _core = core;
        Editing = editing;
        if (editing is not null)
        {
            Name = editing.name;
            CareersUrl = editing.careersUrl;
            Website = editing.website;
            Notes = editing.notes;
            var index = StatusValues.IndexOf(editing.scrapeStatus);
            if (index < 0)
            {
                // A status this app does not know yet: keep it selectable so saving does not change it.
                StatusValues.Add(editing.scrapeStatus);
                index = StatusValues.Count - 1;
            }
            StatusIndex = index;
        }
    }

    /// <summary>The company being edited; null when adding.</summary>
    public CompanyRow? Editing { get; }
    public bool IsEditing => Editing is not null;

    public string Title => Editing is { } c ? $"Edit {c.name}" : "Add company";
    public string PrimaryLabel => IsEditing ? "Save" : "Add";

    public string Hint => IsEditing
        ? "Paused companies are skipped by /scan. Setting a company back to Untested makes /scan try it again."
        : "Ashby, Lever, Greenhouse, Workable, SmartRecruiters and Workday boards are parsed automatically; "
          + "other pages are read by the agent during /scan.";

    /// <summary>Scrape status values in the order of <see cref="StatusLabels"/>.</summary>
    public List<string> StatusValues { get; } = [.. CompanyScrapeStatus.All];
    public List<string> StatusLabels => StatusValues.Select(s => StatusStyle.Scrape(s).Label).ToList();

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(NameError), nameof(HasNameError), nameof(CanSave))]
    public partial string Name { get; set; } = "";

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CareersUrlError), nameof(HasCareersUrlError), nameof(CanSave))]
    public partial string CareersUrl { get; set; } = "";

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(WebsiteError), nameof(HasWebsiteError), nameof(CanSave))]
    public partial string Website { get; set; } = "";

    [ObservableProperty]
    public partial string Notes { get; set; } = "";

    /// <summary>Index into <see cref="StatusValues"/> (edit only).</summary>
    [ObservableProperty]
    public partial int StatusIndex { get; set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanSave), nameof(IsEnabled))]
    public partial bool IsSaving { get; set; }

    /// <summary>The core's answer to the last save attempt.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasError))]
    public partial string ErrorText { get; set; } = "";

    public bool HasError => ErrorText.Length > 0;
    public bool IsEnabled => !IsSaving;

    /// <summary>Set after a successful save.</summary>
    public CompanyRow? Saved { get; private set; }

    // A required name is only flagged once something was typed and removed, so the empty form is not red.
    private bool _nameTouched;

    partial void OnNameChanged(string value) => _nameTouched = true;

    public string NameError => _nameTouched && Name.Trim().Length == 0 ? "Enter the company's name." : "";
    public bool HasNameError => NameError.Length > 0;

    public string CareersUrlError => UrlError(CareersUrl, "careers page");
    public bool HasCareersUrlError => CareersUrlError.Length > 0;

    public string WebsiteError => UrlError(Website, "website");
    public bool HasWebsiteError => WebsiteError.Length > 0;

    public bool CanSave => !IsSaving && Name.Trim().Length > 0 && !HasCareersUrlError && !HasWebsiteError;

    private static string UrlError(string text, string what) =>
        text.Trim().Length == 0 || CompanyFilter.IsWebAddress(text)
            ? ""
            : $"Enter the full {what} address, starting with https://";

    /// <summary>Create or update the company. True when saved; otherwise <see cref="ErrorText"/> says why.</summary>
    public async Task<bool> SaveAsync()
    {
        if (!CanSave)
        {
            _nameTouched = true;
            OnPropertyChanged(nameof(NameError));
            OnPropertyChanged(nameof(HasNameError));
            return false;
        }
        IsSaving = true;
        ErrorText = "";
        try
        {
            var name = Name.Trim();
            var url = CareersUrl.Trim();
            var site = Website.Trim();
            Saved = Editing is { } c
                ? await _core.UpdateCompanyAsync(c.id, name, url, site,
                    StatusValues[Math.Clamp(StatusIndex, 0, StatusValues.Count - 1)], Notes)
                : await _core.CreateCompanyAsync(name, url, site);
            return true;
        }
        catch (Exception e)
        {
            ErrorText = AppError.From(e).Message;
            return false;
        }
        finally
        {
            IsSaving = false;
        }
    }
}
