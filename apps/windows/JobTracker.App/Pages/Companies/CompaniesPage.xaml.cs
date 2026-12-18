// --detail values (with --section companies):
//   manual       the "Check manually" mode (unscrapable companies with "Mark checked")
//   untested | ok | unscrapable | paused   the list with that scrape-status filter preset
//   selected     the first company selected
using JobTracker.ViewModels.Companies;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;

namespace JobTracker.UI.Pages;

public sealed partial class CompaniesPage : Page
{
    private static bool s_detailApplied;

    public CompaniesViewModel ViewModel { get; }

    public CompaniesPage()
    {
        ViewModel = new CompaniesViewModel(App.Current.Core, App.Current.Shell) { ShowForm = ShowFormAsync };
        InitializeComponent();
        ModeBar.SelectionChanged += ModeBar_SelectionChanged;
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
        if (!s_detailApplied && AppPages.FromKey(App.Current.Options.Section) == AppPage.Companies)
        {
            s_detailApplied = true;
            ViewModel.ApplyDetail(App.Current.Options.Detail);
            if (ViewModel.IsManualMode) ManualModeItem.IsSelected = true;
        }
    }

    private static async Task<bool> ShowFormAsync(CompanyFormViewModel form)
    {
        var dialog = new CompanyEditDialog(form);
        var result = await App.Current.Shell.ShowDialogAsync(dialog);
        return result == ContentDialogResult.Primary && form.Saved is not null;
    }

    private void ModeBar_SelectionChanged(SelectorBar sender, SelectorBarSelectionChangedEventArgs args)
    {
        ViewModel.IsManualMode = sender.SelectedItem == ManualModeItem;
    }

    private void AddAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        ViewModel.AddCommand.Execute(null);
    }

    private void SearchAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        SearchBox.Focus(FocusState.Keyboard);
    }

    private void DeleteAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        ViewModel.DeleteSelectedCommand.Execute(null);
    }

    private void EditAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        ViewModel.EditSelectedCommand.Execute(null);
    }

    private void CompanyList_DoubleTapped(object sender, DoubleTappedRoutedEventArgs e)
    {
        // A double click on a row's own button or link is two clicks on it, not "edit".
        for (var element = e.OriginalSource as DependencyObject; element is not null and not ListViewItem;
             element = VisualTreeHelper.GetParent(element))
        {
            if (element is ButtonBase) return;
        }
        ViewModel.EditSelectedCommand.Execute(null);
    }
}
