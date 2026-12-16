using JobTracker.ViewModels.Applications;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Navigation;

namespace JobTracker.UI.Pages;

/// <summary>
/// Applications: counters, the per-day chart (<see cref="ApplicationsChart"/>) and the list. Activating a row
/// (click or Enter) shows the position on the Positions page; Ctrl+F focuses the search.
/// <c>--detail</c> values (screenshots):
/// <list type="bullet">
/// <item><c>range-90</c>, <c>range-all</c>: the chart over 90 days or since the first event (default 30 days);</item>
/// <item><c>search:TEXT</c>: the list filtered by TEXT (<c>search:zzz</c> shows the no-results state).</item>
/// </list>
/// </summary>
public sealed partial class ApplicationsPage : Page
{
    public ApplicationsViewModel ViewModel { get; }

    public ApplicationsPage()
    {
        ViewModel = new ApplicationsViewModel(App.Current.Core, App.Current.Shell);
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
        ViewModel.ShowDetail(App.Current.Options.Detail);
    }

    private void ApplicationsList_ItemClick(object sender, ItemClickEventArgs e) =>
        ViewModel.ShowPositionCommand.Execute(e.ClickedItem as ApplicationRowViewModel);

    private void Search_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        SearchBox.Focus(FocusState.Keyboard);
        SearchBox.SelectAll();
    }
}
