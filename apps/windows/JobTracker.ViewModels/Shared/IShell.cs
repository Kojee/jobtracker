namespace JobTracker;

/// <summary>
/// What view models need from the desktop besides the core: pickers, the clipboard, opening things, confirmation
/// dialogs and windows. The app implements it over WinUI; tests use <see cref="FakeShell"/>.
/// Call it from the UI thread (view models run there).
/// </summary>
public interface IShell
{
    /// <summary>Ask for a file to open. <paramref name="extensions"/> like <c>[".tex", ".pdf"]</c>; empty means any file. Null when cancelled.</summary>
    Task<string?> PickFileAsync(IReadOnlyList<string> extensions);
    /// <summary>Ask for a folder. Null when cancelled.</summary>
    Task<string?> PickFolderAsync();
    /// <summary>Ask where to save a file. <paramref name="extension"/> like <c>".pdf"</c>. Null when cancelled.</summary>
    Task<string?> PickSaveFileAsync(string suggestedName, string extension);

    void CopyToClipboard(string text);
    /// <summary>Open a web address in the default browser, or a file with its default app.</summary>
    void Open(string urlOrPath);
    /// <summary>Show a file or folder in File Explorer (a file is selected in its folder).</summary>
    void RevealInFileExplorer(string path);

    /// <summary>A modal question with a confirm and a cancel button. True when confirmed.</summary>
    Task<bool> ConfirmAsync(string title, string message, string confirmLabel, bool destructive = false);

    /// <summary>
    /// Ask why the user is not interested in <paramref name="title"/> (quick picks and a text box). Null when
    /// cancelled; an empty string when they skipped the reason.
    /// </summary>
    Task<string?> AskPassReasonAsync(string title);

    /// <summary>Open (or bring forward) the editor window of a document.</summary>
    void OpenDocumentEditor(long documentId);
    /// <summary>Show a page of the main window.</summary>
    void Navigate(AppPage page);
    /// <summary>Show the position's drawer on the Positions page.</summary>
    void ShowPosition(long positionId);
}

/// <summary>Records what was asked and answers from the properties below.</summary>
public sealed class FakeShell : IShell
{
    public string? FileToPick { get; set; }
    public string? FolderToPick { get; set; }
    public string? SaveFileToPick { get; set; }
    public bool ConfirmAnswer { get; set; } = true;
    /// <summary>The answer to <see cref="AskPassReasonAsync"/>: null cancels, "" skips.</summary>
    public string? PassReasonAnswer { get; set; } = "";
    public List<string> PassReasonsAsked { get; } = [];

    public List<string> Clipboard { get; } = [];
    public List<string> Opened { get; } = [];
    public List<string> Revealed { get; } = [];
    public List<(string Title, string Message, string ConfirmLabel)> Confirmations { get; } = [];
    public List<long> EditorsOpened { get; } = [];
    public List<AppPage> Navigations { get; } = [];
    public List<long> PositionsShown { get; } = [];

    public Task<string?> PickFileAsync(IReadOnlyList<string> extensions) => Task.FromResult(FileToPick);
    public Task<string?> PickFolderAsync() => Task.FromResult(FolderToPick);
    public Task<string?> PickSaveFileAsync(string suggestedName, string extension) => Task.FromResult(SaveFileToPick);
    public void CopyToClipboard(string text) => Clipboard.Add(text);
    public void Open(string urlOrPath) => Opened.Add(urlOrPath);
    public void RevealInFileExplorer(string path) => Revealed.Add(path);

    public Task<bool> ConfirmAsync(string title, string message, string confirmLabel, bool destructive = false)
    {
        Confirmations.Add((title, message, confirmLabel));
        return Task.FromResult(ConfirmAnswer);
    }

    public Task<string?> AskPassReasonAsync(string title)
    {
        PassReasonsAsked.Add(title);
        return Task.FromResult(PassReasonAnswer);
    }

    public void OpenDocumentEditor(long documentId) => EditorsOpened.Add(documentId);
    public void Navigate(AppPage page) => Navigations.Add(page);
    public void ShowPosition(long positionId) => PositionsShown.Add(positionId);
}
