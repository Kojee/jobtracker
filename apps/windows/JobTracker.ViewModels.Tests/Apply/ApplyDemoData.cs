using System.Diagnostics;

namespace JobTracker.Tests;

/// <summary>
/// A real core over the fictional demo dataset (<c>jobtracker seed-demo</c>, the CLI next to the test assembly) in a
/// throwaway folder. Used where the data needs state that <see cref="ICoreClient"/> cannot create, such as positions
/// prepared by <c>/prep</c>.
/// </summary>
public sealed class ApplyDemoData : IAsyncDisposable
{
    public string Directory { get; }
    public CoreClient Core { get; }

    private ApplyDemoData(string directory)
    {
        Directory = directory;
        Core = new CoreClient(directory);
    }

    public static async Task<ApplyDemoData> OpenAsync()
    {
        var directory = Path.Combine(Path.GetTempPath(), "jobtracker-tests", Guid.NewGuid().ToString("N"));
        var cli = Path.Combine(AppContext.BaseDirectory, OperatingSystem.IsWindows() ? "jobtracker.exe" : "jobtracker");
        var start = new ProcessStartInfo(cli)
        {
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            UseShellExecute = false,
        };
        foreach (var arg in new[] { "--data-dir", directory, "seed-demo" }) start.ArgumentList.Add(arg);
        using (var process = Process.Start(start) ?? throw new InvalidOperationException($"could not start {cli}"))
        {
            var stderr = process.StandardError.ReadToEndAsync();
            await process.StandardOutput.ReadToEndAsync();
            await process.WaitForExitAsync();
            if (process.ExitCode != 0) throw new InvalidOperationException($"seed-demo failed: {await stderr}");
        }

        var data = new ApplyDemoData(directory);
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
