using System.Text.Json;

namespace JobTracker;

/// <summary>
/// The few preferences that are the app's own and not the core's (the port and token live in the database).
/// Stored as JSON next to the default data folder, so they are found before the data folder is known.
/// </summary>
public sealed class AppSettings
{
    /// <summary>Start the local extension/MCP server when the app launches.</summary>
    public bool LaunchServerAtStartup { get; set; } = true;

    /// <summary>A data folder chosen in Settings; empty means the default. Takes effect at the next launch.</summary>
    public string DataDirectory { get; set; } = "";

    /// <summary>Last selected page (a <see cref="AppPage"/> key), restored at launch.</summary>
    public string LastPage { get; set; } = "";

    /// <summary>The user ticked "my agent is connected" in the guide: the app cannot see an agent until it writes something.</summary>
    public bool GuideAgentConfirmed { get; set; }

    public int WindowWidth { get; set; }
    public int WindowHeight { get; set; }

    private string? _path;

    public static string DefaultPath => Path.Combine(JobTracker.DataDirectory.Default, "settings.json");

    private static readonly JsonSerializerOptions Options = new() { WriteIndented = true };

    /// <summary>Read the settings; a missing or unreadable file gives the defaults.</summary>
    public static AppSettings Load(string? path = null)
    {
        path ??= DefaultPath;
        AppSettings? settings = null;
        try
        {
            if (File.Exists(path)) settings = JsonSerializer.Deserialize<AppSettings>(File.ReadAllText(path), Options);
        }
        catch (Exception e) when (e is IOException or JsonException or UnauthorizedAccessException)
        {
            // Fall through to the defaults: a broken settings file must not stop the app from opening.
        }
        settings ??= new AppSettings();
        settings._path = path;
        return settings;
    }

    /// <summary>Write the settings back. Failures are swallowed: preferences are not worth an error banner.</summary>
    public void Save()
    {
        var path = _path ?? DefaultPath;
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            var tmp = path + ".tmp";
            File.WriteAllText(tmp, JsonSerializer.Serialize(this, Options));
            File.Move(tmp, path, overwrite: true);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
        }
    }
}
