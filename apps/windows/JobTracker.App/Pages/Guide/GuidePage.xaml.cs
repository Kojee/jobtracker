// --detail values (App.Current.Options.Detail), each one more CI screenshot of this page:
//   commands   the install commands shown even when an agent is connected, scrolled to them
//   first-run  scrolled to the first-run steps
//   reference  updating, troubleshooting and removal expanded, scrolled to them
using JobTracker.ViewModels.Guide;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;

namespace JobTracker.UI.Pages;

public sealed partial class GuidePage : Page
{
    public GuideViewModel ViewModel { get; }

    public GuidePage()
    {
        ViewModel = new GuideViewModel(App.Current.Core, App.Current.Shell, App.Current.Info, App.Current.Settings);
        InitializeComponent();
    }

    protected override async void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        if (App.Current.MainWindow is { } window) window.Activated += OnWindowActivated;
        await ViewModel.LoadAsync();
        ApplyDetail(App.Current.Options.Detail);
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        if (App.Current.MainWindow is { } window) window.Activated -= OnWindowActivated;
        ViewModel.Unload();
    }

    /// <summary>The steps happen in the terminal and in the agent: look again whenever the user comes back.</summary>
    private async void OnWindowActivated(object sender, WindowActivatedEventArgs args)
    {
        if (args.WindowActivationState != WindowActivationState.Deactivated) await ViewModel.LoadAsync();
    }

    private void ApplyDetail(string? detail)
    {
        FrameworkElement? target = detail?.Trim().ToLowerInvariant() switch
        {
            "commands" => ConnectSection,
            "first-run" => FirstRunSection,
            "reference" => ReferenceSection,
            _ => null,
        };
        if (target is null) return;
        if (target == ConnectSection && !ViewModel.ShowCommands) ViewModel.ToggleCommandsCommand.Execute(null);
        if (target == ReferenceSection)
        {
            UpdatingExpander.IsExpanded = true;
            TroubleExpander.IsExpanded = true;
            RemovingExpander.IsExpanded = true;
        }
        // After the expanded content has been laid out.
        DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () =>
        {
            UpdateLayout();
            target.StartBringIntoView(new BringIntoViewOptions { VerticalAlignmentRatio = 0, AnimationDesired = false });
        });
    }
}
