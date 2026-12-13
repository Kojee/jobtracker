using System.Text.Json;
using JobTrackerCore;

namespace JobTracker.ViewModels.Documents;

/// <summary>
/// One entry of <c>DocumentRow.errorsJson</c>: <c>[{"line": 12, "message": "Undefined control sequence."}]</c>
/// (<c>line</c> may be null when Tectonic did not name one).
/// </summary>
public sealed record CompileError(int? Line, string Message)
{
    public string Label => Line is { } line ? $"line {line}" : "error";

    /// <summary>Lenient decode: an empty or malformed string gives no errors rather than failing the editor.</summary>
    public static IReadOnlyList<CompileError> DecodeList(string? json)
    {
        if (string.IsNullOrWhiteSpace(json)) return [];
        try
        {
            using var document = JsonDocument.Parse(json);
            if (document.RootElement.ValueKind != JsonValueKind.Array) return [];
            var errors = new List<CompileError>();
            foreach (var item in document.RootElement.EnumerateArray())
            {
                if (item.ValueKind != JsonValueKind.Object) return [];
                if (!item.TryGetProperty("message", out var message) || message.ValueKind != JsonValueKind.String) return [];
                int? line = item.TryGetProperty("line", out var l) && l.ValueKind == JsonValueKind.Number && l.TryGetInt32(out var n)
                    ? n
                    : null;
                errors.Add(new CompileError(line, message.GetString() ?? ""));
            }
            return errors;
        }
        catch (JsonException)
        {
            return [];
        }
    }
}

/// <summary><c>DocumentRow.kind</c> and <c>status</c> strings (types::domain <c>DocumentKind</c>, <c>DocumentStatus</c>).</summary>
public static class DocumentNames
{
    public const string Cv = "cv";
    public const string CoverLetter = "cover_letter";

    public const string StatusOk = "ok";
    public const string StatusError = "error";
    public const string StatusNever = "never";

    public static bool IsCv(this DocumentRow row) => row.kind == Cv;

    public static IReadOnlyList<CompileError> Errors(this DocumentRow row) => CompileError.DecodeList(row.errorsJson);

    /// <summary>The badge of a <c>DocumentStatus</c> string: never, ok, error.</summary>
    public static StatusStyle StatusStyle(string status, bool compiling = false)
    {
        if (compiling) return new("Compiling…", StatusTone.Progress);
        return status switch
        {
            StatusOk => new("Compiled", StatusTone.Positive),
            StatusError => new("Compile error", StatusTone.Negative),
            _ => new("Not compiled", StatusTone.Muted),
        };
    }

    /// <summary>The window title: "Base CV", "Cover letter · Acme — Engineer", or the kind alone.</summary>
    public static string Title(DocumentRow doc, PositionRow? position)
    {
        var kind = doc.IsCv() ? "CV" : "Cover letter";
        if (doc.isBase) return $"Base {kind}";
        return position is null ? kind : $"{kind} · {position.companyName} — {position.title}";
    }
}
