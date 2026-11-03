import XCTest
@testable import JobTracker

@MainActor
final class CoreClientTests: XCTestCase {
    func testClientWrapsCoreErrors() async throws {
        let client = CoreClient(dataDirectory: "/nonexistent/never-opened")
        // Not bootstrapped (that would start the server): calls fail with `.unavailable`.
        do {
            _ = try await client.listCompanies()
            XCTFail("expected an error")
        } catch let error as AppError {
            XCTAssertEqual(error.kind, .unavailable)
        }
    }

    func testAppErrorMapsCoreErrorCases() {
        XCTAssertEqual(AppError(CoreError.NotFound(message: "position 9")).kind, .notFound)
        XCTAssertEqual(AppError(CoreError.Invalid(message: "status")).kind, .invalid)
        XCTAssertEqual(AppError(CoreError.Failed(message: "disk")).message, "disk")
    }

    func testStatsDecodeFromPreviewJSON() async throws {
        let json = try await PreviewCore().statsJson()
        let stats = try CoreStats.decode(json)
        XCTAssertEqual(stats.positionsTotal, Fixtures.positions.count)
        XCTAssertEqual(stats.positionsReady, 1)
    }
}

final class DataDirectoryTests: XCTestCase {
    func testEnvironmentOverrideWins() {
        let defaults = UserDefaults(suiteName: "DataDirectoryTests")!
        defaults.removePersistentDomain(forName: "DataDirectoryTests")
        XCTAssertEqual(DataDirectory.resolve(environment: ["JOBTRACKER_DATA_DIR": "/tmp/jt"], defaults: defaults),
                       "/tmp/jt")
        defaults.set("~/jt-arg", forKey: "JOBTRACKER_DATA_DIR")
        XCTAssertEqual(DataDirectory.resolve(environment: [:], defaults: defaults),
                       (("~/jt-arg") as NSString).expandingTildeInPath)
        defaults.removeObject(forKey: "JOBTRACKER_DATA_DIR")
        XCTAssertTrue(DataDirectory.resolve(environment: [:], defaults: defaults)
            .hasSuffix("Library/Application Support/JobTracker"))
    }
}
