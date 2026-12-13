using System.Text.Json;
using JobTracker.ViewModels.Documents;

namespace JobTracker.Tests.Documents;

public class EditorProtocolTests
{
    [Theory]
    [InlineData("""{"type":"ready"}""", EditorMessageType.Ready)]
    [InlineData("""{"type":"save"}""", EditorMessageType.Save)]
    [InlineData("""{"type":"compile"}""", EditorMessageType.Compile)]
    [InlineData("""{"type":"close","extra":1}""", EditorMessageType.Close)]
    public void DecodesSimpleMessages(string json, EditorMessageType type)
    {
        Assert.Equal(type, EditorProtocol.Decode(json, out var problem)!.Type);
        Assert.Null(problem);
    }

    [Fact]
    public void DecodesMessagesWithValues()
    {
        Assert.True(EditorProtocol.Decode("""{"type":"dirty","dirty":true}""", out _)!.Dirty);
        Assert.False(EditorProtocol.Decode("""{"type":"dirty","dirty":false}""", out _)!.Dirty);
        Assert.Equal(42, EditorProtocol.Decode("""{"type":"cursor","line":42}""", out _)!.Line);
        var text = EditorProtocol.Decode("""{"type":"result","id":3,"value":"a\nb \u00e9"}""", out _)!;
        Assert.Equal((3, "a\nb é"), (text.Id, text.Text));
        Assert.Null(text.Flag);
        var flag = EditorProtocol.Decode("""{"type":"result","id":4,"value":false}""", out _)!;
        Assert.Equal(false, flag.Flag);
        var none = EditorProtocol.Decode("""{"type":"result","id":5,"value":null}""", out _)!;
        Assert.Null(none.Text);
        Assert.Null(none.Flag);
        Assert.Equal("boom", EditorProtocol.Decode("""{"type":"error","message":"boom"}""", out _)!.Text);
        Assert.Equal("unknown script error", EditorProtocol.Decode("""{"type":"error"}""", out _)!.Text);
    }

    [Theory]
    [InlineData(null, "empty message")]
    [InlineData("", "empty message")]
    [InlineData("not json", "invalid JSON")]
    [InlineData("[1,2]", "not a JSON object")]
    [InlineData("\"ready\"", "not a JSON object")]
    [InlineData("""{"kind":"ready"}""", "no \"type\"")]
    [InlineData("""{"type":7}""", "no \"type\"")]
    [InlineData("""{"type":"explode"}""", "unknown type")]
    [InlineData("""{"type":"dirty"}""", "dirty")]
    [InlineData("""{"type":"dirty","dirty":"yes"}""", "dirty")]
    [InlineData("""{"type":"cursor","line":0}""", "cursor")]
    [InlineData("""{"type":"cursor","line":1.5}""", "cursor")]
    [InlineData("""{"type":"cursor","line":"3"}""", "cursor")]
    [InlineData("""{"type":"result","value":"x"}""", "id")]
    [InlineData("""{"type":"result","id":0,"value":"x"}""", "id")]
    [InlineData("""{"type":"result","id":1}""", "value")]
    [InlineData("""{"type":"result","id":1,"value":{"a":1}}""", "neither")]
    public void RejectsMalformedMessages(string? json, string reason)
    {
        Assert.Null(EditorProtocol.Decode(json, out var problem));
        Assert.Contains(reason, problem);
    }

    [Fact]
    public void RejectsHugeMessages()
    {
        var json = "{\"type\":\"error\",\"message\":\"" + new string('x', EditorProtocol.MaxMessageLength) + "\"}";
        Assert.Null(EditorProtocol.Decode(json, out var problem));
        Assert.Contains("too large", problem);
    }

    [Fact]
    public void EncodesCommandsAsJsonTheEditorPageReads()
    {
        using var setText = JsonDocument.Parse(EditorProtocol.SetText("\\begin{document}\n\"quoted\" </script>", latex: false));
        Assert.Equal("setText", setText.RootElement.GetProperty("cmd").GetString());
        Assert.Equal("\\begin{document}\n\"quoted\" </script>", setText.RootElement.GetProperty("text").GetString());
        Assert.False(setText.RootElement.GetProperty("latex").GetBoolean());

        using var lines = JsonDocument.Parse(EditorProtocol.SetErrorLines([5, 3, 5, 0, -2]));
        Assert.Equal([3, 5], lines.RootElement.GetProperty("lines").EnumerateArray().Select(e => e.GetInt32()));

        using var replace = JsonDocument.Parse(EditorProtocol.ReplaceFirst(9, "a", "b"));
        Assert.Equal(9, replace.RootElement.GetProperty("id").GetInt32());
        Assert.Equal("""{"cmd":"goToLine","line":12}""", EditorProtocol.GoToLine(12));
        Assert.Equal("""{"cmd":"focus"}""", EditorProtocol.Focus());
        Assert.Equal("""{"cmd":"getText","id":2}""", EditorProtocol.GetText(2));
        Assert.Contains("\"cmd\":\"markSaved\"", EditorProtocol.MarkSaved("x"));
    }
}

public class EditorChannelTests
{
    [Fact]
    public void CommandsQueueUntilThePageIsReady()
    {
        var channel = new EditorChannel();
        var page = new FakeEditorPage(channel, loadNow: false);
        channel.SetText("old", latex: true);
        channel.SetErrorLines([1]);
        // A new document drops what was queued for the previous one.
        channel.SetText("new", latex: false);
        channel.GoToLine(2);
        Assert.False(channel.IsReady);
        Assert.Equal(2, channel.PendingCount);
        Assert.Empty(page.Commands);

        page.Load();
        Assert.True(channel.IsReady);
        Assert.Equal(["setText", "goToLine"], page.Commands);
        Assert.Equal("new", page.Text);
        Assert.False(page.Latex);
        Assert.Equal(0, channel.PendingCount);

        channel.Focus();
        Assert.Equal("focus", page.Commands[^1]);
    }

    [Fact]
    public async Task TextRoundTripsThroughThePage()
    {
        var channel = new EditorChannel();
        var page = new FakeEditorPage(channel);
        channel.SetText("hello", latex: true);
        page.Type("hello world");
        Assert.Equal("hello world", await channel.CurrentTextAsync());
        Assert.True(await channel.ReplaceFirstAsync("world", "there"));
        Assert.Equal("hello there", page.Text);
        Assert.False(await channel.ReplaceFirstAsync("absent", "x"));
    }

    [Fact]
    public async Task BeforeReadyTheTextIsTheLastOneHandedOver()
    {
        var channel = new EditorChannel();
        channel.SetText("from the core", latex: true);
        Assert.Equal("from the core", await channel.CurrentTextAsync());
        Assert.False(await channel.ReplaceFirstAsync("core", "x"));
    }

    [Fact]
    public async Task AnUnansweredRequestGivesNullAndReportsIt()
    {
        var channel = new EditorChannel(TimeSpan.FromMilliseconds(50));
        var page = new FakeEditorPage(channel) { Answers = false };
        var problems = new List<string>();
        channel.ProblemReported += problems.Add;
        Assert.Null(await channel.CurrentTextAsync());
        Assert.Single(problems);
        Assert.Contains("did not answer", problems[0]);
        // A late answer for the abandoned request is ignored.
        channel.Receive("""{"type":"result","id":1,"value":"late"}""");
        page.Answers = true;
        page.Type("now");
        Assert.Equal("now", await channel.CurrentTextAsync());
    }

    [Fact]
    public void EventsReachTheViewModelSide()
    {
        var channel = new EditorChannel();
        var page = new FakeEditorPage(channel);
        var seen = new List<string>();
        channel.DirtyChanged += d => seen.Add($"dirty {d}");
        channel.CursorLineChanged += l => seen.Add($"line {l}");
        channel.SaveRequested += () => seen.Add("save");
        channel.CompileRequested += () => seen.Add("compile");
        channel.CloseRequested += () => seen.Add("close");
        channel.SetText("a", latex: true);
        page.Type("ab");
        page.MoveCursor(3);
        page.PressSave();
        page.PressCompile();
        channel.Receive("""{"type":"close"}""");
        Assert.Equal(["dirty False", "dirty True", "line 3", "save", "compile", "close"], seen);
    }

    [Fact]
    public void InvalidMessagesAreIgnored()
    {
        var channel = new EditorChannel();
        var seen = 0;
        channel.DirtyChanged += _ => seen++;
        channel.Receive("""{"type":"dirty","dirty":"maybe"}""");
        channel.Receive("garbage");
        channel.Receive(null);
        channel.Receive("""{"type":"result","id":99,"value":"x"}""");
        Assert.Equal(0, seen);
        Assert.False(channel.IsReady);
    }

    [Fact]
    public void AfterAReloadTheDocumentIsSentAgain()
    {
        var channel = new EditorChannel();
        var page = new FakeEditorPage(channel);
        channel.SetText("doc", latex: true);
        channel.SetErrorLines([2]);
        channel.MarkSaved("doc saved");

        channel.PageWillReload();
        Assert.False(channel.IsReady);
        channel.GoToLine(4);
        page.Commands.Clear();
        page.Load();
        Assert.Equal(["setText", "setErrorLines", "goToLine"], page.Commands);
        Assert.Equal("doc saved", page.Text);
        Assert.Equal([2], page.ErrorLines);
    }

    [Fact]
    public void TheFirstNavigationKeepsTheQueuedDocument()
    {
        var channel = new EditorChannel();
        var page = new FakeEditorPage(channel, loadNow: false);
        channel.SetText("loaded before the page", latex: true);
        channel.SetErrorLines([1]);
        channel.PageWillReload();
        page.Load();
        Assert.Equal(["setText", "setErrorLines"], page.Commands);
        Assert.Equal("loaded before the page", page.Text);
    }

    [Fact]
    public async Task AReloadCancelsRequestsInFlight()
    {
        var channel = new EditorChannel(TimeSpan.FromSeconds(30));
        var page = new FakeEditorPage(channel) { Answers = false };
        channel.SetText("x", latex: true);
        var pending = channel.CurrentTextAsync();
        channel.PageWillReload();
        Assert.Null(await pending);
        // Not ready any more: the text is the last one handed over.
        Assert.Equal("x", await channel.CurrentTextAsync());
        page.Load();
        Assert.True(channel.IsReady);
    }

    [Fact]
    public void AScriptErrorBeforeReadyIsShownLaterOnesAreOnlyLogged()
    {
        var channel = new EditorChannel();
        var problems = new List<string>();
        channel.ProblemReported += problems.Add;
        channel.Receive("""{"type":"error","message":"CM is not defined"}""");
        Assert.Single(problems);
        Assert.Contains("CM is not defined", problems[0]);
        _ = new FakeEditorPage(channel);
        channel.Receive("""{"type":"error","message":"minor"}""");
        Assert.Single(problems);

        channel.ReportFailure("WebView2 is not installed");
        Assert.Equal("WebView2 is not installed", problems[^1]);
        Assert.False(channel.IsReady);
    }

    [Fact]
    public void ASendFailureDoesNotThrow()
    {
        var channel = new EditorChannel();
        _ = new FakeEditorPage(channel);
        channel.Send = _ => throw new InvalidOperationException("closed");
        channel.Receive("""{"type":"ready"}""");
        channel.Focus();
    }
}

public class EditorWebPolicyTests
{
    [Theory]
    [InlineData("https://editor.jobtracker.example/DocumentEditor.html", true)]
    [InlineData("https://EDITOR.jobtracker.example/codemirror.bundle.js", true)]
    [InlineData("http://editor.jobtracker.example/DocumentEditor.html", false)]
    [InlineData("https://example.com/", false)]
    [InlineData("file:///C:/Web/DocumentEditor.html", false)]
    [InlineData("about:blank", false)]
    [InlineData(null, false)]
    [InlineData("not a url", false)]
    public void TheEditorShowsOnlyItsPage(string? url, bool allowed) => Assert.Equal(allowed, EditorWebPolicy.IsEditorUrl(url));

    [Theory]
    [InlineData("https://preview.jobtracker.example/3-abc.pdf", true)]
    [InlineData("about:blank", true)]
    [InlineData("chrome-extension://mhjfbmdgcfjbbpaeojofohoefgiehjai/index.html", true)]
    [InlineData("https://editor.jobtracker.example/DocumentEditor.html", false)]
    [InlineData("https://evil.example/x.pdf", false)]
    [InlineData("file:///C:/cv.pdf", false)]
    public void ThePreviewShowsOnlyItsFiles(string url, bool allowed) => Assert.Equal(allowed, EditorWebPolicy.IsPreviewUrl(url));

    [Theory]
    [InlineData("https://www.overleaf.com/learn", true)]
    [InlineData("http://example.com", true)]
    [InlineData("mailto:me@example.com", true)]
    [InlineData("file:///C:/Windows/System32/calc.exe", false)]
    [InlineData("javascript:alert(1)", false)]
    [InlineData("https://editor.jobtracker.example/x", false)]
    [InlineData("ms-settings:", false)]
    public void OnlyWebAndMailLinksLeaveTheApp(string url, bool external) => Assert.Equal(external, EditorWebPolicy.IsExternalLink(url));

    [Fact]
    public void ContextMenuKeepsEditingAndDropsNavigation()
    {
        foreach (var name in new[] { "cut", "copy", "paste", "selectAll", "undo", "redo", "emoji", "spellCheck" })
            Assert.True(EditorWebPolicy.KeepMenuItem(name, devTools: false), name);
        foreach (var name in new[] { "back", "forward", "reload", "saveAs", "print", "openLinkInNewWindow", "share", "createQrCode" })
            Assert.False(EditorWebPolicy.KeepMenuItem(name, devTools: true), name);
        Assert.False(EditorWebPolicy.KeepMenuItem("inspectElement", devTools: false));
        Assert.True(EditorWebPolicy.KeepMenuItem("inspectElement", devTools: true));
        Assert.True(EditorWebPolicy.KeepMenuItem(null, devTools: false));
    }

    [Fact]
    public void PreviewCopiesAreFreshAndOldOnesGo()
    {
        var root = Path.Combine(Path.GetTempPath(), "jobtracker-tests", Guid.NewGuid().ToString("N"));
        try
        {
            var pdf = Path.Combine(root, "cv.pdf");
            Directory.CreateDirectory(root);
            File.WriteAllText(pdf, "%PDF-1 first");
            var folder = PdfPreviewFiles.FolderFor(Path.Combine(root, "webview2"), 7);
            Assert.EndsWith(Path.Combine("webview2", "preview", "document-7"), folder);

            var first = PdfPreviewFiles.Stage(pdf, folder, 1);
            Assert.NotNull(first);
            Assert.StartsWith("1-", first);
            Assert.Equal("%PDF-1 first", File.ReadAllText(Path.Combine(folder, first)));

            File.WriteAllText(pdf, "%PDF-1 second");
            var second = PdfPreviewFiles.Stage(pdf, folder, 2);
            Assert.NotEqual(first, second);
            Assert.Equal([second], Directory.GetFiles(folder).Select(Path.GetFileName));
            Assert.Equal("%PDF-1 second", File.ReadAllText(Path.Combine(folder, second!)));

            Assert.Null(PdfPreviewFiles.Stage(null, folder, 3));
            Assert.Null(PdfPreviewFiles.Stage(Path.Combine(root, "missing.pdf"), folder, 3));
            Assert.Equal("https://preview.jobtracker.example/2-a%20b.pdf", PdfPreviewFiles.Url("2-a b.pdf"));
        }
        finally
        {
            Directory.Delete(root, recursive: true);
        }
    }
}
