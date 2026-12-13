using System.Globalization;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;

namespace JobTracker.ViewModels.Connect;

/// <summary>Where the LaTeX engine comes from, in the order the core looks for it.</summary>
public enum LatexEngineSource
{
    /// <summary>The Tectonic that ships with the app.</summary>
    Bundled,
    /// <summary><c>JOBTRACKER_TECTONIC</c> points at it.</summary>
    Environment,
    /// <summary><c>tectonic.exe</c> found on PATH.</summary>
    Path,
    Missing,
}

/// <summary>Which Tectonic the core will run (core/crates/docs/src/engine.rs: <c>$JOBTRACKER_TECTONIC</c>, then PATH).</summary>
public sealed record LatexEngineStatus(LatexEngineSource Source, string? Path)
{
    public const string EnvironmentKey = "JOBTRACKER_TECTONIC";

    /// <param name="bundledPath"><see cref="AppInfo.TectonicPath"/>.</param>
    /// <param name="environment">Reads an environment variable (tests pass their own).</param>
    /// <param name="fileExists">Tests pass their own.</param>
    public static LatexEngineStatus Detect(string? bundledPath, Func<string, string?> environment, Func<string, bool> fileExists)
    {
        if (!string.IsNullOrEmpty(bundledPath)) return new(LatexEngineSource.Bundled, bundledPath);
        if (environment(EnvironmentKey) is { Length: > 0 } configured) return new(LatexEngineSource.Environment, configured);
        foreach (var dir in (environment("PATH") ?? "").Split(System.IO.Path.PathSeparator, StringSplitOptions.RemoveEmptyEntries))
        {
            foreach (var name in new[] { "tectonic.exe", "tectonic" })
            {
                string candidate;
                try
                {
                    candidate = System.IO.Path.Combine(dir.Trim().Trim('"'), name);
                }
                catch (ArgumentException)
                {
                    continue;
                }
                if (fileExists(candidate)) return new(LatexEngineSource.Path, candidate);
            }
        }
        return new(LatexEngineSource.Missing, null);
    }

    public string Label => Source switch
    {
        LatexEngineSource.Bundled => "Bundled",
        LatexEngineSource.Environment => "Custom",
        LatexEngineSource.Path => "Found on PATH",
        _ => "Not found",
    };

    public StatusTone Tone => Source == LatexEngineSource.Missing ? StatusTone.Negative : StatusTone.Positive;

    public string Help => Source switch
    {
        LatexEngineSource.Bundled =>
            "The app compiles CVs and cover letters with the Tectonic that ships with it. Packages it downloads the "
            + "first time a document needs them are kept in the data area (tectonic-cache).",
        LatexEngineSource.Environment =>
            $"{EnvironmentKey} is set, so the app uses that Tectonic. Remove the variable to use the one on PATH.",
        LatexEngineSource.Path =>
            "This build has no bundled Tectonic, so the app uses the one on PATH.",
        _ =>
            "Documents cannot be compiled to PDF. Install Tectonic (tectonic-typesetting.github.io) and put "
            + $"tectonic.exe on PATH, or set {EnvironmentKey} to its full path, then restart JobTracker. "
            + "Editing and saving LaTeX works without it.",
    };
}

/// <summary>
/// The Settings page: the app's own preferences (<see cref="AppSettings"/>) and facts about the install. Port of the
/// macOS settings window (General and About), plus what only Windows needs (LaTeX engine, log folder).
/// </summary>
public sealed partial class SettingsViewModel : ObservableObject
{
    public const string TectonicSite = "https://tectonic-typesetting.github.io";
    public const string PluginDocsUrl = "https://code.claude.com/docs/en/plugins";
    public const string McpSiteUrl = "https://modelcontextprotocol.io";

    private readonly ICoreClient _core;
    private readonly IShell _shell;
    private readonly AppInfo _info;
    private readonly AppSettings _settings;
    private readonly Func<string, string?> _environment;
    private readonly Func<string, bool> _fileExists;

    /// <param name="coreVersion"><c>CoreClient.CoreVersion</c> (static on the concrete class).</param>
    /// <param name="logDirectory">Defaults to <see cref="AppLog.Directory"/>.</param>
    public SettingsViewModel(ICoreClient core, IShell shell, AppInfo info, AppSettings settings, string coreVersion,
        Func<string, string?>? environment = null, Func<string, bool>? fileExists = null, string? logDirectory = null)
    {
        _core = core;
        _shell = shell;
        _info = info;
        _settings = settings;
        _environment = environment ?? Environment.GetEnvironmentVariable;
        _fileExists = fileExists ?? File.Exists;
        CoreVersion = coreVersion;
        LogDirectory = logDirectory ?? AppLog.Directory;
        LaunchServerAtStartup = settings.LaunchServerAtStartup;
        Latex = LatexEngineStatus.Detect(info.TectonicPath, _environment, _fileExists);
    }

    public async Task LoadAsync()
    {
        await _core.RefreshServerStatusAsync();
        PortText = _core.ServerStatus?.port.ToString(CultureInfo.InvariantCulture) ?? "";
        Latex = LatexEngineStatus.Detect(_info.TectonicPath, _environment, _fileExists);
        OnPropertyChanged(string.Empty);
    }

    // ---- local server

    [ObservableProperty] public partial bool LaunchServerAtStartup { get; set; }

    partial void OnLaunchServerAtStartupChanged(bool value)
    {
        if (_settings.LaunchServerAtStartup == value) return;
        _settings.LaunchServerAtStartup = value;
        _settings.Save();
    }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(PortError), nameof(HasPortError), nameof(CanApplyPort))]
    [NotifyCanExecuteChangedFor(nameof(ApplyPortCommand))]
    public partial string PortText { get; set; } = "";

    public string PortError => PortText.Trim().Length > 0 && ConnectSnippets.ParsePort(PortText) is null ? "Use a port from 1024 to 65535." : "";
    public bool HasPortError => PortError.Length > 0;
    public bool CanApplyPort => !IsBusy && ConnectSnippets.ParsePort(PortText) is { } p && p != _core.ServerStatus?.port;

    public static string ServerHelp { get; } =
        "The browser extension and MCP clients need the server. Changing the port restarts it; update the plugin's port "
        + "and the extension's server URL afterwards (both are on the Connect page).";

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanApplyPort))]
    [NotifyCanExecuteChangedFor(nameof(ApplyPortCommand))]
    public partial bool IsBusy { get; set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasServerError))]
    public partial string ServerError { get; set; } = "";

    public bool HasServerError => ServerError.Length > 0;

    [RelayCommand]
    private void DismissServerError() => ServerError = "";

    [RelayCommand(CanExecute = nameof(CanApplyPort))]
    private async Task ApplyPortAsync()
    {
        if (ConnectSnippets.ParsePort(PortText) is not { } port || port == _core.ServerStatus?.port) return;
        IsBusy = true;
        ServerError = "";
        try
        {
            await _core.SetServerPortAsync(port);
        }
        catch (Exception e)
        {
            ServerError = AppError.From(e).Message;
        }
        await _core.RefreshServerStatusAsync();
        PortText = _core.ServerStatus?.port.ToString(CultureInfo.InvariantCulture) ?? PortText;
        IsBusy = false;
    }

    [RelayCommand]
    private void OpenConnect() => _shell.Navigate(AppPage.Connect);

    // ---- data folder

    /// <summary>The folder in use now.</summary>
    public string CurrentDataDirectory => _core.DataDirectory;

    public bool HasChosenDirectory => !string.IsNullOrWhiteSpace(_settings.DataDirectory);

    /// <summary>What Settings will use at the next start.</summary>
    public string ChosenDirectoryText => HasChosenDirectory
        ? _settings.DataDirectory
        : $"Default ({JobTracker.DataDirectory.Default})";

    /// <summary>The folder the next start will open (the environment variable still wins over the setting).</summary>
    public string NextDataDirectory =>
        JobTracker.DataDirectory.Resolve(new LaunchOptions { DataDirectory = EnvironmentOverride }, _settings);

    private string? EnvironmentOverride => _environment(JobTracker.DataDirectory.OverrideKey) is { Length: > 0 } v ? v : null;

    /// <summary>Why the folder in use is not what Settings says, or empty.</summary>
    public string PendingNote
    {
        get
        {
            if (EnvironmentOverride is { } env)
            {
                return $"{JobTracker.DataDirectory.OverrideKey} is set in the environment ({env}); it overrides this setting.";
            }
            var next = NextDataDirectory;
            return SamePath(next, _core.DataDirectory) ? "" : $"Restart JobTracker to use {next}. Until then the app keeps using the folder above.";
        }
    }

    public bool HasPendingNote => PendingNote.Length > 0;

    public static string DataFolderHelp { get; } =
        "Where the database, snapshots, documents and uploads live. A new folder takes effect the next time the app "
        + "starts; an empty folder starts fresh. Nothing is moved or copied.";

    [RelayCommand]
    private async Task ChangeDataDirectoryAsync()
    {
        var folder = await _shell.PickFolderAsync();
        if (folder is null) return;
        SetDataDirectory(folder);
    }

    [RelayCommand]
    private void UseDefaultDataDirectory() => SetDataDirectory("");

    private void SetDataDirectory(string path)
    {
        _settings.DataDirectory = path;
        _settings.Save();
        OnPropertyChanged(nameof(HasChosenDirectory));
        OnPropertyChanged(nameof(ChosenDirectoryText));
        OnPropertyChanged(nameof(NextDataDirectory));
        OnPropertyChanged(nameof(PendingNote));
        OnPropertyChanged(nameof(HasPendingNote));
    }

    [RelayCommand]
    private void RevealDataDirectory() => _shell.RevealInFileExplorer(_core.DataDirectory);

    private static bool SamePath(string a, string b)
    {
        static string Norm(string p)
        {
            try
            {
                return Path.GetFullPath(p).TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
            }
            catch (Exception e) when (e is ArgumentException or NotSupportedException or PathTooLongException)
            {
                return p;
            }
        }
        // Windows paths are case-insensitive.
        return string.Equals(Norm(a), Norm(b), OperatingSystem.IsWindows() ? StringComparison.OrdinalIgnoreCase : StringComparison.Ordinal);
    }

    // ---- LaTeX engine

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(LatexLabel), nameof(LatexTone), nameof(LatexPath), nameof(HasLatexPath),
        nameof(LatexHelp), nameof(LatexMissing))]
    public partial LatexEngineStatus Latex { get; private set; }

    public string LatexLabel => Latex.Label;
    public StatusTone LatexTone => Latex.Tone;
    public string LatexPath => Latex.Path ?? "";
    public bool HasLatexPath => Latex.Path is not null;
    public string LatexHelp => Latex.Help;
    public bool LatexMissing => Latex.Source == LatexEngineSource.Missing;

    [RelayCommand]
    private void OpenTectonicSite() => _shell.Open(TectonicSite);

    // ---- about

    public string AppVersion => _info.Version;
    public string CoreVersion { get; }
    public string InstallKind => _info.IsPackaged ? "Installed package (MSIX)" : "Unpackaged build";
    public string AppDirectory => _info.AppDirectory;

    public string LogDirectory { get; }

    [RelayCommand]
    private void OpenLogFolder()
    {
        try
        {
            Directory.CreateDirectory(LogDirectory);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            _core.Report(new AppError(AppErrorKind.Failed, $"Could not create {LogDirectory}: {e.Message}", e));
            return;
        }
        _shell.Open(LogDirectory);
    }

    public bool HasPlugin => _info.PluginDirectory is { Length: > 0 };
    public string PluginDirectory => _info.PluginDirectory ?? "";

    [RelayCommand]
    private void OpenPluginFolder()
    {
        if (HasPlugin) _shell.Open(PluginDirectory);
    }

    [RelayCommand]
    private void OpenPluginDocs() => _shell.Open(PluginDocsUrl);

    [RelayCommand]
    private void OpenMcpSite() => _shell.Open(McpSiteUrl);
}
