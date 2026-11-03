using JobTrackerCore;

// Deliberately inside a JobTracker.* namespace, like the WinUI app will be (see uniffi.toml on the collision).
namespace JobTracker.App;

static class Program
{
    static void Main()
    {
        Console.WriteLine($"CoreVersion() = {JobtrackerFfiMethods.CoreVersion()}");

        var dir = Path.Combine(Path.GetTempPath(), $"jobtracker-spike-{Guid.NewGuid()}");
        using var core = Core.Open(dir); // Core is IDisposable: Dispose frees the Rust Arc.
        Console.WriteLine($"Core.Open(\"{dir}\") -> {core}");
        Console.WriteLine("data dir now contains: " +
            string.Join(", ", Directory.GetFiles(dir).Select(Path.GetFileName).OrderBy(n => n)));

        // Stub call (package 14): the Rust panic surfaces as a C# exception instead of aborting the process.
        try
        {
            core.ListCompanies();
        }
        catch (Exception e)
        {
            Console.WriteLine($"ListCompanies() stub -> {e.GetType().Name}: {e.Message}");
        }

        // A typed error from Rust: CoreException.Failed (flat error, message only).
        try
        {
            Core.Open("/dev/null/not-a-dir");
        }
        catch (CoreException e)
        {
            Console.WriteLine($"Core.Open(bad path) -> {e.GetType().FullName}: {e.Message}");
        }
    }
}
