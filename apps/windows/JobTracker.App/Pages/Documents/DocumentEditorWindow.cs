using Microsoft.UI.Xaml;

namespace JobTracker.UI.Pages;

/// <summary>
/// The document editor window (LaTeX source, PDF preview, revisions). Placeholder until the Documents package lands:
/// the shell only depends on these three members.
/// </summary>
public static class DocumentEditorWindow
{
    /// <summary>The editor window that is open and was used last, if any (snapshots of the editor use it).</summary>
    public static Window? Current => null;

    /// <summary>Open the editor of a document, or bring its window forward when it is already open.</summary>
    public static void Show(long documentId)
    {
        App.Current.Core.Report(new AppError(AppErrorKind.Unavailable, "The document editor is not built yet."));
    }

    /// <summary>
    /// Called before the app exits: ask about unsaved changes in every open editor and close them.
    /// False when the user cancelled, which keeps the app open.
    /// </summary>
    public static Task<bool> TryCloseAllAsync() => Task.FromResult(true);
}
