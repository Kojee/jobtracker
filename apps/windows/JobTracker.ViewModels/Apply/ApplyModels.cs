using System.Text.Json;

namespace JobTracker.ViewModels.Apply;

/// <summary>One drafted answer from <c>PositionDetail.prepAnswersJson</c> (<c>[{question, answer}]</c>, written by <c>/prep</c>).</summary>
public sealed record ApplyPrepAnswer(string Question, string Answer)
{
    /// <summary>Lenient: invalid JSON, <c>null</c> or entries missing a field give fewer (or no) answers, never an error.</summary>
    public static IReadOnlyList<ApplyPrepAnswer> DecodeList(string? json)
    {
        if (string.IsNullOrWhiteSpace(json)) return [];
        try
        {
            using var document = JsonDocument.Parse(json);
            if (document.RootElement.ValueKind != JsonValueKind.Array) return [];
            var answers = new List<ApplyPrepAnswer>();
            foreach (var item in document.RootElement.EnumerateArray())
            {
                if (item.ValueKind != JsonValueKind.Object) continue;
                var question = Text(item, "question");
                var answer = Text(item, "answer");
                if (question.Length == 0 && answer.Length == 0) continue;
                answers.Add(new ApplyPrepAnswer(question, answer));
            }
            return answers;
        }
        catch (JsonException)
        {
            return [];
        }
    }

    private static string Text(JsonElement item, string name) =>
        item.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String
            ? value.GetString()!.Trim()
            : "";
}

/// <summary>Document kinds of a position, in display order.</summary>
public enum ApplyDocumentKind
{
    Cv,
    CoverLetter,
}

public static class ApplyDocumentKinds
{
    public static readonly IReadOnlyList<ApplyDocumentKind> All = [ApplyDocumentKind.Cv, ApplyDocumentKind.CoverLetter];

    /// <summary>The core's <c>DocumentKind</c> string: "cv" or "cover_letter".</summary>
    public static string Raw(this ApplyDocumentKind kind) => kind == ApplyDocumentKind.Cv ? "cv" : "cover_letter";

    public static string Label(this ApplyDocumentKind kind) => kind == ApplyDocumentKind.Cv ? "CV" : "Cover letter";
}

public static class ApplyDocumentStatus
{
    /// <summary>Compile status of a document (<c>DocumentStatus</c>: never, ok, error).</summary>
    public static StatusStyle Style(string status) => status switch
    {
        "ok" => new("Compiled", StatusTone.Positive),
        "error" => new("Error", StatusTone.Negative),
        "" or "never" => new("Not compiled", StatusTone.Muted),
        _ => new(StatusStyle.Humanize(status), StatusTone.Muted),
    };
}

public static class ApplySelection
{
    /// <summary>What to select once <paramref name="removed"/> left the queue: the next one, else the previous one, else nothing.</summary>
    public static long? AfterRemoving(long removed, IReadOnlyList<long> ids)
    {
        var index = ids.ToList().IndexOf(removed);
        if (index < 0) return ids.Count > 0 ? ids[0] : null;
        var rest = ids.Where(id => id != removed).ToList();
        if (rest.Count == 0) return null;
        return rest[Math.Min(index, rest.Count - 1)];
    }
}

/// <summary>Match score display (old web UI: green from 70, amber from 45, red below; muted when unscored).</summary>
public static class ApplyScore
{
    public static StatusTone Tone(int? score) => score switch
    {
        null => StatusTone.Muted,
        >= 70 => StatusTone.Positive,
        >= 45 => StatusTone.Attention,
        _ => StatusTone.Negative,
    };

    public static string Text(int? score) => score?.ToString() ?? "–";
}
