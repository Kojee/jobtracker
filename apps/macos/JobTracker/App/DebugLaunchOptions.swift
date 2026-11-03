import AppKit
import SwiftUI

/// Development aids driven by environment variables, so agents and scripts can check a screen without screen
/// recording permission:
/// - `JOBTRACKER_SECTION=<sidebar item raw value>` (positions, apply, companies, ...) selects that page at launch;
/// - `JOBTRACKER_SNAPSHOT=<file.png>` renders the main window into that PNG once the core is open and the page had
///   `JOBTRACKER_SNAPSHOT_DELAY` seconds (default 3) to load; `JOBTRACKER_SNAPSHOT_QUIT=1` quits afterwards.
enum DebugLaunchOptions {
    private static var env: [String: String] { ProcessInfo.processInfo.environment }

    static var initialSection: SidebarItem? {
        env["JOBTRACKER_SECTION"].flatMap(SidebarItem.init(rawValue:))
    }

    @MainActor
    static func scheduleSnapshotIfRequested() {
        guard let path = env["JOBTRACKER_SNAPSHOT"], !path.isEmpty else { return }
        let delay = env["JOBTRACKER_SNAPSHOT_DELAY"].flatMap(Double.init) ?? 3
        let quit = env["JOBTRACKER_SNAPSHOT_QUIT"] == "1"
        DispatchQueue.main.asyncAfter(deadline: .now() + delay) {
            let ok = snapshotMainWindow(to: URL(fileURLWithPath: (path as NSString).expandingTildeInPath))
            FileHandle.standardError.write(Data("snapshot \(ok ? "written to" : "FAILED for") \(path)\n".utf8))
            if quit { NSApp.terminate(nil) }
        }
    }

    @MainActor
    private static func snapshotMainWindow(to url: URL) -> Bool {
        guard let window = NSApp.windows.first(where: { $0.isVisible && $0.contentView != nil }),
              let view = window.contentView?.superview ?? window.contentView,
              let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds) else { return false }
        view.cacheDisplay(in: view.bounds, to: rep)
        guard let png = rep.representation(using: .png, properties: [:]) else { return false }
        return (try? png.write(to: url)) != nil
    }
}
