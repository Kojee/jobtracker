import XCTest
@testable import JobTracker

/// Runs against a real data folder only when `JOBTRACKER_DATA_DIR` is set, e.g.
///   TEST_RUNNER_JOBTRACKER_DATA_DIR=$PWD/../../data/dev xcodebuild test -scheme JobTracker
/// (xcodebuild forwards `TEST_RUNNER_*` variables to the test process without the prefix).
@MainActor
final class CoreIntegrationTests: XCTestCase {
    func testOpensCoreAndReadsStats() async throws {
        guard let dir = ProcessInfo.processInfo.environment["JOBTRACKER_DATA_DIR"], !dir.isEmpty else {
            throw XCTSkip("JOBTRACKER_DATA_DIR is not set")
        }
        let core = try Core.open(dataDir: dir)
        let stats = try CoreStats.decode(core.statsJson())
        XCTAssertGreaterThanOrEqual(stats.positionsTotal, stats.positionsOpen)
        let total = try core.countPositions(filter: PositionFilter())
        XCTAssertEqual(Int(total), stats.positionsTotal)
    }
}
