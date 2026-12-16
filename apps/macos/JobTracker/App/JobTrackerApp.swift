import AppKit
import SwiftUI

@main
struct JobTrackerApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var appDelegate

    var body: some Scene {
        WindowGroup("JobTracker", id: "main") {
            RootView()
                .environment(\.core, appDelegate.client)
                .frame(minWidth: 900, minHeight: 560)
        }
        .defaultSize(width: 1280, height: 820)
        .commands {
            SidebarCommands()
            // Replaces the default Help item, which only says that help is not available.
            CommandGroup(replacing: .help) {
                Button("Get Started") { NotificationCenter.default.post(name: .showGuide, object: nil) }
            }
        }
        SettingsScene(core: appDelegate.client)
    }
}

/// Owns the `CoreClient`: opens the core at launch (starting the local server) and stops the server on quit.
@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    let client = CoreClient()

    func applicationDidFinishLaunching(_ notification: Notification) {
        // The unit-test host must not touch the user's data folder or bind the server port.
        guard !AppEnvironment.isRunningTests else { return }
        Task {
            await client.bootstrap(startServer: AppSettings.launchServerAtStartup)
            client.watchForChanges { NSApp.isActive }
            DocumentEditorHost.shared.install(core: client)
            DebugLaunchOptions.scheduleSnapshotIfRequested()
        }
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        DocumentEditorHost.shared.shouldTerminate()
    }

    func applicationWillTerminate(_ notification: Notification) {
        client.shutdown()
    }
}
