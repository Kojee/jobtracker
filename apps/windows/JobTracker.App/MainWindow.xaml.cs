using System.Runtime.InteropServices;
using JobTracker.UI.Pages;
using JobTracker.ViewModels;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.Graphics;
using Windows.System;

namespace JobTracker.UI;

/// <summary>
/// The main window: title bar (server indicator, refresh), the sidebar with live badges, a global error banner
/// and the selected page. Pages are in <c>Pages/&lt;Name&gt;/</c>; <see cref="PageTypes"/> maps them.
/// </summary>
public sealed partial class MainWindow : Window
{
    /// <summary>The WinUI page of each sidebar entry. Adding a page: add it to <c>AppPage</c>/<c>AppPages</c> and here.</summary>
    private static readonly Dictionary<AppPage, Type> PageTypes = new()
    {
        [AppPage.Positions] = typeof(PositionsPage),
        [AppPage.Apply] = typeof(ApplyPage),
        [AppPage.Companies] = typeof(CompaniesPage),
        [AppPage.Scans] = typeof(ScansPage),
        [AppPage.Skills] = typeof(SkillsPage),
        [AppPage.Applications] = typeof(ApplicationsPage),
        [AppPage.Profile] = typeof(ProfilePage),
        [AppPage.Connect] = typeof(ConnectPage),
        [AppPage.Guide] = typeof(GuidePage),
    };

    public ShellViewModel ViewModel { get; }

    private readonly Dictionary<AppPage, NavigationViewItem> _items = [];
    private bool _closing;

    public MainWindow()
    {
        ViewModel = new ShellViewModel(App.Current.Core);
        InitializeComponent();

        ExtendsContentIntoTitleBar = true;
        SetTitleBar(AppTitleBar);
        AppWindow.TitleBar.PreferredHeightOption = TitleBarHeightOption.Tall;
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "Assets", "AppIcon.ico"));
        if (App.Current.Options.SnapshotPath is null) SystemBackdrop = new MicaBackdrop();
        else Root.Background = (Brush)Application.Current.Resources["ApplicationPageBackgroundThemeBrush"];

        RestoreSize();
        BuildSidebar();
        AddKeyboardAccelerators();
        ViewModel.PropertyChanged += (_, _) => UpdateServerDot();
        UpdateServerDot();

        AppWindow.Closing += OnClosing;
        Closed += (_, _) => App.Current.Shutdown();
    }

    /// <summary>Called once the core is open (or failed to open): show the first page.</summary>
    public void OnCoreReady()
    {
        WatchForChanges();
        var options = App.Current.Options;
        var page = AppPages.Initial(options.Section, App.Current.Settings.LastPage, App.Current.Core.Stats);
        if (string.Equals(options.Section, "settings", StringComparison.OrdinalIgnoreCase)) NavView.SelectedItem = NavView.SettingsItem;
        else Navigate(page);
        if (options.Document is { } document && App.Current.Core.IsReady) App.Current.Shell.OpenDocumentEditor(document);
    }

    /// <summary>Select a page in the sidebar (which navigates the frame).</summary>
    public void Navigate(AppPage page, object? parameter = null)
    {
        _pendingParameter = parameter;
        if (ReferenceEquals(NavView.SelectedItem, _items[page]))
        {
            // Already selected: navigate again only when there is something to hand to the page.
            if (parameter is not null) ShowPage(page);
        }
        else
        {
            NavView.SelectedItem = _items[page];
        }
    }

    public void BringToFront()
    {
        if (AppWindow.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Minimized } presenter) presenter.Restore();
        Activate();
        SetForegroundWindow(WinRT.Interop.WindowNative.GetWindowHandle(this));
    }

    private object? _pendingParameter;

    private bool _isActive = true;
    private bool _checking;

    /// <summary>
    /// Every 2 seconds while the window is in front, ask the core whether the data changed (an agent, the extension,
    /// the CLI); shown pages refresh when it did. Coming back to the window checks at once.
    /// </summary>
    private void WatchForChanges()
    {
        if (!App.Current.Core.IsReady) return;
        var timer = DispatcherQueue.CreateTimer();
        timer.Interval = TimeSpan.FromSeconds(2);
        timer.Tick += (_, _) => CheckForChanges();
        timer.Start();
        Activated += (_, e) =>
        {
            _isActive = e.WindowActivationState != WindowActivationState.Deactivated;
            if (_isActive) CheckForChanges();
        };
        Closed += (_, _) => timer.Stop();
        CheckForChanges();
    }

    private async void CheckForChanges()
    {
        if (!_isActive || _checking || _closing) return;
        _checking = true;
        try
        {
            await App.Current.Core.CheckForChangesAsync();
        }
        finally
        {
            _checking = false;
        }
    }

    private void BuildSidebar()
    {
        foreach (var group in Enum.GetValues<AppPageGroup>())
        {
            NavView.MenuItems.Add(new NavigationViewItemHeader { Content = AppPages.GroupTitle(group) });
            foreach (var info in AppPages.InGroup(group))
            {
                var entry = ViewModel.Entries.Single(e => e.Info.Page == info.Page);
                var badge = new InfoBadge { Value = entry.Badge, Visibility = entry.HasBadge ? Visibility.Visible : Visibility.Collapsed };
                var item = new NavigationViewItem
                {
                    Content = entry.Title,
                    Tag = entry.Info.Page,
                    Icon = new FontIcon { Glyph = entry.Glyph },
                    InfoBadge = badge,
                };
                ToolTipService.SetToolTip(item, $"{entry.Title} (Ctrl+{entry.Info.Number})");
                entry.PropertyChanged += (_, _) =>
                {
                    badge.Value = entry.Badge;
                    badge.Visibility = entry.HasBadge ? Visibility.Visible : Visibility.Collapsed;
                };
                _items[entry.Info.Page] = item;
                NavView.MenuItems.Add(item);
            }
        }
    }

    private void AddKeyboardAccelerators()
    {
        void Add(VirtualKey key, VirtualKeyModifiers modifiers, Action action)
        {
            var accelerator = new KeyboardAccelerator { Key = key, Modifiers = modifiers };
            accelerator.Invoked += (_, e) =>
            {
                action();
                e.Handled = true;
            };
            Root.KeyboardAccelerators.Add(accelerator);
        }

        foreach (var info in AppPages.All)
        {
            Add(VirtualKey.Number0 + info.Number, VirtualKeyModifiers.Control, () => Navigate(info.Page));
        }
        // F1 is where Windows users look for help: the guide is the app's help page.
        Add(VirtualKey.F1, VirtualKeyModifiers.None, () => Navigate(AppPage.Guide));
        Add(VirtualKey.F5, VirtualKeyModifiers.None, () => ViewModel.RefreshCommand.Execute(null));
        Add(VirtualKey.R, VirtualKeyModifiers.Control, () => ViewModel.RefreshCommand.Execute(null));
        // Ctrl+, opens Settings (VK_OEM_COMMA has no VirtualKey name).
        Add((VirtualKey)0xBC, VirtualKeyModifiers.Control, () => NavView.SelectedItem = NavView.SettingsItem);
    }

    private void NavView_SelectionChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if (args.IsSettingsSelected)
        {
            NavFrame.Navigate(typeof(SettingsPage));
        }
        else if (args.SelectedItem is NavigationViewItem { Tag: AppPage page })
        {
            ShowPage(page);
            App.Current.Settings.LastPage = page.Info().Key;
        }
    }

    private void ShowPage(AppPage page)
    {
        var parameter = _pendingParameter;
        _pendingParameter = null;
        NavFrame.Navigate(PageTypes[page], parameter);
    }

    private void TitleBar_PaneToggleRequested(TitleBar sender, object args) => NavView.IsPaneOpen = !NavView.IsPaneOpen;

    private async void RetryOpen_Click(object sender, RoutedEventArgs e)
    {
        await App.Current.Core.BootstrapAsync(App.Current.Settings.LaunchServerAtStartup && !App.Current.Options.NoServer);
        if (App.Current.Core.IsReady && NavFrame.Content is null) OnCoreReady();
    }

    private void UpdateServerDot()
    {
        var key = ViewModel.ServerRunning ? "SystemFillColorSuccessBrush" : "TextFillColorTertiaryBrush";
        ServerDot.Fill = (Brush)Application.Current.Resources[key];
    }

    /// <summary>Ask the open document editors about unsaved changes before the app goes away.</summary>
    private async void OnClosing(AppWindow sender, AppWindowClosingEventArgs args)
    {
        if (_closing) return;
        args.Cancel = true;
        if (!await DocumentEditorWindow.TryCloseAllAsync()) return;
        SaveSize();
        _closing = true;
        Close();
    }

    private void RestoreSize()
    {
        var settings = App.Current.Settings;
        var scale = GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(this)) / 96.0;
        var width = settings.WindowWidth >= 900 ? settings.WindowWidth : 1280;
        var height = settings.WindowHeight >= 560 ? settings.WindowHeight : 820;
        var area = DisplayArea.GetFromWindowId(AppWindow.Id, DisplayAreaFallback.Primary).WorkArea;
        AppWindow.Resize(new SizeInt32(Math.Min((int)(width * scale), area.Width), Math.Min((int)(height * scale), area.Height)));
        if (AppWindow.Presenter is OverlappedPresenter presenter)
        {
            presenter.PreferredMinimumWidth = (int)(900 * scale);
            presenter.PreferredMinimumHeight = (int)(560 * scale);
        }
    }

    private void SaveSize()
    {
        if (AppWindow.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Restored })
        {
            var scale = GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(this)) / 96.0;
            App.Current.Settings.WindowWidth = (int)(AppWindow.Size.Width / scale);
            App.Current.Settings.WindowHeight = (int)(AppWindow.Size.Height / scale);
        }
    }

    [DllImport("user32.dll")]
    private static extern uint GetDpiForWindow(IntPtr hwnd);

    [DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(IntPtr hwnd);
}
