using System.Text.Json;
using JobTracker.ViewModels.Documents;

namespace JobTracker.Tests.Documents;

/// <summary>
/// The page side of <see cref="EditorProtocol"/>, in C#: what <c>Web/DocumentEditor.html</c> does with each
/// command, so channel and view model tests run the real message round trip.
/// </summary>
public sealed class FakeEditorPage
{
    private readonly EditorChannel _channel;
    private string _baseline = "";
    private bool? _lastDirty;

    public FakeEditorPage(EditorChannel channel, bool loadNow = true)
    {
        _channel = channel;
        channel.Send = Receive;
        if (loadNow) Load();
    }

    public string Text { get; private set; } = "";
    public bool Latex { get; private set; } = true;
    public List<int> ErrorLines { get; private set; } = [];
    public int? FocusedLine { get; private set; }
    /// <summary>Every command received, as its <c>cmd</c>.</summary>
    public List<string> Commands { get; } = [];
    /// <summary>When false the page ignores requests (simulates a hung renderer).</summary>
    public bool Answers { get; set; } = true;

    /// <summary>The page finished loading.</summary>
    public void Load() => Post(new { type = "ready" });

    /// <summary>The user typed: the page now holds <paramref name="text"/> and reports dirtiness.</summary>
    public void Type(string text)
    {
        Text = text;
        ReportDirty();
    }

    public void PressSave() => Post(new { type = "save" });
    public void PressCompile() => Post(new { type = "compile" });
    public void MoveCursor(int line) => Post(new { type = "cursor", line });

    private void Receive(string json)
    {
        using var document = JsonDocument.Parse(json);
        var root = document.RootElement;
        var cmd = root.GetProperty("cmd").GetString()!;
        Commands.Add(cmd);
        switch (cmd)
        {
            case "setText":
                Text = root.GetProperty("text").GetString()!;
                Latex = root.GetProperty("latex").GetBoolean();
                _baseline = Text;
                _lastDirty = false;
                Post(new { type = "dirty", dirty = false });
                break;
            case "markSaved":
                _baseline = root.GetProperty("text").GetString()!;
                _lastDirty = null;
                ReportDirty();
                break;
            case "setErrorLines":
                ErrorLines = root.GetProperty("lines").EnumerateArray().Select(e => e.GetInt32()).ToList();
                break;
            case "goToLine":
                FocusedLine = root.GetProperty("line").GetInt32();
                break;
            case "focus":
                break;
            case "getText":
                if (Answers) Post(new { type = "result", id = root.GetProperty("id").GetInt32(), value = Text });
                break;
            case "replaceFirst":
                var find = root.GetProperty("find").GetString()!;
                var at = Text.IndexOf(find, StringComparison.Ordinal);
                if (at >= 0)
                {
                    Text = Text[..at] + root.GetProperty("replacement").GetString() + Text[(at + find.Length)..];
                    ReportDirty();
                }
                if (Answers) Post(new { type = "result", id = root.GetProperty("id").GetInt32(), value = at >= 0 });
                break;
            default:
                throw new InvalidOperationException("unknown command " + cmd);
        }
    }

    private void ReportDirty()
    {
        var dirty = Text != _baseline;
        if (dirty == _lastDirty) return;
        _lastDirty = dirty;
        Post(new { type = "dirty", dirty });
    }

    private void Post(object message) => _channel.Receive(JsonSerializer.Serialize(message));
}
