using JobTracker.ViewModels.Apply;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Navigation;

namespace JobTracker.UI.Pages;

/// <summary>
/// The Apply queue. Ctrl+Enter marks the selected application as applied; Up/Down move through the list.
/// <c>--detail</c> values (screenshots):
/// <list type="bullet">
/// <item><c>answers</c>: selects the first prepared application with drafted answers and unfolds them.</item>
/// </list>
/// </summary>
public sealed partial class ApplyPage : Page
{
    public ApplyViewModel ViewModel { get; }

    public ApplyPage()
    {
        ViewModel = new ApplyViewModel(App.Current.Core, App.Current.Shell);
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
        if (ViewModel.Selected is { } selected)
        {
            QueueList.ScrollIntoView(selected);
            QueueList.Focus(FocusState.Programmatic);
        }
    }

    private async void MarkApplied_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        if (ViewModel.MarkSelectedAppliedCommand.CanExecute(null)) await ViewModel.MarkSelectedAppliedCommand.ExecuteAsync(null);
    }
}
