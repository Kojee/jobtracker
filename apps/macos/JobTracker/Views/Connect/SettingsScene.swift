import AppKit
import SwiftUI

/// Preferences stored in `UserDefaults`.
enum AppSettings {
    /// Bool, default true: start the local server when the app launches. Read by the shell's `AppDelegate`
    /// (`AppSettings.launchServerAtStartup`); until it does, the server always starts.
    static let launchServerAtStartupKey = "launchServerAtStartup"

    static var launchServerAtStartup: Bool {
        UserDefaults.standard.object(forKey: launchServerAtStartupKey) as? Bool ?? true
    }

    /// The data folder chosen in Settings, stored under the key `DataDirectory.resolve()` already reads
    /// (environment `JOBTRACKER_DATA_DIR` still wins). Takes effect at the next launch.
    static var chosenDataDirectory: String? {
        get { UserDefaults.standard.string(forKey: DataDirectory.overrideKey) }
        set {
            if let newValue { UserDefaults.standard.set(newValue, forKey: DataDirectory.overrideKey) }
            else { UserDefaults.standard.removeObject(forKey: DataDirectory.overrideKey) }
        }
    }
}

/// The app's Settings window (⌘,). Add to `JobTrackerApp.body`: `SettingsScene(core: appDelegate.client)`.
struct SettingsScene: Scene {
    let core: any CoreProviding

    var body: some Scene {
        Settings {
            SettingsView()
                .environment(\.core, core)
        }
    }
}

struct SettingsView: View {
    var body: some View {
        TabView {
            GeneralSettingsView()
                .tabItem { Label("General", systemImage: "gearshape") }
            AboutSettingsView()
                .tabItem { Label("About", systemImage: "info.circle") }
        }
        .frame(width: 560)
    }
}

struct GeneralSettingsView: View {
    @Environment(\.core) private var core
    @AppStorage(AppSettings.launchServerAtStartupKey) private var launchServerAtStartup = true

    @State private var portText = ""
    @State private var chosenDirectory = AppSettings.chosenDataDirectory
    @State private var error: AppError?
    @State private var busy = false

    private var envOverride: String? {
        ProcessInfo.processInfo.environment[DataDirectory.overrideKey].flatMap { $0.isEmpty ? nil : $0 }
    }

    var body: some View {
        Form {
            Section("Data") {
                LabeledContent("Data folder") {
                    VStack(alignment: .trailing, spacing: Spacing.xs) {
                        Text(core.dataDirectory)
                            .font(TypeScale.monoSmall)
                            .textSelection(.enabled)
                            .lineLimit(2)
                            .truncationMode(.middle)
                        HStack {
                            Button("Reveal in Finder") {
                                NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: core.dataDirectory)])
                            }
                            Button("Change…", action: chooseDirectory)
                            if chosenDirectory != nil {
                                Button("Use default") { setDirectory(nil) }
                            }
                        }
                        .controlSize(.small)
                    }
                }
                if let pending = pendingDirectoryNote {
                    Text(pending)
                        .font(TypeScale.caption)
                        .foregroundStyle(SemanticColor.warning)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Section("Local server") {
                LabeledContent("Port") {
                    HStack {
                        TextField("Port", text: $portText)
                            .labelsHidden()
                            .font(TypeScale.mono)
                            .frame(width: 80)
                            .onSubmit(applyPort)
                        Button("Apply", action: applyPort)
                            .disabled(ServerCard.parsePort(portText) == nil
                                      || ServerCard.parsePort(portText) == core.serverStatus?.port)
                    }
                }
                Toggle("Start the server when the app launches", isOn: $launchServerAtStartup)
                Text("The Chrome extension and MCP clients need the server. Changing the port restarts it; "
                    + "update the plugin's port and the extension's server URL afterwards.")
                    .font(TypeScale.caption)
                    .foregroundStyle(SemanticColor.textSecondary)
                    .fixedSize(horizontal: false, vertical: true)
                if let error {
                    ErrorBanner(error: error, onDismiss: { self.error = nil })
                }
            }
        }
        .formStyle(.grouped)
        .disabled(busy)
        .task {
            await core.refreshServerStatus()
            portText = core.serverStatus.map { String($0.port) } ?? ""
        }
    }

    private var pendingDirectoryNote: String? {
        if let envOverride {
            return "JOBTRACKER_DATA_DIR is set in the environment (\(envOverride)); it overrides this setting."
        }
        let next = chosenDirectory.map { ($0 as NSString).expandingTildeInPath } ?? DataDirectory.defaultURL.path
        return next == core.dataDirectory ? nil : "Quit and reopen the app to use \(next)."
    }

    private func chooseDirectory() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.canCreateDirectories = true
        panel.prompt = "Use Folder"
        panel.message = "Choose the folder for the job tracker's database and files. An empty folder starts fresh."
        guard panel.runModal() == .OK, let url = panel.url else { return }
        setDirectory(url.path)
    }

    private func setDirectory(_ path: String?) {
        AppSettings.chosenDataDirectory = path
        chosenDirectory = path
    }

    private func applyPort() {
        guard let port = ServerCard.parsePort(portText), port != core.serverStatus?.port else { return }
        busy = true
        error = nil
        Task {
            do {
                _ = try await core.setServerPort(port: port)
            } catch {
                self.error = AppError(error)
            }
            await core.refreshServerStatus()
            portText = core.serverStatus.map { String($0.port) } ?? portText
            busy = false
        }
    }
}

struct AboutSettingsView: View {
    private var appVersion: String {
        let info = Bundle.main.infoDictionary
        let short = info?["CFBundleShortVersionString"] as? String ?? "?"
        let build = info?["CFBundleVersion"] as? String ?? "?"
        return "\(short) (\(build))"
    }

    var body: some View {
        Form {
            Section {
                LabeledContent("App version", value: appVersion)
                LabeledContent("Core version", value: coreVersion())
                LabeledContent("Bundle", value: Bundle.main.bundleIdentifier ?? "—")
            } header: {
                Text("JobTracker")
            } footer: {
                Text("A local job-application tracker with a Rust core and an MCP server for your agent.")
                    .font(TypeScale.caption)
                    .foregroundStyle(SemanticColor.textSecondary)
            }
            Section("Links") {
                Link("Claude Code plugins", destination: URL(string: "https://code.claude.com/docs/en/plugins")!)
                Link("Model Context Protocol", destination: URL(string: "https://modelcontextprotocol.io")!)
                if let plugin = BundledFolder.plugin.resolve() {
                    Button("Open the bundled plugin folder") { NSWorkspace.shared.open(plugin) }
                        .buttonStyle(.link)
                }
                if let ext = BundledFolder.extension.resolve() {
                    Button("Open the bundled Chrome extension folder") { NSWorkspace.shared.open(ext) }
                        .buttonStyle(.link)
                }
            }
        }
        .formStyle(.grouped)
    }
}

#Preview("General") { GeneralSettingsView().environment(\.core, PreviewCore()).frame(width: 560, height: 420) }
#Preview("About") { AboutSettingsView().frame(width: 560, height: 360) }
