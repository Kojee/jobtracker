namespace JobTracker;

/// <summary>Where the app keeps its database, snapshots, documents and uploads.</summary>
public static class DataDirectory
{
    public const string OverrideKey = "JOBTRACKER_DATA_DIR";

    /// <summary>
    /// <c>--data-dir</c> / <c>JOBTRACKER_DATA_DIR</c> (launch options), else the folder saved in the settings,
    /// else <c>%LOCALAPPDATA%\JobTracker</c>.
    /// </summary>
    public static string Resolve(LaunchOptions options, AppSettings settings)
    {
        if (!string.IsNullOrWhiteSpace(options.DataDirectory)) return Expand(options.DataDirectory);
        if (!string.IsNullOrWhiteSpace(settings.DataDirectory)) return Expand(settings.DataDirectory);
        return Default;
    }

    /// <summary><c>%LOCALAPPDATA%\JobTracker</c> (on macOS and Linux, for development: the local application data folder).</summary>
    public static string Default => Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData, Environment.SpecialFolderOption.Create),
        "JobTracker");

    private static string Expand(string path)
    {
        path = Environment.ExpandEnvironmentVariables(path.Trim());
        if (path == "~" || path.StartsWith("~/") || path.StartsWith("~\\"))
        {
            path = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), path[1..].TrimStart('/', '\\'));
        }
        return Path.GetFullPath(path);
    }
}
