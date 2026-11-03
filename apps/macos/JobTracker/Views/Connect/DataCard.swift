import AppKit
import SwiftUI

/// The JSON `importDjango` returns (core/crates/cli/src/import_django.rs `run`).
struct DjangoImportReport: Decodable, Equatable {
    struct TableCount: Decodable, Equatable {
        var source: Int
        var imported: Int
    }

    var source: String
    var target: String
    var replaced: Bool
    var tables: [String: TableCount]
    var filesCopied: Int
    var filesMissing: [String]
    var warnings: [String]
    var durationMs: Int

    static func decode(_ json: String) throws -> DjangoImportReport {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try decoder.decode(DjangoImportReport.self, from: Data(json.utf8))
    }

    /// Tables sorted by name for display.
    var sortedTables: [(name: String, count: TableCount)] {
        tables.keys.sorted().map { ($0, tables[$0]!) }
    }

    var totalImported: Int { tables.values.reduce(0) { $0 + $1.imported } }
}

enum DataFolderInfo {
    static let databaseName = "jobtracker.sqlite3"

    /// Size of the database with its WAL and shared-memory files; nil when the database does not exist.
    static func databaseSize(in directory: String, fileManager: FileManager = .default) -> Int64? {
        let base = URL(fileURLWithPath: directory).appendingPathComponent(databaseName).path
        guard fileManager.fileExists(atPath: base) else { return nil }
        return [base, base + "-wal", base + "-shm"].reduce(Int64(0)) { total, path in
            let size = (try? fileManager.attributesOfItem(atPath: path)[.size] as? NSNumber)?.int64Value ?? 0
            return total + size
        }
    }

    static func formatSize(_ bytes: Int64) -> String {
        ByteCountFormatter.string(fromByteCount: bytes, countStyle: .file)
    }
}

/// Data folder, database size and the one-time import from the Django app.
struct DataCard: View {
    @Environment(\.core) private var core

    @State private var dbSize: Int64?
    @State private var importing = false
    @State private var report: DjangoImportReport?
    @State private var rawReport: String?
    @State private var error: AppError?

    private var nonEmpty: Bool {
        guard let stats = core.stats else { return false }
        return stats.companies > 0 || stats.positionsTotal > 0
    }

    var body: some View {
        ConnectCard(title: "Data", systemImage: "externaldrive") {
            if let error {
                ErrorBanner(error: error, onDismiss: { self.error = nil })
            }
            HStack(alignment: .firstTextBaseline, spacing: Spacing.m) {
                Text("Data folder")
                    .foregroundStyle(SemanticColor.textSecondary)
                    .frame(width: ConnectLayout.labelWidth, alignment: .leading)
                Text(core.dataDirectory)
                    .font(TypeScale.monoSmall)
                    .textSelection(.enabled)
                    .lineLimit(1)
                    .truncationMode(.middle)
                Spacer(minLength: Spacing.s)
                Button("Reveal in Finder") {
                    NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: core.dataDirectory)])
                }
                .controlSize(.small)
            }
            HStack(alignment: .firstTextBaseline, spacing: Spacing.m) {
                Text("Database")
                    .foregroundStyle(SemanticColor.textSecondary)
                    .frame(width: ConnectLayout.labelWidth, alignment: .leading)
                Text(dbSize.map(DataFolderInfo.formatSize) ?? "not created yet")
                    .monospacedDigit()
                if let stats = core.stats {
                    Text("· \(stats.companies) companies, \(stats.positionsTotal) positions")
                        .foregroundStyle(SemanticColor.textSecondary)
                }
            }
            Divider().padding(.vertical, Spacing.xs)
            HStack(alignment: .firstTextBaseline, spacing: Spacing.m) {
                Button("Import from the old Django app…", action: pickAndImport)
                    .disabled(importing)
                if importing { ProgressView().controlSize(.small) }
            }
            Label(nonEmpty
                  ? "This database already holds companies or positions, so the import will refuse to run. "
                      + "Import into an empty data folder (start the app with JOBTRACKER_DATA_DIR pointing at a new "
                      + "folder), or use the CLI's import-django --replace."
                  : "Pick the Django app's data/ folder (the one with db.sqlite3). It is only read. The import "
                      + "refuses a database that already holds companies or positions.",
                  systemImage: nonEmpty ? "exclamationmark.triangle.fill" : "info.circle")
                .font(TypeScale.caption)
                .foregroundStyle(nonEmpty ? SemanticColor.warning : SemanticColor.textSecondary)
                .fixedSize(horizontal: false, vertical: true)
            if let report {
                ImportReportView(report: report)
            } else if let rawReport {
                CodeBlock(code: rawReport, caption: "Import report")
            }
        }
        .loadingOverlay(importing, label: "Importing…")
        .task(id: core.stats?.positionsTotal) { dbSize = DataFolderInfo.databaseSize(in: core.dataDirectory) }
    }

    private func pickAndImport() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        panel.prompt = "Import"
        panel.message = "Choose the Django app's data folder (it contains db.sqlite3)."
        guard panel.runModal() == .OK, let url = panel.url else { return }
        importing = true
        error = nil
        report = nil
        rawReport = nil
        Task {
            do {
                let json = try await core.importDjango(dataDir: url.path)
                if let decoded = try? DjangoImportReport.decode(json) {
                    report = decoded
                } else {
                    rawReport = json
                }
                await core.refreshStats()
                dbSize = DataFolderInfo.databaseSize(in: core.dataDirectory)
            } catch {
                self.error = AppError(error)
            }
            importing = false
        }
    }
}

struct ImportReportView: View {
    let report: DjangoImportReport

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.s) {
            Label("Imported \(report.totalImported) rows and \(report.filesCopied) files in "
                    + "\(String(format: "%.1f", Double(report.durationMs) / 1000)) s",
                  systemImage: "checkmark.circle.fill")
                .foregroundStyle(SemanticColor.positive)
            Text("From \(report.source)")
                .font(TypeScale.caption)
                .foregroundStyle(SemanticColor.textSecondary)
                .textSelection(.enabled)
            Grid(alignment: .leading, horizontalSpacing: Spacing.l, verticalSpacing: Spacing.xxs) {
                GridRow {
                    Text("Table").fontWeight(.medium)
                    Text("Source").fontWeight(.medium).gridColumnAlignment(.trailing)
                    Text("Imported").fontWeight(.medium).gridColumnAlignment(.trailing)
                }
                ForEach(report.sortedTables, id: \.name) { row in
                    GridRow {
                        Text(row.name).font(TypeScale.monoSmall)
                        Text("\(row.count.source)").monospacedDigit()
                        Text("\(row.count.imported)").monospacedDigit()
                            .foregroundStyle(row.count.imported == row.count.source
                                             ? SemanticColor.textPrimary : SemanticColor.warning)
                    }
                }
            }
            .font(TypeScale.secondary)
            if !report.warnings.isEmpty || !report.filesMissing.isEmpty {
                DisclosureGroup("\(report.warnings.count) warnings, \(report.filesMissing.count) missing files") {
                    VStack(alignment: .leading, spacing: Spacing.xxs) {
                        ForEach(report.warnings + report.filesMissing.map { "missing: \($0)" }, id: \.self) {
                            Text($0).font(TypeScale.monoSmall).textSelection(.enabled)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .foregroundStyle(SemanticColor.warning)
            }
        }
        .padding(Spacing.m)
        .background(SemanticColor.background, in: RoundedRectangle(cornerRadius: Radius.card))
    }
}

#Preview("Data card") {
    DataCard()
        .environment(\.core, PreviewCore())
        .padding()
        .frame(width: 760)
}

#Preview("Import report") {
    ImportReportView(report: try! DjangoImportReport.decode(Fixtures.djangoImportReportJSON))
        .padding()
        .frame(width: 600)
}
