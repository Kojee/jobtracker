using JobTrackerCore;

namespace JobTracker;

public static class CoreExtensions
{
    /// <summary><c>http://127.0.0.1:&lt;port&gt;</c>, the base of the extension API and <c>/health</c>.</summary>
    public static string BaseUrl(this ServerStatus status) => $"http://127.0.0.1:{status.port}";
}
