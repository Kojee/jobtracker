// --detail values (App.Current.Options.Detail), each one more CI screenshot of this page:
//   token           the token revealed everywhere on the page
//   manual          the "Manual setup without the plugin" expander open
//   claude-desktop  "Other MCP clients" on Claude Desktop (the default)
//   cursor          "Other MCP clients" on Cursor
//   other           "Other MCP clients" on Other (streamable HTTP), with the stdio bridge
//   health          the server health check run once
using JobTracker.ViewModels.Connect;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Navigation;
using Windows.System;

namespace JobTracker.UI.Pages;

public sealed partial class ConnectPage : Page
{
    public ConnectViewModel ViewModel { get; }

    public ConnectPage()
    {
        ViewModel = new ConnectViewModel(App.Current.Core, App.Current.Shell, App.Current.Info);
        InitializeComponent();
    }

    protected override async void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        await ViewModel.LoadAsync();
        await ViewModel.ApplyDetailAsync(App.Current.Options.Detail);
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        ViewModel.Unload();
    }

    /// <summary>Enter in the port box applies the port.</summary>
    private void PortBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Enter) return;
        e.Handled = true;
        if (ViewModel.ApplyPortCommand.CanExecute(null)) ViewModel.ApplyPortCommand.Execute(null);
    }
}
