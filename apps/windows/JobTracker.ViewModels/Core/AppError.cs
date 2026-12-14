using JobTrackerCore;

namespace JobTracker;

public enum AppErrorKind
{
    /// <summary>The record no longer exists (deleted elsewhere, e.g. by an agent through MCP).</summary>
    NotFound,
    /// <summary>The input was rejected (bad date, unknown status...). The message says which field.</summary>
    Invalid,
    /// <summary>Anything else from the core: database, filesystem, LaTeX, server.</summary>
    Failed,
    /// <summary>The core is not open (still starting, or it failed to open).</summary>
    Unavailable,
}

/// <summary>A user-facing error. Every failure that crosses <see cref="ICoreClient"/> arrives as one of these.</summary>
public sealed class AppError : Exception
{
    public AppErrorKind Kind { get; }

    public AppError(AppErrorKind kind, string message, Exception? inner = null) : base(message, inner)
    {
        Kind = kind;
    }

    /// <summary>Map any exception: core errors keep their kind, everything else (including a Rust panic) is Failed.</summary>
    public static AppError From(Exception error) => error switch
    {
        AppError e => e,
        AggregateException { InnerExceptions.Count: 1 } e => From(e.InnerExceptions[0]),
        CoreException.NotFound e => new AppError(AppErrorKind.NotFound, e.Message, e),
        CoreException.Invalid e => new AppError(AppErrorKind.Invalid, e.Message, e),
        CoreException.Failed e => new AppError(AppErrorKind.Failed, e.Message, e),
        _ => new AppError(AppErrorKind.Failed, error.Message, error),
    };

    public static AppError Unavailable(string message = "The job tracker core is not open.") =>
        new(AppErrorKind.Unavailable, message);

    public string Title => Kind switch
    {
        AppErrorKind.NotFound => "Not found",
        AppErrorKind.Invalid => "Invalid input",
        AppErrorKind.Unavailable => "Not available",
        _ => "Something went wrong",
    };
}
