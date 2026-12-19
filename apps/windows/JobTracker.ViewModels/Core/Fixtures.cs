using JobTrackerCore;

namespace JobTracker;

/// <summary>Hand-made records shaped like real data, for <see cref="FakeCoreClient"/> and tests.</summary>
public static class Fixtures
{
    public const string Now = "2026-11-03T09:15:00.000000Z";

    public static readonly IReadOnlyList<CompanyRow> Companies =
    [
        new(1, "Anthropic", "https://job-boards.greenhouse.io/anthropic", "https://www.anthropic.com", "ok", "",
            "greenhouse", "2026-11-03T07:02:11.120044Z", null, "", 2),
        new(2, "Mistral AI", "https://jobs.lever.co/mistral", "https://mistral.ai", "ok", "", "lever",
            "2026-11-03T07:02:40.553201Z", null, "", 1),
        new(3, "Ecosia", "https://jobs.ecosia.org", "https://www.ecosia.org", "unscrapable", "Cloudflare challenge", "",
            null, null, "Check manually on Mondays", 0),
    ];

    public static readonly IReadOnlyList<PositionRow> Positions =
    [
        Position(1, Companies[0], "Research Engineer, Agents", "London, UK", "new", 88, 93, "2026-10-31", prepared: Now),
        Position(2, Companies[0], "Software Engineer, Developer Tools", "Remote, EU", "applied", 81, 81, "2026-10-20",
            applied: "2026-10-28"),
        Position(3, Companies[1], "Applied AI Engineer", "Paris, France", "interviewed", 74, 74, "2026-10-02",
            applied: "2026-10-10"),
        Position(4, Companies[1], "Solutions Architect", "Munich, Germany", "looking", null, 5, null),
        Position(5, Companies[2], "Senior Backend Engineer", "Berlin, Germany", "rejected", 62, 62, "2026-09-12",
            applied: "2026-09-15", isOpen: false),
    ];

    public static PositionRow Position(long id, CompanyRow company, string title, string location, string status,
        int? score, int priority, string? posted, string? applied = null, string? prepared = null, bool isOpen = true) =>
        new(id, company.id, company.name, title, $"{company.careersUrl}/jobs/{1000 + id}", location, "", "scan", status,
            isOpen, score, priority, false, posted is null ? null : $"{posted}T00:00:00.000000Z",
            "2026-10-01T07:00:00.000000Z", applied, prepared, prepared is not null, prepared is not null);

    public static PositionDetail Detail(PositionRow row) => new(
        row,
        "We are looking for an engineer to build tools that make agents useful.\n\n"
            + "You will work across Rust and Python services.",
        row.id.ToString(), "Strong overlap with agent tooling and Rust.", "", "", "", null, null, null,
        row.preparedAt is null ? "" : "Lead with the MCP server work.",
        "", "[]",
        [new CommentRow(1, "Referral from a former colleague", Now)],
        [new PositionSkillRow(1, "Rust", "proficient", true), new PositionSkillRow(2, "Kubernetes", "none", false)]);

    public static readonly IReadOnlyList<AnswerRow> Answers =
    [
        new(1, "Notice period", "One month"),
        new(2, "Do you need visa sponsorship?", "No"),
    ];

    public static readonly ProfileRow Profile = new(
        "cv/base.tex", "2026-10-01T08:00:00.000000Z", "Alex Example ...", "{}",
        "Remote or London; agents and developer tools.", "", ["London", "Remote"], ["engineer"], ["intern"], [], "{}", 7,
        "2026-10-01T08:05:00.000000Z", false);

    public static readonly DocumentRow BaseCv = new(
        1, "cv", null, true, "\\documentclass{article}\n\\begin{document}\nAlex Example\n\\end{document}\n", "ok", "[]", 1,
        Now, null, false, Now);

    /// <summary>A structured profile shaped like what <c>/profile</c> writes.</summary>
    public const string StructuredProfileJson = """
        {"name": "Alex Example", "headline": "Backend engineer", "location": "Berlin", "years_experience": 8,
         "seniority": "senior", "frameworks_tools": ["Django", "Postgres", "Docker"],
         "languages_programming": {"Python": "expert", "Rust": "intermediate"},
         "experience": [{"title": "Senior Engineer", "company": "Acme", "start": "2021", "end": "present",
                         "highlights": ["Built the billing pipeline", "Led a team of 4"]}],
         "education": [{"degree": "MSc Computer Science", "institution": "TU Berlin", "years": "2014-2016"}],
         "gaps_or_risks": []}
        """;

    /// <summary>The profile with a structured profile and application fields filled in.</summary>
    public static readonly ProfileRow FilledProfile = Profile with
    {
        dataJson = StructuredProfileJson,
        projects = "## Job tracker (personal, 2026)\n- Rust core, native apps",
        filterExcludeLocations = ["Australia"],
        applicationFieldsJson = """{"first_name": "Alex", "last_name": "Example", "email": "alex@example.com"}""",
        needsExtraction = true,
    };

    public static readonly SkillsSummary Skills = new(4, 3, 70,
    [
        new SkillRow(1, "Rust", "language", [], "known", true, 3, 2, 2),
        new SkillRow(2, "Kubernetes", "infra", ["k8s"], "unknown", false, 2, 1, 2),
        new SkillRow(3, "Terraform", "infra", [], "learning", true, 2, 0, 1),
        new SkillRow(4, "PyTorch", "ai_ml", ["torch"], "unknown", false, 1, 1, 1),
    ]);

    public static readonly IReadOnlyList<ScanRunRow> ScanRuns =
    [
        new(12, "2026-11-03T07:00:00.000000Z", "2026-11-03T07:04:31.000000Z",
            """{"companies":84,"auto":61,"needs_review":19,"errors":4,"new_positions_auto":7}""",
            "finished", 84, 84, 4, ""),
        new(11, "2026-11-02T07:00:00.000000Z", "2026-11-02T07:05:02.000000Z",
            """{"companies":84,"auto":60,"needs_review":20,"errors":4,"new_positions_auto":2}""",
            "finished", 84, 84, 4, ""),
    ];

    public static readonly RunRow RunningScan = new(13, "scan", "running", 84, 31, 1, "2026-11-04T07:00:00.000000Z", null,
        false, "", "{}");

    public static readonly ServerStatus ServerStatus = new(true, 47831, "fake-token", "http://127.0.0.1:47831/mcp");

    public static CoreStats Stats(IReadOnlyCollection<PositionRow> positions, IReadOnlyCollection<CompanyRow> companies) => new()
    {
        Companies = companies.Count,
        CompaniesUnscrapable = companies.Count(c => c.scrapeStatus == "unscrapable"),
        CompaniesUntested = companies.Count(c => c.scrapeStatus == "untested"),
        CompaniesMissingUrl = companies.Count(c => c.careersUrl.Length == 0),
        PositionsOpen = positions.Count(p => p.isOpen),
        PositionsNew = positions.Count(p => p.status == "new"),
        PositionsUnscored = positions.Count(p => p.matchScore is null),
        PositionsSkillsPending = 0,
        PositionsReady = positions.Count(p => p.preparedAt is not null && p.status is "new" or "looking"),
        PositionsReadyClosed = 0,
        PositionsStaleScore = 0,
        CapturesPending = 0,
        SnapshotsNeedingReview = 1,
        ProfileNeedsExtraction = false,
        ByStatus = positions.GroupBy(p => p.status).ToDictionary(g => g.Key, g => g.Count()),
        LastScan = ScanRuns.Select(r => new CoreStats.LastScanInfo { Id = r.id, StartedAt = r.startedAt, FinishedAt = r.finishedAt })
            .FirstOrDefault(),
    };

    public static readonly IReadOnlyList<SnapshotRow> Snapshots =
    [
        new(301, 12, 1, "Anthropic", "greenhouse", "auto", "", 412, 38, 2, "2026-11-03T07:01:12.000000Z"),
        new(302, 12, 2, "Mistral AI", "lever", "auto", "", 96, 11, 1, "2026-11-03T07:01:40.000000Z"),
        new(303, 12, 3, "Ecosia", "", "needs_review", "", 0, 0, 0, "2026-11-03T07:02:05.000000Z"),
        new(304, 12, 3, "Ecosia", "", "error", "HTTP 403 from https://jobs.ecosia.org (Cloudflare challenge)", 0, 0, 0,
            "2026-11-03T07:02:06.000000Z"),
    ];

    public static readonly IReadOnlyList<CaptureRow> Captures =
    [
        new(41, "https://jobs.ecosia.org/o/senior-backend-engineer", "Senior Backend Engineer", "pending", "", "Ecosia",
            "2026-11-02T18:22:10.000000Z"),
        new(42, "https://www.linkedin.com/jobs/view/4012345678", "", "pending", "", null, "2026-11-03T08:40:00.000000Z"),
    ];

    /// <summary>What <c>ImportDjango</c> returns (core/crates/cli/src/import_django.rs), trimmed.</summary>
    public const string DjangoImportReportJson = """
        {"source":"C:/Users/me/repos/job-app/data","target":"C:/Users/me/AppData/Local/JobTracker","replaced":false,
         "tables":{"company":{"source":42,"imported":42},"position":{"source":515,"imported":515},
                   "comment":{"source":12,"imported":12},"document":{"source":30,"imported":30}},
         "files_copied":318,"files_missing":["C:/Users/me/old/cv.pdf"],
         "warnings":["1 files referenced by the database are missing"],"duration_ms":1840}
        """;

    public const string DocumentRevisionSource =
        "\\documentclass[11pt]{article}\n\\usepackage[margin=2cm]{geometry}\n\\begin{document}\n"
        + "\\section*{Alex Example}\nSoftware engineer, London.\n\\section*{Experience}\n"
        + "\\textbf{Acme} --- Backend engineer, 2021--2024.\n\\end{document}\n";

    public static readonly DocumentRow DocumentCvWithErrors = new(
        3, "cv", 12, false, "\\documentclass{article}\n\\begin{document}\n\\textbff{Alex}\n\\end{documen}\n", "error",
        """[{"line": 3, "message": "Undefined control sequence."}, {"line": null, "message": "Emergency stop."}]""", 1,
        Now, null, false, Now);

    public static readonly IReadOnlyList<RevisionRow> DocumentRevisions =
    [
        new(13, 1, "tailored for Acme", false, null, "2026-11-02T18:40:00.000000Z", 310),
        new(12, 1, "applied to Initech", true, null, "2026-10-28T10:05:00.000000Z", 260),
        new(11, 1, "uploaded base.tex", false, null, "2026-10-01T08:00:00.000000Z", 240),
    ];
}
