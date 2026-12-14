using System.Runtime.InteropServices;
using System.Text;

namespace JobTracker.UI;

/// <summary>What the app sets up around the core before opening it: bundled Tectonic, its cache, the plugin copy.</summary>
public static class AppEnvironment
{
    /// <summary>True when running with package identity (installed from the MSIX).</summary>
    public static bool IsPackaged { get; } = DetectPackaged();

    /// <summary>
    /// Point the core at the Tectonic that ships with the app (the core reads <c>JOBTRACKER_TECTONIC</c>, and
    /// Tectonic reads <c>TECTONIC_CACHE_DIR</c>; the child process inherits both), seed its package cache on first
    /// run, and refresh the stable copies of the Claude Code plugin and the browser extension (the install folder's
    /// path changes with every update; the agent and the browser need one that does not).
    /// </summary>
    public static AppInfo Prepare(AppInfo info)
    {
        var app = info.AppDirectory;
        string? tectonic = null;
        var bundled = Path.Combine(app, "tectonic", "tectonic.exe");
        if (string.IsNullOrEmpty(Environment.GetEnvironmentVariable("JOBTRACKER_TECTONIC")) && File.Exists(bundled))
        {
            tectonic = bundled;
            Environment.SetEnvironmentVariable("JOBTRACKER_TECTONIC", bundled);
            // The install folder is read-only, and Tectonic adds to its cache when a document needs a new package:
            // keep the cache in the data area, seeded from the one that ships with the app.
            var cache = Path.Combine(DataDirectory.Default, "tectonic-cache");
            // (One zip, not loose files: the cache's file names are URL-encoded, which MSIX packaging cannot carry.)
            var seed = Path.Combine(app, "tectonic", "cache.zip");
            if (File.Exists(seed)) BundledFolder.SyncZip(seed, cache, $"{info.Version}-{new FileInfo(seed).Length}");
            Directory.CreateDirectory(cache);
            if (string.IsNullOrEmpty(Environment.GetEnvironmentVariable("TECTONIC_CACHE_DIR")))
            {
                Environment.SetEnvironmentVariable("TECTONIC_CACHE_DIR", cache);
            }
            AppLog.Info($"tectonic: {bundled}, cache {cache}");
        }

        var plugin = BundledFolder.Sync(Path.Combine(app, "plugin"), AppInfo.DefaultPluginDirectory, info.Version);
        var extension = BundledFolder.Sync(Path.Combine(app, "extension"), AppInfo.DefaultExtensionDirectory, info.Version);
        return info with { PluginDirectory = plugin, ExtensionDirectory = extension, TectonicPath = tectonic };
    }

    private static bool DetectPackaged()
    {
        const int APPMODEL_ERROR_NO_PACKAGE = 15700;
        var length = 0;
        return GetCurrentPackageFullName(ref length, null) != APPMODEL_ERROR_NO_PACKAGE;
    }

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetCurrentPackageFullName(ref int packageFullNameLength, StringBuilder? packageFullName);
}
