using System.ComponentModel;
using JobTrackerCore;

namespace JobTracker;

/// <summary>
/// What view models talk to. <see cref="CoreClient"/> implements it over the Rust core; <see cref="FakeCoreClient"/>
/// over hand-made records, for tests.
///
/// Every method mirrors one <c>Core</c> method of <c>core/crates/ffi/src/lib.rs</c>, is asynchronous, runs the FFI
/// call off the calling thread and throws <see cref="AppError"/>. Records and integers stay as UniFFI generates
/// them (namespace <c>JobTrackerCore</c>; record properties are camelCase, e.g. <c>row.companyName</c>).
///
/// The state properties raise <see cref="INotifyPropertyChanged.PropertyChanged"/> on the thread that awaited the
/// call (the UI thread in the app).
/// </summary>
public interface ICoreClient : INotifyPropertyChanged
{
    // -- observable state
    /// <summary>The folder holding <c>jobtracker.sqlite3</c>.</summary>
    string DataDirectory { get; }
    /// <summary>True once the core is open. Calls made before throw <see cref="AppError.Unavailable"/>.</summary>
    bool IsReady { get; }
    /// <summary>Set when opening the core failed; the window shows it with a retry.</summary>
    AppError? OpenError { get; }
    /// <summary>Latest status of the local extension/MCP server.</summary>
    ServerStatus? ServerStatus { get; }
    /// <summary>Latest decoded <c>StatsJson()</c>; refreshed at launch and by <see cref="RefreshStatsAsync"/>.</summary>
    CoreStats? Stats { get; }
    /// <summary>An error for the global banner. View models set it with <see cref="Report"/> for failures they do not show inline.</summary>
    AppError? LastError { get; set; }

    /// <summary>
    /// Bumped when the data changed: an agent, the browser extension, the CLI or another window. Pages refresh when
    /// it moves (<see cref="LiveRefresh.OnDataChanged"/>), keeping unsaved text and the selection.
    /// </summary>
    int DataVersion { get; }
    /// <summary>Compare the core's change counter with the last one seen; bump <see cref="DataVersion"/> and the stats when it moved.</summary>
    Task<bool> CheckForChangesAsync();

    /// <summary>Show an error in the global banner.</summary>
    void Report(Exception error);
    /// <summary>Reload the counters (sidebar badges). Call it after a write that changes them.</summary>
    Task RefreshStatsAsync();
    Task RefreshServerStatusAsync();

    // -- status
    Task<string> StatsJsonAsync();

    // -- companies
    Task<List<CompanyRow>> ListCompaniesAsync();
    Task<CompanyRow> CreateCompanyAsync(string name, string careersUrl, string website);
    Task<CompanyRow> UpdateCompanyAsync(long id, string? name = null, string? careersUrl = null, string? website = null,
        string? scrapeStatus = null, string? notes = null);
    Task DeleteCompanyAsync(long id);
    Task<CompanyRow> MarkCompanyCheckedAsync(long id);

    // -- positions
    Task<List<PositionRow>> ListPositionsAsync(PositionFilter? filter = null);
    Task<uint> CountPositionsAsync(PositionFilter? filter = null);
    Task<PositionDetail> GetPositionAsync(long id);
    Task<PositionDetail> CreatePositionAsync(long companyId, string title, string url, string location);
    /// <summary>Setting the status to <c>applied</c> snapshots the position's documents as sent revisions.</summary>
    Task<PositionDetail> UpdatePositionAsync(long id, PositionPatch patch);
    Task DeletePositionAsync(long id);
    Task<CommentRow> AddCommentAsync(long positionId, string text);
    Task DeleteCommentAsync(long id);
    /// <summary>Prepared positions still new/looking: the Apply queue.</summary>
    Task<List<PositionRow>> ApplyQueueAsync();
    Task<List<ApplicationRow>> ApplicationsAsync();

    // -- profile
    Task<ProfileRow> ProfileAsync();
    Task<ProfileRow> UpdateProfileAsync(ProfilePatch patch);
    /// <summary>Store an uploaded CV (.tex/.pdf/.txt/.docx), extract its text, and for .tex create the base CV document.</summary>
    Task<ProfileRow> UploadCvAsync(string path);
    Task<List<AnswerRow>> ListAnswersAsync();
    Task<AnswerRow> SaveAnswerAsync(long? id, string question, string answer);
    Task DeleteAnswerAsync(long id);

    // -- documents
    Task<DocumentRow?> BaseCvAsync();
    Task<DocumentRow> GetDocumentAsync(long id);
    Task<List<DocumentRow>> PositionDocumentsAsync(long positionId);
    /// <summary>Create the tailored CV (forked from the base) or a blank cover letter. <paramref name="kind"/>: "cv" or "cover_letter".</summary>
    Task<DocumentRow> CreatePositionDocumentAsync(long positionId, string kind);
    /// <summary>Save as a new revision and compile. Returns the updated document (status, errors, page count).</summary>
    Task<DocumentRow> SaveDocumentAsync(long id, string source, string note);
    Task<DocumentRow> CompileDocumentAsync(long id);
    Task<List<RevisionRow>> ListRevisionsAsync(long documentId);
    Task<string> RevisionSourceAsync(long revisionId);
    Task<DocumentRow> RestoreRevisionAsync(long revisionId);
    Task DeleteDocumentAsync(long id);

    // -- skills
    Task<SkillsSummary> SkillsAsync(bool includeClosed);
    Task<SkillRow> SetSkillLevelAsync(long id, string level);

    // -- scans and captures
    Task<List<ScanRunRow>> ListScanRunsAsync(uint limit);
    /// <summary>Start a background scan of every scannable company; a scan already going comes back instead.</summary>
    Task<StartedRun> StartScanAsync();
    /// <summary>Start downloading missing job descriptions in the background.</summary>
    Task<StartedRun> StartFetchDetailsAsync();
    /// <summary>Scans and description fetches still going, newest first.</summary>
    Task<List<RunRow>> ActiveRunsAsync();
    /// <summary>Ask a running run to stop after the pages in flight.</summary>
    Task<RunRow> CancelRunAsync(long id);
    Task<List<SnapshotRow>> ListSnapshotsAsync(long? runId = null, string? status = null);
    Task<List<CaptureRow>> ListCapturesAsync(string? status = null);
    Task DeleteCaptureAsync(long id);

    // -- server (extension API + MCP). These also update <see cref="ServerStatus"/>.
    Task<ServerStatus> StartServerAsync();
    Task StopServerAsync();
    Task<ServerStatus> RegenerateTokenAsync();
    Task<ServerStatus> SetServerPortAsync(ushort port);

    // -- import
    /// <summary>Import the Django app's <c>data/</c> folder. Returns the report as JSON.</summary>
    Task<string> ImportDjangoAsync(string dataDir);
}
