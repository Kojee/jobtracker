import Foundation
import Observation

/// In-memory stand-in for `CoreClient`, for SwiftUI previews: `.environment(\.core, PreviewCore())`.
/// Reads return the fixtures below; a few writes update them; anything else throws `AppError.unavailable`.
/// View packages may add fixtures here (keep them small and realistic).
@MainActor
@Observable
final class PreviewCore: CoreProviding {
    let dataDirectory = "/tmp/jobtracker-preview"
    let isReady: Bool
    let openError: AppError?
    var serverStatus: ServerStatus?
    var stats: CoreStats?
    var lastError: AppError?
    var dataVersion = 0

    var companies: [CompanyRow]
    var positions: [PositionRow]
    var answers: [AnswerRow]

    /// `empty: true` gives a fresh install (no companies, no positions); `failing:` simulates a core that did not open.
    init(empty: Bool = false, failing: AppError? = nil) {
        isReady = failing == nil
        openError = failing
        companies = empty ? [] : Fixtures.companies
        positions = empty ? [] : Fixtures.positions
        answers = empty ? [] : Fixtures.answers
        serverStatus = Fixtures.serverStatus
        stats = Fixtures.stats(positions: positions, companies: companies)
    }

    func refreshStats() async { stats = Fixtures.stats(positions: positions, companies: companies) }
    func refreshServerStatus() async {}

    private func unavailable(_ what: String = #function) -> AppError {
        .unavailable("\(what) is not available in previews.")
    }

    // MARK: status
    func statsJson() async throws -> String {
        let encoder = JSONEncoder()
        encoder.keyEncodingStrategy = .convertToSnakeCase
        let data = try encoder.encode(Fixtures.stats(positions: positions, companies: companies))
        return String(decoding: data, as: UTF8.self)
    }

    // MARK: companies
    func listCompanies() async throws -> [CompanyRow] { companies }
    func createCompany(name: String, careersUrl: String, website: String) async throws -> CompanyRow {
        let row = CompanyRow(id: (companies.map(\.id).max() ?? 0) + 1, name: name, careersUrl: careersUrl,
                             website: website, scrapeStatus: "untested", scrapeNote: "", adapter: "",
                             lastScannedAt: nil, lastCheckedManuallyAt: nil, notes: "", openPositions: 0)
        companies.append(row)
        return row
    }
    func updateCompany(id: Int64, name: String?, careersUrl: String?, website: String?, scrapeStatus: String?,
                       notes: String?) async throws -> CompanyRow {
        guard let i = companies.firstIndex(where: { $0.id == id }) else { throw notFound("company", id) }
        if let name { companies[i].name = name }
        if let careersUrl { companies[i].careersUrl = careersUrl }
        if let website { companies[i].website = website }
        if let scrapeStatus { companies[i].scrapeStatus = scrapeStatus }
        if let notes { companies[i].notes = notes }
        return companies[i]
    }
    func deleteCompany(id: Int64) async throws { companies.removeAll { $0.id == id } }
    func markCompanyChecked(id: Int64) async throws -> CompanyRow {
        guard let c = companies.first(where: { $0.id == id }) else { throw notFound("company", id) }
        return c
    }

    // MARK: positions
    func listPositions(filter: PositionFilter) async throws -> [PositionRow] {
        var rows = positions.filter { p in
            (filter.status == nil || p.status == filter.status)
                && (filter.companyId == nil || p.companyId == filter.companyId)
                && (!filter.openOnly || p.isOpen)
                && (!filter.preparedOnly || p.preparedAt != nil)
                && (filter.search.map { s in s.isEmpty || p.title.localizedCaseInsensitiveContains(s)
                    || p.companyName.localizedCaseInsensitiveContains(s) } ?? true)
        }
        rows.sort { $0.priority > $1.priority }
        let offset = Int(filter.offset ?? 0)
        let limit = filter.limit.map(Int.init) ?? rows.count
        return Array(rows.dropFirst(offset).prefix(limit))
    }
    func countPositions(filter: PositionFilter) async throws -> UInt32 {
        var f = filter
        f.limit = nil
        f.offset = nil
        return UInt32(try await listPositions(filter: f).count)
    }
    func getPosition(id: Int64) async throws -> PositionDetail {
        guard let row = positions.first(where: { $0.id == id }) else { throw notFound("position", id) }
        return Fixtures.detail(for: row)
    }
    func createPosition(companyId: Int64, title: String, url: String, location: String) async throws
        -> PositionDetail { throw unavailable() }
    func updatePosition(id: Int64, patch: PositionPatch) async throws -> PositionDetail {
        guard let i = positions.firstIndex(where: { $0.id == id }) else { throw notFound("position", id) }
        if let status = patch.status { positions[i].status = status }
        if let appliedAt = patch.appliedAt { positions[i].appliedAt = appliedAt.isEmpty ? nil : appliedAt }
        if let title = patch.title { positions[i].title = title }
        if let location = patch.location { positions[i].location = location }
        if let salary = patch.salary { positions[i].salary = salary }
        if let url = patch.url { positions[i].url = url }
        return Fixtures.detail(for: positions[i])
    }
    func deletePosition(id: Int64) async throws { positions.removeAll { $0.id == id } }
    func addComment(positionId: Int64, text: String) async throws -> CommentRow {
        CommentRow(id: Int64.random(in: 100...999), text: text, createdAt: Fixtures.now)
    }
    func deleteComment(id: Int64) async throws {}
    func applyQueue() async throws -> [PositionRow] {
        positions.filter { $0.preparedAt != nil && ["new", "looking"].contains($0.status) }
    }
    func applications() async throws -> [ApplicationRow] {
        positions.filter { $0.appliedAt != nil }.map {
            ApplicationRow(id: $0.id, title: $0.title, companyName: $0.companyName, status: $0.status,
                           appliedAt: $0.appliedAt, interviewedAt: nil, rejectedAt: nil)
        }
    }

    // MARK: profile
    func profile() async throws -> ProfileRow { Fixtures.profile }
    func updateProfile(patch: ProfilePatch) async throws -> ProfileRow { Fixtures.profile }
    func uploadCv(path: String) async throws -> ProfileRow { throw unavailable() }
    func listAnswers() async throws -> [AnswerRow] { answers }
    func saveAnswer(id: Int64?, question: String, answer: String) async throws -> AnswerRow {
        let row = AnswerRow(id: id ?? (answers.map(\.id).max() ?? 0) + 1, question: question, answer: answer)
        answers.removeAll { $0.id == row.id }
        answers.append(row)
        return row
    }
    func deleteAnswer(id: Int64) async throws { answers.removeAll { $0.id == id } }

    // MARK: documents
    func baseCv() async throws -> DocumentRow? { Fixtures.baseCv }
    func getDocument(id: Int64) async throws -> DocumentRow {
        guard id == Fixtures.baseCv.id else { throw notFound("document", id) }
        return Fixtures.baseCv
    }
    func positionDocuments(positionId: Int64) async throws -> [DocumentRow] { [] }
    func createPositionDocument(positionId: Int64, kind: String) async throws -> DocumentRow { throw unavailable() }
    func saveDocument(id: Int64, source: String, note: String) async throws -> DocumentRow { throw unavailable() }
    func compileDocument(id: Int64) async throws -> DocumentRow { throw unavailable() }
    func listRevisions(documentId: Int64) async throws -> [RevisionRow] { [] }
    func revisionSource(revisionId: Int64) async throws -> String { Fixtures.baseCv.source }
    func restoreRevision(revisionId: Int64) async throws -> DocumentRow { throw unavailable() }
    func deleteDocument(id: Int64) async throws { throw unavailable() }

    // MARK: skills
    func skills(includeClosed: Bool) async throws -> SkillsSummary { Fixtures.skills }
    func setSkillLevel(id: Int64, level: String) async throws -> SkillRow {
        guard var s = Fixtures.skills.skills.first(where: { $0.id == id }) else { throw notFound("skill", id) }
        s.level = level
        s.levelSetByUser = true
        return s
    }

    // MARK: scans and captures
    func listScanRuns(limit: UInt32) async throws -> [ScanRunRow] { Array(Fixtures.scanRuns.prefix(Int(limit))) }
    func startScan() async throws -> StartedRun { StartedRun(run: Fixtures.runningScan, alreadyRunning: false) }
    func startFetchDetails() async throws -> StartedRun {
        var run = Fixtures.runningScan
        run.kind = "details"
        return StartedRun(run: run, alreadyRunning: false)
    }
    func activeRuns() async throws -> [RunRow] { [] }
    func cancelRun(id: Int64) async throws -> RunRow {
        var run = Fixtures.runningScan
        run.cancelRequested = true
        return run
    }
    func listSnapshots(runId: Int64?, status: String?) async throws -> [SnapshotRow] {
        Fixtures.snapshots.filter { (runId == nil || $0.runId == runId) && (status == nil || $0.status == status) }
    }
    func listCaptures(status: String?) async throws -> [CaptureRow] {
        Fixtures.captures.filter { status == nil || $0.status == status }
    }
    func deleteCapture(id: Int64) async throws {}

    // MARK: server
    func startServer() async throws -> ServerStatus { Fixtures.serverStatus }
    func stopServer() async throws {}
    func regenerateToken() async throws -> ServerStatus { Fixtures.serverStatus }
    func setServerPort(port: UInt16) async throws -> ServerStatus {
        ServerStatus(running: true, port: port, token: Fixtures.serverStatus.token,
                     mcpUrl: "http://127.0.0.1:\(port)/mcp")
    }

    // MARK: import
    func importDjango(dataDir: String) async throws -> String { throw unavailable() }

    private func notFound(_ what: String, _ id: Int64) -> AppError {
        AppError(kind: .notFound, message: "\(what) \(id)")
    }
}

/// Hand-made records shaped like the imported data.
enum Fixtures {
    static let now = "2026-11-03T09:15:00.000000Z"

    static let companies: [CompanyRow] = [
        CompanyRow(id: 1, name: "Anthropic", careersUrl: "https://job-boards.greenhouse.io/anthropic",
                   website: "https://www.anthropic.com", scrapeStatus: "ok", scrapeNote: "", adapter: "greenhouse",
                   lastScannedAt: "2026-11-03T07:02:11.120044Z", lastCheckedManuallyAt: nil, notes: "", openPositions: 2),
        CompanyRow(id: 2, name: "Mistral AI", careersUrl: "https://jobs.lever.co/mistral",
                   website: "https://mistral.ai", scrapeStatus: "ok", scrapeNote: "", adapter: "lever",
                   lastScannedAt: "2026-11-03T07:02:40.553201Z", lastCheckedManuallyAt: nil, notes: "", openPositions: 1),
        CompanyRow(id: 3, name: "Ecosia", careersUrl: "https://jobs.ecosia.org",
                   website: "https://www.ecosia.org", scrapeStatus: "unscrapable",
                   scrapeNote: "Cloudflare challenge", adapter: "", lastScannedAt: nil,
                   lastCheckedManuallyAt: nil, notes: "Check manually on Mondays", openPositions: 0),
    ]

    static let positions: [PositionRow] = [
        position(1, company: companies[0], title: "Research Engineer, Agents", location: "London, UK",
                 status: "new", score: 88, priority: 93, posted: "2026-10-31", prepared: now),
        position(2, company: companies[0], title: "Software Engineer, Developer Tools", location: "Remote, EU",
                 status: "applied", score: 81, priority: 81, posted: "2026-10-20", applied: "2026-10-28"),
        position(3, company: companies[1], title: "Applied AI Engineer", location: "Paris, France",
                 status: "interviewed", score: 74, priority: 74, posted: "2026-10-02", applied: "2026-10-10"),
        position(4, company: companies[1], title: "Solutions Architect", location: "Munich, Germany",
                 status: "looking", score: nil, priority: 5, posted: nil),
        position(5, company: companies[2], title: "Senior Backend Engineer", location: "Berlin, Germany",
                 status: "rejected", score: 62, priority: 62, posted: "2026-09-12", applied: "2026-09-15",
                 isOpen: false),
    ]

    static func position(_ id: Int64, company: CompanyRow, title: String, location: String, status: String,
                         score: Int32?, priority: Int32, posted: String?, applied: String? = nil,
                         prepared: String? = nil, isOpen: Bool = true) -> PositionRow {
        PositionRow(id: id, companyId: company.id, companyName: company.name, title: title,
                    url: "\(company.careersUrl)/jobs/\(1000 + id)", location: location, salary: "",
                    source: "scan", status: status, isOpen: isOpen, matchScore: score, priority: priority,
                    scoreStale: false, postedAt: posted.map { "\($0)T00:00:00.000000Z" },
                    firstSeenAt: "2026-10-01T07:00:00.000000Z", appliedAt: applied, preparedAt: prepared,
                    hasTailoredCv: prepared != nil, hasCoverLetter: prepared != nil)
    }

    static func detail(for row: PositionRow) -> PositionDetail {
        PositionDetail(row: row,
                       description: "We are looking for an engineer to build tools that make agents useful.\n\n"
                           + "You will work across Rust and Python services.",
                       externalId: "\(row.id)", matchRationale: "Strong overlap with agent tooling and Rust.",
                       nextAction: "", contact: "", notes: "", interviewedAt: nil, rejectedAt: nil, closedAt: nil,
                       prepNote: row.preparedAt == nil ? "" : "Lead with the MCP server work.",
                       passReason: row.status == "not_interested" ? "Location: France-only remote" : "",
                       prepAnswersJson: "[]",
                       comments: [CommentRow(id: 1, text: "Referral from a former colleague", createdAt: now)],
                       skills: [PositionSkillRow(skillId: 1, name: "Rust", level: "proficient", required: true),
                                PositionSkillRow(skillId: 2, name: "Kubernetes", level: "none", required: false)])
    }

    static let answers: [AnswerRow] = [
        AnswerRow(id: 1, question: "Notice period", answer: "One month"),
        AnswerRow(id: 2, question: "Do you need visa sponsorship?", answer: "No"),
    ]

    static let profile = ProfileRow(
        cvFile: "cv/base.tex", cvUploadedAt: "2026-10-01T08:00:00.000000Z", cvText: "Marco Filippozzi ...",
        dataJson: "{}", preferences: "Remote or London; agents and developer tools.", projects: "",
        filterLocations: ["London", "Remote"], filterKeywords: ["engineer"], filterExcludeKeywords: ["intern"],
        filterExcludeLocations: [], applicationFieldsJson: "{}", version: 7,
        profileExtractedAt: "2026-10-01T08:05:00.000000Z", needsExtraction: false)

    static let baseCv = DocumentRow(
        id: 1, kind: "cv", positionId: nil, isBase: true,
        source: "\\documentclass{article}\n\\begin{document}\nMarco Filippozzi\n\\end{document}\n",
        status: "ok", errorsJson: "[]", pageCount: 1, compiledAt: now, pdfPath: nil, sent: false, updatedAt: now)

    /// A structured profile shaped like what `/profile` writes (Profile package).
    static let structuredProfileJson = """
    {"name": "Alex Example", "headline": "Backend engineer", "location": "Berlin", "years_experience": 8,
     "seniority": "senior", "frameworks_tools": ["Django", "Postgres", "Docker"],
     "languages_programming": {"Python": "expert", "Rust": "intermediate"},
     "experience": [{"title": "Senior Engineer", "company": "Acme", "start": "2021", "end": "present",
                     "highlights": ["Built the billing pipeline", "Led a team of 4"]}],
     "education": [{"degree": "MSc Computer Science", "institution": "TU Berlin", "years": "2014-2016"}],
     "gaps_or_risks": []}
    """

    /// The profile with a structured profile and application fields filled in (Profile package).
    static let filledProfile = ProfileRow(
        cvFile: profile.cvFile, cvUploadedAt: profile.cvUploadedAt, cvText: profile.cvText,
        dataJson: structuredProfileJson, preferences: profile.preferences,
        projects: "## Job tracker (personal, 2026)\n- Rust core, SwiftUI app", filterLocations: profile.filterLocations,
        filterKeywords: profile.filterKeywords, filterExcludeKeywords: profile.filterExcludeKeywords,
        filterExcludeLocations: ["Australia"],
        applicationFieldsJson: #"{"first_name": "Alex", "last_name": "Example", "email": "alex@example.com"}"#,
        version: profile.version, profileExtractedAt: profile.profileExtractedAt, needsExtraction: true)

    static let skills = SkillsSummary(positionsAnalysed: 4, goodFitPositions: 3, goodFitScore: 70, skills: [
        SkillRow(id: 1, name: "Rust", category: "language", aliases: [], level: "known", levelSetByUser: true,
                 positions: 3, required: 2, goodFit: 2),
        SkillRow(id: 2, name: "Kubernetes", category: "infra", aliases: ["k8s"], level: "unknown",
                 levelSetByUser: false, positions: 2, required: 1, goodFit: 2),
        SkillRow(id: 3, name: "Terraform", category: "infra", aliases: [], level: "learning", levelSetByUser: true,
                 positions: 2, required: 0, goodFit: 1),
        SkillRow(id: 4, name: "PyTorch", category: "ai_ml", aliases: ["torch"], level: "unknown",
                 levelSetByUser: false, positions: 1, required: 1, goodFit: 1),
    ])

    static let scanRuns: [ScanRunRow] = [
        ScanRunRow(id: 12, startedAt: "2026-11-03T07:00:00.000000Z", finishedAt: "2026-11-03T07:04:31.000000Z",
                   summaryJson: #"{"companies":84,"auto":61,"needs_review":19,"errors":4,"new_positions_auto":7}"#,
                   status: "finished", total: 84, done: 84, failed: 4, error: ""),
        ScanRunRow(id: 11, startedAt: "2026-11-02T07:00:00.000000Z", finishedAt: "2026-11-02T07:05:02.000000Z",
                   summaryJson: #"{"companies":84,"auto":60,"needs_review":20,"errors":4,"new_positions_auto":2}"#,
                   status: "finished", total: 84, done: 84, failed: 4, error: ""),
    ]

    static let runningScan = RunRow(id: 13, kind: "scan", status: "running", total: 84, done: 31, failed: 1,
                                    startedAt: "2026-11-04T07:00:00.000000Z", finishedAt: nil,
                                    cancelRequested: false, error: "", summaryJson: "{}")

    static let serverStatus = ServerStatus(running: true, port: 47831, token: "preview-token",
                                           mcpUrl: "http://127.0.0.1:47831/mcp")

    static func stats(positions: [PositionRow], companies: [CompanyRow]) -> CoreStats {
        CoreStats(companies: companies.count,
                  companiesUnscrapable: companies.filter { $0.scrapeStatus == "unscrapable" }.count,
                  companiesUntested: companies.filter { $0.scrapeStatus == "untested" }.count,
                  companiesMissingUrl: companies.filter { $0.careersUrl.isEmpty }.count,
                  positionsOpen: positions.filter(\.isOpen).count,
                  positionsNew: positions.filter { $0.status == "new" }.count,
                  positionsUnscored: positions.filter { $0.matchScore == nil }.count,
                  positionsSkillsPending: 0,
                  positionsReady: positions.filter { $0.preparedAt != nil && ["new", "looking"].contains($0.status) }
                      .count,
                  positionsReadyClosed: 0, positionsStaleScore: 0, capturesPending: 0, snapshotsNeedingReview: 1,
                  profileNeedsExtraction: false,
                  byStatus: Dictionary(grouping: positions, by: \.status).mapValues(\.count),
                  lastScan: scanRuns.first.map {
                      CoreStats.LastScan(id: $0.id, startedAt: $0.startedAt, finishedAt: $0.finishedAt)
                  })
    }

    // Package 20 (Companies, Scans, Skills).
    static let snapshots: [SnapshotRow] = [
        SnapshotRow(id: 301, runId: 12, companyId: 1, companyName: "Anthropic", adapter: "greenhouse", status: "auto",
                    error: "", jobsFound: 412, jobsKept: 38, jobsNew: 2, createdAt: "2026-11-03T07:01:12.000000Z"),
        SnapshotRow(id: 302, runId: 12, companyId: 2, companyName: "Mistral AI", adapter: "lever", status: "auto",
                    error: "", jobsFound: 96, jobsKept: 11, jobsNew: 1, createdAt: "2026-11-03T07:01:40.000000Z"),
        SnapshotRow(id: 303, runId: 12, companyId: 3, companyName: "Ecosia", adapter: "", status: "needs_review",
                    error: "", jobsFound: 0, jobsKept: 0, jobsNew: 0, createdAt: "2026-11-03T07:02:05.000000Z"),
        SnapshotRow(id: 304, runId: 12, companyId: 3, companyName: "Ecosia", adapter: "", status: "error",
                    error: "HTTP 403 from https://jobs.ecosia.org (Cloudflare challenge)", jobsFound: 0, jobsKept: 0,
                    jobsNew: 0, createdAt: "2026-11-03T07:02:06.000000Z"),
    ]

    static let captures: [CaptureRow] = [
        CaptureRow(id: 41, url: "https://jobs.ecosia.org/o/senior-backend-engineer", title: "Senior Backend Engineer",
                   status: "pending", note: "", companyName: "Ecosia", createdAt: "2026-11-02T18:22:10.000000Z"),
        CaptureRow(id: 42, url: "https://www.linkedin.com/jobs/view/4012345678", title: "", status: "pending",
                   note: "", companyName: nil, createdAt: "2026-11-03T08:40:00.000000Z"),
    ]
}

// MARK: - Connect (package 21)

extension Fixtures {
    /// What `importDjango` returns (core/crates/cli/src/import_django.rs), trimmed.
    static let djangoImportReportJSON = """
    {"source":"/Users/me/repos/job-app/data","target":"/tmp/jobtracker-preview","replaced":false,
     "tables":{"company":{"source":42,"imported":42},"position":{"source":515,"imported":515},
               "comment":{"source":12,"imported":12},"document":{"source":30,"imported":30}},
     "files_copied":318,"files_missing":["/Users/me/old/cv.pdf"],
     "warnings":["1 files referenced by the database are missing"],"duration_ms":1840}
    """
}

// MARK: - Documents (package 19: document editor)

extension Fixtures {
    static let documentRevisionSource = """
    \\documentclass[11pt]{article}
    \\usepackage[margin=2cm]{geometry}
    \\begin{document}
    \\section*{Marco Filippozzi}
    Software engineer, London.
    \\section*{Experience}
    \\textbf{Acme} --- Backend engineer, 2021--2024.
    \\end{document}

    """

    static let documentCv = DocumentRow(
        id: 2, kind: "cv", positionId: nil, isBase: true,
        source: """
        \\documentclass[11pt]{article}
        \\usepackage[margin=2cm]{geometry}
        \\begin{document}
        \\section*{Marco Filippozzi}
        Software engineer, London. Agents and developer tools.
        \\section*{Experience}
        \\textbf{Acme} --- Senior backend engineer, 2021--2024.
        \\section*{Projects}
        Job application tracker (Rust, SwiftUI).
        \\end{document}

        """,
        status: "ok", errorsJson: "[]", pageCount: 1, compiledAt: now, pdfPath: nil, sent: false, updatedAt: now)

    static let documentCvWithErrors = DocumentRow(
        id: 3, kind: "cv", positionId: 12, isBase: false,
        source: "\\documentclass{article}\n\\begin{document}\n\\textbff{Marco}\n\\end{documen}\n",
        status: "error",
        errorsJson: #"[{"line": 3, "message": "Undefined control sequence."}, {"line": null, "message": "Emergency stop."}]"#,
        pageCount: 1, compiledAt: now, pdfPath: nil, sent: false, updatedAt: now)

    static let documentRevisions: [RevisionRow] = [
        RevisionRow(id: 13, documentId: 2, note: "tailored for Acme", sent: false, pdfPath: nil,
                    createdAt: "2026-11-02T18:40:00.000000Z", sourceChars: 310),
        RevisionRow(id: 12, documentId: 2, note: "applied to Initech", sent: true,
                    pdfPath: "/tmp/jobtracker-preview/documents/2/rev_12.pdf",
                    createdAt: "2026-10-28T10:05:00.000000Z", sourceChars: 260),
        RevisionRow(id: 11, documentId: 2, note: "uploaded base.tex", sent: false, pdfPath: nil,
                    createdAt: "2026-10-01T08:00:00.000000Z", sourceChars: 240),
    ]
}
