namespace JobTracker;

/// <summary>
/// A small append-only log file (<c>%LOCALAPPDATA%\JobTracker\logs\jobtracker.log</c>) for what the user cannot see:
/// start-up steps, unhandled exceptions, failed background work. Not for routine tracing.
/// </summary>
public static class AppLog
{
    private static readonly object Gate = new();

    public static string Directory { get; set; } = Path.Combine(DataDirectory.Default, "logs");
    public static string FilePath => Path.Combine(Directory, "jobtracker.log");

    public static void Info(string message) => Write("INFO", message);
    public static void Error(string message, Exception? error = null) =>
        Write("ERROR", error is null ? message : $"{message}: {error}");

    private static void Write(string level, string message)
    {
        try
        {
            lock (Gate)
            {
                System.IO.Directory.CreateDirectory(Directory);
                var file = new FileInfo(FilePath);
                // One generation is enough: start over past 1 MB, keeping the previous file.
                if (file.Exists && file.Length > 1_000_000) file.MoveTo(FilePath + ".1", overwrite: true);
                File.AppendAllText(FilePath, $"{DateTimeOffset.Now:yyyy-MM-dd HH:mm:ss.fff zzz} {level} {message}{Environment.NewLine}");
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            // Logging must never take the app down.
        }
    }
}
