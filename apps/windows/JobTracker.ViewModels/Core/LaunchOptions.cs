namespace JobTracker;

/// <summary>
/// Launch options from the command line and the environment (the command line wins). Besides the data folder
/// they are development aids, so scripts and agents can check a screen without driving the UI:
/// <list type="bullet">
/// <item><c>--data-dir DIR</c> / <c>JOBTRACKER_DATA_DIR</c>: the data folder for this run;</item>
/// <item><c>--section NAME</c> / <c>JOBTRACKER_SECTION</c>: the page to open (positions, apply, companies, ...);</item>
/// <item><c>--snapshot FILE.png</c> / <c>JOBTRACKER_SNAPSHOT</c>: render the window into that PNG once the page had
/// <c>--snapshot-delay SECONDS</c> / <c>JOBTRACKER_SNAPSHOT_DELAY</c> (default 3) to load;</item>
/// <item><c>--quit</c> / <c>JOBTRACKER_SNAPSHOT_QUIT=1</c>: exit after the snapshot;</item>
/// <item><c>--no-server</c> / <c>JOBTRACKER_NO_SERVER=1</c>: do not start the local server.</item>
/// </list>
/// </summary>
public sealed record LaunchOptions
{
    public string? DataDirectory { get; init; }
    public string? Section { get; init; }
    public string? SnapshotPath { get; init; }
    public double SnapshotDelaySeconds { get; init; } = 3;
    public bool QuitAfterSnapshot { get; init; }
    public bool NoServer { get; init; }
    /// <summary>Open the editor of this document id at launch (development aid, like <c>--section</c>).</summary>
    public long? Document { get; init; }
    /// <summary>
    /// Page-specific: a sub-state to show right after the page loads, so a script can screenshot it
    /// (<c>--detail</c> / <c>JOBTRACKER_DETAIL</c>). Each page documents its values; unknown values are ignored.
    /// </summary>
    public string? Detail { get; init; }

    public static LaunchOptions Parse(IReadOnlyList<string> args, Func<string, string?>? environment = null)
    {
        environment ??= Environment.GetEnvironmentVariable;
        string? Env(string name) => environment(name) is { Length: > 0 } v ? v : null;

        var values = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        var flags = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        for (var i = 0; i < args.Count; i++)
        {
            var arg = args[i];
            if (!arg.StartsWith("--")) continue;
            var eq = arg.IndexOf('=');
            if (eq > 0) values[arg[2..eq]] = arg[(eq + 1)..];
            else if (arg is "--quit" or "--no-server") flags.Add(arg[2..]);
            else if (i + 1 < args.Count && !args[i + 1].StartsWith("--")) values[arg[2..]] = args[++i];
            else flags.Add(arg[2..]);
        }
        string? Value(string option, string env) => values.TryGetValue(option, out var v) && v.Length > 0 ? v : Env(env);

        var delay = Value("snapshot-delay", "JOBTRACKER_SNAPSHOT_DELAY");
        var document = Value("document", "JOBTRACKER_DOCUMENT");
        return new LaunchOptions
        {
            DataDirectory = Value("data-dir", JobTracker.DataDirectory.OverrideKey),
            Section = Value("section", "JOBTRACKER_SECTION"),
            SnapshotPath = Value("snapshot", "JOBTRACKER_SNAPSHOT"),
            SnapshotDelaySeconds = double.TryParse(delay, System.Globalization.NumberStyles.Float,
                System.Globalization.CultureInfo.InvariantCulture, out var d) && d >= 0 ? d : 3,
            QuitAfterSnapshot = flags.Contains("quit") || Env("JOBTRACKER_SNAPSHOT_QUIT") == "1",
            NoServer = flags.Contains("no-server") || Env("JOBTRACKER_NO_SERVER") == "1",
            Document = long.TryParse(document, out var id) ? id : null,
            Detail = Value("detail", "JOBTRACKER_DETAIL"),
        };
    }
}
