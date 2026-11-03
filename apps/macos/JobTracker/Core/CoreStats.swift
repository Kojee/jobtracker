import Foundation

/// Decoded `Core.statsJson()` (`types::mcp::StatusOutput`): the counters the old top bar showed.
struct CoreStats: Codable, Equatable, Sendable {
    struct LastScan: Codable, Equatable, Sendable {
        var id: Int64
        var startedAt: String
        var finishedAt: String?
    }

    var companies: Int
    var companiesUnscrapable: Int
    var companiesUntested: Int
    var companiesMissingUrl: Int
    var positionsOpen: Int
    var positionsNew: Int
    var positionsUnscored: Int
    var positionsSkillsPending: Int
    /// Prepared and still new/looking: the Apply queue length.
    var positionsReady: Int
    var positionsReadyClosed: Int
    var positionsStaleScore: Int
    var capturesPending: Int
    var snapshotsNeedingReview: Int
    var profileNeedsExtraction: Bool
    /// status string -> count over all positions.
    var byStatus: [String: Int]
    var lastScan: LastScan?

    var positionsTotal: Int { byStatus.values.reduce(0, +) }

    static func decode(_ json: String) throws -> CoreStats {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        do {
            return try decoder.decode(CoreStats.self, from: Data(json.utf8))
        } catch {
            throw AppError(kind: .failed, message: "Could not read the core status: \(error)")
        }
    }
}
