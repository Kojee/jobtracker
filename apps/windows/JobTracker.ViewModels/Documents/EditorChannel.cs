namespace JobTracker.ViewModels.Documents;

/// <summary>The source editor as the view model sees it (the CodeMirror page, or a fake in tests).</summary>
public interface ISourceEditor
{
    /// <summary>The page reports whether its text differs from the saved baseline.</summary>
    event Action<bool>? DirtyChanged;
    event Action<int>? CursorLineChanged;
    /// <summary>Ctrl+S / Ctrl+B / Ctrl+W pressed inside the page (the window's own shortcuts do not see those keys).</summary>
    event Action? SaveRequested;
    event Action? CompileRequested;
    event Action? CloseRequested;
    /// <summary>Something went wrong talking to the page; the text says what (shown to the user).</summary>
    event Action<string>? ProblemReported;

    bool IsReady { get; }

    void SetText(string text, bool latex);
    void MarkSaved(string text);
    void SetErrorLines(IReadOnlyList<int> lines);
    void GoToLine(int line);
    void Focus();

    /// <summary>The editor's current text; null when the page did not answer (do not save then: edits would be lost).</summary>
    Task<string?> CurrentTextAsync();

    /// <summary>Replace the first occurrence of <paramref name="find"/>, as an undoable edit. False when not found or not ready.</summary>
    Task<bool> ReplaceFirstAsync(string find, string replacement);
}

/// <summary>
/// <see cref="ISourceEditor"/> over a JSON message channel (<see cref="EditorProtocol"/>). The window wires it to
/// WebView2: <see cref="Send"/> posts with <c>PostWebMessageAsJson</c>, <c>WebMessageReceived</c> calls
/// <see cref="Receive"/>. Commands sent before the page reports <c>ready</c> are queued and replayed; after a page
/// reload (renderer crash) the last document is sent again. Call everything on the UI thread.
/// </summary>
public sealed class EditorChannel : ISourceEditor
{
    private readonly List<string> _pending = [];
    private readonly Dictionary<int, TaskCompletionSource<EditorMessage?>> _requests = [];
    private readonly TimeSpan _timeout;
    private Action<string>? _send;
    private int _nextId;
    private bool _everReady;
    private bool _queuedSetText;
    private string? _lastText;
    private bool _lastLatex = true;
    private IReadOnlyList<int> _lastErrorLines = [];

    public EditorChannel(TimeSpan? requestTimeout = null)
    {
        _timeout = requestTimeout ?? TimeSpan.FromSeconds(5);
    }

    public event Action<bool>? DirtyChanged;
    public event Action<int>? CursorLineChanged;
    public event Action? SaveRequested;
    public event Action? CompileRequested;
    public event Action? CloseRequested;
    public event Action<string>? ProblemReported;

    public bool IsReady { get; private set; }

    /// <summary>How to post a JSON message to the page. Null while there is no page (messages queue).</summary>
    public Action<string>? Send
    {
        get => _send;
        set
        {
            _send = value;
            if (value is null) IsReady = false;
        }
    }

    /// <summary>Messages waiting for the page to be ready (for tests and diagnostics).</summary>
    public int PendingCount => _pending.Count;

    public void SetText(string text, bool latex)
    {
        _lastText = text;
        _lastLatex = latex;
        // Only the latest document matters: drop queued commands that referred to the previous one.
        if (!IsReady)
        {
            _pending.Clear();
            _queuedSetText = true;
        }
        Post(EditorProtocol.SetText(text, latex));
    }

    public void MarkSaved(string text)
    {
        _lastText = text;
        Post(EditorProtocol.MarkSaved(text));
    }

    public void SetErrorLines(IReadOnlyList<int> lines)
    {
        _lastErrorLines = lines.ToArray();
        Post(EditorProtocol.SetErrorLines(lines));
    }

    public void GoToLine(int line)
    {
        if (line >= 1) Post(EditorProtocol.GoToLine(line));
    }

    public void Focus() => Post(EditorProtocol.Focus());

    public async Task<string?> CurrentTextAsync()
    {
        // Before the page is ready nobody could type: the text is what was last handed over.
        if (!IsReady) return _lastText;
        var answer = await RequestAsync(id => EditorProtocol.GetText(id), "read the editor text");
        return answer?.Text;
    }

    public async Task<bool> ReplaceFirstAsync(string find, string replacement)
    {
        if (!IsReady) return false;
        var answer = await RequestAsync(id => EditorProtocol.ReplaceFirst(id, find, replacement), "edit the text");
        return answer?.Flag == true;
    }

    /// <summary>A message from the page (<c>WebMessageReceived</c>'s JSON). Invalid messages are logged and ignored.</summary>
    public void Receive(string? json)
    {
        var message = EditorProtocol.Decode(json, out var problem);
        if (message is null)
        {
            AppLog.Error($"document editor: ignored a message from the page ({problem})");
            return;
        }
        switch (message.Type)
        {
            case EditorMessageType.Ready:
                OnReady();
                break;
            case EditorMessageType.Dirty:
                DirtyChanged?.Invoke(message.Dirty);
                break;
            case EditorMessageType.Cursor:
                CursorLineChanged?.Invoke(message.Line);
                break;
            case EditorMessageType.Save:
                SaveRequested?.Invoke();
                break;
            case EditorMessageType.Compile:
                CompileRequested?.Invoke();
                break;
            case EditorMessageType.Close:
                CloseRequested?.Invoke();
                break;
            case EditorMessageType.Result:
                if (_requests.Remove(message.Id, out var request)) request.TrySetResult(message);
                else AppLog.Error($"document editor: result for unknown request {message.Id}");
                break;
            case EditorMessageType.Error:
                AppLog.Error($"document editor page: {message.Text}");
                // Before `ready` a script error means the editor did not start: say so. Later ones are logged only.
                if (!IsReady) ProblemReported?.Invoke($"The source editor failed to start: {message.Text}");
                break;
        }
    }

    /// <summary>
    /// The page is (re)loading (first navigation, reload, renderer crash): queue again until the next <c>ready</c>.
    /// What is already queued stays queued (the first navigation usually starts after the document was handed over).
    /// </summary>
    public void PageWillReload()
    {
        IsReady = false;
        CancelRequests();
    }

    /// <summary>The page could not be shown at all (WebView2 missing, load failed).</summary>
    public void ReportFailure(string message)
    {
        AppLog.Error($"document editor: {message}");
        IsReady = false;
        CancelRequests();
        ProblemReported?.Invoke(message);
    }

    private void OnReady()
    {
        var reload = _everReady;
        _everReady = true;
        IsReady = true;
        var queued = _pending.ToList();
        _pending.Clear();
        // After a reload the page is empty: hand it the document again (unless a newer one is already queued).
        if (reload && !_queuedSetText && _lastText is not null)
        {
            SendNow(EditorProtocol.SetText(_lastText, _lastLatex));
            if (_lastErrorLines.Count > 0) SendNow(EditorProtocol.SetErrorLines(_lastErrorLines));
        }
        _queuedSetText = false;
        foreach (var json in queued) SendNow(json);
    }

    private void Post(string json)
    {
        if (!IsReady || _send is null)
        {
            _pending.Add(json);
            return;
        }
        SendNow(json);
    }

    private void SendNow(string json)
    {
        try
        {
            _send?.Invoke(json);
        }
        catch (Exception e)
        {
            // The web view is gone or broken (e.g. closed while a save was running).
            AppLog.Error("document editor: posting to the page failed", e);
        }
    }

    private async Task<EditorMessage?> RequestAsync(Func<int, string> build, string what)
    {
        var id = ++_nextId;
        var request = new TaskCompletionSource<EditorMessage?>(TaskCreationOptions.RunContinuationsAsynchronously);
        _requests[id] = request;
        SendNow(build(id));
        var finished = await Task.WhenAny(request.Task, Task.Delay(_timeout));
        if (finished != request.Task)
        {
            _requests.Remove(id);
            var message = $"The source editor did not answer (could not {what}).";
            AppLog.Error("document editor: " + message);
            ProblemReported?.Invoke(message);
            return null;
        }
        return await request.Task;
    }

    private void CancelRequests()
    {
        foreach (var request in _requests.Values) request.TrySetResult(null);
        _requests.Clear();
    }
}
