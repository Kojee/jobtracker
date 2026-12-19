using CommunityToolkit.Mvvm.ComponentModel;
using JobTrackerCore;

namespace JobTracker;

/// <summary>
/// In-memory stand-in for <see cref="CoreClient"/>, for view model tests (no database, no native library).
/// Reads return <see cref="Fixtures"/>; the writes a test is likely to exercise update the lists below; anything
/// else throws <see cref="AppError.Unavailable"/>. Every call is recorded in <see cref="Calls"/>.
/// View packages may add fixtures and behaviour here: append, do not reshape what exists.
/// </summary>
public sealed partial class FakeCoreClient : ObservableObject, ICoreClient
{
    public string DataDirectory { get; set; } = Path.Combine(Path.GetTempPath(), "jobtracker-fake");
    public bool IsReady { get; }
    public AppError? OpenError { get; }
    [ObservableProperty] public partial ServerStatus? ServerStatus { get; set; }
    [ObservableProperty] public partial CoreStats? Stats { get; set; }
    [ObservableProperty] public partial AppError? LastError { get; set; }
    [ObservableProperty] public partial int DataVersion { get; set; }

    public List<CompanyRow> Companies { get; set; }
    public List<PositionRow> Positions { get; set; }
    public List<AnswerRow> Answers { get; set; }
    public List<CaptureRow> Captures { get; set; }
    public List<SkillRow> SkillRows { get; set; }
    public ProfileRow CurrentProfile { get; set; } = Fixtures.Profile;
    public Dictionary<long, DocumentRow> Documents { get; } = new() { [Fixtures.BaseCv.id] = Fixtures.BaseCv };
    public Dictionary<long, List<RevisionRow>> Revisions { get; } = [];
    public Dictionary<long, PositionDetail> Details { get; } = [];

    /// <summary>Names of the methods called, in order ("UpdatePosition", ...), so tests can assert on side effects.</summary>
    public List<string> Calls { get; } = [];

    /// <summary>When set, the next call throws it (once).</summary>
    public AppError? FailNext { get; set; }

    /// <param name="empty">A fresh install: no companies, no positions.</param>
    /// <param name="failing">Simulates a core that did not open.</param>
    public FakeCoreClient(bool empty = false, AppError? failing = null)
    {
        IsReady = failing is null;
        OpenError = failing;
        Companies = empty ? [] : [.. Fixtures.Companies];
        Positions = empty ? [] : [.. Fixtures.Positions];
        Answers = empty ? [] : [.. Fixtures.Answers];
        Captures = empty ? [] : [.. Fixtures.Captures];
        SkillRows = empty ? [] : [.. Fixtures.Skills.skills];
        ServerStatus = Fixtures.ServerStatus;
        Stats = Fixtures.Stats(Positions, Companies);
    }

    public void Report(Exception error) => LastError = AppError.From(error);

    /// <summary>Set it to make the next <see cref="CheckForChangesAsync"/> report a change (as an agent's write would).</summary>
    public bool ChangedElsewhere { get; set; }

    public async Task<bool> CheckForChangesAsync()
    {
        Calls.Add("CheckForChanges");
        if (!ChangedElsewhere) return false;
        ChangedElsewhere = false;
        DataVersion++;
        await RefreshStatsAsync();
        return true;
    }

    public Task RefreshStatsAsync()
    {
        Calls.Add("RefreshStats");
        Stats = Fixtures.Stats(Positions, Companies);
        return Task.CompletedTask;
    }

    public Task RefreshServerStatusAsync() => Task.CompletedTask;

    private Task<T> Call<T>(string name, Func<T> body)
    {
        Calls.Add(name);
        if (FailNext is { } error)
        {
            FailNext = null;
            return Task.FromException<T>(error);
        }
        try
        {
            return Task.FromResult(body());
        }
        catch (AppError e)
        {
            return Task.FromException<T>(e);
        }
    }

    private Task Call(string name, Action body) => Call<object?>(name, () =>
    {
        body();
        return null;
    });

    private static AppError NotFound(string what, long id) => new(AppErrorKind.NotFound, $"{what} {id}");
    private static AppError Unavailable(string what) => AppError.Unavailable($"{what} is not available in the fake core.");

    // ---- status
    public Task<string> StatsJsonAsync() => Call("StatsJson", () => Fixtures.Stats(Positions, Companies).Encode());

    // ---- companies
    public Task<List<CompanyRow>> ListCompaniesAsync() => Call("ListCompanies", () => Companies.ToList());

    public Task<CompanyRow> CreateCompanyAsync(string name, string careersUrl, string website) => Call("CreateCompany", () =>
    {
        var row = new CompanyRow(Companies.Select(c => c.id).DefaultIfEmpty().Max() + 1, name, careersUrl, website,
            "untested", "", "", null, null, "", 0);
        Companies.Add(row);
        return row;
    });

    public Task<CompanyRow> UpdateCompanyAsync(long id, string? name = null, string? careersUrl = null,
        string? website = null, string? scrapeStatus = null, string? notes = null) => Call("UpdateCompany", () =>
    {
        var i = Companies.FindIndex(c => c.id == id);
        if (i < 0) throw NotFound("company", id);
        var c = Companies[i];
        return Companies[i] = c with
        {
            name = name ?? c.name,
            careersUrl = careersUrl ?? c.careersUrl,
            website = website ?? c.website,
            scrapeStatus = scrapeStatus ?? c.scrapeStatus,
            notes = notes ?? c.notes,
        };
    });

    public Task DeleteCompanyAsync(long id) => Call("DeleteCompany", () => { Companies.RemoveAll(c => c.id == id); });

    public Task<CompanyRow> MarkCompanyCheckedAsync(long id) => Call("MarkCompanyChecked", () =>
    {
        var i = Companies.FindIndex(c => c.id == id);
        if (i < 0) throw NotFound("company", id);
        return Companies[i] = Companies[i] with { lastCheckedManuallyAt = Fixtures.Now };
    });

    // ---- positions
    private List<PositionRow> Filtered(PositionFilter f)
    {
        bool Matches(PositionRow p) =>
            (f.status is null || p.status == f.status)
            && (f.companyId is null || p.companyId == f.companyId)
            && (!f.openOnly || p.isOpen)
            && (!f.preparedOnly || p.preparedAt is not null)
            && (!f.hideApplied || f.status is not null || p.status is not ("applied" or "interviewed" or "offer"))
            && (!f.hideNotInterested || f.status is not null || p.status != "not_interested")
            && (string.IsNullOrWhiteSpace(f.search)
                || p.title.Contains(f.search, StringComparison.OrdinalIgnoreCase)
                || p.companyName.Contains(f.search, StringComparison.OrdinalIgnoreCase));
        IEnumerable<PositionRow> rows = Positions.Where(Matches);
        rows = f.sort switch
        {
            "score" => rows.OrderByDescending(p => p.matchScore ?? -1),
            "first_seen" => rows.OrderByDescending(p => p.firstSeenAt, StringComparer.Ordinal),
            "company" => rows.OrderBy(p => p.companyName, StringComparer.OrdinalIgnoreCase),
            "title" => rows.OrderBy(p => p.title, StringComparer.OrdinalIgnoreCase),
            _ => rows.OrderByDescending(p => p.priority),
        };
        return rows.ToList();
    }

    public Task<List<PositionRow>> ListPositionsAsync(PositionFilter? filter = null) => Call("ListPositions", () =>
    {
        var f = filter ?? new PositionFilter();
        var rows = Filtered(f);
        return rows.Skip((int)(f.offset ?? 0)).Take((int)(f.limit ?? (uint)rows.Count)).ToList();
    });

    public Task<uint> CountPositionsAsync(PositionFilter? filter = null) =>
        Call("CountPositions", () => (uint)Filtered(filter ?? new PositionFilter()).Count);

    public Task<PositionDetail> GetPositionAsync(long id) => Call("GetPosition", () => Detail(id));

    private PositionDetail Detail(long id)
    {
        var row = Positions.Find(p => p.id == id) ?? throw NotFound("position", id);
        return Details.TryGetValue(id, out var d) ? d with { row = row } : Fixtures.Detail(row);
    }

    public Task<PositionDetail> CreatePositionAsync(long companyId, string title, string url, string location) =>
        Call("CreatePosition", () =>
        {
            var company = Companies.Find(c => c.id == companyId) ?? throw NotFound("company", companyId);
            var row = Fixtures.Position(Positions.Select(p => p.id).DefaultIfEmpty().Max() + 1, company, title, location,
                "new", null, 0, null) with { url = url, source = "manual" };
            Positions.Add(row);
            return Fixtures.Detail(row) with { comments = [], skills = [], matchRationale = "", description = "" };
        });

    public Task<PositionDetail> UpdatePositionAsync(long id, PositionPatch patch) => Call("UpdatePosition", () =>
    {
        var i = Positions.FindIndex(p => p.id == id);
        if (i < 0) throw NotFound("position", id);
        var p = Positions[i];
        static string? Day(string? patched, string? current) => patched is null ? current : patched.Length == 0 ? null : patched;
        Positions[i] = p with
        {
            status = patch.status ?? p.status,
            appliedAt = Day(patch.appliedAt, p.appliedAt),
            title = patch.title ?? p.title,
            url = patch.url ?? p.url,
            location = patch.location ?? p.location,
            salary = patch.salary ?? p.salary,
        };
        var d = Detail(id);
        d = d with
        {
            interviewedAt = Day(patch.interviewedAt, d.interviewedAt),
            rejectedAt = Day(patch.rejectedAt, d.rejectedAt),
            nextAction = patch.nextAction ?? d.nextAction,
            contact = patch.contact ?? d.contact,
            notes = patch.notes ?? d.notes,
            passReason = patch.passReason?.Trim() ?? d.passReason,
            description = patch.description ?? d.description,
        };
        Details[id] = d;
        return d;
    });

    public Task DeletePositionAsync(long id) => Call("DeletePosition", () => { Positions.RemoveAll(p => p.id == id); });

    public Task<CommentRow> AddCommentAsync(long positionId, string text) => Call("AddComment", () =>
    {
        var d = Detail(positionId);
        var comment = new CommentRow(100 + d.comments.Count, text, Fixtures.Now);
        Details[positionId] = d with { comments = [.. d.comments, comment] };
        return comment;
    });

    public Task DeleteCommentAsync(long id) => Call("DeleteComment", () =>
    {
        foreach (var (key, d) in Details.ToList())
        {
            Details[key] = d with { comments = d.comments.Where(c => c.id != id).ToList() };
        }
    });

    public Task<List<PositionRow>> ApplyQueueAsync() => Call("ApplyQueue", () =>
        Positions.Where(p => p.preparedAt is not null && p.status is "new" or "looking").ToList());

    public Task<List<ApplicationRow>> ApplicationsAsync() => Call("Applications", () =>
        Positions.Where(p => p.appliedAt is not null)
            .Select(p => new ApplicationRow(p.id, p.title, p.companyName, p.status, p.appliedAt,
                Details.GetValueOrDefault(p.id)?.interviewedAt, Details.GetValueOrDefault(p.id)?.rejectedAt))
            .ToList());

    // ---- profile
    public Task<ProfileRow> ProfileAsync() => Call("Profile", () => CurrentProfile);

    public Task<ProfileRow> UpdateProfileAsync(ProfilePatch patch) => Call("UpdateProfile", () =>
    {
        var p = CurrentProfile;
        return CurrentProfile = p with
        {
            preferences = patch.preferences ?? p.preferences,
            projects = patch.projects ?? p.projects,
            filterLocations = patch.filterLocations ?? p.filterLocations,
            filterKeywords = patch.filterKeywords ?? p.filterKeywords,
            filterExcludeKeywords = patch.filterExcludeKeywords ?? p.filterExcludeKeywords,
            filterExcludeLocations = patch.filterExcludeLocations ?? p.filterExcludeLocations,
            applicationFieldsJson = patch.applicationFieldsJson ?? p.applicationFieldsJson,
            version = p.version + 1,
        };
    });

    public Task<ProfileRow> UploadCvAsync(string path) => Call("UploadCv", () =>
        CurrentProfile = CurrentProfile with
        {
            cvFile = "cv/" + Path.GetFileName(path),
            cvUploadedAt = Fixtures.Now,
            needsExtraction = true,
        });

    public Task<List<AnswerRow>> ListAnswersAsync() => Call("ListAnswers", () => Answers.ToList());

    public Task<AnswerRow> SaveAnswerAsync(long? id, string question, string answer) => Call("SaveAnswer", () =>
    {
        var row = new AnswerRow(id ?? Answers.Select(a => a.id).DefaultIfEmpty().Max() + 1, question, answer);
        var i = Answers.FindIndex(a => a.id == row.id);
        if (i >= 0) Answers[i] = row;
        else Answers.Add(row);
        return row;
    });

    public Task DeleteAnswerAsync(long id) => Call("DeleteAnswer", () => { Answers.RemoveAll(a => a.id == id); });

    // ---- documents
    public Task<DocumentRow?> BaseCvAsync() => Call("BaseCv", () => Documents.Values.FirstOrDefault(d => d.isBase));

    public Task<DocumentRow> GetDocumentAsync(long id) => Call("GetDocument", () => Document(id));

    private DocumentRow Document(long id) => Documents.GetValueOrDefault(id) ?? throw NotFound("document", id);

    public Task<List<DocumentRow>> PositionDocumentsAsync(long positionId) => Call("PositionDocuments", () =>
        Documents.Values.Where(d => d.positionId == positionId).OrderBy(d => d.id).ToList());

    public Task<DocumentRow> CreatePositionDocumentAsync(long positionId, string kind) => Call("CreatePositionDocument", () =>
    {
        if (kind is not ("cv" or "cover_letter")) throw new AppError(AppErrorKind.Invalid, $"kind: unknown value \"{kind}\"");
        var existing = Documents.Values.FirstOrDefault(d => d.positionId == positionId && d.kind == kind);
        if (existing is not null) return existing;
        var doc = Fixtures.BaseCv with
        {
            id = Documents.Keys.DefaultIfEmpty().Max() + 1,
            kind = kind,
            positionId = positionId,
            isBase = false,
            source = kind == "cv" ? Fixtures.BaseCv.source : "",
        };
        Documents[doc.id] = doc;
        return doc;
    });

    public Task<DocumentRow> SaveDocumentAsync(long id, string source, string note) => Call("SaveDocument", () =>
    {
        var doc = Document(id) with { source = source, updatedAt = Fixtures.Now, compiledAt = Fixtures.Now };
        Documents[id] = doc;
        var revisions = Revisions.TryGetValue(id, out var list) ? list : Revisions[id] = [];
        var revisionId = Revisions.Values.SelectMany(r => r).Select(r => r.id).DefaultIfEmpty(10).Max() + 1;
        revisions.Insert(0, new RevisionRow(revisionId, id, note, false, null, Fixtures.Now, (uint)source.Length));
        RevisionSources[revisionId] = source;
        return doc;
    });

    public Task<DocumentRow> CompileDocumentAsync(long id) => Call("CompileDocument", () =>
        Documents[id] = Document(id) with { compiledAt = Fixtures.Now });

    public Dictionary<long, string> RevisionSources { get; } = [];

    public Task<List<RevisionRow>> ListRevisionsAsync(long documentId) => Call("ListRevisions", () =>
    {
        Document(documentId);
        return Revisions.TryGetValue(documentId, out var list) ? list.ToList() : [];
    });

    public Task<string> RevisionSourceAsync(long revisionId) => Call("RevisionSource", () =>
        RevisionSources.GetValueOrDefault(revisionId) ?? Fixtures.DocumentRevisionSource);

    public Task<DocumentRow> RestoreRevisionAsync(long revisionId) => Call("RestoreRevision", () =>
    {
        var revision = Revisions.Values.SelectMany(r => r).FirstOrDefault(r => r.id == revisionId)
            ?? throw NotFound("revision", revisionId);
        var source = RevisionSources.GetValueOrDefault(revisionId) ?? Fixtures.DocumentRevisionSource;
        return Documents[revision.documentId] = Document(revision.documentId) with { source = source, updatedAt = Fixtures.Now };
    });

    public Task DeleteDocumentAsync(long id) => Call("DeleteDocument", () =>
    {
        Document(id);
        Documents.Remove(id);
        Revisions.Remove(id);
    });

    // ---- skills
    public Task<SkillsSummary> SkillsAsync(bool includeClosed) => Call("Skills", () => Fixtures.Skills with { skills = SkillRows.ToList() });

    public Task<SkillRow> SetSkillLevelAsync(long id, string level) => Call("SetSkillLevel", () =>
    {
        var i = SkillRows.FindIndex(s => s.id == id);
        if (i < 0) throw NotFound("skill", id);
        return SkillRows[i] = SkillRows[i] with { level = level, levelSetByUser = true };
    });

    // ---- scans and captures
    public Task<List<ScanRunRow>> ListScanRunsAsync(uint limit) => Call("ListScanRuns", () =>
        Fixtures.ScanRuns.Take((int)Math.Min(limit, int.MaxValue)).ToList());

    /// <summary>Runs still going; <see cref="StartScanAsync"/> adds one, as the core does.</summary>
    public List<RunRow> Active { get; } = [];

    public Task<StartedRun> StartScanAsync() => Call("StartScan", () => Start("scan"));
    public Task<StartedRun> StartFetchDetailsAsync() => Call("StartFetchDetails", () => Start("details"));

    private StartedRun Start(string kind)
    {
        if (Active.FirstOrDefault(r => r.kind == kind) is { } running) return new StartedRun(running, true);
        var run = Fixtures.RunningScan with { id = 13 + Active.Count, kind = kind };
        Active.Insert(0, run);
        return new StartedRun(run, false);
    }

    public Task<List<RunRow>> ActiveRunsAsync() => Call("ActiveRuns", () => Active.ToList());

    public Task<RunRow> CancelRunAsync(long id) => Call("CancelRun", () =>
    {
        var i = Active.FindIndex(r => r.id == id);
        if (i < 0) throw NotFound("run", id);
        return Active[i] = Active[i] with { cancelRequested = true };
    });

    public Task<List<SnapshotRow>> ListSnapshotsAsync(long? runId = null, string? status = null) => Call("ListSnapshots", () =>
        Fixtures.Snapshots.Where(s => (runId is null || s.runId == runId) && (status is null || s.status == status)).ToList());

    public Task<List<CaptureRow>> ListCapturesAsync(string? status = null) => Call("ListCaptures", () =>
        Captures.Where(c => status is null || c.status == status).ToList());

    public Task DeleteCaptureAsync(long id) => Call("DeleteCapture", () => { Captures.RemoveAll(c => c.id == id); });

    // ---- server
    public Task<ServerStatus> StartServerAsync() => Call("StartServer", () =>
        ServerStatus = (ServerStatus ?? Fixtures.ServerStatus) with { running = true });

    public Task StopServerAsync() => Call("StopServer", () =>
    {
        ServerStatus = (ServerStatus ?? Fixtures.ServerStatus) with { running = false };
    });

    public Task<ServerStatus> RegenerateTokenAsync() => Call("RegenerateToken", () =>
        ServerStatus = (ServerStatus ?? Fixtures.ServerStatus) with { token = "regenerated-token" });

    public Task<ServerStatus> SetServerPortAsync(ushort port) => Call("SetServerPort", () =>
        ServerStatus = (ServerStatus ?? Fixtures.ServerStatus) with { port = port, mcpUrl = $"http://127.0.0.1:{port}/mcp" });

    // ---- import
    /// <summary>What <see cref="ImportDjangoAsync"/> returns; null makes it throw.</summary>
    public string? DjangoImportReport { get; set; } = Fixtures.DjangoImportReportJson;

    public Task<string> ImportDjangoAsync(string dataDir) => Call("ImportDjango", () =>
        DjangoImportReport ?? throw Unavailable("ImportDjango"));
}
