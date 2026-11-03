import SwiftUI

private struct CoreKey: EnvironmentKey {
    /// Previews that forget `.environment(\.core, ...)` still render, against fixtures. The app always injects
    /// the real `CoreClient` at the root.
    static let defaultValue: any CoreProviding = MainActor.assumeIsolated { PreviewCore() }
}

extension EnvironmentValues {
    /// The core the view talks to: `@Environment(\.core) private var core`.
    var core: any CoreProviding {
        get { self[CoreKey.self] }
        set { self[CoreKey.self] = newValue }
    }
}
