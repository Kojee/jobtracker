using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using JobTrackerCore;

namespace JobTracker.ViewModels.Profile;

/// <summary>Texts of the header notice.</summary>
public static class ProfileNotice
{
    public static string VersionChanged(string what, int version) =>
        $"{what} saved · profile v{version}: scores are stale, run /match";
}

/// <summary>
/// The Profile page (macOS <c>ProfileView</c>): CV upload and base CV, the structured profile the agent extracted,
/// preferences, projects, the four scan-filter lists, application fields and saved answers.
///
/// Saving follows the macOS screen:
/// <list type="bullet">
/// <item>preferences and projects save when their text box loses focus, or with Save (never per keystroke);</item>
/// <item>a filter list saves on every add or remove;</item>
/// <item>application fields save with Save details or Enter in a field;</item>
/// <item>saved answers save with Add answer / Save on the row.</item>
/// </list>
/// Leaving the page (<see cref="LeaveAsync"/>) commits pending preferences and projects as a focus change would, and
/// asks (<see cref="IShell.ConfirmAsync"/>) whether to save unsaved application fields and answer drafts.
/// </summary>
public sealed partial class ProfileViewModel : ObservableObject
{
    public static readonly IReadOnlyList<string> CvExtensions = [".tex", ".pdf", ".txt", ".docx"];

    private readonly ICoreClient _core;
    private readonly IShell _shell;
    private ProfileApplicationFields _savedFields = new();
    private bool _applyingFields;

    public ProfileViewModel(ICoreClient core, IShell shell)
    {
        _core = core;
        _shell = shell;
        Preferences = new ProfileTextDraft("Preferences",
            "Free text: locations, seniority, salary floor, company types. /match uses it on top of the CV; saving "
            + "bumps the profile version.",
            "e.g. Senior backend or full-stack roles. Berlin, Dublin, remote-EU preferred. Salary floor 90k EUR. No "
            + "management-only roles.",
            text => SaveAsync(new ProfilePatch(preferences: text), "Preferences"));
        Projects = new ProfileTextDraft("Projects",
            "Markdown: work that did not fit on the CV. /tailor and /match use it as evidence; name the employer when "
            + "it was done at work.",
            "## Expense splitter (personal, 2024)\n- Vue 3 + FastAPI, deployed on Fly.io\n- ~200 monthly users",
            text => SaveAsync(new ProfilePatch(projects: text), "Projects"));
        Filters =
        [
            new("filterKeywords", "Title keywords", "Only keep positions whose title contains one of these.",
                "Add keyword", false, list => SaveAsync(new ProfilePatch(filterKeywords: [.. list]), "Filters")),
            new("filterLocations", "Locations", "Only keep positions whose location contains one of these.",
                "Add location", false, list => SaveAsync(new ProfilePatch(filterLocations: [.. list]), "Filters")),
            new("filterExcludeKeywords", "Excluded title keywords",
                "Drop positions whose title contains one of these (e.g. “electrical”), even when another keyword matches.",
                "Add excluded keyword", true,
                list => SaveAsync(new ProfilePatch(filterExcludeKeywords: [.. list]), "Filters")),
            new("filterExcludeLocations", "Excluded locations",
                "Drop positions whose location contains one of these (e.g. “Australia”), even if it also says Remote.",
                "Add excluded location", true,
                list => SaveAsync(new ProfilePatch(filterExcludeLocations: [.. list]), "Filters")),
        ];
        Fields = new(ProfileApplicationFields.Fields.Select(f => new ApplicationFieldViewModel(f.Key, f.Label, FieldsChanged)));
        Answers = new SavedAnswersViewModel(core, shell, text => ShowNotice(text, stale: false));
    }

    // ---- texts that do not change

    public string CvSubtitle =>
        "The base CV is the starting point for every tailored CV; editing it does not change CVs already tailored.";
    public string CvHint => "Accepts .tex, .pdf, .txt or .docx. A .tex file also becomes the editable base CV.";
    public string FiltersSubtitle =>
        "Applied when /scan discovers positions: one is kept if its title contains any keyword and its location "
        + "contains any location. They never apply to pages captured with the extension or to positions added by hand. "
        + "Positions with an unknown location always pass.";
    public string FieldsSubtitle =>
        "Contact details the browser extension types into application forms (only into empty fields). Name and email "
        + "fall back to the structured profile when blank.";
    public string FieldsDirtyHint => "Unsaved changes (Enter saves)";
    public string AnswersSubtitle =>
        "Your answers to recurring form questions. The browser extension fills a field when its label matches the "
        + "question, and /prep follows your wording when it drafts answers.";
    public string VersionToolTip => "Profile version: bumped when the structured profile, preferences or projects change";

    // ---- sections

    public ProfileTextDraft Preferences { get; }
    public ProfileTextDraft Projects { get; }
    public IReadOnlyList<FilterChipEditorViewModel> Filters { get; }
    public ObservableCollection<ApplicationFieldViewModel> Fields { get; }
    public SavedAnswersViewModel Answers { get; }

    // ---- page state

    /// <summary>The stored profile; null until the first load succeeds.</summary>
    [ObservableProperty] public partial ProfileRow? Profile { get; private set; }
    [ObservableProperty] public partial bool IsLoading { get; private set; }
    /// <summary>Loading failed and nothing is shown: the page shows this with a retry.</summary>
    [ObservableProperty] public partial string? LoadError { get; private set; }
    /// <summary>A save, upload or open failed (dismissable banner under the header).</summary>
    [ObservableProperty] public partial AppError? Error { get; private set; }
    /// <summary>Header notice after a save or upload ("Filters saved").</summary>
    [ObservableProperty] public partial string? Notice { get; private set; }
    /// <summary>The notice asks for follow-up (scores are stale, run /profile): attention tone instead of positive.</summary>
    [ObservableProperty] public partial bool NoticeIsStale { get; private set; }
    [ObservableProperty] public partial bool IsStructuredExpanded { get; set; }
    [ObservableProperty] public partial bool IsFieldsDirty { get; private set; }
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsCvBusy))]
    public partial bool IsUploading { get; private set; }
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsCvBusy))]
    public partial bool IsOpeningEditor { get; private set; }

    /// <summary>An upload or the opening of the base CV is in progress (spinner next to the CV buttons).</summary>
    public bool IsCvBusy => IsUploading || IsOpeningEditor;
    public StatusTone VersionTone => StatusTone.Info;

    public bool HasProfile => Profile is not null;
    public bool HasLoadError => LoadError is not null && Profile is null;
    public bool HasError => Error is not null;
    public string ErrorTitle => Error?.Title ?? "";
    public string ErrorMessage => Error?.Message ?? "";
    public string NoticeText => Notice ?? "";
    public string LoadErrorText => LoadError ?? "";
    public bool HasNotice => Notice is not null;
    public bool HasPositiveNotice => Notice is not null && !NoticeIsStale;
    public bool HasStaleNotice => Notice is not null && NoticeIsStale;

    partial void OnProfileChanged(ProfileRow? value) => ProfileDerivedChanged();
    partial void OnLoadErrorChanged(string? value)
    {
        OnPropertyChanged(nameof(HasLoadError));
        OnPropertyChanged(nameof(LoadErrorText));
    }

    partial void OnErrorChanged(AppError? value)
    {
        OnPropertyChanged(nameof(HasError));
        OnPropertyChanged(nameof(ErrorTitle));
        OnPropertyChanged(nameof(ErrorMessage));
    }

    partial void OnNoticeChanged(string? value) => NoticeDerivedChanged();
    partial void OnNoticeIsStaleChanged(bool value) => NoticeDerivedChanged();

    private void NoticeDerivedChanged()
    {
        OnPropertyChanged(nameof(HasNotice));
        OnPropertyChanged(nameof(NoticeText));
        OnPropertyChanged(nameof(HasPositiveNotice));
        OnPropertyChanged(nameof(HasStaleNotice));
    }

    // ---- derived from the profile

    public string VersionText => Profile is null ? "" : $"v{Profile.version}";
    public bool HasCv => Profile is { cvFile.Length: > 0 };
    public bool HasNoCv => Profile is not null && !HasCv;

    /// <summary>"base.tex" from "cv/base.tex".</summary>
    public string CvFileName
    {
        get
        {
            var file = Profile?.cvFile ?? "";
            var i = file.LastIndexOfAny(['/', '\\']);
            return i >= 0 && i < file.Length - 1 ? file[(i + 1)..] : file;
        }
    }

    public string CvDetails
    {
        get
        {
            if (Profile is null) return "";
            var parts = new List<string> { "uploaded " + DateFormatting.ShortDateTime(Profile.cvUploadedAt) };
            if (Profile.cvText.Length > 0) parts.Add($"{Profile.cvText.Length} characters extracted");
            return string.Join(" · ", parts);
        }
    }

    public bool ShowExtractionBanner => Profile is { } p && (p.needsExtraction || p.cvFile.Length == 0);

    public string ExtractionMessage => HasCv
        ? "The CV changed since the last extraction. Run /profile in your agent to rebuild the structured profile."
        : "Upload a CV, then run /profile in your agent to build the structured profile.";

    public string StructuredLabel
    {
        get
        {
            if (Profile is null) return "Structured profile";
            var label = $"Structured profile (v{Profile.version})";
            if (Profile.profileExtractedAt is { } extracted) label += ", extracted " + DateFormatting.ShortDateTime(extracted);
            return label;
        }
    }

    /// <summary>The structured profile's rows (rebuilt when the profile's data changes).</summary>
    [ObservableProperty] public partial IReadOnlyList<StructuredProfileNode> StructuredNodes { get; private set; } = [];
    public bool HasStructuredProfile => StructuredNodes.Count > 0;
    public bool HasNoStructuredProfile => StructuredNodes.Count == 0;
    public string StructuredEmptyText => StructuredProfile.EmptyText;

    partial void OnStructuredNodesChanged(IReadOnlyList<StructuredProfileNode> value)
    {
        OnPropertyChanged(nameof(HasStructuredProfile));
        OnPropertyChanged(nameof(HasNoStructuredProfile));
    }

    private string? _structuredSource;

    private void ProfileDerivedChanged()
    {
        foreach (var name in new[]
                 {
                     nameof(HasProfile), nameof(HasLoadError), nameof(VersionText), nameof(HasCv), nameof(HasNoCv),
                     nameof(CvFileName), nameof(CvDetails), nameof(ShowExtractionBanner), nameof(ExtractionMessage),
                     nameof(StructuredLabel),
                 })
            OnPropertyChanged(name);
        if (Profile is { } p && p.dataJson != _structuredSource)
        {
            _structuredSource = p.dataJson;
            StructuredNodes = StructuredProfile.Build(p.dataJson);
        }
    }

    // ---- loading

    public async Task LoadAsync()
    {
        if (Profile is null) IsLoading = true;
        try
        {
            Apply(await _core.ProfileAsync(), resetDrafts: true);
            LoadError = null;
        }
        catch (Exception e)
        {
            var error = AppError.From(e);
            if (Profile is null) LoadError = error.Message;
            else Error = error;
        }
        finally
        {
            IsLoading = false;
        }
        await Answers.LoadAsync();
    }

    [RelayCommand]
    private Task RetryAsync() => LoadAsync();

    /// <summary>The data changed elsewhere: show it, keeping drafts the user has not saved.</summary>
    public async Task RefreshAsync()
    {
        if (Profile is null) return;
        try
        {
            Apply(await _core.ProfileAsync(), resetDrafts: false);
        }
        catch (AppError)
        {
            // Shown on the next save or load; a background refresh does not interrupt.
        }
        await Answers.LoadAsync();
    }

    /// <summary>
    /// Store a fresh profile. Drafts are reset to it on load, or when they had no unsaved edits (so an edit in
    /// progress survives a save of another section).
    /// </summary>
    private void Apply(ProfileRow profile, bool resetDrafts)
    {
        var previous = Profile;
        if (resetDrafts || Preferences.Text == previous?.preferences) Preferences.Text = profile.preferences;
        Preferences.Saved = profile.preferences;
        if (resetDrafts || Projects.Text == previous?.projects) Projects.Text = profile.projects;
        Projects.Saved = profile.projects;

        var fieldsClean = !IsFieldsDirty;
        _savedFields = ProfileApplicationFields.FromJson(profile.applicationFieldsJson);
        if (resetDrafts || fieldsClean) SetFieldDrafts(_savedFields);
        else FieldsChanged();

        Filters[0].SetItems(profile.filterKeywords);
        Filters[1].SetItems(profile.filterLocations);
        Filters[2].SetItems(profile.filterExcludeKeywords);
        Filters[3].SetItems(profile.filterExcludeLocations);

        Profile = profile;
    }

    // ---- saving

    private async Task SaveAsync(ProfilePatch patch, string what)
    {
        var before = Profile?.version;
        try
        {
            var updated = await _core.UpdateProfileAsync(patch);
            // The saved group's draft now equals the stored value.
            if (patch.preferences is not null) Preferences.Text = updated.preferences;
            if (patch.projects is not null) Projects.Text = updated.projects;
            if (patch.applicationFieldsJson is not null)
            {
                _savedFields = ProfileApplicationFields.FromJson(updated.applicationFieldsJson);
                SetFieldDrafts(_savedFields);
            }
            Apply(updated, resetDrafts: false);
            Error = null;
            if (before is { } b && updated.version != b)
            {
                ShowNotice(ProfileNotice.VersionChanged(what, updated.version), stale: true);
                await _core.RefreshStatsAsync();
            }
            else
            {
                ShowNotice(what + " saved", stale: false);
            }
        }
        catch (Exception e)
        {
            Error = AppError.From(e);
        }
    }

    private void ShowNotice(string text, bool stale)
    {
        NoticeIsStale = stale;
        Notice = text;
    }

    [RelayCommand]
    private void DismissError() => Error = null;

    // ---- application fields

    private ProfileApplicationFields DraftFields() =>
        _savedFields.With(Fields.ToDictionary(f => f.Key, f => f.Value));

    private void SetFieldDrafts(ProfileApplicationFields fields)
    {
        _applyingFields = true;
        try
        {
            foreach (var f in Fields) f.Value = fields[f.Key];
        }
        finally
        {
            _applyingFields = false;
        }
        FieldsChanged();
    }

    private void FieldsChanged()
    {
        if (_applyingFields) return;
        IsFieldsDirty = !DraftFields().IsEquivalent(_savedFields);
        SaveFieldsCommand.NotifyCanExecuteChanged();
        RevertFieldsCommand.NotifyCanExecuteChanged();
    }

    /// <summary>Save details (also Enter in a field): only when something changed.</summary>
    [RelayCommand(CanExecute = nameof(IsFieldsDirty))]
    private async Task SaveFieldsAsync()
    {
        if (Profile is null || !IsFieldsDirty) return;
        await SaveAsync(new ProfilePatch(applicationFieldsJson: DraftFields().ToJson()), "Application fields");
    }

    [RelayCommand(CanExecute = nameof(IsFieldsDirty))]
    private void RevertFields() => SetFieldDrafts(_savedFields);

    // ---- CV

    [RelayCommand]
    private async Task UploadCvAsync()
    {
        var path = await _shell.PickFileAsync(CvExtensions);
        if (path is null) return;
        IsUploading = true;
        try
        {
            Apply(await _core.UploadCvAsync(path), resetDrafts: false);
            Error = null;
            ShowNotice("CV uploaded: run /profile in your agent", stale: true);
            await _core.RefreshStatsAsync();
        }
        catch (Exception e)
        {
            Error = AppError.From(e);
        }
        finally
        {
            IsUploading = false;
        }
    }

    [RelayCommand]
    private async Task OpenBaseCvAsync()
    {
        IsOpeningEditor = true;
        try
        {
            if (await _core.BaseCvAsync() is not { } document)
            {
                Error = new AppError(AppErrorKind.NotFound, "No base CV yet: upload a .tex CV first.");
                return;
            }
            _shell.OpenDocumentEditor(document.id);
        }
        catch (Exception e)
        {
            Error = AppError.From(e);
        }
        finally
        {
            IsOpeningEditor = false;
        }
    }

    // ---- page-wide

    /// <summary>Ctrl+S: save every section with unsaved edits.</summary>
    [RelayCommand]
    private async Task SaveAllAsync()
    {
        await Preferences.CommitAsync();
        await Projects.CommitAsync();
        if (IsFieldsDirty) await SaveFieldsAsync();
    }

    /// <summary>
    /// The user is leaving the page. Preferences and projects are committed (on macOS leaving moves focus, which
    /// saves them). Unsaved application fields and answer drafts, which only save explicitly, are offered for saving
    /// in one question; declining discards them.
    /// </summary>
    public async Task LeaveAsync()
    {
        if (Profile is null) return;
        await Preferences.CommitAsync();
        await Projects.CommitAsync();
        var pending = new List<string>();
        if (IsFieldsDirty) pending.Add("the application fields");
        if (Answers.HasUnsavedDrafts) pending.Add(Answers.UnsavedDraftsDescription);
        if (pending.Count == 0) return;
        var save = await _shell.ConfirmAsync("Save your changes?",
            $"You have unsaved changes to {string.Join(", ", pending)}.", "Save");
        if (save)
        {
            if (IsFieldsDirty) await SaveFieldsAsync();
            await Answers.SaveDraftsAsync();
        }
        else
        {
            RevertFields();
            Answers.DiscardDrafts();
        }
    }
}
