using System.Text.Json;
using JobTracker.ViewModels.Connect;

namespace JobTracker.Tests;

public class ConnectSnippetsTests
{
    private const string Token = "a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6";
    private const ushort Port = 51234;

    private static JsonElement Server(string json)
    {
        using var doc = JsonDocument.Parse(json);
        return doc.RootElement.GetProperty("mcpServers").GetProperty("jobtracker").Clone();
    }

    // ---- substitution

    [Fact]
    public void ClaudeCodeMcpJsonFillsPortAndToken()
    {
        var s = Server(ConnectSnippets.ClaudeCodeMcpJson(Port, Token));
        Assert.Equal("http", s.GetProperty("type").GetString());
        Assert.Equal("http://127.0.0.1:51234/mcp", s.GetProperty("url").GetString());
        Assert.Equal($"Bearer {Token}", s.GetProperty("headers").GetProperty("Authorization").GetString());
    }

    [Fact]
    public void CursorJsonFillsPortAndToken()
    {
        var s = Server(ConnectSnippets.CursorJson(Port, Token));
        Assert.False(s.TryGetProperty("type", out _));
        Assert.Equal("http://127.0.0.1:51234/mcp", s.GetProperty("url").GetString());
        Assert.Equal($"Bearer {Token}", s.GetProperty("headers").GetProperty("Authorization").GetString());
    }

    [Fact]
    public void ClaudeDesktopUsesTheBridgeWithPortAndToken()
    {
        var s = Server(ConnectSnippets.ClaudeDesktopJson(Port, Token));
        Assert.Equal("npx", s.GetProperty("command").GetString());
        Assert.Equal(["-y", "mcp-remote", "http://127.0.0.1:51234/mcp", "--header", $"Authorization: Bearer {Token}"],
            s.GetProperty("args").EnumerateArray().Select(a => a.GetString()));
    }

    [Fact]
    public void JsonSnippetsStayValidWithAwkwardTokens()
    {
        const string weird = "to\"k\\en\n\u0001";
        foreach (var json in new[] { ConnectSnippets.ClaudeCodeMcpJson(Port, weird), ConnectSnippets.CursorJson(Port, weird) })
        {
            Assert.Equal($"Bearer {weird}", Server(json).GetProperty("headers").GetProperty("Authorization").GetString());
        }
        var desktop = Server(ConnectSnippets.ClaudeDesktopJson(Port, weird));
        Assert.Equal($"Authorization: Bearer {weird}", desktop.GetProperty("args").EnumerateArray().Last().GetString());
    }

    [Fact]
    public void CommandsAreExactForPowerShell()
    {
        Assert.Equal(
            $"claude mcp add --transport http jobtracker http://127.0.0.1:51234/mcp --header \"Authorization: Bearer {Token}\"",
            ConnectSnippets.ClaudeMcpAddCommand(Port, Token));
        Assert.Equal(
            $"npx -y mcp-remote http://127.0.0.1:51234/mcp --header \"Authorization: Bearer {Token}\"",
            ConnectSnippets.StdioBridgeCommand(Port, Token));
        Assert.Equal("claude plugin install jobtracker@jobtracker", ConnectSnippets.PluginInstallCommand);
    }

    [Fact]
    public void GenericHttpIsExactAndUsesInvokeRestMethod()
    {
        Assert.Equal(
            "Transport: streamable HTTP (stateless, JSON responses)\n"
            + "URL:       http://127.0.0.1:51234/mcp\n"
            + $"Header:    Authorization: Bearer {Token}\n"
            + "\n"
            + "# smoke test in PowerShell: list the tools\n"
            + "Invoke-RestMethod -Method Post -Uri http://127.0.0.1:51234/mcp `\n"
            + $"  -Headers @{{ Authorization = 'Bearer {Token}'; Accept = 'application/json, text/event-stream' }} `\n"
            + "  -ContentType 'application/json' `\n"
            + "  -Body '{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}'",
            ConnectSnippets.GenericHttp(Port, Token));
        Assert.DoesNotContain("curl", ConnectSnippets.GenericHttp(Port, Token));
        Assert.Contains("Authorization = 'Bearer it''s'", ConnectSnippets.GenericHttp(Port, "it's"));
    }

    [Fact]
    public void NoSnippetMentionsTheDefaultPortWhenAnotherIsUsed()
    {
        foreach (var text in new[]
                 {
                     ConnectSnippets.GenericHttp(Port, Token), ConnectSnippets.StdioBridgeCommand(Port, Token),
                     ConnectSnippets.ClaudeMcpAddCommand(Port, Token), ConnectSnippets.CursorJson(Port, Token),
                     ConnectSnippets.ClaudeDesktopJson(Port, Token), ConnectSnippets.ClaudeCodeMcpJson(Port, Token),
                 })
        {
            Assert.Contains("http://127.0.0.1:51234/mcp", text);
            Assert.DoesNotContain("47831", text);
        }
    }

    [Fact]
    public void PluginCommandsQuoteWindowsPaths()
    {
        Assert.Equal(@"claude plugin marketplace add C:\Users\marco\AppData\Local\JobTracker\plugin",
            ConnectSnippets.MarketplaceAddCommand(@"C:\Users\marco\AppData\Local\JobTracker\plugin"));
        Assert.Equal(@"claude plugin marketplace add ""C:\Users\Marco Rossi\AppData\Local\JobTracker\plugin""",
            ConnectSnippets.MarketplaceAddCommand(@"C:\Users\Marco Rossi\AppData\Local\JobTracker\plugin"));
        Assert.Equal(@"claude plugin marketplace add ""C:\Users\O'Brien\AppData\Local\JobTracker\plugin""",
            ConnectSnippets.MarketplaceAddCommand(@"C:\Users\O'Brien\AppData\Local\JobTracker\plugin"));
        // PowerShell expands $ inside double quotes: such a path goes in single quotes.
        Assert.Equal(@"claude plugin marketplace add 'D:\$work\it''s here\plugin'",
            ConnectSnippets.MarketplaceAddCommand(@"D:\$work\it's here\plugin"));
        // A trailing backslash would escape the closing quote.
        Assert.Equal(@"claude plugin marketplace add ""D:\My Tools\plugin""",
            ConnectSnippets.MarketplaceAddCommand(@"D:\My Tools\plugin\"));
        Assert.Equal(@"claude plugin marketplace add C:\", ConnectSnippets.MarketplaceAddCommand(@"C:\"));
        Assert.Equal("/plugin marketplace add D:\\My Tools\\plugin\n/plugin install jobtracker@jobtracker",
            ConnectSnippets.SlashCommands(@"D:\My Tools\plugin\"));
    }

    [Fact]
    public void QuoteRules()
    {
        Assert.Equal("plain-word_1.2", ConnectSnippets.Quote("plain-word_1.2"));
        Assert.Equal("\"\"", ConnectSnippets.Quote(""));
        Assert.Equal("\"a,b\"", ConnectSnippets.Quote("a,b")); // a comma makes an array in PowerShell
        Assert.Equal("\"@x\"", ConnectSnippets.Quote("@x"));
        Assert.Equal("'say \"hi\"'", ConnectSnippets.Quote("say \"hi\""));
        Assert.Equal("'a`b'", ConnectSnippets.Quote("a`b"));
        Assert.Equal("'it''s'", ConnectSnippets.PowerShellLiteral("it's"));
    }

    [Fact]
    public void Urls()
    {
        Assert.Equal("http://127.0.0.1:47831", ConnectSnippets.BaseUrl(47831));
        Assert.Equal("http://127.0.0.1:47831/mcp", ConnectSnippets.McpUrl(47831));
        Assert.Equal("Bearer x", ConnectSnippets.AuthorizationHeader("x"));
    }

    // ---- masking

    [Fact]
    public void MaskKeepsFourCharactersAtEachEnd()
    {
        var masked = ConnectSnippets.Mask(Token);
        Assert.Equal("a1b2" + new string('•', 12) + "c5d6", masked);
        Assert.DoesNotContain("e5f6", masked);
    }

    [Fact]
    public void MaskCapsBulletsAndHandlesShortTokens()
    {
        Assert.Equal("", ConnectSnippets.Mask(""));
        Assert.Equal("•••••", ConnectSnippets.Mask("short"));
        Assert.Equal("••••••••", ConnectSnippets.Mask("12345678"));
        Assert.Equal("1234•6789", ConnectSnippets.Mask("123456789"));
        Assert.Equal(4 + 12 + 4, ConnectSnippets.Mask(new string('x', 200)).Length);
    }

    // ---- other helpers

    [Fact]
    public void PortParsing()
    {
        Assert.Equal((ushort)47831, ConnectSnippets.ParsePort("47831"));
        Assert.Equal((ushort)1024, ConnectSnippets.ParsePort(" 1024 "));
        Assert.Equal((ushort)65535, ConnectSnippets.ParsePort("65535"));
        Assert.Null(ConnectSnippets.ParsePort("80"));
        Assert.Null(ConnectSnippets.ParsePort("70000"));
        Assert.Null(ConnectSnippets.ParsePort("abc"));
        Assert.Null(ConnectSnippets.ParsePort("-2000"));
        Assert.Null(ConnectSnippets.ParsePort(""));
        Assert.Null(ConnectSnippets.ParsePort(null));
    }

    [Fact]
    public void ImportReportDecodes()
    {
        var report = DjangoImportReport.TryDecode(Fixtures.DjangoImportReportJson)!;
        Assert.Equal(515, report.Tables["position"].Imported);
        Assert.Equal(318, report.FilesCopied);
        Assert.Equal(42 + 515 + 12 + 30, report.TotalImported);
        Assert.Equal(["comment", "company", "document", "position"], report.SortedTables.Select(t => t.Name));
        Assert.Equal(["1 files referenced by the database are missing", "missing: C:/Users/me/old/cv.pdf"], report.Problems);
        Assert.Equal(1840, report.DurationMs);
        Assert.Null(DjangoImportReport.TryDecode("not json"));
    }

    [Fact]
    public void SizesCountLikeFileExplorer()
    {
        Assert.Equal("512 bytes", DataFolderInfo.FormatSize(512));
        Assert.Equal((2.5).ToString("0.#") + " KB", DataFolderInfo.FormatSize(2560));
        Assert.Equal("3 MB", DataFolderInfo.FormatSize(3L * 1024 * 1024));
        Assert.Null(DataFolderInfo.DatabaseSize(Path.Combine(Path.GetTempPath(), "jt-none-" + Guid.NewGuid().ToString("N"))));
    }
}
