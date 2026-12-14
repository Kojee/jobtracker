namespace JobTracker.Tests;

/// <summary>A real core in a throwaway data folder: <c>await using var data = await TempData.OpenAsync();</c></summary>
public sealed class TempData : IAsyncDisposable
{
    public string Directory { get; }
    public CoreClient Core { get; }

    private TempData(string directory)
    {
        Directory = directory;
        Core = new CoreClient(directory);
    }

    /// <summary>Opens the core without starting the server (tests must not bind the port).</summary>
    public static async Task<TempData> OpenAsync()
    {
        var data = new TempData(Path.Combine(Path.GetTempPath(), "jobtracker-tests", Guid.NewGuid().ToString("N")));
        await data.Core.BootstrapAsync(startServer: false);
        if (data.Core.OpenError is { } error) throw error;
        return data;
    }

    public ValueTask DisposeAsync()
    {
        Core.Shutdown();
        try
        {
            System.IO.Directory.Delete(Directory, recursive: true);
        }
        catch (IOException)
        {
            // A file still held for a moment on Windows: the temp folder is cleaned up by the system.
        }
        return ValueTask.CompletedTask;
    }
}
