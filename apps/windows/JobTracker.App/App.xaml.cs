using Microsoft.UI.Xaml;
using Microsoft.Windows.AppLifecycle;

namespace JobTracker.UI;

/// <summary>
/// Owns the app's singletons: the <see cref="CoreClient"/> (opened at launch, which starts the local server, and
/// shut down on exit), the settings, the desktop services and the main window.
/// Pages reach them through <c>App.Current</c>.
/// </summary>
public partial class App : Application
{
    public static new App Current => (App)Application.Current;

    public LaunchOptions Options { get; }
    public AppSettings Settings { get; }
    public CoreClient Core { get; }
    public WindowsShell Shell { get; }
    public AppInfo Info { get; private set; }
    public MainWindow? MainWindow { get; private set; }

    public App(LaunchOptions options, AppSettings settings, string dataDirectory)
    {
        Options = options;
        Settings = settings;
        Core = new CoreClient(dataDirectory);
        Shell = new WindowsShell();
        Info = new AppInfo { Version = AppVersion(), IsPackaged = AppEnvironment.IsPackaged };
        InitializeComponent();

        UnhandledException += (_, e) =>
        {
            // Keep the app alive (the data is on disk and the server may be in use by an agent), but leave a trace.
            AppLog.Error("unhandled exception", e.Exception);
            e.Handled = true;
            Core.Report(e.Exception);
        };
        TaskScheduler.UnobservedTaskException += (_, e) =>
        {
            AppLog.Error("unobserved task exception", e.Exception);
            e.SetObserved();
        };
    }

    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        AppLog.Info($"JobTracker {Info.Version} starting (packaged: {Info.IsPackaged}), data folder {Core.DataDirectory}");
        try
        {
            Info = AppEnvironment.Prepare(Info);
            MainWindow = new MainWindow();
            MainWindow.Activate();
            AppInstance.GetCurrent().Activated += (_, _) =>
                MainWindow.DispatcherQueue.TryEnqueue(() => MainWindow.BringToFront());

            await Core.BootstrapAsync(startServer: Settings.LaunchServerAtStartup && !Options.NoServer);
            if (Core.OpenError is { } error) AppLog.Error($"opening {Core.DataDirectory} failed", error);
            else AppLog.Info($"core {CoreClient.CoreVersion} open; server running: {Core.ServerStatus?.running}");

            MainWindow.OnCoreReady();
            Snapshot.ScheduleIfRequested(MainWindow, Options);
        }
        catch (Exception e)
        {
            AppLog.Error("launch failed", e);
            throw;
        }
    }

    /// <summary>Stop the server and close the database. Called when the main window closes.</summary>
    public void Shutdown()
    {
        Settings.Save();
        Core.Shutdown();
        AppLog.Info("JobTracker stopped");
    }

    private static string AppVersion()
    {
        var v = typeof(App).Assembly.GetName().Version;
        return v is null ? "0.0.0" : $"{v.Major}.{v.Minor}.{v.Build}";
    }
}
