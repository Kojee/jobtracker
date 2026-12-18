// --detail values (with --section scans); the latest run is selected and "Needs review" is the filter by default:
//   all            every page status of the latest run
//   all-runs       every page status of every run (no run selected)
//   previous       the run before the latest selected, every status
//   error          the pages that failed, of every run, with the first error expanded
//   needs_review | auto | legible | illegible | superseded   that status filter preset
using JobTracker.ViewModels.Scans;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Navigation;

namespace JobTracker.UI.Pages;

public sealed partial class ScansPage : Page
{
    private static bool s_detailApplied;

    public ScansViewModel ViewModel { get; }

    public ScansPage()
    {
        ViewModel = new ScansViewModel(App.Current.Core, App.Current.Shell);
        InitializeComponent();
    }

    /// <summary>Refreshes the page while it is shown, when an agent or the extension changes the data.</summary>
    private IDisposable? _live;

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        _live?.Dispose();
        _live = null;
    }

    protected override async void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        _live ??= App.Current.Core.OnDataChanged(ViewModel.RefreshAsync);
        await ViewModel.LoadAsync();
        if (!s_detailApplied && AppPages.FromKey(App.Current.Options.Section) == AppPage.Scans)
        {
            s_detailApplied = true;
            await ViewModel.ApplyDetailAsync(App.Current.Options.Detail);
        }
    }

    private void ReloadAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        ViewModel.ReloadCommand.Execute(null);
    }
}
