import Foundation

/// What views talk to. `CoreClient` implements it over the Rust core; `PreviewCore` over hand-made records so SwiftUI
/// previews run without opening a database. Views get it from the environment: `@Environment(\.core) var core`.
///
/// Every method mirrors one `Core` method of `core/crates/ffi/src/lib.rs` (same name and labels), is async, runs
/// the FFI call off the main thread and throws `AppError`. Integers stay as UniFFI generates them (`UInt32`, `Int64`).
@MainActor
protocol CoreProviding: AnyObject {
    // -- observable state
    /// The folder holding `jobtracker.sqlite3`.
    var dataDirectory: String { get }
    /// True once the core is open. Calls made before throw `AppError.unavailable`.
    var isReady: Bool { get }
    /// Set when opening the core failed; the root view shows it with a retry.
    var openError: AppError? { get }
    /// Latest status of the local extension/MCP server.
    var serverStatus: ServerStatus? { get }
    /// Latest `statsJson()`; refreshed at launch and by `refreshStats()`.
    var stats: CoreStats? { get }
    /// An error for the global banner. Views set it with `report(_:)` for failures they do not show inline.
    var lastError: AppError? { get set }
    /// Bumped when the data changed: an agent, the browser extension, the CLI, or another window. Views that show
    /// data reload when it moves (`.task(id: core.dataVersion)`), keeping unsaved text and the selection.
    var dataVersion: Int { get }

    func refreshStats() async
    func refreshServerStatus() async

    // -- status
    func statsJson() async throws -> String

    // -- companies
    func listCompanies() async throws -> [CompanyRow]
    func createCompany(name: String, careersUrl: String, website: String) async throws -> CompanyRow
    func updateCompany(id: Int64, name: String?, careersUrl: String?, website: String?, scrapeStatus: String?,
                       notes: String?) async throws -> CompanyRow
    func deleteCompany(id: Int64) async throws
    func markCompanyChecked(id: Int64) async throws -> CompanyRow

    // -- positions
    func listPositions(filter: PositionFilter) async throws -> [PositionRow]
    func countPositions(filter: PositionFilter) async throws -> UInt32
    func getPosition(id: Int64) async throws -> PositionDetail
    func createPosition(companyId: Int64, title: String, url: String, location: String) async throws -> PositionDetail
    func updatePosition(id: Int64, patch: PositionPatch) async throws -> PositionDetail
    func deletePosition(id: Int64) async throws
    func addComment(positionId: Int64, text: String) async throws -> CommentRow
    func deleteComment(id: Int64) async throws
    func applyQueue() async throws -> [PositionRow]
    func applications() async throws -> [ApplicationRow]

    // -- profile
    func profile() async throws -> ProfileRow
    func updateProfile(patch: ProfilePatch) async throws -> ProfileRow
    func uploadCv(path: String) async throws -> ProfileRow
    func listAnswers() async throws -> [AnswerRow]
    func saveAnswer(id: Int64?, question: String, answer: String) async throws -> AnswerRow
    func deleteAnswer(id: Int64) async throws

    // -- documents
    func baseCv() async throws -> DocumentRow?
    func getDocument(id: Int64) async throws -> DocumentRow
    func positionDocuments(positionId: Int64) async throws -> [DocumentRow]
    func createPositionDocument(positionId: Int64, kind: String) async throws -> DocumentRow
    func saveDocument(id: Int64, source: String, note: String) async throws -> DocumentRow
    func compileDocument(id: Int64) async throws -> DocumentRow
    func listRevisions(documentId: Int64) async throws -> [RevisionRow]
    func revisionSource(revisionId: Int64) async throws -> String
    func restoreRevision(revisionId: Int64) async throws -> DocumentRow
    func deleteDocument(id: Int64) async throws

    // -- skills
    func skills(includeClosed: Bool) async throws -> SkillsSummary
    func setSkillLevel(id: Int64, level: String) async throws -> SkillRow

    // -- scans and captures
    func listScanRuns(limit: UInt32) async throws -> [ScanRunRow]
    /// Start a background scan (every scannable company); a scan already going comes back instead.
    func startScan() async throws -> StartedRun
    /// Start downloading missing job descriptions in the background.
    func startFetchDetails() async throws -> StartedRun
    /// Scans and description fetches still going.
    func activeRuns() async throws -> [RunRow]
    /// Ask a running run to stop after the pages in flight.
    func cancelRun(id: Int64) async throws -> RunRow
    func listSnapshots(runId: Int64?, status: String?) async throws -> [SnapshotRow]
    func listCaptures(status: String?) async throws -> [CaptureRow]
    func deleteCapture(id: Int64) async throws

    // -- server
    func startServer() async throws -> ServerStatus
    func stopServer() async throws
    func regenerateToken() async throws -> ServerStatus
    func setServerPort(port: UInt16) async throws -> ServerStatus

    // -- import
    func importDjango(dataDir: String) async throws -> String
}

extension CoreProviding {
    /// Show an error in the global banner.
    func report(_ error: Error) {
        lastError = AppError(error)
    }

    func countPositions() async throws -> UInt32 {
        try await countPositions(filter: PositionFilter())
    }

    func listPositions() async throws -> [PositionRow] {
        try await listPositions(filter: PositionFilter())
    }
}
