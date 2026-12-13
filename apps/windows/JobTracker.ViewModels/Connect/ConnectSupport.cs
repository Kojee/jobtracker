using System.Globalization;
using System.Net.Http;
using System.Text.Json;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;

namespace JobTracker.ViewModels.Connect;

/// <summary>
/// A code block on the Connect screen: what it shows (the token masked unless revealed) and what its copy button puts
/// on the clipboard (always the real values).
/// </summary>
public sealed partial class ConnectSnippet : ObservableObject
{
    private readonly Action<string, string> _copy;

    /// <param name="copy">Called with the text and <paramref name="name"/> when the user copies.</param>
    public ConnectSnippet(string name, Action<string, string> copy)
    {
        Name = name;
        _copy = copy;
    }

    /// <summary>Short name for the "Copied ..." feedback ("the .mcp.json").</summary>
    public string Name { get; }

    [ObservableProperty] public partial string Shown { get; private set; } = "";
    [ObservableProperty] public partial string Caption { get; private set; } = "";

    public string CopyText { get; private set; } = "";

    public void Set(string shown, string copyText, string caption = "")
    {
        CopyText = copyText;
        Shown = shown;
        Caption = caption;
    }

    [RelayCommand]
    private void Copy() => _copy(CopyText, Name);
}

/// <summary>One of the "Other MCP clients" choices.</summary>
public enum McpClient
{
    ClaudeDesktop,
    Cursor,
    Generic,
}

/// <summary><c>GET /health</c> → <c>{"ok": true, "version": "..."}</c> (core/crates/server). No token needed.</summary>
public static class HealthCheck
{
    public readonly record struct Result(bool Ok, string Message);

    private sealed record Response(bool Ok, string? Version);

    public static async Task<Result> RunAsync(HttpClient http, string baseUrl, CancellationToken cancellation = default)
    {
        if (!Uri.TryCreate($"{baseUrl}/health", UriKind.Absolute, out var url))
        {
            return new Result(false, $"Invalid URL {baseUrl}/health");
        }
        var started = DateTimeOffset.UtcNow;
        try
        {
            using var timeout = CancellationTokenSource.CreateLinkedTokenSource(cancellation);
            timeout.CancelAfter(TimeSpan.FromSeconds(3));
            using var response = await http.GetAsync(url, timeout.Token);
            var ms = (int)(DateTimeOffset.UtcNow - started).TotalMilliseconds;
            if ((int)response.StatusCode != 200) return new Result(false, $"HTTP {(int)response.StatusCode} from /health");
            var body = JsonSerializer.Deserialize<Response>(await response.Content.ReadAsStringAsync(timeout.Token),
                new JsonSerializerOptions { PropertyNameCaseInsensitive = true });
            if (body is null) return new Result(false, "Unexpected answer from /health: empty body");
            var version = body.Version is { Length: > 0 } v ? $" · core {v}" : "";
            return body.Ok
                ? new Result(true, $"Healthy{version} · {ms.ToString(CultureInfo.CurrentCulture)} ms")
                : new Result(false, "The server answered ok: false");
        }
        catch (HttpRequestException)
        {
            return new Result(false, $"Nothing is listening on {baseUrl}");
        }
        catch (OperationCanceledException) when (!cancellation.IsCancellationRequested)
        {
            return new Result(false, $"No answer from {baseUrl} within 3 seconds");
        }
        catch (JsonException e)
        {
            return new Result(false, $"Unexpected answer from /health: {e.Message}");
        }
    }
}

/// <summary>The JSON <c>ImportDjangoAsync</c> returns (core/crates/cli/src/import_django.rs <c>run</c>).</summary>
public sealed record DjangoImportReport
{
    public sealed record TableCount
    {
        public int Source { get; init; }
        public int Imported { get; init; }
    }

    public string Source { get; init; } = "";
    public string Target { get; init; } = "";
    public bool Replaced { get; init; }
    public Dictionary<string, TableCount> Tables { get; init; } = [];
    public int FilesCopied { get; init; }
    public List<string> FilesMissing { get; init; } = [];
    public List<string> Warnings { get; init; } = [];
    public long DurationMs { get; init; }

    /// <summary>Null when the text is not a report (then the screen shows it raw).</summary>
    public static DjangoImportReport? TryDecode(string json)
    {
        try
        {
            return JsonSerializer.Deserialize<DjangoImportReport>(json, CoreStats.JsonOptions);
        }
        catch (JsonException)
        {
            return null;
        }
    }

    /// <summary>Tables sorted by name, for display.</summary>
    public IReadOnlyList<ImportTableRow> SortedTables =>
        Tables.OrderBy(t => t.Key, StringComparer.Ordinal)
            .Select(t => new ImportTableRow(t.Key, t.Value.Source, t.Value.Imported))
            .ToList();

    public int TotalImported => Tables.Values.Sum(t => t.Imported);

    /// <summary>"Imported 599 rows and 318 files in 1.8 s".</summary>
    public string Summary => string.Format(CultureInfo.CurrentCulture, "Imported {0} rows and {1} files in {2:0.0} s",
        TotalImported, FilesCopied, DurationMs / 1000.0);

    /// <summary>Warnings, then the missing files.</summary>
    public IReadOnlyList<string> Problems => [.. Warnings, .. FilesMissing.Select(f => $"missing: {f}")];
}

/// <summary>One line of the import report's table.</summary>
public sealed record ImportTableRow(string Name, int Source, int Imported)
{
    public string SourceText => Source.ToString("N0", CultureInfo.CurrentCulture);
    public string ImportedText => Imported.ToString("N0", CultureInfo.CurrentCulture);
    /// <summary>Fewer rows imported than found: the row is highlighted.</summary>
    public bool IsShort => Imported != Source;
}

/// <summary>Facts about the data folder for the Data card.</summary>
public static class DataFolderInfo
{
    public const string DatabaseName = "jobtracker.sqlite3";

    /// <summary>Size of the database with its WAL and shared-memory files; null when the database does not exist.</summary>
    public static long? DatabaseSize(string directory)
    {
        var path = Path.Combine(directory, DatabaseName);
        if (!File.Exists(path)) return null;
        long total = 0;
        foreach (var file in new[] { path, path + "-wal", path + "-shm" })
        {
            try
            {
                var info = new FileInfo(file);
                if (info.Exists) total += info.Length;
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException)
            {
            }
        }
        return total;
    }

    /// <summary>As File Explorer counts: 1 KB = 1024 bytes.</summary>
    public static string FormatSize(long bytes)
    {
        if (bytes < 1024) return string.Format(CultureInfo.CurrentCulture, "{0} bytes", bytes);
        string[] units = ["KB", "MB", "GB", "TB"];
        double value = bytes;
        var unit = -1;
        while (value >= 1024 && unit < units.Length - 1)
        {
            value /= 1024;
            unit++;
        }
        return string.Format(CultureInfo.CurrentCulture, "{0:0.#} {1}", value, units[unit]);
    }
}
