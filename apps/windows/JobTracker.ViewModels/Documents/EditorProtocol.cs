using System.Text.Json;

namespace JobTracker.ViewModels.Documents;

/// <summary>What the editor page (<c>JobTracker.App/Web/DocumentEditor.html</c>) posts to the app.</summary>
public enum EditorMessageType
{
    /// <summary>The page loaded and <c>window.editor</c> exists: queued commands can go.</summary>
    Ready,
    /// <summary>The text differs (or no longer differs) from the saved baseline. <see cref="EditorMessage.Dirty"/>.</summary>
    Dirty,
    /// <summary>The cursor moved to another line. <see cref="EditorMessage.Line"/>.</summary>
    Cursor,
    /// <summary>Ctrl+S in the editor.</summary>
    Save,
    /// <summary>Ctrl+B in the editor.</summary>
    Compile,
    /// <summary>Ctrl+W in the editor.</summary>
    Close,
    /// <summary>The answer to a request (<c>getText</c>, <c>replaceFirst</c>): <see cref="EditorMessage.Id"/> and a value.</summary>
    Result,
    /// <summary>A script error in the page. <see cref="EditorMessage.Text"/>.</summary>
    Error,
}

/// <summary>A validated message from the editor page.</summary>
public sealed record EditorMessage(EditorMessageType Type)
{
    public bool Dirty { get; init; }
    public int Line { get; init; }
    public int Id { get; init; }
    /// <summary>A string result (<c>getText</c>) or the error text.</summary>
    public string? Text { get; init; }
    /// <summary>A boolean result (<c>replaceFirst</c>).</summary>
    public bool? Flag { get; init; }
}

/// <summary>
/// The JSON both sides exchange over WebView2 (<c>chrome.webview.postMessage</c> / <c>PostWebMessageAsJson</c>).
/// Same protocol as the macOS bridge, as messages instead of direct calls:
/// <code>
/// page -> app  {type: "ready"} | {type: "dirty", dirty} | {type: "cursor", line} | {type: "save"} | {type: "compile"}
///              {type: "close"} | {type: "result", id, value} | {type: "error", message}
/// app -> page  {cmd: "setText", text, latex}      new document, clean, history reset
///              {cmd: "markSaved", text}           the saved text becomes the clean baseline
///              {cmd: "setErrorLines", lines: [n]} red background on those lines
///              {cmd: "goToLine", line}            select and scroll to line n, focus
///              {cmd: "focus"}
///              {cmd: "getText", id}               answered by {type: "result", id, value: text}
///              {cmd: "replaceFirst", id, find, replacement}   answered with value true/false
/// </code>
/// Everything that arrives is validated here: a malformed message is rejected with a reason, never half-applied.
/// </summary>
public static class EditorProtocol
{
    /// <summary>Messages larger than this are rejected (a CV is a few KB; this leaves room for long letters).</summary>
    public const int MaxMessageLength = 8 * 1024 * 1024;

    public static string SetText(string text, bool latex) => Encode(new { cmd = "setText", text, latex });
    public static string MarkSaved(string text) => Encode(new { cmd = "markSaved", text });
    public static string SetErrorLines(IEnumerable<int> lines) =>
        Encode(new { cmd = "setErrorLines", lines = lines.Where(l => l >= 1).Distinct().Order().ToArray() });
    public static string GoToLine(int line) => Encode(new { cmd = "goToLine", line });
    public static string Focus() => Encode(new { cmd = "focus" });
    public static string GetText(int id) => Encode(new { cmd = "getText", id });
    public static string ReplaceFirst(int id, string find, string replacement) =>
        Encode(new { cmd = "replaceFirst", id, find, replacement });

    private static string Encode<T>(T value) => JsonSerializer.Serialize(value);

    /// <summary>Decode and validate a message from the page. Null with <paramref name="problem"/> set when it is not a valid message.</summary>
    public static EditorMessage? Decode(string? json, out string? problem)
    {
        problem = null;
        if (string.IsNullOrEmpty(json))
        {
            problem = "empty message";
            return null;
        }
        if (json.Length > MaxMessageLength)
        {
            problem = $"message too large ({json.Length} characters)";
            return null;
        }
        try
        {
            using var document = JsonDocument.Parse(json);
            var root = document.RootElement;
            if (root.ValueKind != JsonValueKind.Object)
            {
                problem = "not a JSON object";
                return null;
            }
            if (!root.TryGetProperty("type", out var typeElement) || typeElement.ValueKind != JsonValueKind.String)
            {
                problem = "no \"type\"";
                return null;
            }
            var type = typeElement.GetString();
            switch (type)
            {
                case "ready":
                    return new EditorMessage(EditorMessageType.Ready);
                case "save":
                    return new EditorMessage(EditorMessageType.Save);
                case "compile":
                    return new EditorMessage(EditorMessageType.Compile);
                case "close":
                    return new EditorMessage(EditorMessageType.Close);
                case "dirty":
                    if (!TryBool(root, "dirty", out var dirty))
                    {
                        problem = "dirty: \"dirty\" is not a boolean";
                        return null;
                    }
                    return new EditorMessage(EditorMessageType.Dirty) { Dirty = dirty };
                case "cursor":
                    if (!TryInt(root, "line", out var line) || line < 1)
                    {
                        problem = "cursor: \"line\" is not a line number";
                        return null;
                    }
                    return new EditorMessage(EditorMessageType.Cursor) { Line = line };
                case "result":
                    if (!TryInt(root, "id", out var id) || id < 1)
                    {
                        problem = "result: \"id\" is missing";
                        return null;
                    }
                    if (!root.TryGetProperty("value", out var value))
                    {
                        problem = "result: \"value\" is missing";
                        return null;
                    }
                    return value.ValueKind switch
                    {
                        JsonValueKind.String => new EditorMessage(EditorMessageType.Result) { Id = id, Text = value.GetString() },
                        JsonValueKind.True or JsonValueKind.False => new EditorMessage(EditorMessageType.Result) { Id = id, Flag = value.GetBoolean() },
                        // A request the page could not answer (e.g. it threw): the requester gets nothing.
                        JsonValueKind.Null => new EditorMessage(EditorMessageType.Result) { Id = id },
                        _ => Reject(out problem, "result: \"value\" is neither text nor a boolean"),
                    };
                case "error":
                    var message = root.TryGetProperty("message", out var m) && m.ValueKind == JsonValueKind.String ? m.GetString() : null;
                    return new EditorMessage(EditorMessageType.Error) { Text = string.IsNullOrWhiteSpace(message) ? "unknown script error" : message };
                default:
                    problem = $"unknown type \"{type}\"";
                    return null;
            }
        }
        catch (JsonException e)
        {
            problem = "invalid JSON: " + e.Message;
            return null;
        }
    }

    private static EditorMessage? Reject(out string? problem, string reason)
    {
        problem = reason;
        return null;
    }

    private static bool TryBool(JsonElement root, string name, out bool value)
    {
        value = false;
        if (!root.TryGetProperty(name, out var element)) return false;
        if (element.ValueKind is not (JsonValueKind.True or JsonValueKind.False)) return false;
        value = element.GetBoolean();
        return true;
    }

    private static bool TryInt(JsonElement root, string name, out int value)
    {
        value = 0;
        return root.TryGetProperty(name, out var element) && element.ValueKind == JsonValueKind.Number && element.TryGetInt32(out value);
    }
}
