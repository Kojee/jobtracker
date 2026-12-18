// --detail values (with --section skills); by default only the skills you do not know are listed:
//   all        every level: the whole ranking, including what you know or are learning
//   closed     closed positions included, every level
//   <category> one category over every level, e.g. infra, language, ai_ml (the raw category value)
using JobTracker.ViewModels.Skills;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Navigation;

namespace JobTracker.UI.Pages;

public sealed partial class SkillsPage : Page
{
    private static bool s_detailApplied;

    public SkillsViewModel ViewModel { get; }

    public SkillsPage()
    {
        ViewModel = new SkillsViewModel(App.Current.Core);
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
        if (!s_detailApplied && AppPages.FromKey(App.Current.Options.Section) == AppPage.Skills)
        {
            s_detailApplied = true;
            await ViewModel.ApplyDetailAsync(App.Current.Options.Detail);
        }
    }

    private void SearchAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        SearchBox.Focus(FocusState.Keyboard);
    }

    private void ReloadAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        ViewModel.ReloadCommand.Execute(null);
    }
}
