// --detail: none. Every setting is visible without a click (the folder picker is a system dialog).
using JobTracker.ViewModels.Connect;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Navigation;
using Windows.System;

namespace JobTracker.UI.Pages;

public sealed partial class SettingsPage : Page
{
    public SettingsViewModel ViewModel { get; }

    public SettingsPage()
    {
        ViewModel = new SettingsViewModel(App.Current.Core, App.Current.Shell, App.Current.Info, App.Current.Settings,
            CoreClient.CoreVersion);
        InitializeComponent();
    }

    protected override async void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        await ViewModel.LoadAsync();
    }

    /// <summary>Enter in the port box applies the port.</summary>
    private void PortBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Enter) return;
        e.Handled = true;
        if (ViewModel.ApplyPortCommand.CanExecute(null)) ViewModel.ApplyPortCommand.Execute(null);
    }
}
