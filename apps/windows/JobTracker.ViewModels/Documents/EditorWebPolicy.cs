namespace JobTracker.ViewModels.Documents;

/// <summary>
/// The rules the editor window applies to its two WebView2 controls, kept here so they are tested: which addresses
/// they may show, which context-menu entries stay, and where the PDF preview reads its file from.
/// </summary>
public static class EditorWebPolicy
{
    /// <summary>Virtual host serving <c>&lt;app folder&gt;\Web</c> (the editor page and the CodeMirror bundle).</summary>
    public const string EditorHost = "editor.jobtracker.example";
    /// <summary>Virtual host serving the preview copy of the compiled PDF.</summary>
    public const string PreviewHost = "preview.jobtracker.example";
    public const string EditorPage = "DocumentEditor.html";

    public static string EditorUrl => $"https://{EditorHost}/{EditorPage}";

    /// <summary>The editor web view only ever shows its own page.</summary>
    public static bool IsEditorUrl(string? url) => IsOnHost(url, EditorHost);

    /// <summary>The preview web view only shows files from its virtual host (and the PDF viewer's own pages).</summary>
    public static bool IsPreviewUrl(string? url) => IsOnHost(url, PreviewHost) || IsBuiltInViewer(url);

    /// <summary>A link the user clicked that the app may hand to the default browser or mail app (never file:, javascript:, ...).</summary>
    public static bool IsExternalLink(string? url) =>
        Uri.TryCreate(url, UriKind.Absolute, out var uri) && uri.Scheme is "http" or "https" or "mailto"
        && !string.Equals(uri.Host, EditorHost, StringComparison.OrdinalIgnoreCase)
        && !string.Equals(uri.Host, PreviewHost, StringComparison.OrdinalIgnoreCase);

    private static bool IsOnHost(string? url, string host) =>
        Uri.TryCreate(url, UriKind.Absolute, out var uri) && uri.Scheme == "https"
        && string.Equals(uri.Host, host, StringComparison.OrdinalIgnoreCase);

    /// <summary>Chromium's PDF viewer loads itself from an extension origin and <c>about:blank</c>.</summary>
    private static bool IsBuiltInViewer(string? url) =>
        url is not null && (url.StartsWith("about:", StringComparison.Ordinal)
                            || url.StartsWith("chrome-extension://", StringComparison.Ordinal));

    /// <summary>
    /// Context-menu entries (<c>CoreWebView2ContextMenuItem.Name</c>) that make no sense on an editor surface:
    /// navigation, saving or sharing the page, opening links inside the web view. Text editing entries stay.
    /// </summary>
    private static readonly HashSet<string> RemovedMenuItems = new(StringComparer.OrdinalIgnoreCase)
    {
        "back", "forward", "reload", "saveAs", "print", "createQrCode", "share", "webCapture", "webSelect",
        "openLinkInNewWindow", "saveLinkAs", "copyLinkLocation", "copyLinkToHighlight", "saveImageAs",
        "copyImageLocation", "openImageInNewWindow", "readAloud", "translate", "searchWeb", "visualSearch",
        "addToCollections", "openInImmersiveReader", "sendTabToSelf",
    };

    /// <summary>Whether a context-menu entry stays. <c>inspectElement</c> only when dev tools are on (debug builds).</summary>
    public static bool KeepMenuItem(string? name, bool devTools)
    {
        if (string.IsNullOrEmpty(name)) return true;
        if (string.Equals(name, "inspectElement", StringComparison.OrdinalIgnoreCase)) return devTools;
        return !RemovedMenuItems.Contains(name);
    }
}

/// <summary>
/// The PDF preview shows a copy of the compiled file, never the file itself: a web view may keep the file open,
/// and on Windows that would make the next compile fail to rewrite it. Each copy gets a new name, so the viewer
/// cannot show a cached older version; older copies are deleted.
/// </summary>
public static class PdfPreviewFiles
{
    /// <summary>The folder for one document's preview copies under the web view data folder.</summary>
    public static string FolderFor(string webViewDataFolder, long documentId) =>
        Path.Combine(webViewDataFolder, "preview", $"document-{documentId}");

    /// <summary>
    /// Copy <paramref name="pdfPath"/> into <paramref name="folder"/> as <c>&lt;stamp&gt;-&lt;random&gt;.pdf</c> and remove the
    /// previous copies. Returns the copy's file name, or null when there is no PDF (or it cannot be read; the
    /// reason is logged).
    /// </summary>
    public static string? Stage(string? pdfPath, string folder, int stamp)
    {
        if (string.IsNullOrEmpty(pdfPath) || !File.Exists(pdfPath)) return null;
        // Unique even across windows of earlier runs whose copy may still be held by a closing viewer.
        var name = $"{stamp}-{Guid.NewGuid():N}.pdf";
        try
        {
            Directory.CreateDirectory(folder);
            // FileShare.ReadWrite | Delete: the core may be writing the next version at the same moment.
            using (var source = new FileStream(pdfPath, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
            using (var target = new FileStream(Path.Combine(folder, name), FileMode.Create, FileAccess.Write, FileShare.Read))
            {
                source.CopyTo(target);
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            AppLog.Error($"document editor: could not copy {pdfPath} for the preview", e);
            return null;
        }
        foreach (var old in Directory.EnumerateFiles(folder, "*.pdf"))
        {
            if (string.Equals(Path.GetFileName(old), name, StringComparison.OrdinalIgnoreCase)) continue;
            try
            {
                File.Delete(old);
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException)
            {
                // Still open in the viewer: removed next time.
            }
        }
        return name;
    }

    /// <summary>The address of a staged copy on <see cref="EditorWebPolicy.PreviewHost"/>.</summary>
    public static string Url(string fileName) =>
        $"https://{EditorWebPolicy.PreviewHost}/{Uri.EscapeDataString(fileName)}";
}
