using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Globalization;
using System.Net.Http;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using JobTrackerCore;

namespace JobTracker.ViewModels.Connect;

/// <summary>
/// "Connect your agent": the local server (status, addresses, token, port, start/stop, health), how to connect
/// Claude Code (plugin or plain MCP), other MCP clients and the browser extension, and the data folder with the
/// Django import. Port of the macOS <c>ConnectView</c> and its cards.
/// </summary>
public sealed partial class ConnectViewModel : ObservableObject
{
    private static readonly HttpClient SharedHttp = new();

    private readonly ICoreClient _core;
    private readonly IShell _shell;
    private readonly AppInfo _info;
    private readonly HttpClient _http;
    private bool _attached;
    private int _copyGeneration;

    /// <param name="home">The user's profile folder, where Antigravity keeps its plugins (tests pass a temp folder).</param>
    public ConnectViewModel(ICoreClient core, IShell shell, AppInfo info, HttpClient? http = null, string? home = null)
    {
        _core = core;
        _shell = shell;
        _info = info;
        _http = http ?? SharedHttp;
        _home = home ?? Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        AntigravityCommand = new ConnectSnippet("the PowerShell commands", Copy);

        MarketplaceAdd = new ConnectSnippet("the marketplace command", Copy);
        PluginInstall = new ConnectSnippet("the install command", Copy);
        ManualJson = new ConnectSnippet("the .mcp.json", Copy);
        McpAddCommand = new ConnectSnippet("the claude mcp add command", Copy);
        ClientSnippet = new ConnectSnippet("the client config", Copy);
        BridgeSnippet = new ConnectSnippet("the bridge command", Copy);
        Update();
    }

    // ---- loading

    /// <summary>Refresh the server status and the data facts; start following the core's state.</summary>
    public async Task LoadAsync()
    {
        if (!_attached)
        {
            _core.PropertyChanged += OnCoreChanged;
            _attached = true;
        }
        IsLoading = true;
        await _core.RefreshServerStatusAsync();
        IsLoading = false;
        Update();
    }

    /// <summary>Stop following the core (the page calls it when navigated away, so the view model can be collected).</summary>
    public void Unload()
    {
        if (!_attached) return;
        _core.PropertyChanged -= OnCoreChanged;
        _attached = false;
    }

    /// <summary>
    /// <c>--detail</c> values: <c>token</c> (token revealed), <c>manual</c> (manual setup expanded),
    /// <c>claude-desktop</c>, <c>cursor</c>, <c>other</c> (that MCP client selected), <c>health</c> (run the health check).
    /// Unknown values are ignored.
    /// </summary>
    public async Task ApplyDetailAsync(string? detail)
    {
        switch (detail?.Trim().ToLowerInvariant())
        {
            case "token": IsTokenRevealed = true; break;
            case "manual": IsManualExpanded = true; break;
            case "claude-desktop": SelectedClientIndex = (int)McpClient.ClaudeDesktop; break;
            case "cursor": SelectedClientIndex = (int)McpClient.Cursor; break;
            case "other": SelectedClientIndex = (int)McpClient.Generic; break;
            case "health": await CheckHealthAsync(); break;
        }
    }

    public static IReadOnlyList<string> DetailValues { get; } = ["token", "manual", "claude-desktop", "cursor", "other", "health"];

    [ObservableProperty] public partial bool IsLoading { get; set; }

    private void OnCoreChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(ICoreClient.ServerStatus) or nameof(ICoreClient.Stats) or null or "") Update();
    }

    private ServerStatus? Status => _core.ServerStatus;
    private ushort Port => Status?.port ?? ConnectSnippets.DefaultPort;
    private string Token => Status?.token ?? ConnectSnippets.PlaceholderToken;
    private string ShownToken => IsTokenRevealed ? Token : ConnectSnippets.Mask(Token);

    // ---- local server

    public bool HasStatus => Status is not null;
    public bool IsRunning => Status?.running == true;
    public bool IsStopped => Status is { running: false };
    public string StatusLabel => Status is null ? "Unknown" : IsRunning ? "Running" : "Stopped";
    public StatusTone StatusTone => Status is null ? StatusTone.Muted : IsRunning ? StatusTone.Positive : StatusTone.Negative;
    public string ServerUrl => ConnectSnippets.BaseUrl(Port);
    public string McpUrl => Status?.mcpUrl is { Length: > 0 } url ? url : ConnectSnippets.McpUrl(Port);
    public string PortDisplay => Port.ToString(CultureInfo.InvariantCulture);

    /// <summary>Shared by every token on the screen: one toggle reveals them all.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(TokenShown), nameof(RevealButtonText), nameof(RevealButtonHelp))]
    public partial bool IsTokenRevealed { get; set; }

    public string TokenShown => ShownToken;
    public string RevealButtonText => IsTokenRevealed ? "Hide" : "Show";
    public string RevealButtonHelp => IsTokenRevealed ? "Hide the token" : "Show the token";

    partial void OnIsTokenRevealedChanged(bool value) => Update();

    [RelayCommand]
    private void ToggleToken() => IsTokenRevealed = !IsTokenRevealed;

    /// <summary>An action on the server is running.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsIdle))]
    public partial bool IsBusy { get; set; }

    public bool IsIdle => !IsBusy;

    /// <summary>The last server action's failure, shown in the card.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasServerError))]
    public partial string ServerError { get; set; } = "";

    public bool HasServerError => ServerError.Length > 0;

    [RelayCommand]
    private void DismissServerError() => ServerError = "";

    [RelayCommand]
    private Task StartServerAsync() => PerformAsync(() => _core.StartServerAsync());

    [RelayCommand]
    private Task StopServerAsync() => PerformAsync(() => _core.StopServerAsync());

    [RelayCommand]
    private async Task RegenerateTokenAsync()
    {
        var confirmed = await _shell.ConfirmAsync("Regenerate the token?", RegenerateMessage, "Regenerate", destructive: true);
        if (!confirmed) return;
        await PerformAsync(() => _core.RegenerateTokenAsync());
    }

    public const string RegenerateMessage =
        "The current token stops working immediately. Every connected agent (the Claude Code plugin, the Antigravity plugin, Claude Desktop, "
        + "Cursor, any other MCP client) and the browser extension must be updated with the new token. "
        + "In Claude Code: claude plugin configure jobtracker.";

    // ---- port

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(PortError), nameof(HasPortError), nameof(CanApplyPort))]
    [NotifyCanExecuteChangedFor(nameof(ApplyPortCommand))]
    public partial string PortText { get; set; } = "";

    public string PortError => PortText.Trim().Length > 0 && ConnectSnippets.ParsePort(PortText) is null ? "Use a port from 1024 to 65535." : "";
    public bool HasPortError => PortError.Length > 0;
    public bool CanApplyPort => ConnectSnippets.ParsePort(PortText) is { } p && p != Status?.port;

    public static string PortHint { get; } = "Restarts the server. Update the plugin's port and the extension's server URL too.";

    [RelayCommand(CanExecute = nameof(CanApplyPort))]
    private async Task ApplyPortAsync()
    {
        if (ConnectSnippets.ParsePort(PortText) is not { } port || port == Status?.port) return;
        await PerformAsync(() => _core.SetServerPortAsync(port));
    }

    private string? _syncedPort;

    private void SyncPort()
    {
        var port = Status?.port.ToString(CultureInfo.InvariantCulture);
        if (port is null || port == _syncedPort) return;
        _syncedPort = port;
        PortText = port;
    }

    private async Task PerformAsync(Func<Task> action)
    {
        IsBusy = true;
        ServerError = "";
        ClearHealth();
        try
        {
            await action();
        }
        catch (Exception e)
        {
            ServerError = AppError.From(e).Message;
        }
        await _core.RefreshServerStatusAsync();
        IsBusy = false;
        Update();
    }

    // ---- health

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanCheckHealth))]
    public partial bool IsCheckingHealth { get; set; }

    public bool CanCheckHealth => !IsCheckingHealth;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasHealth), nameof(HealthGood), nameof(HealthBad))]
    public partial string HealthText { get; set; } = "";

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HealthGood), nameof(HealthBad))]
    public partial bool HealthOk { get; set; }

    public bool HasHealth => HealthText.Length > 0;
    public bool HealthGood => HasHealth && HealthOk;
    public bool HealthBad => HasHealth && !HealthOk;

    [RelayCommand]
    private async Task CheckHealthAsync()
    {
        IsCheckingHealth = true;
        ClearHealth();
        var result = await HealthCheck.RunAsync(_http, ServerUrl);
        HealthOk = result.Ok;
        HealthText = result.Message;
        IsCheckingHealth = false;
    }

    private void ClearHealth()
    {
        HealthText = "";
        HealthOk = false;
    }

    // ---- copy feedback

    /// <summary>"Copied the token" for a moment after a copy button.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasCopyFeedback))]
    public partial string CopyFeedback { get; set; } = "";

    public bool HasCopyFeedback => CopyFeedback.Length > 0;

    /// <summary>Copy and show the feedback. The guide's own snippets go through it too.</summary>
    internal void Copy(string text, string what)
    {
        if (text.Length == 0) return;
        _shell.CopyToClipboard(text);
        CopyFeedback = $"Copied {what}";
        var generation = ++_copyGeneration;
        _ = ClearCopyFeedbackLaterAsync(generation);
    }

    private async Task ClearCopyFeedbackLaterAsync(int generation)
    {
        await Task.Delay(TimeSpan.FromSeconds(2.5));
        if (generation == _copyGeneration) CopyFeedback = "";
    }

    [RelayCommand] private void CopyServerUrl() => Copy(ServerUrl, "the server URL");
    [RelayCommand] private void CopyMcpUrl() => Copy(McpUrl, "the MCP URL");
    [RelayCommand] private void CopyToken() => Copy(Status?.token ?? "", "the token");
    [RelayCommand] private void CopyPort() => Copy(PortDisplay, "the port");
    [RelayCommand] private void CopyPluginPath() => Copy(_info.PluginDirectory ?? "", "the plugin folder");
    [RelayCommand] private void CopyExtensionPath() => Copy(_info.ExtensionDirectory ?? "", "the extension folder");
    [RelayCommand] private void CopyChromeExtensionsUrl() => Copy("chrome://extensions", "chrome://extensions");
    [RelayCommand] private void CopyEdgeExtensionsUrl() => Copy("edge://extensions", "edge://extensions");

    // ---- Claude Code

    public bool HasPlugin => _info.PluginDirectory is { Length: > 0 };
    public bool NoPlugin => !HasPlugin;
    public string PluginDirectory => _info.PluginDirectory ?? "";

    public static string PluginMissingText { get; } =
        "This build of the app does not include the Claude Code plugin. Get the plugin folder from the JobTracker "
        + "repository (the plugin\\ folder at its root) or install the full app, which keeps a copy at "
        + "%LOCALAPPDATA%\\JobTracker\\plugin. Then use that folder's path in the first command below.";

    /// <summary>Where the plugin folder goes in the command when this build has none.</summary>
    public const string PluginPathPlaceholder = @"C:\path\to\plugin";

    public string SlashCommandsHint => $"Inside Claude Code instead: /plugin marketplace add "
        + $"{(HasPlugin ? PluginDirectory : "<plugin folder>")}, then /plugin install jobtracker@jobtracker.";

    public ConnectSnippet MarketplaceAdd { get; }
    public ConnectSnippet PluginInstall { get; }
    public ConnectSnippet ManualJson { get; }
    public ConnectSnippet McpAddCommand { get; }

    [ObservableProperty] public partial bool IsManualExpanded { get; set; }

    // ---- Antigravity

    private readonly string _home;

    private string? AntigravitySource => HasPlugin ? AntigravityPlugin.Source(PluginDirectory) : null;

    /// <summary>Null when this build has no plugin folder.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(AntigravityButtonText), nameof(CanInstallAntigravity), nameof(AntigravityStatusText),
        nameof(HasAntigravityStatus), nameof(AntigravityIsCurrent), nameof(AntigravityNeedsAttention))]
    [NotifyCanExecuteChangedFor(nameof(InstallAntigravityCommand))]
    public partial AntigravityPlugin.State? AntigravityState { get; private set; }

    public string AntigravityButtonText => AntigravityState switch
    {
        AntigravityPlugin.State.Outdated => "Update the plugin",
        AntigravityPlugin.State.Current => "Installed",
        _ => "Install in Antigravity",
    };

    public bool CanInstallAntigravity => AntigravityState is { } s && s != AntigravityPlugin.State.Current;

    public string AntigravityStatusText => AntigravityState switch
    {
        AntigravityPlugin.State.NoAntigravity =>
            "Antigravity has not run on this PC yet. Install and open it first, or install the plugin now.",
        AntigravityPlugin.State.Outdated => "An older copy is installed.",
        AntigravityPlugin.State.Current => @"Up to date in %USERPROFILE%\.gemini\config\plugins\jobtracker",
        _ => "",
    };

    public bool HasAntigravityStatus => AntigravityStatusText.Length > 0;
    public bool AntigravityIsCurrent => AntigravityState == AntigravityPlugin.State.Current;
    public bool AntigravityNeedsAttention => HasAntigravityStatus && !AntigravityIsCurrent;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasAntigravityError))]
    public partial string AntigravityError { get; private set; } = "";

    public bool HasAntigravityError => AntigravityError.Length > 0;

    /// <summary>The PowerShell way to do what the Install button does.</summary>
    public ConnectSnippet AntigravityCommand { get; }

    [RelayCommand(CanExecute = nameof(CanInstallAntigravity))]
    private void InstallAntigravity()
    {
        if (AntigravitySource is not { } source) return;
        try
        {
            AntigravityPlugin.Install(source, _home);
            AntigravityError = "";
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            AntigravityError = $"Could not copy the plugin: {e.Message}";
        }
        RefreshAntigravity();
    }

    private void RefreshAntigravity() =>
        AntigravityState = AntigravitySource is { } source ? AntigravityPlugin.Status(source, _home) : null;

    // ---- other MCP clients

    public IReadOnlyList<string> ClientNames { get; } = ["Claude Desktop", "Cursor", "Other (streamable HTTP)"];

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsGenericClient))]
    public partial int SelectedClientIndex { get; set; }

    partial void OnSelectedClientIndexChanged(int value) => Update();

    private McpClient SelectedClient => SelectedClientIndex is >= 0 and <= 2 ? (McpClient)SelectedClientIndex : McpClient.ClaudeDesktop;

    public bool IsGenericClient => SelectedClient == McpClient.Generic;

    public ConnectSnippet ClientSnippet { get; }
    public ConnectSnippet BridgeSnippet { get; }

    public static string ClientCaption(McpClient client) => client switch
    {
        McpClient.ClaudeDesktop =>
            $"{ConnectSnippets.ClaudeDesktopConfigPath} (Claude Desktop: Settings → Developer → Edit Config). Claude "
            + "Desktop launches local servers over stdio, so this goes through the mcp-remote bridge; it needs Node.js. "
            + "If Claude Desktop cannot start npx, use \"command\": \"cmd\" with \"/c\", \"npx\" in front of the args. "
            + "Restart Claude Desktop afterwards (quit it from the notification area).",
        McpClient.Cursor =>
            $"{ConnectSnippets.CursorConfigPath} (or .cursor\\mcp.json in a project). The same block works in most "
            + "clients with an mcpServers section.",
        _ => "Any client that speaks streamable HTTP. The smoke test runs in PowerShell. Stdio-only clients can use the "
            + "bridge below (needs Node.js).",
    };

    public string PromptsText => "The workflows are served as MCP prompts named scan, match, skills, profile, tailor and "
        + "prep (pick them from the client's prompt or slash-command menu). The app serves their text itself: nothing "
        + "else to install.";

    // ---- browser extension

    public bool HasExtension => _info.ExtensionDirectory is { Length: > 0 };
    public bool NoExtension => !HasExtension;
    public string ExtensionDirectory => _info.ExtensionDirectory ?? "";

    [RelayCommand]
    private void ShowExtensionFolder()
    {
        if (HasExtension) _shell.RevealInFileExplorer(ExtensionDirectory);
    }

    /// <summary>Shown when the build has no extension folder (a development build).</summary>
    public static string ExtensionFolderText { get; } =
        "This build does not include the extension. Get the extension folder from the JobTracker repository "
        + "(the extension\\ folder at its root) and keep it somewhere it can stay, for example in your Documents folder: "
        + "the browser loads it from there every time it starts.";

    public string LoadUnpackedText => HasExtension
        ? "Click \"Load unpacked\" and select the extension folder above. After an app update, press the reload icon "
          + "on the extension's card."
        : "Click \"Load unpacked\" and select the extension folder. After you replace the folder with a newer copy, "
          + "press the reload icon on the extension's card.";

    // ---- data

    public string DataDirectory => _core.DataDirectory;

    [ObservableProperty] public partial string DatabaseText { get; private set; } = "";

    public string CountsText => _core.Stats is { } s
        ? string.Format(CultureInfo.CurrentCulture, "{0:N0} companies, {1:N0} positions", s.Companies, s.PositionsTotal)
        : "";

    public bool HasCounts => _core.Stats is not null;

    /// <summary>The import refuses a database that already holds companies or positions.</summary>
    public bool DatabaseHasData => _core.Stats is { } s && (s.Companies > 0 || s.PositionsTotal > 0);

    public bool DatabaseIsEmpty => !DatabaseHasData;

    public static string ImportNonEmptyText { get; } =
        "This database already holds companies or positions, so the import will refuse to run. Import into an empty "
        + "data folder (choose one in Settings, then restart the app, or start it with --data-dir pointing at a new "
        + "folder), or use the CLI's import-django --replace.";

    public static string ImportHelpText { get; } =
        "Pick the db.sqlite3 file in the Django app's data folder; the import reads that whole folder (database, "
        + "snapshots, uploaded files) and changes nothing in it. It refuses a database that already holds companies "
        + "or positions.";

    [RelayCommand]
    private void RevealDataFolder() => _shell.RevealInFileExplorer(_core.DataDirectory);

    [RelayCommand]
    private void ShowPluginFolder()
    {
        if (HasPlugin) _shell.RevealInFileExplorer(PluginDirectory);
    }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanImport))]
    public partial bool IsImporting { get; set; }

    public bool CanImport => !IsImporting;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasImportError))]
    public partial string ImportError { get; set; } = "";

    public bool HasImportError => ImportError.Length > 0;

    [RelayCommand]
    private void DismissImportError() => ImportError = "";

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasImportReport), nameof(ImportSummary), nameof(ImportSource),
        nameof(ImportProblemsTitle), nameof(ImportProblemsText), nameof(HasImportProblems))]
    public partial DjangoImportReport? ImportReport { get; private set; }

    public bool HasImportReport => ImportReport is not null;
    public string ImportSummary => ImportReport?.Summary ?? "";
    public string ImportSource => ImportReport is { } r ? $"From {r.Source}" : "";
    public ObservableCollection<ImportTableRow> ImportTables { get; } = [];
    public bool HasImportProblems => ImportReport is { } r && r.Problems.Count > 0;
    public string ImportProblemsTitle => ImportReport is { } r
        ? $"{r.Warnings.Count} warnings, {r.FilesMissing.Count} missing files"
        : "";
    public string ImportProblemsText => ImportReport is { } r ? string.Join("\n", r.Problems) : "";

    /// <summary>The report as returned, when it could not be decoded.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasRawImportReport))]
    public partial string RawImportReport { get; private set; } = "";

    public bool HasRawImportReport => RawImportReport.Length > 0;

    [RelayCommand]
    private async Task ImportDjangoAsync()
    {
        var database = await _shell.PickFileAsync([".sqlite3"]);
        if (database is null) return;
        var folder = Path.GetDirectoryName(database) ?? database;
        IsImporting = true;
        ImportError = "";
        ImportReport = null;
        ImportTables.Clear();
        RawImportReport = "";
        try
        {
            var json = await _core.ImportDjangoAsync(folder);
            if (DjangoImportReport.TryDecode(json) is { } report)
            {
                ImportReport = report;
                foreach (var row in report.SortedTables) ImportTables.Add(row);
            }
            else
            {
                RawImportReport = json;
            }
            await _core.RefreshStatsAsync();
        }
        catch (Exception e)
        {
            ImportError = AppError.From(e).Message;
        }
        IsImporting = false;
        Update();
    }

    // ---- recompute

    private void Update()
    {
        SyncPort();
        var port = Port;
        var token = Token;
        var shown = ShownToken;

        var pluginPath = HasPlugin ? PluginDirectory : PluginPathPlaceholder;
        var marketplace = ConnectSnippets.MarketplaceAddCommand(pluginPath);
        MarketplaceAdd.Set(marketplace, marketplace);
        PluginInstall.Set(ConnectSnippets.PluginInstallCommand, ConnectSnippets.PluginInstallCommand);
        var antigravity = AntigravityPlugin.InstallCommand(pluginPath);
        AntigravityCommand.Set(antigravity, antigravity);
        RefreshAntigravity();
        ManualJson.Set(ConnectSnippets.ClaudeCodeMcpJson(port, shown), ConnectSnippets.ClaudeCodeMcpJson(port, token));
        McpAddCommand.Set(ConnectSnippets.ClaudeMcpAddCommand(port, shown), ConnectSnippets.ClaudeMcpAddCommand(port, token));

        string Client(string t) => SelectedClient switch
        {
            McpClient.ClaudeDesktop => ConnectSnippets.ClaudeDesktopJson(port, t),
            McpClient.Cursor => ConnectSnippets.CursorJson(port, t),
            _ => ConnectSnippets.GenericHttp(port, t),
        };
        ClientSnippet.Set(Client(shown), Client(token), ClientCaption(SelectedClient));
        BridgeSnippet.Set(ConnectSnippets.StdioBridgeCommand(port, shown), ConnectSnippets.StdioBridgeCommand(port, token),
            "stdio bridge");

        var size = DataFolderInfo.DatabaseSize(_core.DataDirectory);
        DatabaseText = size is { } bytes ? DataFolderInfo.FormatSize(bytes) : "not created yet";

        OnPropertyChanged(nameof(HasStatus));
        OnPropertyChanged(nameof(IsRunning));
        OnPropertyChanged(nameof(IsStopped));
        OnPropertyChanged(nameof(StatusLabel));
        OnPropertyChanged(nameof(StatusTone));
        OnPropertyChanged(nameof(ServerUrl));
        OnPropertyChanged(nameof(McpUrl));
        OnPropertyChanged(nameof(PortDisplay));
        OnPropertyChanged(nameof(TokenShown));
        OnPropertyChanged(nameof(CanApplyPort));
        ApplyPortCommand.NotifyCanExecuteChanged();
        OnPropertyChanged(nameof(CountsText));
        OnPropertyChanged(nameof(HasCounts));
        OnPropertyChanged(nameof(DatabaseHasData));
        OnPropertyChanged(nameof(DatabaseIsEmpty));
        OnPropertyChanged(nameof(DataDirectory));
    }
}
