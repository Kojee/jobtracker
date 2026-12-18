namespace JobTracker.ViewModels.Connect;

/// <summary>
/// The Antigravity plugin shipped inside the plugin folder (<c>plugin\antigravity\jobtracker</c>), and its installed
/// copy in <c>%USERPROFILE%\.gemini\config\plugins\jobtracker</c>. Antigravity keeps the token and port in its own
/// settings, not in this folder, so replacing the folder keeps them. Port of the macOS <c>AntigravityPlugin</c>.
/// </summary>
public static class AntigravityPlugin
{
    public static readonly string BundledSubpath = Path.Combine("antigravity", "jobtracker");

    public enum State
    {
        /// <summary>No <c>.gemini</c> folder: Antigravity has never run on this account.</summary>
        NoAntigravity,
        NotInstalled,
        /// <summary>Installed, but its files differ from this app's copy (an older app put it there, or it was edited).</summary>
        Outdated,
        Current,
    }

    public static string Source(string pluginDirectory) => Path.Combine(pluginDirectory, BundledSubpath);

    public static string Destination(string home) => Path.Combine(home, ".gemini", "config", "plugins", "jobtracker");

    public static State Status(string source, string home)
    {
        var destination = Destination(home);
        if (!File.Exists(Path.Combine(destination, "plugin.json")))
            return Directory.Exists(Path.Combine(home, ".gemini")) ? State.NotInstalled : State.NoAntigravity;
        var want = Files(source);
        var have = Files(destination);
        var same = want.Count == have.Count
            && want.All(kv => have.TryGetValue(kv.Key, out var bytes) && bytes.AsSpan().SequenceEqual(kv.Value));
        return same ? State.Current : State.Outdated;
    }

    /// <summary>Replace the installed copy with this app's.</summary>
    public static void Install(string source, string home)
    {
        var destination = Destination(home);
        if (Directory.Exists(destination)) Directory.Delete(destination, recursive: true);
        foreach (var file in Directory.EnumerateFiles(source, "*", SearchOption.AllDirectories))
        {
            var target = Path.Combine(destination, Path.GetRelativePath(source, file));
            Directory.CreateDirectory(Path.GetDirectoryName(target)!);
            File.Copy(file, target, overwrite: true);
        }
    }

    /// <summary>The PowerShell way to do what the card's Install button does.</summary>
    public static string InstallCommand(string pluginDirectory) =>
        "New-Item -ItemType Directory -Force \"$env:USERPROFILE\\.gemini\\config\\plugins\" | Out-Null\n"
        + $"Copy-Item -Recurse -Force {ConnectSnippets.Quote(Source(pluginDirectory))} "
        + "\"$env:USERPROFILE\\.gemini\\config\\plugins\"";

    private static Dictionary<string, byte[]> Files(string root)
    {
        if (!Directory.Exists(root)) return [];
        return Directory.EnumerateFiles(root, "*", SearchOption.AllDirectories)
            .Where(f => Path.GetFileName(f) is not ("desktop.ini" or ".DS_Store"))
            .ToDictionary(f => Path.GetRelativePath(root, f).Replace('\\', '/'), File.ReadAllBytes);
    }
}
