using System.Globalization;
using System.Text;

namespace JobTracker.ViewModels.Connect;

/// <summary>
/// Text the Connect screen shows and copies: install commands and MCP client configs with the real port and token
/// filled in. Pure functions, pinned by <c>ConnectSnippetsTests</c>. Ported from the macOS <c>ConnectSnippets</c>; the
/// shapes follow <c>plugin/README.md</c>. What differs on Windows: commands are written for PowerShell (the Windows
/// Terminal default), quoting follows PowerShell (double quotes when that is safe, which cmd.exe also reads), the
/// smoke test uses <c>Invoke-RestMethod</c> (in Windows PowerShell <c>curl</c> is an alias of
/// <c>Invoke-WebRequest</c>), and config file locations are Windows paths.
/// </summary>
public static class ConnectSnippets
{
    /// <summary>MCP server name used in every client config (same as <c>plugin/.mcp.json</c>).</summary>
    public const string ServerName = "jobtracker";

    /// <summary>The port the core uses until the user picks another one.</summary>
    public const ushort DefaultPort = 47831;

    /// <summary>Shown in the snippets while the server status is not known yet.</summary>
    public const string PlaceholderToken = "<token>";

    public const string ClaudeDesktopConfigPath = @"%APPDATA%\Claude\claude_desktop_config.json";
    public const string CursorConfigPath = @"%USERPROFILE%\.cursor\mcp.json";

    public static string BaseUrl(ushort port) => $"http://127.0.0.1:{port.ToString(CultureInfo.InvariantCulture)}";
    public static string McpUrl(ushort port) => $"{BaseUrl(port)}/mcp";
    public static string AuthorizationHeader(string token) => $"Bearer {token}";

    // ---- Claude Code plugin

    /// <summary><c>claude plugin marketplace add &lt;folder&gt;</c>, the folder quoted for PowerShell when needed.</summary>
    public static string MarketplaceAddCommand(string pluginPath) =>
        $"claude plugin marketplace add {Quote(TrimSeparators(pluginPath))}";

    public const string PluginInstallCommand = "claude plugin install jobtracker@jobtracker";

    /// <summary>The same two steps typed inside a Claude Code session.</summary>
    public static string SlashCommands(string pluginPath) =>
        $"/plugin marketplace add {TrimSeparators(pluginPath)}\n/plugin install jobtracker@jobtracker";

    /// <summary>After installing a newer app: refresh Claude Code's copy of the plugin.</summary>
    public const string PluginUpdateCommands =
        "claude plugin marketplace update jobtracker\nclaude plugin update jobtracker@jobtracker";

    /// <summary>When the update did not take: remove and install again (the token has to be entered again).</summary>
    public static string PluginReinstallCommands(string pluginPath) =>
        $"claude plugin marketplace remove jobtracker\n{MarketplaceAddCommand(pluginPath)}\n{PluginInstallCommand}";

    public const string PluginRemoveCommands =
        "claude plugin uninstall jobtracker@jobtracker\nclaude plugin marketplace remove jobtracker";

    public const string PluginConfigureCommand = "claude plugin configure jobtracker@jobtracker";

    /// <summary>
    /// Project-level <c>.mcp.json</c> for a manual Claude Code setup (no plugin): the plugin's server with the values
    /// substituted. <c>type: "http"</c> is Claude Code's name for streamable HTTP.
    /// </summary>
    public static string ClaudeCodeMcpJson(ushort port, string token) =>
        "{\n"
        + "  \"mcpServers\": {\n"
        + $"    \"{ServerName}\": {{\n"
        + "      \"type\": \"http\",\n"
        + $"      \"url\": \"{Json(McpUrl(port))}\",\n"
        + $"      \"headers\": {{ \"Authorization\": \"{Json(AuthorizationHeader(token))}\" }}\n"
        + "    }\n"
        + "  }\n"
        + "}";

    /// <summary><c>claude mcp add</c> one-liner for the same manual setup.</summary>
    public static string ClaudeMcpAddCommand(ushort port, string token) =>
        $"claude mcp add --transport http {ServerName} {McpUrl(port)} "
        + $"--header {Quote($"Authorization: {AuthorizationHeader(token)}")}";

    // ---- other clients

    /// <summary>
    /// Claude Desktop (<see cref="ClaudeDesktopConfigPath"/>) launches stdio servers only, so it goes through the
    /// <c>mcp-remote</c> bridge mentioned in <c>plugin/README.md</c>.
    /// </summary>
    public static string ClaudeDesktopJson(ushort port, string token) =>
        "{\n"
        + "  \"mcpServers\": {\n"
        + $"    \"{ServerName}\": {{\n"
        + "      \"command\": \"npx\",\n"
        + "      \"args\": [\n"
        + $"        \"-y\", \"mcp-remote\", \"{Json(McpUrl(port))}\",\n"
        + $"        \"--header\", \"Authorization: {Json(AuthorizationHeader(token))}\"\n"
        + "      ]\n"
        + "    }\n"
        + "  }\n"
        + "}";

    /// <summary>Cursor (<see cref="CursorConfigPath"/>) and most clients with an <c>mcpServers</c> block that speaks streamable HTTP.</summary>
    public static string CursorJson(ushort port, string token) =>
        "{\n"
        + "  \"mcpServers\": {\n"
        + $"    \"{ServerName}\": {{\n"
        + $"      \"url\": \"{Json(McpUrl(port))}\",\n"
        + $"      \"headers\": {{ \"Authorization\": \"{Json(AuthorizationHeader(token))}\" }}\n"
        + "    }\n"
        + "  }\n"
        + "}";

    /// <summary>The raw facts for any streamable-HTTP client, plus a PowerShell smoke test.</summary>
    public static string GenericHttp(ushort port, string token) =>
        "Transport: streamable HTTP (stateless, JSON responses)\n"
        + $"URL:       {McpUrl(port)}\n"
        + $"Header:    Authorization: {AuthorizationHeader(token)}\n"
        + "\n"
        + "# smoke test in PowerShell: list the tools\n"
        + $"Invoke-RestMethod -Method Post -Uri {McpUrl(port)} `\n"
        + $"  -Headers @{{ Authorization = {PowerShellLiteral(AuthorizationHeader(token))}; "
        + "Accept = 'application/json, text/event-stream' } `\n"
        + "  -ContentType 'application/json' `\n"
        + "  -Body '{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}'";

    /// <summary>Stdio-only clients: the <c>mcp-remote</c> bridge command line.</summary>
    public static string StdioBridgeCommand(ushort port, string token) =>
        $"npx -y mcp-remote {McpUrl(port)} --header {Quote($"Authorization: {AuthorizationHeader(token)}")}";

    // ---- token masking

    /// <summary>
    /// <c>abcd••••••••wxyz</c>: the first and last four characters, the rest as bullets (at most 12, so the field keeps
    /// a stable width). Tokens of 8 characters or fewer are fully masked; an empty token stays empty.
    /// </summary>
    public static string Mask(string token)
    {
        if (token.Length == 0) return "";
        const char bullet = '•';
        if (token.Length <= 8) return new string(bullet, token.Length);
        var hidden = Math.Min(token.Length - 8, 12);
        return token[..4] + new string(bullet, hidden) + token[^4..];
    }

    // ---- port

    /// <summary>A valid unprivileged port (1024 to 65535), or null.</summary>
    public static ushort? ParsePort(string? text)
    {
        if (!int.TryParse((text ?? "").Trim(), NumberStyles.None, CultureInfo.InvariantCulture, out var value)) return null;
        return value is >= 1024 and <= 65535 ? (ushort)value : null;
    }

    // ---- helpers

    /// <summary>Escape a string for the inside of a JSON string literal.</summary>
    public static string Json(string s)
    {
        var sb = new StringBuilder(s.Length);
        foreach (var c in s)
        {
            switch (c)
            {
                case '"': sb.Append("\\\""); break;
                case '\\': sb.Append("\\\\"); break;
                case '\n': sb.Append("\\n"); break;
                case '\r': sb.Append("\\r"); break;
                case '\t': sb.Append("\\t"); break;
                case < ' ': sb.Append("\\u").Append(((int)c).ToString("x4", CultureInfo.InvariantCulture)); break;
                default: sb.Append(c); break;
            }
        }
        return sb.ToString();
    }

    /// <summary>
    /// One command-line argument for PowerShell: as is when it holds only safe characters, else in double quotes
    /// (also understood by cmd.exe) unless it contains <c>"</c>, <c>`</c> or <c>$</c>, which PowerShell would
    /// interpret inside double quotes; then a single-quoted PowerShell literal.
    /// </summary>
    public static string Quote(string s)
    {
        if (s.Length > 0 && s.All(IsSafe)) return s;
        if (s.IndexOfAny(['"', '`', '$']) < 0) return "\"" + s + "\"";
        return PowerShellLiteral(s);
    }

    /// <summary>A single-quoted PowerShell string: nothing inside is expanded; a quote is doubled.</summary>
    public static string PowerShellLiteral(string s) => "'" + s.Replace("'", "''") + "'";

    private static bool IsSafe(char c) => char.IsAsciiLetterOrDigit(c) || c is '\\' or '/' or '.' or '_' or '-' or ':' or '+' or '=';

    /// <summary>
    /// "C:\dir\" → "C:\dir": a trailing backslash before a closing quote would escape the quote for the program
    /// reading its command line. A drive root keeps its backslash.
    /// </summary>
    private static string TrimSeparators(string path)
    {
        var trimmed = path.TrimEnd('\\', '/');
        return trimmed.Length == 0 || trimmed.EndsWith(':') ? path : trimmed;
    }
}
