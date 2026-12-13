namespace JobTracker;

/// <summary>Facts about the running app that view models show or need: where it is installed and what ships with it.</summary>
public sealed record AppInfo
{
    /// <summary>App version, e.g. "0.1.0".</summary>
    public string Version { get; init; } = "0.0.0";
    /// <summary>The folder holding JobTracker.exe.</summary>
    public string AppDirectory { get; init; } = AppContext.BaseDirectory;
    /// <summary>True when installed from the MSIX package (false for a plain build folder).</summary>
    public bool IsPackaged { get; init; }
    /// <summary>
    /// The Claude Code plugin folder to give to <c>claude plugin marketplace add</c>: a copy of the bundled plugin
    /// kept at a path that stays the same across app updates. Null when the app has none.
    /// </summary>
    public string? PluginDirectory { get; init; }
    /// <summary>
    /// The browser extension folder to pick with "Load unpacked": a copy of the bundled extension at a stable path.
    /// Null when the app has none.
    /// </summary>
    public string? ExtensionDirectory { get; init; }
    /// <summary>The bundled Tectonic binary, when the app ships one.</summary>
    public string? TectonicPath { get; init; }

    /// <summary>Stable location of the plugin copy: <c>%LOCALAPPDATA%\JobTracker\plugin</c>.</summary>
    public static string DefaultPluginDirectory => Path.Combine(DataDirectory.Default, "plugin");

    /// <summary>Stable location of the extension copy: <c>%LOCALAPPDATA%\JobTracker\extension</c>.</summary>
    public static string DefaultExtensionDirectory => Path.Combine(DataDirectory.Default, "extension");
}

/// <summary>Keeps a copy of a folder that ships with the app (read-only, path changes with every update) at a stable path.</summary>
public static class BundledFolder
{
    private const string Marker = ".jobtracker-version";

    /// <summary>
    /// Mirror <paramref name="source"/> into <paramref name="destination"/> when the stamp differs (first run, or a
    /// new app version). Returns the destination, or null when the source does not exist or the copy failed.
    /// With <paramref name="keepExisting"/>, files already there are left alone (a cache the user has added to).
    /// </summary>
    public static string? Sync(string source, string destination, string stamp, bool keepExisting = false)
    {
        if (!Directory.Exists(source)) return null;
        var marker = Path.Combine(destination, Marker);
        try
        {
            if (File.Exists(marker) && File.ReadAllText(marker).Trim() == stamp) return destination;
            if (!keepExisting && Directory.Exists(destination)) Directory.Delete(destination, recursive: true);
            foreach (var file in Directory.EnumerateFiles(source, "*", SearchOption.AllDirectories))
            {
                var target = Path.Combine(destination, Path.GetRelativePath(source, file));
                if (keepExisting && File.Exists(target)) continue;
                Directory.CreateDirectory(Path.GetDirectoryName(target)!);
                File.Copy(file, target, overwrite: true);
                // Files copied out of an installed package can be read-only; ours must stay replaceable.
                File.SetAttributes(target, File.GetAttributes(target) & ~FileAttributes.ReadOnly);
            }
            Directory.CreateDirectory(destination);
            File.WriteAllText(marker, stamp);
            return destination;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            AppLog.Error($"copying {source} to {destination} failed", e);
            return null;
        }
    }

    /// <summary>
    /// Unpack a zip that ships with the app into <paramref name="destination"/> when the stamp differs, leaving
    /// files that are already there alone (a cache the user's work has added to). Returns the destination, or null
    /// when there is no zip or unpacking failed.
    /// </summary>
    public static string? SyncZip(string zipPath, string destination, string stamp)
    {
        if (!File.Exists(zipPath)) return null;
        var marker = Path.Combine(destination, Marker);
        try
        {
            if (File.Exists(marker) && File.ReadAllText(marker).Trim() == stamp) return destination;
            var root = Path.GetFullPath(destination + Path.DirectorySeparatorChar);
            Directory.CreateDirectory(root);
            using (var zip = System.IO.Compression.ZipFile.OpenRead(zipPath))
            {
                foreach (var entry in zip.Entries)
                {
                    if (entry.FullName.EndsWith('/') || entry.FullName.EndsWith('\\')) continue;
                    var target = Path.GetFullPath(Path.Combine(root, entry.FullName));
                    // Never write outside the destination, whatever the archive says.
                    if (!target.StartsWith(root, StringComparison.OrdinalIgnoreCase) || File.Exists(target)) continue;
                    Directory.CreateDirectory(Path.GetDirectoryName(target)!);
                    using var input = entry.Open();
                    using var output = File.Create(target);
                    input.CopyTo(output);
                }
            }
            File.WriteAllText(marker, stamp);
            return destination;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or InvalidDataException)
        {
            AppLog.Error($"unpacking {zipPath} to {destination} failed", e);
            return null;
        }
    }
}
