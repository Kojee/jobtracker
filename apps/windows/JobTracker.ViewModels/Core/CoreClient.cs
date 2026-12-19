using CommunityToolkit.Mvvm.ComponentModel;
using JobTrackerCore;

namespace JobTracker;

/// <summary>
/// The app's single handle to the Rust core. Opens the data folder, starts the local extension/MCP server at
/// launch and stops it on exit, and runs every FFI call on the thread pool (the core is synchronous and may block
/// on SQLite, the filesystem or LaTeX).
/// </summary>
public sealed partial class CoreClient : ObservableObject, ICoreClient, IDisposable
{
    public string DataDirectory { get; }

    [ObservableProperty] public partial bool IsReady { get; private set; }
    [ObservableProperty] public partial AppError? OpenError { get; private set; }
    [ObservableProperty] public partial ServerStatus? ServerStatus { get; private set; }
    [ObservableProperty] public partial CoreStats? Stats { get; private set; }
    [ObservableProperty] public partial AppError? LastError { get; set; }
    [ObservableProperty] public partial int DataVersion { get; private set; }

    private Core? _core;
    private ulong? _lastChangeCounter;

    public CoreClient(string dataDirectory)
    {
        DataDirectory = dataDirectory;
    }

    /// <summary>The Rust library's version, for the About text.</summary>
    public static string CoreVersion => JobtrackerFfiMethods.CoreVersion();

    /// <summary>Open the core, start the server and load the first stats. Safe to call again after a failure (retry).</summary>
    public async Task BootstrapAsync(bool startServer = true)
    {
        if (_core is not null) return;
        OpenError = null;
        try
        {
            var dir = DataDirectory;
            _core = await Task.Run(() => Core.Open(dir));
            IsReady = true;
        }
        catch (Exception e)
        {
            OpenError = AppError.From(e);
            return;
        }
        if (startServer)
        {
            try
            {
                ServerStatus = await RunAsync(c => c.StartServer());
            }
            catch (AppError e)
            {
                // Most likely the port is taken (another instance, or the CLI's `serve`). The app still works.
                LastError = new AppError(e.Kind, $"The local server did not start: {e.Message}", e);
                await RefreshServerStatusAsync();
            }
        }
        else
        {
            await RefreshServerStatusAsync();
        }
        await RefreshStatsAsync();
    }

    /// <summary>Stop the server and close the database. Called when the app exits, so it is synchronous.</summary>
    public void Shutdown()
    {
        var core = Interlocked.Exchange(ref _core, null);
        if (core is null) return;
        try
        {
            core.StopServer();
        }
        catch (Exception)
        {
            // Exiting anyway.
        }
        core.Dispose();
    }

    public void Dispose() => Shutdown();

    public void Report(Exception error) => LastError = AppError.From(error);

    /// <summary>The first call only records the counter. The app calls it every few seconds while in front.</summary>
    public async Task<bool> CheckForChangesAsync()
    {
        ulong counter;
        try
        {
            counter = await RunAsync(c => c.ChangeCounter());
        }
        catch (AppError)
        {
            return false;
        }
        var previous = _lastChangeCounter;
        _lastChangeCounter = counter;
        if (previous is null || previous == counter) return false;
        DataVersion++;
        await RefreshStatsAsync();
        return true;
    }

    public async Task RefreshStatsAsync()
    {
        try
        {
            Stats = CoreStats.Decode(await StatsJsonAsync());
        }
        catch (AppError e)
        {
            Report(e);
        }
    }

    public async Task RefreshServerStatusAsync()
    {
        try
        {
            ServerStatus = await RunAsync(c => c.ServerStatus());
        }
        catch (AppError e)
        {
            Report(e);
        }
    }

    /// <summary>
    /// Run <paramref name="body"/> against the core on the thread pool, mapping every failure to <see cref="AppError"/>.
    /// Use it for anything <see cref="ICoreClient"/> does not wrap yet.
    /// </summary>
    public async Task<T> RunAsync<T>(Func<Core, T> body)
    {
        var core = _core ?? throw AppError.Unavailable();
        try
        {
            return await Task.Run(() => body(core));
        }
        catch (Exception e)
        {
            throw AppError.From(e);
        }
    }

    private Task RunAsync(Action<Core> body) => RunAsync<object?>(c =>
    {
        body(c);
        return null;
    });

    // ---- ICoreClient forwarding (one line per FFI method)

    public Task<string> StatsJsonAsync() => RunAsync(c => c.StatsJson());

    public Task<List<CompanyRow>> ListCompaniesAsync() => RunAsync(c => c.ListCompanies());
    public Task<CompanyRow> CreateCompanyAsync(string name, string careersUrl, string website) =>
        RunAsync(c => c.CreateCompany(name, careersUrl, website));
    public Task<CompanyRow> UpdateCompanyAsync(long id, string? name = null, string? careersUrl = null,
        string? website = null, string? scrapeStatus = null, string? notes = null) =>
        RunAsync(c => c.UpdateCompany(id, name, careersUrl, website, scrapeStatus, notes));
    public Task DeleteCompanyAsync(long id) => RunAsync(c => c.DeleteCompany(id));
    public Task<CompanyRow> MarkCompanyCheckedAsync(long id) => RunAsync(c => c.MarkCompanyChecked(id));

    public Task<List<PositionRow>> ListPositionsAsync(PositionFilter? filter = null) =>
        RunAsync(c => c.ListPositions(filter ?? new PositionFilter()));
    public Task<uint> CountPositionsAsync(PositionFilter? filter = null) =>
        RunAsync(c => c.CountPositions(filter ?? new PositionFilter()));
    public Task<PositionDetail> GetPositionAsync(long id) => RunAsync(c => c.GetPosition(id));
    public Task<PositionDetail> CreatePositionAsync(long companyId, string title, string url, string location) =>
        RunAsync(c => c.CreatePosition(companyId, title, url, location));
    public Task<PositionDetail> UpdatePositionAsync(long id, PositionPatch patch) =>
        RunAsync(c => c.UpdatePosition(id, patch));
    public Task DeletePositionAsync(long id) => RunAsync(c => c.DeletePosition(id));
    public Task<CommentRow> AddCommentAsync(long positionId, string text) =>
        RunAsync(c => c.AddComment(positionId, text));
    public Task DeleteCommentAsync(long id) => RunAsync(c => c.DeleteComment(id));
    public Task<List<PositionRow>> ApplyQueueAsync() => RunAsync(c => c.ApplyQueue());
    public Task<List<ApplicationRow>> ApplicationsAsync() => RunAsync(c => c.Applications());

    public Task<ProfileRow> ProfileAsync() => RunAsync(c => c.Profile());
    public Task<ProfileRow> UpdateProfileAsync(ProfilePatch patch) => RunAsync(c => c.UpdateProfile(patch));
    public Task<ProfileRow> UploadCvAsync(string path) => RunAsync(c => c.UploadCv(path));
    public Task<List<AnswerRow>> ListAnswersAsync() => RunAsync(c => c.ListAnswers());
    public Task<AnswerRow> SaveAnswerAsync(long? id, string question, string answer) =>
        RunAsync(c => c.SaveAnswer(id, question, answer));
    public Task DeleteAnswerAsync(long id) => RunAsync(c => c.DeleteAnswer(id));

    public Task<DocumentRow?> BaseCvAsync() => RunAsync(c => c.BaseCv());
    public Task<DocumentRow> GetDocumentAsync(long id) => RunAsync(c => c.GetDocument(id));
    public Task<List<DocumentRow>> PositionDocumentsAsync(long positionId) =>
        RunAsync(c => c.PositionDocuments(positionId));
    public Task<DocumentRow> CreatePositionDocumentAsync(long positionId, string kind) =>
        RunAsync(c => c.CreatePositionDocument(positionId, kind));
    public Task<DocumentRow> SaveDocumentAsync(long id, string source, string note) =>
        RunAsync(c => c.SaveDocument(id, source, note));
    public Task<DocumentRow> CompileDocumentAsync(long id) => RunAsync(c => c.CompileDocument(id));
    public Task<List<RevisionRow>> ListRevisionsAsync(long documentId) => RunAsync(c => c.ListRevisions(documentId));
    public Task<string> RevisionSourceAsync(long revisionId) => RunAsync(c => c.RevisionSource(revisionId));
    public Task<DocumentRow> RestoreRevisionAsync(long revisionId) => RunAsync(c => c.RestoreRevision(revisionId));
    public Task DeleteDocumentAsync(long id) => RunAsync(c => c.DeleteDocument(id));

    public Task<SkillsSummary> SkillsAsync(bool includeClosed) => RunAsync(c => c.Skills(includeClosed));
    public Task<SkillRow> SetSkillLevelAsync(long id, string level) => RunAsync(c => c.SetSkillLevel(id, level));

    public Task<List<ScanRunRow>> ListScanRunsAsync(uint limit) => RunAsync(c => c.ListScanRuns(limit));
    public Task<StartedRun> StartScanAsync() => RunAsync(c => c.StartScan([], false));
    public Task<StartedRun> StartFetchDetailsAsync() => RunAsync(c => c.StartFetchDetails(false, 300));
    public Task<List<RunRow>> ActiveRunsAsync() => RunAsync(c => c.ActiveRuns());
    public Task<RunRow> CancelRunAsync(long id) => RunAsync(c => c.CancelRun(id));
    public Task<List<SnapshotRow>> ListSnapshotsAsync(long? runId = null, string? status = null) =>
        RunAsync(c => c.ListSnapshots(runId, status));
    public Task<List<CaptureRow>> ListCapturesAsync(string? status = null) => RunAsync(c => c.ListCaptures(status));
    public Task DeleteCaptureAsync(long id) => RunAsync(c => c.DeleteCapture(id));

    public async Task<ServerStatus> StartServerAsync() => ServerStatus = await RunAsync(c => c.StartServer());
    public async Task StopServerAsync()
    {
        await RunAsync(c => c.StopServer());
        await RefreshServerStatusAsync();
    }
    public async Task<ServerStatus> RegenerateTokenAsync() => ServerStatus = await RunAsync(c => c.RegenerateToken());
    public async Task<ServerStatus> SetServerPortAsync(ushort port) =>
        ServerStatus = await RunAsync(c => c.SetServerPort(port));

    public Task<string> ImportDjangoAsync(string dataDir) => RunAsync(c => c.ImportDjango(dataDir));
}
