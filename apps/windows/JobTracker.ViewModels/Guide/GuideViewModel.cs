using System.ComponentModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using JobTracker.ViewModels.Connect;
using JobTrackerCore;

namespace JobTracker.ViewModels.Guide;

/// <summary>
/// "Get started": the steps of <c>INSTALL.md</c> as a checklist that ticks itself from what the core reports. The app
/// opens here while the data folder is empty; afterwards it stays in the sidebar and under F1. Port of the macOS
/// <c>GuideView</c>; what differs is how the app is installed, updated and removed.
/// </summary>
public sealed partial class GuideViewModel : ObservableObject
{
    private readonly ICoreClient _core;
    private readonly IShell _shell;
    private readonly AppInfo _info;
    private readonly AppSettings _settings;
    private ProfileRow? _profile;
    private bool _attached;

    private readonly GuideAction _startServer, _openConnect, _markAgent, _toggleCommands, _openScans, _openPositions;
    private readonly GuideRowViewModel _server, _agent, _uploadCv, _profileRow, _companies, _scan, _match, _prepare;

    public GuideViewModel(ICoreClient core, IShell shell, AppInfo info, AppSettings settings)
    {
        _core = core;
        _shell = shell;
        _info = info;
        _settings = settings;
        Connect = new ConnectViewModel(core, shell, info);

        _startServer = new("Start server", Connect.StartServerCommand);
        _openConnect = Open("Open Connect", AppPage.Connect);
        _markAgent = new("Mark as done", ToggleAgentConfirmedCommand);
        _toggleCommands = new("Show the commands", ToggleCommandsCommand);
        _openScans = Open("Open Scans", AppPage.Scans);
        _openPositions = Open("Open Positions", AppPage.Positions);

        _server = new(GuideStep.Server, _startServer, _openConnect);
        _agent = new(GuideStep.Agent, _markAgent, _toggleCommands, Open("Other MCP clients", AppPage.Connect));
        _uploadCv = new(GuideStep.UploadCv, Open("Open Profile", AppPage.Profile)) { Title = "Upload your CV" };
        _profileRow = new(GuideStep.Profile, CopyCommandAction("/profile"), Open("Open Profile", AppPage.Profile))
        {
            Title = "Run /profile in your agent",
        };
        _companies = new(GuideStep.Companies, Open("Open Companies", AppPage.Companies)) { Title = "Add companies" };
        _scan = new(GuideStep.Scan, CopyCommandAction("/scan"), _openScans) { Title = "Run /scan" };
        _match = new(GuideStep.Match, CopyCommandAction("/match"), _openPositions) { Title = "Run /match" };
        _prepare = new(GuideStep.Prepare, CopyCommandAction("/prep"), Open("Open Apply", AppPage.Apply))
        {
            Title = "Run /tailor or /prep",
        };

        InstallRows = [_server];
        ConnectRows = [_agent];
        FirstRunRows =
        [
            _uploadCv,
            _profileRow,
            new(GuideStep.Preferences, Open("Open Profile", AppPage.Profile))
            {
                Title = "Write your preferences",
                Detail = "Profile → Preferences. Free text: where you want to work, where you may work without "
                    + "sponsorship, the seniority you are after, a salary floor, company types, and anything you rule "
                    + "out. /match scores against this, so a line here changes every score.",
            },
            new(GuideStep.ScanFilters, Open("Open Profile", AppPage.Profile))
            {
                Title = "Set scan filters",
                Detail = "Profile → Scan filters. Title keywords and locations to keep or drop when positions are "
                    + "discovered. Empty means no filtering.",
            },
            _companies,
            _scan,
            _match,
            _prepare,
        ];

        UpdatePlugin = new ConnectSnippet("the update commands", Connect.Copy);
        ReinstallPlugin = new ConnectSnippet("the reinstall commands", Connect.Copy);
        ConfigurePlugin = new ConnectSnippet("the configure command", Connect.Copy);
        RemovePlugin = new ConnectSnippet("the removal commands", Connect.Copy);
        Set(UpdatePlugin, ConnectSnippets.PluginUpdateCommands);
        Set(ReinstallPlugin, ConnectSnippets.PluginReinstallCommands(info.PluginDirectory ?? ConnectViewModel.PluginPathPlaceholder));
        Set(ConfigurePlugin, ConnectSnippets.PluginConfigureCommand);
        Set(RemovePlugin, ConnectSnippets.PluginRemoveCommands);
        Update();
    }

    /// <summary>The Connect page's view model: the server actions, the install commands, the token and the copy feedback.</summary>
    public ConnectViewModel Connect { get; }

    public IReadOnlyList<GuideRowViewModel> InstallRows { get; }
    public IReadOnlyList<GuideRowViewModel> ConnectRows { get; }
    public IReadOnlyList<GuideRowViewModel> FirstRunRows { get; }

    public ConnectSnippet UpdatePlugin { get; }
    public ConnectSnippet ReinstallPlugin { get; }
    public ConnectSnippet ConfigurePlugin { get; }
    public ConnectSnippet RemovePlugin { get; }

    private GuideAction Open(string label, AppPage page) => new(label, new RelayCommand(() => _shell.Navigate(page)));

    private GuideAction CopyCommandAction(string command) =>
        new($"Copy {command}", new RelayCommand(() => Connect.Copy(command, command)));

    private static void Set(ConnectSnippet snippet, string text) => snippet.Set(text, text);

    // ---- loading

    /// <summary>Read everything the checklist depends on. The page calls it when shown and when the window is activated again.</summary>
    public async Task LoadAsync()
    {
        if (!_attached)
        {
            _core.PropertyChanged += OnCoreChanged;
            _attached = true;
        }
        if (!_core.IsReady || IsLoading) return;
        IsLoading = true;
        try
        {
            await Connect.LoadAsync();
            await _core.RefreshStatsAsync();
            _profile = await _core.ProfileAsync();
            LoadError = "";
        }
        catch (Exception e)
        {
            LoadError = AppError.From(e).Message;
        }
        finally
        {
            IsLoading = false;
        }
        Update();
    }

    /// <summary>Stop following the core (the page calls it when navigated away).</summary>
    public void Unload()
    {
        Connect.Unload();
        if (!_attached) return;
        _core.PropertyChanged -= OnCoreChanged;
        _attached = false;
    }

    [RelayCommand]
    private Task RetryAsync() => LoadAsync();

    [ObservableProperty] public partial bool IsLoading { get; set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasLoadError))]
    public partial string LoadError { get; set; } = "";

    public bool HasLoadError => LoadError.Length > 0;

    private void OnCoreChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(ICoreClient.ServerStatus) or nameof(ICoreClient.Stats) or null or "") Update();
    }

    // ---- progress

    public GuideChecklist Checklist { get; private set; } = new(new GuideFacts());

    public double RequiredCount => GuideChecklist.Required.Count;
    public double DoneCount => Checklist.DoneCount;
    public bool IsComplete => Checklist.IsComplete;
    public string ProgressText => Checklist.IsComplete
        ? $"All {GuideChecklist.Required.Count} steps done. You are set up."
        : $"{Checklist.DoneCount} of {GuideChecklist.Required.Count} steps done";

    public string InstallSummary => Checklist.Summary(GuideGroup.Install);
    public string ConnectSummary => Checklist.Summary(GuideGroup.Connect);
    public string FirstRunSummary => Checklist.Summary(GuideGroup.FirstRun);
    public StatusTone InstallTone => Tone(GuideGroup.Install);
    public StatusTone ConnectTone => Tone(GuideGroup.Connect);
    public StatusTone FirstRunTone => Tone(GuideGroup.FirstRun);

    private StatusTone Tone(GuideGroup group) => Checklist.IsGroupComplete(group) ? StatusTone.Positive : StatusTone.Muted;

    // ---- install

    public string DataFolderText => $"Your data lives in {_core.DataDirectory}. Back up that folder to back up everything.";

    [RelayCommand]
    private void ShowDataFolder() => _shell.RevealInFileExplorer(_core.DataDirectory);

    // ---- connect

    private bool _commandsRequested;

    private bool AgentDone => Checklist.Status(GuideStep.Agent) == GuideStepStatus.Done;

    /// <summary>The install commands: always there until the agent is connected, on request afterwards.</summary>
    public bool ShowCommands => !AgentDone || _commandsRequested;

    [RelayCommand]
    private void ToggleCommands()
    {
        _commandsRequested = !_commandsRequested;
        Update();
    }

    [RelayCommand]
    private void ToggleAgentConfirmed()
    {
        _settings.GuideAgentConfirmed = !_settings.GuideAgentConfirmed;
        _settings.Save();
        Update();
    }

    [RelayCommand]
    private void OpenConnect() => _shell.Navigate(AppPage.Connect);

    [RelayCommand]
    private void OpenProfile() => _shell.Navigate(AppPage.Profile);

    public const string ClaudeCodeUrl = "https://claude.com/claude-code";

    [RelayCommand]
    private void OpenClaudeCodeSite() => _shell.Open(ClaudeCodeUrl);

    // ---- reference

    public string UpdateText => (_info.IsPackaged ? "1. Install the newer JobTracker package." : "1. Run the newer JobTracker-Setup file.")
        + " It replaces the app and leaves your data alone.\n2. Open JobTracker once: it refreshes its copy of the plugin."
        + "\n3. Refresh the plugin in Claude Code, then restart Claude Code:";

    public string RemoveText => "Uninstall JobTracker in Windows Settings → Apps → Installed apps. Your data stays in "
        + $"{_core.DataDirectory}; delete that folder to remove it too. Remove the plugin with:";

    // ---- texts that follow the state

    private void Update()
    {
        var facts = GuideFacts.From(_profile, _core.Stats, _core.ServerStatus, _settings.GuideAgentConfirmed);
        Checklist = new GuideChecklist(facts);
        foreach (var row in InstallRows.Concat(ConnectRows).Concat(FirstRunRows))
        {
            row.Status = Checklist.Status(row.Step);
            row.IsNext = Checklist.Next == row.Step;
        }

        _server.Title = facts.ServerRunning ? $"The local server is running on port {Connect.PortDisplay}" : "Start the local server";
        _server.Detail = facts.ServerRunning
            ? "The title bar shows a green dot while it runs. Keep the app open while you use your agent."
            : "Your agent and the browser extension talk to the app through it. If it does not start, another program "
                + "uses the port: change the port on the Connect page.";
        _startServer.IsVisible = _openConnect.IsVisible = !facts.ServerRunning;

        _agent.Title = AgentDone ? "Your agent is connected" : "Check that Claude Code lists jobtracker";
        _agent.Detail = facts.AgentEvidence
            ? "It has already written to the tracker."
            : AgentDone
                ? "Marked as done by you. Run /profile to see it work."
                : "Restart Claude Code and run /mcp: it should list jobtracker as connected. The app cannot see an agent "
                    + "until it runs a command, so tick this yourself; it also ticks once /profile or /scan has run.";
        _markAgent.IsVisible = !facts.AgentEvidence;
        _markAgent.Label = facts.AgentConfirmed ? "Mark as not done" : "Mark as done";
        _toggleCommands.IsVisible = AgentDone;
        _toggleCommands.Label = _commandsRequested ? "Hide the commands" : "Show the commands";

        _uploadCv.Detail = CvDetail(facts);
        _profileRow.Detail = facts.ProfileStale
            ? "The CV changed after the profile was written: run /profile again."
            : "It reads the CV and writes the structured profile. Check the result on the Profile page.";
        _companies.Detail = facts.Companies > 0
            ? $"{Count(facts.Companies, "company", "companies")} so far. Add more on the Companies page, each with its careers page URL."
            : "Companies → Add company, one per company, with its careers page URL.";
        _scan.Detail = facts.Positions > 0
            ? $"{Count(facts.Positions, "position", "positions")} stored. Run it again whenever you want fresh postings."
            : facts.HasScanned
                ? "The last scan kept no positions. Loosen the scan filters on the Profile page, or check the careers "
                    + "URLs on the Companies page."
                : "It fetches every careers page and stores the open positions.";
        _openScans.IsVisible = facts.HasScanned;
        _match.Detail = facts.Scored > 0
            ? $"{Count(facts.Scored, "open position", "open positions")} scored. 70 and above means apply."
            : "It scores the positions from 0 to 100 with a short reason. 70 and above means apply.";
        _openPositions.IsVisible = facts.Positions > 0;
        _prepare.Detail = "/tailor <position id> adapts your CV to one posting. /prep prepares a batch (CV, cover letter, "
            + "answers) and puts it in the Apply queue for you to review."
            + (facts is { HasCv: true, CvIsLatex: false } ? " Both need a LaTeX CV: upload a .tex file first." : "");

        OnPropertyChanged(string.Empty);
    }

    private string CvDetail(GuideFacts facts)
    {
        if (!facts.HasCv || _profile is null) return "Profile → Upload CV. Accepts .tex, .pdf, .txt or .docx.";
        // The core stores the path with either separator.
        var name = _profile.cvFile[(_profile.cvFile.LastIndexOfAny(['/', '\\']) + 1)..];
        return facts.CvIsLatex
            ? $"{name} uploaded. It is also the editable base CV."
            : $"{name} uploaded. It is not LaTeX: the profile and the scores work, tailored CVs need a .tex file.";
    }

    private static string Count(int n, string one, string many) => $"{n} {(n == 1 ? one : many)}";
}
