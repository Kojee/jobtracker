using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using JobTrackerCore;

namespace JobTracker.ViewModels.Positions;

/// <summary>
/// "New position": company, title, URL, location -> <c>CreatePosition</c> (a manual position). The page shows it in
/// a dialog: <see cref="LoadAsync"/> when it opens, <see cref="CreateAsync"/> on the primary button (the dialog stays
/// open while it returns null, with <see cref="ErrorText"/> set).
/// </summary>
public sealed partial class PositionNewForm : ObservableObject
{
    private readonly ICoreClient _core;
    private List<CompanyRow> _companies = [];

    public PositionNewForm(ICoreClient core)
    {
        _core = core;
    }

    /// <summary>Company names, sorted, for the picker (index matches <see cref="SelectedCompanyIndex"/>).</summary>
    public ObservableCollection<string> CompanyNames { get; } = [];

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanSave))]
    public partial int SelectedCompanyIndex { get; set; } = -1;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanSave))]
    public partial string Title { get; set; } = "";

    [ObservableProperty]
    public partial string Url { get; set; } = "";

    [ObservableProperty]
    public partial string Location { get; set; } = "";

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanSave))]
    public partial bool IsBusy { get; set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasError))]
    public partial string ErrorText { get; set; } = "";

    public bool HasError => ErrorText.Length > 0;

    /// <summary>True when there is no company to pick: a position needs one.</summary>
    [ObservableProperty]
    public partial bool HasNoCompanies { get; set; }

    public long? SelectedCompanyId =>
        SelectedCompanyIndex >= 0 && SelectedCompanyIndex < _companies.Count ? _companies[SelectedCompanyIndex].id : null;

    public bool CanSave => SelectedCompanyId is not null && Title.Trim().Length > 0 && !IsBusy;

    public async Task LoadAsync()
    {
        IsBusy = true;
        try
        {
            _companies = (await _core.ListCompaniesAsync())
                .OrderBy(c => c.name, StringComparer.CurrentCultureIgnoreCase).ToList();
            CompanyNames.Clear();
            foreach (var c in _companies) CompanyNames.Add(c.name);
            HasNoCompanies = _companies.Count == 0;
            ErrorText = HasNoCompanies ? "Add a company on the Companies page first." : "";
        }
        catch (Exception e)
        {
            ErrorText = AppError.From(e).Message;
        }
        finally
        {
            IsBusy = false;
        }
    }

    /// <summary>Creates the position; null (and <see cref="ErrorText"/>) when it failed or the form is incomplete.</summary>
    public async Task<PositionDetail?> CreateAsync()
    {
        if (!CanSave || SelectedCompanyId is not { } companyId) return null;
        IsBusy = true;
        try
        {
            var detail = await _core.CreatePositionAsync(companyId, Title.Trim(), Url.Trim(), Location.Trim());
            ErrorText = "";
            await _core.RefreshStatsAsync();
            return detail;
        }
        catch (Exception e)
        {
            ErrorText = AppError.From(e).Message;
            return null;
        }
        finally
        {
            IsBusy = false;
        }
    }
}

/// <summary>"Edit details…": title, URL, location, salary, description. <see cref="ToPatch"/> sends only what changed.</summary>
public sealed partial class PositionEditForm : ObservableObject
{
    private readonly PositionDetail _original;

    public PositionEditForm(PositionDetail detail)
    {
        _original = detail;
        Title = detail.row.title;
        Url = detail.row.url;
        Location = detail.row.location;
        Salary = detail.row.salary;
        Description = detail.description;
    }

    public long PositionId => _original.row.id;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanSave))]
    public partial string Title { get; set; }

    [ObservableProperty]
    public partial string Url { get; set; }

    [ObservableProperty]
    public partial string Location { get; set; }

    [ObservableProperty]
    public partial string Salary { get; set; }

    [ObservableProperty]
    public partial string Description { get; set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanSave))]
    public partial bool IsBusy { get; set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasError))]
    public partial string ErrorText { get; set; } = "";

    public bool HasError => ErrorText.Length > 0;

    public bool CanSave => Title.Trim().Length > 0 && !IsBusy;

    public PositionPatch ToPatch()
    {
        static string? Changed(string value, string original) => value == original ? null : value;
        return new PositionPatch(
            title: Changed(Title.Trim(), _original.row.title),
            url: Changed(Url.Trim(), _original.row.url),
            location: Changed(Location, _original.row.location),
            salary: Changed(Salary, _original.row.salary),
            description: Changed(Description, _original.description));
    }

    public bool HasChanges => ToPatch() != new PositionPatch();
}
