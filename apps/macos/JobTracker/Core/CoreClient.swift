import Foundation
import Observation
import os

/// The app's single handle to the Rust core. Opens the data folder, starts the local extension/MCP server at launch
/// and stops it on quit, and runs every FFI call on a background thread (the core is synchronous and may block on
/// SQLite, the filesystem or LaTeX).
@MainActor
@Observable
final class CoreClient: CoreProviding {
    private(set) var dataDirectory: String
    private(set) var isReady = false
    private(set) var openError: AppError?
    private(set) var serverStatus: ServerStatus?
    private(set) var stats: CoreStats?
    var lastError: AppError?
    private(set) var dataVersion = 0

    @ObservationIgnored private var core: Core?
    @ObservationIgnored private var lastChangeCounter: UInt64?
    @ObservationIgnored private var watcher: Task<Void, Never>?
    @ObservationIgnored private let log = Logger(subsystem: "net.marcofilippozzi.jobtracker", category: "core")

    init(dataDirectory: String = DataDirectory.resolve()) {
        self.dataDirectory = dataDirectory
    }

    /// Open the core, start the server and load the first stats. Safe to call again after a failure (retry).
    func bootstrap(startServer: Bool = true) async {
        guard core == nil else { return }
        openError = nil
        let dir = dataDirectory
        do {
            let opened = try await Task.detached(priority: .userInitiated) { try Core.open(dataDir: dir) }.value
            core = opened
            isReady = true
            log.info("core \(coreVersion(), privacy: .public) opened at \(dir, privacy: .public)")
        } catch {
            openError = AppError(error)
            log.error("opening \(dir, privacy: .public) failed: \(String(describing: error), privacy: .public)")
            return
        }
        if startServer {
            do {
                serverStatus = try await run { try $0.startServer() }
            } catch {
                // Most likely the port is taken (another instance, or the CLI's `serve`). The app still works.
                lastError = AppError(kind: AppError(error).kind,
                                     message: "The local server did not start: \(AppError(error).message)")
                await refreshServerStatus()
            }
        } else {
            await refreshServerStatus()
        }
        await refreshStats()
    }

    /// Stop the server. Called from `applicationWillTerminate`, so it is synchronous.
    func shutdown() {
        guard let core else { return }
        do {
            try core.stopServer()
        } catch {
            log.error("stopping the server failed: \(String(describing: error), privacy: .public)")
        }
    }

    /// Check for changes every `interval` while `isActive()` (the app is in front), so agents' edits show up
    /// without reopening a page.
    func watchForChanges(every interval: Duration = .seconds(2), isActive: @escaping @MainActor () -> Bool) {
        watcher?.cancel()
        watcher = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: interval)
                guard let self, isActive() else { continue }
                await self.checkForChanges()
            }
        }
    }

    /// Compare the core's change counter with the last one seen; when it moved, bump `dataVersion` and the stats.
    /// The first call only records the counter. Returns whether the data changed.
    @discardableResult
    func checkForChanges() async -> Bool {
        guard let counter = try? await run({ try $0.changeCounter() }) else { return false }
        let previous = lastChangeCounter
        lastChangeCounter = counter
        guard let previous, previous != counter else { return false }
        dataVersion += 1
        await refreshStats()
        return true
    }

    func refreshStats() async {
        do {
            let json = try await statsJson()
            stats = try CoreStats.decode(json)
        } catch {
            report(error)
        }
    }

    func refreshServerStatus() async {
        do {
            serverStatus = try await run { try $0.serverStatus() }
        } catch {
            report(error)
        }
    }

    /// Run `body` against the core on a background thread, mapping every failure to `AppError`.
    /// Use it for anything `CoreProviding` does not wrap yet.
    func run<T: Sendable>(_ body: @escaping @Sendable (Core) throws -> T) async throws -> T {
        guard let core else { throw AppError.unavailable() }
        do {
            return try await Task.detached(priority: .userInitiated) { try body(core) }.value
        } catch {
            throw AppError(error)
        }
    }

    // MARK: - CoreProviding forwarding (one line per FFI method)


    // status
    func statsJson() async throws -> String {
        try await run { try $0.statsJson() }
    }

    // companies
    func listCompanies() async throws -> [CompanyRow] {
        try await run { try $0.listCompanies() }
    }
    func createCompany(name: String, careersUrl: String, website: String) async throws -> CompanyRow {
        try await run { try $0.createCompany(name: name, careersUrl: careersUrl, website: website) }
    }
    func updateCompany(id: Int64, name: String?, careersUrl: String?, website: String?, scrapeStatus: String?, notes: String?) async throws -> CompanyRow {
        try await run { try $0.updateCompany(id: id, name: name, careersUrl: careersUrl, website: website, scrapeStatus: scrapeStatus, notes: notes) }
    }
    func deleteCompany(id: Int64) async throws {
        try await run { try $0.deleteCompany(id: id) }
    }
    func markCompanyChecked(id: Int64) async throws -> CompanyRow {
        try await run { try $0.markCompanyChecked(id: id) }
    }

    // positions
    func listPositions(filter: PositionFilter) async throws -> [PositionRow] {
        try await run { try $0.listPositions(filter: filter) }
    }
    func countPositions(filter: PositionFilter) async throws -> UInt32 {
        try await run { try $0.countPositions(filter: filter) }
    }
    func getPosition(id: Int64) async throws -> PositionDetail {
        try await run { try $0.getPosition(id: id) }
    }
    func createPosition(companyId: Int64, title: String, url: String, location: String) async throws -> PositionDetail {
        try await run { try $0.createPosition(companyId: companyId, title: title, url: url, location: location) }
    }
    func updatePosition(id: Int64, patch: PositionPatch) async throws -> PositionDetail {
        try await run { try $0.updatePosition(id: id, patch: patch) }
    }
    func deletePosition(id: Int64) async throws {
        try await run { try $0.deletePosition(id: id) }
    }
    func addComment(positionId: Int64, text: String) async throws -> CommentRow {
        try await run { try $0.addComment(positionId: positionId, text: text) }
    }
    func deleteComment(id: Int64) async throws {
        try await run { try $0.deleteComment(id: id) }
    }
    func applyQueue() async throws -> [PositionRow] {
        try await run { try $0.applyQueue() }
    }
    func applications() async throws -> [ApplicationRow] {
        try await run { try $0.applications() }
    }

    // profile
    func profile() async throws -> ProfileRow {
        try await run { try $0.profile() }
    }
    func updateProfile(patch: ProfilePatch) async throws -> ProfileRow {
        try await run { try $0.updateProfile(patch: patch) }
    }
    func uploadCv(path: String) async throws -> ProfileRow {
        try await run { try $0.uploadCv(path: path) }
    }
    func listAnswers() async throws -> [AnswerRow] {
        try await run { try $0.listAnswers() }
    }
    func saveAnswer(id: Int64?, question: String, answer: String) async throws -> AnswerRow {
        try await run { try $0.saveAnswer(id: id, question: question, answer: answer) }
    }
    func deleteAnswer(id: Int64) async throws {
        try await run { try $0.deleteAnswer(id: id) }
    }

    // documents
    func baseCv() async throws -> DocumentRow? {
        try await run { try $0.baseCv() }
    }
    func getDocument(id: Int64) async throws -> DocumentRow {
        try await run { try $0.getDocument(id: id) }
    }
    func positionDocuments(positionId: Int64) async throws -> [DocumentRow] {
        try await run { try $0.positionDocuments(positionId: positionId) }
    }
    func createPositionDocument(positionId: Int64, kind: String) async throws -> DocumentRow {
        try await run { try $0.createPositionDocument(positionId: positionId, kind: kind) }
    }
    func saveDocument(id: Int64, source: String, note: String) async throws -> DocumentRow {
        try await run { try $0.saveDocument(id: id, source: source, note: note) }
    }
    func compileDocument(id: Int64) async throws -> DocumentRow {
        try await run { try $0.compileDocument(id: id) }
    }
    func listRevisions(documentId: Int64) async throws -> [RevisionRow] {
        try await run { try $0.listRevisions(documentId: documentId) }
    }
    func revisionSource(revisionId: Int64) async throws -> String {
        try await run { try $0.revisionSource(revisionId: revisionId) }
    }
    func restoreRevision(revisionId: Int64) async throws -> DocumentRow {
        try await run { try $0.restoreRevision(revisionId: revisionId) }
    }
    func deleteDocument(id: Int64) async throws {
        try await run { try $0.deleteDocument(id: id) }
    }

    // skills
    func skills(includeClosed: Bool) async throws -> SkillsSummary {
        try await run { try $0.skills(includeClosed: includeClosed) }
    }
    func setSkillLevel(id: Int64, level: String) async throws -> SkillRow {
        try await run { try $0.setSkillLevel(id: id, level: level) }
    }

    // scans and captures
    func listScanRuns(limit: UInt32) async throws -> [ScanRunRow] {
        try await run { try $0.listScanRuns(limit: limit) }
    }
    func startScan() async throws -> StartedRun {
        try await run { try $0.startScan(companyIds: [], includeUnscrapable: false) }
    }
    func startFetchDetails() async throws -> StartedRun {
        try await run { try $0.startFetchDetails(refetchThin: false, limit: 300) }
    }
    func activeRuns() async throws -> [RunRow] {
        try await run { try $0.activeRuns() }
    }
    func cancelRun(id: Int64) async throws -> RunRow {
        try await run { try $0.cancelRun(id: id) }
    }
    func listSnapshots(runId: Int64?, status: String?) async throws -> [SnapshotRow] {
        try await run { try $0.listSnapshots(runId: runId, status: status) }
    }
    func listCaptures(status: String?) async throws -> [CaptureRow] {
        try await run { try $0.listCaptures(status: status) }
    }
    func deleteCapture(id: Int64) async throws {
        try await run { try $0.deleteCapture(id: id) }
    }

    // server
    func startServer() async throws -> ServerStatus {
        let status = try await run { try $0.startServer() }
        serverStatus = status
        return status
    }
    func stopServer() async throws {
        try await run { try $0.stopServer() }
        await refreshServerStatus()
    }
    func regenerateToken() async throws -> ServerStatus {
        let status = try await run { try $0.regenerateToken() }
        serverStatus = status
        return status
    }
    func setServerPort(port: UInt16) async throws -> ServerStatus {
        let status = try await run { try $0.setServerPort(port: port) }
        serverStatus = status
        return status
    }

    // import
    func importDjango(dataDir: String) async throws -> String {
        try await run { try $0.importDjango(dataDir: dataDir) }
    }
}
