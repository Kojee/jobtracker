import SwiftUI

/// `GET /health` -> `{"ok": true, "version": "..."}` (core/crates/server/src/lib.rs). No token needed.
enum HealthCheck {
    struct Response: Decodable, Equatable, Sendable {
        var ok: Bool
        var version: String?
    }

    struct Result: Equatable, Sendable {
        var ok: Bool
        var message: String
    }

    static func run(baseURL: String, session: URLSession = .shared) async -> Result {
        guard let url = URL(string: "\(baseURL)/health") else {
            return Result(ok: false, message: "Invalid URL \(baseURL)/health")
        }
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 3)
        request.httpMethod = "GET"
        let started = Date()
        do {
            let (data, response) = try await session.data(for: request)
            let ms = Int(Date().timeIntervalSince(started) * 1000)
            let code = (response as? HTTPURLResponse)?.statusCode ?? 0
            guard code == 200 else { return Result(ok: false, message: "HTTP \(code) from /health") }
            let body = try JSONDecoder().decode(Response.self, from: data)
            let version = body.version.map { " · core \($0)" } ?? ""
            return Result(ok: body.ok, message: body.ok ? "Healthy\(version) · \(ms) ms" : "The server answered ok: false")
        } catch let error as URLError {
            return Result(ok: false, message: error.code == .cannotConnectToHost
                ? "Nothing is listening on \(baseURL)" : error.localizedDescription)
        } catch {
            return Result(ok: false, message: "Unexpected answer from /health: \(error.localizedDescription)")
        }
    }
}

/// Status, addresses, port, start/stop, token and health of the local extension/MCP server.
struct ServerCard: View {
    @Environment(\.core) private var core
    let status: ServerStatus?
    /// Called with the new status after every action (nil after a failure, so the parent refreshes).
    let onChange: (ServerStatus) -> Void
    /// Shared with the agent cards, so one toggle reveals the token everywhere on the screen.
    @Binding var revealToken: Bool

    @State private var portText = ""
    @State private var confirmRegenerate = false
    @State private var busy = false
    @State private var error: AppError?
    @State private var health: HealthCheck.Result?
    @State private var checkingHealth = false

    var body: some View {
        ConnectCard(title: "Local server", systemImage: "server.rack",
                    subtitle: "The app serves the Chrome extension and MCP clients on 127.0.0.1 only. "
                        + "Every request except /health needs the token.") {
            if let status { StatusBadge(Self.style(running: status.running)) }
        } content: {
            if let error {
                ErrorBanner(error: error, onDismiss: { self.error = nil })
            }
            if let status {
                rows(status)
            } else {
                Text("Server status not available yet.").foregroundStyle(SemanticColor.textSecondary)
            }
        }
        .loadingOverlay(busy)
        .onAppear { syncPort() }
        .onChange(of: status?.port) { syncPort() }
        .confirmationDialog("Regenerate the token?", isPresented: $confirmRegenerate) {
            Button("Regenerate", role: .destructive) { perform { try await core.regenerateToken() } }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("The current token stops working immediately. Every connected agent (the Claude Code plugin, "
                + "the Antigravity plugin, Claude Desktop, Cursor, any other MCP client) and the Chrome extension must be updated with "
                + "the new token. In Claude Code: claude plugin configure jobtracker.")
        }
    }

    static func style(running: Bool) -> StatusStyle {
        running ? StatusStyle(label: "Running", tone: .positive) : StatusStyle(label: "Stopped", tone: .negative)
    }

    @ViewBuilder
    private func rows(_ status: ServerStatus) -> some View {
        VStack(alignment: .leading, spacing: Spacing.s) {
            CopyableRow(label: "Server URL", value: status.baseURL)
            CopyableRow(label: "MCP URL", value: status.mcpUrl)
            HStack(alignment: .firstTextBaseline, spacing: Spacing.m) {
                Text("Token")
                    .foregroundStyle(SemanticColor.textSecondary)
                    .frame(width: ConnectLayout.labelWidth, alignment: .leading)
                Text(revealToken ? status.token : ConnectSnippets.mask(status.token))
                    .font(TypeScale.mono)
                    .textSelection(.enabled)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .accessibilityLabel(revealToken ? "Token \(status.token)" : "Token hidden")
                Button {
                    revealToken.toggle()
                } label: {
                    Image(systemName: revealToken ? "eye.slash" : "eye")
                }
                .buttonStyle(.borderless)
                .help(revealToken ? "Hide the token" : "Reveal the token")
                .accessibilityLabel(revealToken ? "Hide token" : "Reveal token")
                Spacer(minLength: Spacing.s)
                CopyButton(text: status.token, help: "Copy the token").controlSize(.small)
                Button("Regenerate…") { confirmRegenerate = true }.controlSize(.small)
            }
            HStack(alignment: .firstTextBaseline, spacing: Spacing.m) {
                Text("Port")
                    .foregroundStyle(SemanticColor.textSecondary)
                    .frame(width: ConnectLayout.labelWidth, alignment: .leading)
                TextField("Port", text: $portText)
                    .font(TypeScale.mono)
                    .frame(width: 80)
                    .onSubmit(applyPort)
                    .accessibilityLabel("Server port")
                Button("Apply", action: applyPort)
                    .controlSize(.small)
                    .disabled(Self.parsePort(portText) == nil || Self.parsePort(portText) == status.port)
                if !portText.isEmpty, Self.parsePort(portText) == nil {
                    Text("1024 to 65535").font(TypeScale.caption).foregroundStyle(SemanticColor.negative)
                } else {
                    Text("Restarts the server; update the plugin's port and the extension's server URL too.")
                        .font(TypeScale.caption)
                        .foregroundStyle(SemanticColor.textSecondary)
                }
            }
            Divider().padding(.vertical, Spacing.xs)
            HStack(spacing: Spacing.s) {
                if status.running {
                    Button("Stop server") { stop(status) }
                } else {
                    Button("Start server") { perform { try await core.startServer() } }
                        .buttonStyle(.borderedProminent)
                }
                Button {
                    checkHealth(status)
                } label: {
                    Label("Check health", systemImage: "stethoscope")
                }
                .disabled(checkingHealth)
                if checkingHealth {
                    ProgressView().controlSize(.small)
                } else if let health {
                    Label(health.message, systemImage: health.ok ? "checkmark.circle.fill" : "xmark.octagon.fill")
                        .font(TypeScale.secondary)
                        .foregroundStyle(health.ok ? SemanticColor.positive : SemanticColor.negative)
                        .textSelection(.enabled)
                }
                Spacer()
            }
        }
    }

    /// A valid unprivileged port, or nil.
    static func parsePort(_ text: String) -> UInt16? {
        guard let value = Int(text.trimmingCharacters(in: .whitespaces)), (1024...65535).contains(value) else {
            return nil
        }
        return UInt16(value)
    }

    private func syncPort() {
        if let port = status?.port { portText = String(port) }
    }

    private func applyPort() {
        guard let port = Self.parsePort(portText), port != status?.port else { return }
        perform { try await core.setServerPort(port: port) }
    }

    private func stop(_ current: ServerStatus) {
        perform {
            try await core.stopServer()
            return ServerStatus(running: false, port: current.port, token: current.token, mcpUrl: current.mcpUrl)
        }
    }

    private func perform(_ action: @escaping @MainActor () async throws -> ServerStatus) {
        busy = true
        error = nil
        health = nil
        Task {
            do {
                let new = try await action()
                onChange(new)
            } catch {
                self.error = AppError(error)
                await core.refreshServerStatus()
                if let refreshed = core.serverStatus { onChange(refreshed) }
            }
            busy = false
        }
    }

    private func checkHealth(_ status: ServerStatus) {
        checkingHealth = true
        Task {
            health = await HealthCheck.run(baseURL: status.baseURL)
            checkingHealth = false
        }
    }
}

#Preview {
    ServerCard(status: Fixtures.serverStatus, onChange: { _ in }, revealToken: .constant(false))
        .environment(\.core, PreviewCore())
        .padding()
        .frame(width: 760)
}
