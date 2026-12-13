using System.Net;
using System.Net.Http;
using JobTracker.ViewModels.Connect;

namespace JobTracker.Tests;

public class ConnectViewModelTests
{
    private const string PluginDir = @"C:\Users\Marco Rossi\AppData\Local\JobTracker\plugin";

    private static (ConnectViewModel Vm, FakeCoreClient Core, FakeShell Shell) Make(string? plugin = PluginDir,
        HttpClient? http = null, bool empty = false)
    {
        var core = new FakeCoreClient(empty);
        var shell = new FakeShell();
        var vm = new ConnectViewModel(core, shell, new AppInfo { PluginDirectory = plugin }, http);
        return (vm, core, shell);
    }

    private sealed class StubHandler(Func<HttpRequestMessage, HttpResponseMessage> answer) : HttpMessageHandler
    {
        public List<Uri> Requests { get; } = [];

        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            Requests.Add(request.RequestUri!);
            return Task.FromResult(answer(request));
        }
    }

    [Fact]
    public async Task LoadShowsTheServerWithTheTokenMasked()
    {
        var (vm, _, _) = Make();
        await vm.LoadAsync();

        Assert.True(vm.HasStatus);
        Assert.True(vm.IsRunning);
        Assert.False(vm.IsStopped);
        Assert.Equal("Running", vm.StatusLabel);
        Assert.Equal(StatusTone.Positive, vm.StatusTone);
        Assert.Equal("http://127.0.0.1:47831", vm.ServerUrl);
        Assert.Equal("http://127.0.0.1:47831/mcp", vm.McpUrl);
        Assert.Equal("47831", vm.PortText);
        Assert.False(vm.CanApplyPort);
        Assert.Equal("fake••oken", vm.TokenShown);
        Assert.DoesNotContain("fake-token", vm.TokenShown);
        Assert.DoesNotContain("fake-token", vm.ManualJson.Shown);
        Assert.Contains("fake-token", vm.ManualJson.CopyText);
        Assert.False(vm.IsLoading);
    }

    [Fact]
    public async Task UnknownStatusUsesPlaceholders()
    {
        var (vm, core, shell) = Make();
        core.ServerStatus = null;
        await vm.LoadAsync();
        Assert.False(vm.HasStatus);
        Assert.Equal("Unknown", vm.StatusLabel);
        Assert.Equal(StatusTone.Muted, vm.StatusTone);
        Assert.Contains("http://127.0.0.1:47831/mcp", vm.ManualJson.CopyText);
        Assert.Contains("Bearer <token>", vm.ManualJson.CopyText);
        vm.CopyTokenCommand.Execute(null);
        Assert.Empty(shell.Clipboard);
    }

    [Fact]
    public async Task RevealShowsTheTokenEverywhereAndCopyIsAlwaysTheRealToken()
    {
        var (vm, _, shell) = Make();
        await vm.LoadAsync();
        Assert.Equal("Show", vm.RevealButtonText);

        vm.CopyTokenCommand.Execute(null);
        vm.ClientSnippet.CopyCommand.Execute(null);
        Assert.Equal("fake-token", shell.Clipboard[0]);
        Assert.Contains("Bearer fake-token", shell.Clipboard[1]);
        Assert.Equal("Copied the client config", vm.CopyFeedback);

        vm.ToggleTokenCommand.Execute(null);
        Assert.True(vm.IsTokenRevealed);
        Assert.Equal("Hide", vm.RevealButtonText);
        Assert.Equal("fake-token", vm.TokenShown);
        Assert.Contains("fake-token", vm.ManualJson.Shown);
        Assert.Contains("fake-token", vm.McpAddCommand.Shown);
        Assert.Contains("fake-token", vm.ClientSnippet.Shown);
    }

    [Fact]
    public async Task StartStopAndRegenerateGoThroughTheCore()
    {
        var (vm, core, shell) = Make();
        await vm.LoadAsync();

        await vm.StopServerCommand.ExecuteAsync(null);
        Assert.True(vm.IsStopped);
        Assert.Equal("Stopped", vm.StatusLabel);
        Assert.Equal(StatusTone.Negative, vm.StatusTone);

        await vm.StartServerCommand.ExecuteAsync(null);
        Assert.True(vm.IsRunning);

        shell.ConfirmAnswer = false;
        await vm.RegenerateTokenCommand.ExecuteAsync(null);
        Assert.DoesNotContain("RegenerateToken", core.Calls);

        shell.ConfirmAnswer = true;
        await vm.RegenerateTokenCommand.ExecuteAsync(null);
        Assert.Contains("RegenerateToken", core.Calls);
        Assert.Equal("Regenerate the token?", shell.Confirmations[^1].Title);
        Assert.Contains("claude plugin configure jobtracker", shell.Confirmations[^1].Message);
        Assert.Contains("regenerated-token", vm.ManualJson.CopyText);
        Assert.False(vm.IsBusy);
    }

    [Fact]
    public async Task ServerFailureIsShownInTheCard()
    {
        var (vm, core, _) = Make();
        await vm.LoadAsync();
        core.FailNext = new AppError(AppErrorKind.Failed, "address already in use");

        await vm.StartServerCommand.ExecuteAsync(null);

        Assert.True(vm.HasServerError);
        Assert.Equal("address already in use", vm.ServerError);
        Assert.Null(core.LastError);
        Assert.False(vm.IsBusy);
        vm.DismissServerErrorCommand.Execute(null);
        Assert.False(vm.HasServerError);
    }

    [Fact]
    public async Task PortIsValidatedAndApplied()
    {
        var (vm, core, _) = Make();
        await vm.LoadAsync();

        vm.PortText = "80";
        Assert.True(vm.HasPortError);
        Assert.False(vm.CanApplyPort);
        Assert.False(vm.ApplyPortCommand.CanExecute(null));
        await vm.ApplyPortCommand.ExecuteAsync(null);
        Assert.DoesNotContain("SetServerPort", core.Calls);

        vm.PortText = "50000";
        Assert.False(vm.HasPortError);
        Assert.True(vm.CanApplyPort);
        Assert.True(vm.ApplyPortCommand.CanExecute(null));
        await vm.ApplyPortCommand.ExecuteAsync(null);

        Assert.Contains("SetServerPort", core.Calls);
        Assert.Equal("http://127.0.0.1:50000", vm.ServerUrl);
        Assert.Equal("http://127.0.0.1:50000/mcp", vm.McpUrl);
        Assert.Equal("50000", vm.PortText);
        Assert.Contains("http://127.0.0.1:50000/mcp", vm.McpAddCommand.CopyText);
        Assert.False(vm.CanApplyPort);
    }

    [Fact]
    public async Task PluginFolderComesFromAppInfo()
    {
        var (vm, _, shell) = Make();
        await vm.LoadAsync();
        Assert.True(vm.HasPlugin);
        Assert.Equal($"claude plugin marketplace add \"{PluginDir}\"", vm.MarketplaceAdd.Shown);
        Assert.Contains(PluginDir, vm.SlashCommandsHint);
        // The app serves the prompts itself (they are no longer files in the plugin folder).
        Assert.DoesNotContain(PluginDir, vm.PromptsText);

        vm.ShowPluginFolderCommand.Execute(null);
        vm.CopyPluginPathCommand.Execute(null);
        Assert.Equal([PluginDir], shell.Revealed);
        Assert.Equal([PluginDir], shell.Clipboard);
    }

    [Fact]
    public async Task WithoutAPluginTheScreenSaysHowToGetIt()
    {
        var (vm, _, shell) = Make(plugin: null);
        await vm.LoadAsync();
        Assert.False(vm.HasPlugin);
        Assert.True(vm.NoPlugin);
        Assert.Equal(@"claude plugin marketplace add C:\path\to\plugin", vm.MarketplaceAdd.Shown);
        Assert.Contains("<plugin folder>", vm.SlashCommandsHint);
        Assert.Contains("repository", ConnectViewModel.PluginMissingText);
        vm.ShowPluginFolderCommand.Execute(null);
        Assert.Empty(shell.Revealed);
    }

    [Fact]
    public async Task ClientChoiceSwitchesTheSnippet()
    {
        var (vm, _, _) = Make();
        await vm.LoadAsync();
        Assert.Equal(3, vm.ClientNames.Count);
        Assert.Contains("\"command\": \"npx\"", vm.ClientSnippet.Shown);
        Assert.Contains(@"%APPDATA%\Claude\claude_desktop_config.json", vm.ClientSnippet.Caption);
        Assert.False(vm.IsGenericClient);

        vm.SelectedClientIndex = (int)McpClient.Cursor;
        Assert.DoesNotContain("npx", vm.ClientSnippet.Shown);
        Assert.Contains(@"%USERPROFILE%\.cursor\mcp.json", vm.ClientSnippet.Caption);

        vm.SelectedClientIndex = (int)McpClient.Generic;
        Assert.True(vm.IsGenericClient);
        Assert.Contains("Invoke-RestMethod", vm.ClientSnippet.Shown);
        Assert.StartsWith("npx -y mcp-remote http://127.0.0.1:47831/mcp", vm.BridgeSnippet.CopyText);
    }

    [Fact]
    public async Task DetailValuesSetTheSubStates()
    {
        var (vm, _, _) = Make();
        await vm.LoadAsync();
        await vm.ApplyDetailAsync("token");
        Assert.True(vm.IsTokenRevealed);
        await vm.ApplyDetailAsync("manual");
        Assert.True(vm.IsManualExpanded);
        await vm.ApplyDetailAsync("cursor");
        Assert.Equal((int)McpClient.Cursor, vm.SelectedClientIndex);
        await vm.ApplyDetailAsync(" Other ");
        Assert.Equal((int)McpClient.Generic, vm.SelectedClientIndex);
        await vm.ApplyDetailAsync("claude-desktop");
        Assert.Equal((int)McpClient.ClaudeDesktop, vm.SelectedClientIndex);
        await vm.ApplyDetailAsync("nonsense");
        await vm.ApplyDetailAsync(null);
        Assert.Equal(6, ConnectViewModel.DetailValues.Count);
    }

    [Fact]
    public async Task HealthCheckReportsTheAnswer()
    {
        var handler = new StubHandler(_ => new HttpResponseMessage(HttpStatusCode.OK)
        {
            Content = new StringContent("""{"ok": true, "version": "0.1.0"}"""),
        });
        var (vm, _, _) = Make(http: new HttpClient(handler));
        await vm.LoadAsync();

        await vm.ApplyDetailAsync("health");

        Assert.Equal(new Uri("http://127.0.0.1:47831/health"), handler.Requests.Single());
        Assert.True(vm.HealthGood);
        Assert.StartsWith("Healthy · core 0.1.0 · ", vm.HealthText);
        Assert.False(vm.IsCheckingHealth);
    }

    [Fact]
    public async Task HealthCheckFailuresAreExplained()
    {
        var refused = new StubHandler(_ => throw new HttpRequestException("refused"));
        var (vm, _, _) = Make(http: new HttpClient(refused));
        await vm.CheckHealthCommand.ExecuteAsync(null);
        Assert.True(vm.HealthBad);
        Assert.Equal("Nothing is listening on http://127.0.0.1:47831", vm.HealthText);

        var unauthorized = new StubHandler(_ => new HttpResponseMessage(HttpStatusCode.ServiceUnavailable));
        (vm, _, _) = Make(http: new HttpClient(unauthorized));
        await vm.CheckHealthCommand.ExecuteAsync(null);
        Assert.Equal("HTTP 503 from /health", vm.HealthText);

        var notOk = new StubHandler(_ => new HttpResponseMessage(HttpStatusCode.OK) { Content = new StringContent("""{"ok": false}""") });
        (vm, _, _) = Make(http: new HttpClient(notOk));
        await vm.CheckHealthCommand.ExecuteAsync(null);
        Assert.Equal("The server answered ok: false", vm.HealthText);

        // A server action clears the previous result.
        await vm.StopServerCommand.ExecuteAsync(null);
        Assert.False(vm.HasHealth);
    }

    [Fact]
    public async Task DataCardShowsTheFolderAndCounts()
    {
        var (vm, core, shell) = Make();
        await vm.LoadAsync();
        Assert.Equal(core.DataDirectory, vm.DataDirectory);
        Assert.True(vm.HasCounts);
        Assert.Contains("companies", vm.CountsText);
        Assert.True(vm.DatabaseHasData);
        Assert.Equal("not created yet", vm.DatabaseText);

        vm.RevealDataFolderCommand.Execute(null);
        Assert.Equal([core.DataDirectory], shell.Revealed);

        var (empty, _, _) = Make(empty: true);
        await empty.LoadAsync();
        Assert.True(empty.DatabaseIsEmpty);
    }

    [Fact]
    public async Task ImportReadsTheFolderOfThePickedDatabase()
    {
        var (vm, core, shell) = Make(empty: true);
        await vm.LoadAsync();

        shell.FileToPick = null;
        await vm.ImportDjangoCommand.ExecuteAsync(null);
        Assert.DoesNotContain("ImportDjango", core.Calls);

        var folder = Path.Combine(Path.GetTempPath(), "job-app", "data");
        shell.FileToPick = Path.Combine(folder, "db.sqlite3");
        await vm.ImportDjangoCommand.ExecuteAsync(null);

        Assert.Contains("ImportDjango", core.Calls);
        Assert.Contains("RefreshStats", core.Calls);
        Assert.True(vm.HasImportReport);
        Assert.StartsWith("Imported 599 rows and 318 files in ", vm.ImportSummary);
        Assert.Equal("From C:/Users/me/repos/job-app/data", vm.ImportSource);
        Assert.Equal(4, vm.ImportTables.Count);
        Assert.Equal("1 warnings, 1 missing files", vm.ImportProblemsTitle);
        Assert.True(vm.HasImportProblems);
        Assert.False(vm.IsImporting);
    }

    [Fact]
    public async Task ImportShowsAnUndecodableReportRawAndFailuresInline()
    {
        var (vm, core, shell) = Make(empty: true);
        shell.FileToPick = @"C:\old\data\db.sqlite3";
        core.DjangoImportReport = "{\"something\": [unexpected";
        await vm.ImportDjangoCommand.ExecuteAsync(null);
        Assert.False(vm.HasImportReport);
        Assert.True(vm.HasRawImportReport);

        core.FailNext = new AppError(AppErrorKind.Failed, "the database already holds companies");
        await vm.ImportDjangoCommand.ExecuteAsync(null);
        Assert.True(vm.HasImportError);
        Assert.Equal("the database already holds companies", vm.ImportError);
        Assert.False(vm.HasRawImportReport);
        Assert.Empty(vm.ImportTables);
        Assert.Null(core.LastError);
    }

    [Fact]
    public async Task UnloadStopsFollowingTheCore()
    {
        var (vm, core, _) = Make();
        await vm.LoadAsync();
        var changes = new List<string?>();
        vm.PropertyChanged += (_, e) => changes.Add(e.PropertyName);
        core.ServerStatus = core.ServerStatus! with { running = false };
        Assert.Contains(nameof(vm.IsRunning), changes);

        vm.Unload();
        changes.Clear();
        core.ServerStatus = core.ServerStatus! with { running = true };
        Assert.Empty(changes);
    }

    // ---- real core

    [Fact]
    public async Task RealCoreTokenDatabaseAndImportErrors()
    {
        await using var data = await TempData.OpenAsync();
        var shell = new FakeShell { ConfirmAnswer = true };
        var vm = new ConnectViewModel(data.Core, shell, new AppInfo());
        await vm.LoadAsync();

        Assert.True(vm.HasStatus);
        Assert.False(vm.IsRunning);
        var before = data.Core.ServerStatus!.token;
        Assert.True(before.Length > 8);
        Assert.Equal(ConnectSnippets.Mask(before), vm.TokenShown);

        await vm.RegenerateTokenCommand.ExecuteAsync(null);
        Assert.False(vm.HasServerError, vm.ServerError);
        Assert.NotEqual(before, data.Core.ServerStatus!.token);
        Assert.Contains(data.Core.ServerStatus!.token, vm.ManualJson.CopyText);

        Assert.NotEqual("not created yet", vm.DatabaseText);
        Assert.Equal("0 companies, 0 positions", vm.CountsText);
        Assert.True(vm.DatabaseIsEmpty);

        // A folder without db.sqlite3: the core's message is shown in the card.
        var notDjango = Path.Combine(data.Directory, "not-django");
        Directory.CreateDirectory(notDjango);
        shell.FileToPick = Path.Combine(notDjango, "db.sqlite3");
        await vm.ImportDjangoCommand.ExecuteAsync(null);
        Assert.True(vm.HasImportError);
        Assert.False(vm.HasImportReport);
    }
}
