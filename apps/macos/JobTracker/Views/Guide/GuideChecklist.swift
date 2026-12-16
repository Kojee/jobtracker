import Foundation

/// Where the running app bundle sits. The Claude Code plugin is installed from a folder inside the bundle, so the
/// guide warns until the app is in an Applications folder.
enum AppLocation: Equatable, Sendable {
    case applications
    /// Gatekeeper's app translocation: a downloaded app opened from where it was unzipped runs from a random
    /// read-only path that changes at every launch.
    case translocated
    case elsewhere

    static var current: AppLocation { classify(bundlePath: Bundle.main.bundlePath) }

    static func classify(bundlePath: String, home: String = NSHomeDirectory()) -> AppLocation {
        if bundlePath.contains("/AppTranslocation/") { return .translocated }
        let folder = (bundlePath as NSString).deletingLastPathComponent
        for root in ["/Applications", (home as NSString).appendingPathComponent("Applications")]
        where folder == root || folder.hasPrefix(root + "/") {
            return .applications
        }
        return .elsewhere
    }
}

/// The `com.apple.quarantine` mark macOS puts on downloaded files. It stays on an app opened through "Open Anyway".
enum Quarantine {
    static func isSet(path: String = Bundle.main.bundlePath) -> Bool {
        getxattr(path, "com.apple.quarantine", nil, 0, 0, 0) >= 0
    }
}

/// The steps of the "Get started" page, in the order a new user does them (the order of `INSTALL.md`).
enum GuideStep: String, CaseIterable, Identifiable, Sendable {
    case location, server, agent, uploadCV, profile, preferences, scanFilters, companies, scan, match, prepare

    enum Group: Int, CaseIterable, Sendable {
        case install = 1, connect, firstRun
    }

    var id: String { rawValue }

    var group: Group {
        switch self {
        case .location, .server: .install
        case .agent: .connect
        case .uploadCV, .profile, .preferences, .scanFilters, .companies, .scan, .match, .prepare: .firstRun
        }
    }

    /// Optional steps never count towards progress and are never "the next step".
    var isOptional: Bool { self == .scanFilters }
}

enum GuideStepStatus: Equatable, Sendable {
    case done
    case todo
    /// Not done, and something needs fixing first (app in the wrong place, server off, profile out of date).
    case attention
}

/// Everything the checklist is computed from: what the core reports plus two facts about this Mac.
struct GuideFacts: Equatable, Sendable {
    var location: AppLocation = .applications
    var serverRunning = false
    /// The user ticked "my agent is connected". The app cannot see an agent until it calls a tool.
    var agentConfirmed = false
    var hasCV = false
    /// The CV is a `.tex` file, which `/tailor` and `/prep` need.
    var cvIsLatex = false
    var profileExtracted = false
    /// A CV was uploaded after the last `/profile`.
    var profileStale = false
    var hasPreferences = false
    var hasScanFilters = false
    var companies = 0
    var hasScanned = false
    var positions = 0
    /// Open positions with a match score.
    var scored = 0
    /// Positions that were prepared (Apply queue) or already moved past it.
    var prepared = 0

    init() {}

    init(profile: ProfileRow?, stats: CoreStats?, server: ServerStatus?, location: AppLocation,
         agentConfirmed: Bool) {
        self.location = location
        self.agentConfirmed = agentConfirmed
        serverRunning = server?.running == true
        if let profile {
            hasCV = !profile.cvFile.isEmpty
            cvIsLatex = profile.cvFile.lowercased().hasSuffix(".tex")
            profileExtracted = profile.profileExtractedAt != nil
            profileStale = profileExtracted && profile.needsExtraction
            hasPreferences = !profile.preferences.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            hasScanFilters = !(profile.filterKeywords.isEmpty && profile.filterLocations.isEmpty
                && profile.filterExcludeKeywords.isEmpty && profile.filterExcludeLocations.isEmpty)
        }
        if let stats {
            companies = stats.companies
            hasScanned = stats.lastScan != nil
            positions = stats.positionsTotal
            scored = max(0, stats.positionsOpen - stats.positionsUnscored)
            prepared = stats.positionsReady + stats.positionsReadyClosed
                + ["applied", "interviewed", "offer", "rejected"].reduce(0) { $0 + (stats.byStatus[$1] ?? 0) }
        }
    }

    /// Something only an agent writes exists, so one has been connected at some point.
    var agentEvidence: Bool { profileExtracted || hasScanned || scored > 0 }
}

/// Which steps are done, which one is next, and the progress shown at the top of the page.
struct GuideChecklist: Equatable, Sendable {
    let facts: GuideFacts

    func status(_ step: GuideStep) -> GuideStepStatus {
        switch step {
        case .location: facts.location == .applications ? .done : .attention
        case .server: facts.serverRunning ? .done : .attention
        case .agent: facts.agentConfirmed || facts.agentEvidence ? .done : .todo
        case .uploadCV: facts.hasCV ? .done : .todo
        case .profile: !facts.profileExtracted ? .todo : facts.profileStale ? .attention : .done
        case .preferences: facts.hasPreferences ? .done : .todo
        case .scanFilters: facts.hasScanFilters ? .done : .todo
        case .companies: facts.companies > 0 ? .done : .todo
        // A scan that kept nothing is worth pointing at: the filters or the careers URLs are off.
        case .scan: facts.positions > 0 ? .done : facts.hasScanned ? .attention : .todo
        case .match: facts.scored > 0 ? .done : .todo
        case .prepare: facts.prepared > 0 ? .done : .todo
        }
    }

    static let required = GuideStep.allCases.filter { !$0.isOptional }

    /// The first required step that is not done.
    var next: GuideStep? { Self.required.first { status($0) != .done } }

    var doneCount: Int { Self.required.filter { status($0) == .done }.count }
    var requiredCount: Int { Self.required.count }
    var isComplete: Bool { next == nil }

    func isComplete(_ group: GuideStep.Group) -> Bool {
        Self.required.filter { $0.group == group }.allSatisfy { status($0) == .done }
    }

    /// "Done", or "2 of 7" over the group's required steps.
    func summary(_ group: GuideStep.Group) -> String {
        let steps = Self.required.filter { $0.group == group }
        let done = steps.filter { status($0) == .done }.count
        return done == steps.count ? "Done" : "\(done) of \(steps.count)"
    }

    /// An empty data folder: the app opens on the guide instead of an empty Positions list.
    static func isFreshInstall(_ stats: CoreStats) -> Bool {
        stats.companies == 0 && stats.positionsTotal == 0
    }
}

/// Preferences the guide keeps in `UserDefaults`.
enum GuideSettings {
    static let agentConfirmedKey = "guide.agentConfirmed"
}

extension Notification.Name {
    /// Posted by Help → Get Started; the main window selects the guide.
    static let showGuide = Notification.Name("net.marcofilippozzi.jobtracker.showGuide")
}
