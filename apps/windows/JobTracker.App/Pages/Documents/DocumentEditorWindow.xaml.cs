using System.ComponentModel;
using System.Runtime.InteropServices;
using JobTracker.ViewModels.Documents;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.Web.WebView2.Core;
using Windows.Graphics;
using Windows.System;

namespace JobTracker.UI.Pages;

/// <summary>
/// The document editor window (port of the macOS <c>DocumentEditorHost</c> + <c>DocumentEditorView</c>): one window
/// per document. The source is CodeMirror in a WebView2 (<c>Web/DocumentEditor.html</c>, bridged by
/// <see cref="EditorChannel"/>), the preview is a second WebView2 showing a copy of the compiled PDF, everything else
/// is native. All logic lives in <see cref="DocumentEditorViewModel"/>; this file wires WebView2 and the window.
/// The shell uses <see cref="Current"/>, <see cref="Show"/> and <see cref="TryCloseAllAsync"/>.
/// </summary>
public sealed partial class DocumentEditorWindow : Window
{
    private static readonly Dictionary<long, DocumentEditorWindow> OpenWindows = [];
    private static DocumentEditorWindow? _current;
    private static Task<CoreWebView2Environment>? _environment;

#if DEBUG
    private const bool DevTools = true;
#else
    private const bool DevTools = false;
#endif

    /// <summary>The editor window that is open and was used last, if any (snapshots of the editor use it).</summary>
    /// <remarks>Hides <c>Window.Current</c>, which is always null in desktop apps.</remarks>
    public static new Window? Current => _current;

    /// <summary>Open the editor of a document, or bring its window forward when it is already open.</summary>
    public static void Show(long documentId)
    {
        if (OpenWindows.TryGetValue(documentId, out var open))
        {
            open.BringToFront();
            return;
        }
        if (!App.Current.Core.IsReady)
        {
            App.Current.Core.Report(AppError.Unavailable());
            return;
        }
        try
        {
            var window = new DocumentEditorWindow(documentId);
            OpenWindows[documentId] = window;
            _current = window;
            window.Activate();
        }
        catch (Exception e)
        {
            AppLog.Error($"document editor: opening document {documentId} failed", e);
            App.Current.Core.Report(new AppError(AppErrorKind.Failed, $"Could not open the document editor: {e.Message}", e));
        }
    }

    /// <summary>
    /// Called before the app exits: ask about unsaved changes in every open editor and close them.
    /// False when the user cancelled, which keeps the app open.
    /// </summary>
    public static async Task<bool> TryCloseAllAsync()
    {
        foreach (var window in OpenWindows.Values.ToList())
        {
            if (!await window.ConfirmCloseAsync()) return false;
        }
        foreach (var window in OpenWindows.Values.ToList())
        {
            window._closeConfirmed = true;
            window.Close();
        }
        return true;
    }

    /// <summary>Where both web views keep their profile, and where the PDF preview copies go. Writable when packaged.</summary>
    private static string WebViewDataFolder => Path.Combine(DataDirectory.Default, "webview2");

    private static string WebFolder => Path.Combine(AppContext.BaseDirectory, "Web");

    public DocumentEditorViewModel ViewModel { get; }

    private readonly long _documentId;
    private readonly EditorChannel _channel = new();
    private bool _closeConfirmed;
    private bool _askingToClose;
    private bool _closed;
    private bool _started;
    private bool _syncingSelection;
    private Task? _previewReady;
    private int _previewToken = -1;

    private DocumentEditorWindow(long documentId)
    {
        _documentId = documentId;
        ViewModel = new DocumentEditorViewModel(App.Current.Core, App.Current.Shell, documentId, _channel);
        InitializeComponent();

        ExtendsContentIntoTitleBar = true;
        SetTitleBar(EditorTitleBar);
        AppWindow.TitleBar.PreferredHeightOption = TitleBarHeightOption.Tall;
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "Assets", "AppIcon.ico"));
        if (App.Current.Options.SnapshotPath is null) SystemBackdrop = new MicaBackdrop();
        else Root.Background = (Brush)Application.Current.Resources["ApplicationPageBackgroundThemeBrush"];
        Title = ViewModel.WindowTitle;
        SetSize();
        AddKeyboardAccelerators();

        ViewModel.PropertyChanged += OnViewModelChanged;
        ViewModel.CloseRequested += () => _ = RequestCloseAsync();
        Root.Loaded += Root_Loaded;
        Root.ActualThemeChanged += (_, _) => ApplyTheme();
        Activated += OnActivated;
        AppWindow.Closing += OnClosing;
        Closed += OnClosed;
    }

    // ---- start-up

    private async void Root_Loaded(object sender, RoutedEventArgs e)
    {
        if (_started) return;
        _started = true;
        var source = StartSourceEditorAsync();
        await ViewModel.LoadAsync();
        await source;
        if (App.Current.Options.Document == _documentId && App.Current.Options.Detail is { Length: > 0 } detail)
        {
            await ViewModel.ShowDetailAsync(detail);
        }
    }

    private static Task<CoreWebView2Environment> SharedEnvironmentAsync()
    {
        return _environment ??= Create();

        static async Task<CoreWebView2Environment> Create()
        {
            try
            {
                Directory.CreateDirectory(WebViewDataFolder);
                // Explicit user data folder: next to the exe is read-only when the app is installed from its package.
                return await CoreWebView2Environment.CreateWithOptionsAsync("", WebViewDataFolder, new CoreWebView2EnvironmentOptions());
            }
            catch
            {
                _environment = null; // let the next window try again
                throw;
            }
        }
    }

    private async Task StartSourceEditorAsync()
    {
        try
        {
            if (!File.Exists(Path.Combine(WebFolder, EditorWebPolicy.EditorPage)) || !File.Exists(Path.Combine(WebFolder, "codemirror.bundle.js")))
            {
                _channel.ReportFailure($"The source editor is missing from the app folder ({WebFolder}). Reinstall the app.");
                return;
            }
            SourceView.DefaultBackgroundColor = Microsoft.UI.Colors.Transparent;
            await SourceView.EnsureCoreWebView2Async(await SharedEnvironmentAsync());
            if (_closed) return;
            var web = SourceView.CoreWebView2;
            Configure(web.Settings, editor: true);
            web.SetVirtualHostNameToFolderMapping(EditorWebPolicy.EditorHost, WebFolder, CoreWebView2HostResourceAccessKind.Allow);
            web.WebMessageReceived += SourceWeb_WebMessageReceived;
            web.NavigationStarting += SourceWeb_NavigationStarting;
            web.NavigationCompleted += SourceWeb_NavigationCompleted;
            web.NewWindowRequested += Web_NewWindowRequested;
            web.ContextMenuRequested += Web_ContextMenuRequested;
            web.ProcessFailed += SourceWeb_ProcessFailed;
            ApplyTheme();
            _channel.Send = json => web.PostWebMessageAsJson(json);
            web.Navigate(EditorWebPolicy.EditorUrl);
        }
        catch (Exception e)
        {
            _channel.ReportFailure("The source editor could not start. It needs the Microsoft Edge WebView2 Runtime "
                + $"(installed with Windows 11; on Windows 10 install it from Microsoft). Details: {e.Message}");
            AppLog.Error("document editor: WebView2 start failed", e);
        }
    }

    private async Task StartPreviewAsync()
    {
        try
        {
            PreviewView.DefaultBackgroundColor = Microsoft.UI.Colors.Transparent;
            await PreviewView.EnsureCoreWebView2Async(await SharedEnvironmentAsync());
            if (_closed) return;
            var web = PreviewView.CoreWebView2;
            Configure(web.Settings, editor: false);
            var folder = PdfPreviewFiles.FolderFor(WebViewDataFolder, _documentId);
            Directory.CreateDirectory(folder);
            web.SetVirtualHostNameToFolderMapping(EditorWebPolicy.PreviewHost, folder, CoreWebView2HostResourceAccessKind.Allow);
            web.NavigationStarting += PreviewWeb_NavigationStarting;
            web.NavigationCompleted += PreviewWeb_NavigationCompleted;
            web.NewWindowRequested += Web_NewWindowRequested;
            web.ContextMenuRequested += Web_ContextMenuRequested;
            web.ProcessFailed += PreviewWeb_ProcessFailed;
            ApplyTheme();
        }
        catch (Exception e)
        {
            AppLog.Error("document editor: WebView2 start failed (preview)", e);
            ViewModel.PreviewProblem = $"The PDF preview could not start (it needs the Microsoft Edge WebView2 Runtime): {e.Message}. "
                + "Use “Open PDF” in the ⋯ menu instead.";
        }
    }

    /// <summary>What an editor surface should not have: browser navigation keys, zoom, autofill, status bar.</summary>
    private static void Configure(CoreWebView2Settings settings, bool editor)
    {
        settings.AreDevToolsEnabled = DevTools;
        settings.AreDefaultContextMenusEnabled = true; // filtered in Web_ContextMenuRequested
        settings.AreHostObjectsAllowed = false;
        settings.IsStatusBarEnabled = false;
        settings.IsGeneralAutofillEnabled = false;
        settings.IsPasswordAutosaveEnabled = false;
        settings.IsSwipeNavigationEnabled = false;
        // Ctrl+F/F5/Ctrl+P/zoom keys go to the page (CodeMirror's own search) instead of the browser.
        settings.AreBrowserAcceleratorKeysEnabled = false;
        settings.IsZoomControlEnabled = !editor;
        settings.IsPinchZoomEnabled = !editor;
        settings.IsWebMessageEnabled = editor;
        if (!editor)
        {
            // The copy's file name means nothing; "Show PDF in File Explorer" gives the real file.
            settings.HiddenPdfToolbarItems = CoreWebView2PdfToolbarItems.Save | CoreWebView2PdfToolbarItems.SaveAs;
        }
    }

    /// <summary>The web views follow the window's theme (the editor page uses prefers-color-scheme).</summary>
    private void ApplyTheme()
    {
        var scheme = Root.ActualTheme == ElementTheme.Dark ? CoreWebView2PreferredColorScheme.Dark : CoreWebView2PreferredColorScheme.Light;
        foreach (var view in new[] { SourceView, PreviewView })
        {
            try
            {
                if (view.CoreWebView2 is { } web) web.Profile.PreferredColorScheme = scheme;
            }
            catch (Exception e)
            {
                AppLog.Error("document editor: setting the web view theme failed", e);
            }
        }
    }

    // ---- source editor bridge

    private void SourceWeb_WebMessageReceived(CoreWebView2 sender, CoreWebView2WebMessageReceivedEventArgs args)
    {
        string json;
        try
        {
            if (!EditorWebPolicy.IsEditorUrl(args.Source))
            {
                AppLog.Error($"document editor: ignored a message from {args.Source}");
                return;
            }
            json = args.WebMessageAsJson;
        }
        catch (Exception e)
        {
            AppLog.Error("document editor: unreadable message from the page", e);
            return;
        }
        _channel.Receive(json);
    }

    private void SourceWeb_NavigationStarting(CoreWebView2 sender, CoreWebView2NavigationStartingEventArgs args)
    {
        if (EditorWebPolicy.IsEditorUrl(args.Uri))
        {
            _channel.PageWillReload();
            return;
        }
        // Only the bundled page; links and dropped files never navigate the editor away.
        args.Cancel = true;
        OpenExternal(args.Uri);
    }

    private void SourceWeb_NavigationCompleted(CoreWebView2 sender, CoreWebView2NavigationCompletedEventArgs args)
    {
        if (!args.IsSuccess && args.WebErrorStatus != CoreWebView2WebErrorStatus.OperationCanceled)
        {
            _channel.ReportFailure($"The source editor page did not load ({args.WebErrorStatus}).");
        }
    }

    private void SourceWeb_ProcessFailed(CoreWebView2 sender, CoreWebView2ProcessFailedEventArgs args)
    {
        AppLog.Error($"document editor: web view process failed ({args.ProcessFailedKind}, {args.Reason})");
        _channel.PageWillReload();
        if (args.ProcessFailedKind == CoreWebView2ProcessFailedKind.BrowserProcessExited)
        {
            _channel.ReportFailure("The source editor stopped. Copy any unsaved text you need, then close and reopen this window.");
            return;
        }
        if (args.ProcessFailedKind is CoreWebView2ProcessFailedKind.RenderProcessExited or CoreWebView2ProcessFailedKind.RenderProcessUnresponsive)
        {
            // The page comes back empty; the channel hands it the last saved text when it reports ready.
            ViewModel.ActionError = new AppError(AppErrorKind.Failed,
                "The source editor crashed and was reloaded with the last saved text. Unsaved edits may be lost.");
            try
            {
                sender.Reload();
            }
            catch (Exception e)
            {
                _channel.ReportFailure($"The source editor could not be reloaded: {e.Message}");
            }
        }
    }

    // ---- preview

    private void PreviewWeb_NavigationStarting(CoreWebView2 sender, CoreWebView2NavigationStartingEventArgs args)
    {
        if (EditorWebPolicy.IsPreviewUrl(args.Uri)) return;
        // A link inside the PDF: open it in the browser, keep the preview.
        args.Cancel = true;
        OpenExternal(args.Uri);
    }

    private void PreviewWeb_NavigationCompleted(CoreWebView2 sender, CoreWebView2NavigationCompletedEventArgs args)
    {
        if (!args.IsSuccess && args.WebErrorStatus != CoreWebView2WebErrorStatus.OperationCanceled)
        {
            AppLog.Error($"document editor: preview did not load ({args.WebErrorStatus})");
            ViewModel.PreviewProblem = $"The PDF could not be shown ({args.WebErrorStatus}). Use “Open PDF” in the ⋯ menu.";
        }
    }

    private void PreviewWeb_ProcessFailed(CoreWebView2 sender, CoreWebView2ProcessFailedEventArgs args)
    {
        AppLog.Error($"document editor: preview process failed ({args.ProcessFailedKind}, {args.Reason})");
        ViewModel.PreviewProblem = "The PDF preview stopped. Save or compile to show it again, or use “Open PDF” in the ⋯ menu.";
        _previewToken = -1;
        if (args.ProcessFailedKind != CoreWebView2ProcessFailedKind.BrowserProcessExited)
        {
            try
            {
                sender.Reload();
            }
            catch (Exception e)
            {
                AppLog.Error("document editor: preview reload failed", e);
            }
        }
    }

    /// <summary>
    /// Show the PDF of the current document: copy it (the core rewrites the original in place) and navigate. Runs
    /// when the PDF changes and when the preview becomes visible; the web view starts on first use, while visible.
    /// </summary>
    private async Task UpdatePreviewAsync()
    {
        var token = ViewModel.PdfReloadToken;
        if (!ViewModel.HasPdf || ViewModel.ShowRevisions || token == _previewToken || _closed) return;
        _previewToken = token;
        var folder = PdfPreviewFiles.FolderFor(WebViewDataFolder, _documentId);
        var name = PdfPreviewFiles.Stage(ViewModel.PdfPath, folder, token);
        if (name is null)
        {
            ViewModel.PreviewProblem = $"The PDF could not be read ({ViewModel.PdfPath}). Compile again to recreate it.";
            return;
        }
        await (_previewReady ??= StartPreviewAsync());
        // A newer compile arrived while the preview started.
        if (_closed || token != ViewModel.PdfReloadToken || PreviewView.CoreWebView2 is not { } web) return;
        try
        {
            web.Navigate(PdfPreviewFiles.Url(name));
        }
        catch (Exception e)
        {
            AppLog.Error("document editor: preview navigation failed", e);
            ViewModel.PreviewProblem = $"The PDF could not be shown: {e.Message}";
        }
    }

    // ---- shared web view policy

    private void Web_NewWindowRequested(CoreWebView2 sender, CoreWebView2NewWindowRequestedEventArgs args)
    {
        args.Handled = true;
        OpenExternal(args.Uri);
    }

    private void Web_ContextMenuRequested(CoreWebView2 sender, CoreWebView2ContextMenuRequestedEventArgs args)
    {
        try
        {
            var items = args.MenuItems;
            for (var i = items.Count - 1; i >= 0; i--)
            {
                if (!EditorWebPolicy.KeepMenuItem(items[i].Name, DevTools)) items.RemoveAt(i);
            }
        }
        catch (Exception e)
        {
            AppLog.Error("document editor: filtering the context menu failed", e);
        }
    }

    private static void OpenExternal(string? url)
    {
        if (EditorWebPolicy.IsExternalLink(url)) App.Current.Shell.Open(url!);
        else AppLog.Info($"document editor: blocked navigation to {url}");
    }

    // ---- view model

    private void OnViewModelChanged(object? sender, PropertyChangedEventArgs e)
    {
        switch (e.PropertyName)
        {
            case nameof(DocumentEditorViewModel.WindowTitle):
                Title = ViewModel.WindowTitle;
                break;
            case nameof(DocumentEditorViewModel.PdfReloadToken):
            case nameof(DocumentEditorViewModel.ShowRevisions):
                _ = UpdatePreviewAsync();
                break;
            case nameof(DocumentEditorViewModel.SelectedRevision):
                SyncRevisionSelection();
                break;
        }
    }

    private void SyncRevisionSelection()
    {
        if (ReferenceEquals(RevisionList.SelectedItem, ViewModel.SelectedRevision)) return;
        _syncingSelection = true;
        try
        {
            RevisionList.SelectedItem = ViewModel.SelectedRevision;
            if (ViewModel.SelectedRevision is { } item) RevisionList.ScrollIntoView(item);
        }
        finally
        {
            _syncingSelection = false;
        }
    }

    private void RevisionList_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_syncingSelection) return;
        var item = RevisionList.SelectedItem as DocumentRevisionItem;
        if (ReferenceEquals(item, ViewModel.SelectedRevision)) return;
        _ = ViewModel.SelectRevisionAsync(item);
    }

    private void ErrorList_ItemClick(object sender, ItemClickEventArgs e) => ViewModel.GoToError(e.ClickedItem as CompileErrorItem);

    private void SaveButton_Click(object sender, RoutedEventArgs e) => _ = ViewModel.SaveAsync();

    private void CompileButton_Click(object sender, RoutedEventArgs e) => _ = ViewModel.CompileAsync();

    private void RestoreButton_Click(object sender, RoutedEventArgs e) => _ = ViewModel.RestoreSelectedRevisionAsync();

    private void NoteBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Enter) return;
        e.Handled = true;
        _ = ViewModel.SaveAsync();
    }

    private void AddKeyboardAccelerators()
    {
        // Keys pressed inside the source editor do not reach these: the page posts save/compile/close itself.
        void Add(VirtualKey key, Action action)
        {
            var accelerator = new KeyboardAccelerator { Key = key, Modifiers = VirtualKeyModifiers.Control };
            accelerator.Invoked += (_, e) =>
            {
                action();
                e.Handled = true;
            };
            Root.KeyboardAccelerators.Add(accelerator);
        }

        Root.KeyboardAcceleratorPlacementMode = KeyboardAcceleratorPlacementMode.Hidden;
        Add(VirtualKey.S, () => _ = ViewModel.SaveAsync());
        Add(VirtualKey.B, () => _ = ViewModel.CompileAsync());
        Add(VirtualKey.W, () => _ = RequestCloseAsync());
    }

    // ---- activation and closing

    private void OnActivated(object sender, WindowActivatedEventArgs args)
    {
        var shell = App.Current.Shell;
        if (args.WindowActivationState == WindowActivationState.Deactivated)
        {
            // Dialogs and pickers go back to the main window.
            if (ReferenceEquals(shell.ActiveWindow, this)) shell.ActiveWindow = null;
        }
        else if (!_closed)
        {
            shell.ActiveWindow = this;
            _current = this;
        }
    }

    private void OnClosing(AppWindow sender, AppWindowClosingEventArgs args)
    {
        if (_closeConfirmed || !ViewModel.IsDirty) return;
        args.Cancel = true;
        _ = RequestCloseAsync();
    }

    private async Task RequestCloseAsync()
    {
        if (_closed || !await ConfirmCloseAsync()) return;
        _closeConfirmed = true;
        Close();
    }

    /// <summary>Whether this window may close: asks Save / Don't save / Cancel when there are unsaved changes.</summary>
    private async Task<bool> ConfirmCloseAsync()
    {
        if (!ViewModel.IsDirty || _closeConfirmed) return true;
        if (_askingToClose) return false;
        _askingToClose = true;
        try
        {
            BringToFront();
            var dialog = new ContentDialog
            {
                Title = ViewModel.CloseQuestion,
                Content = new TextBlock { Text = "Your edits are lost if you close without saving.", TextWrapping = TextWrapping.Wrap },
                PrimaryButtonText = "Save",
                SecondaryButtonText = "Don't save",
                CloseButtonText = "Cancel",
                DefaultButton = ContentDialogButton.Primary,
            };
            // The dialog belongs to this window even when the question comes from the main window closing.
            App.Current.Shell.ActiveWindow = this;
            var result = await App.Current.Shell.ShowDialogAsync(dialog);
            var choice = result switch
            {
                ContentDialogResult.Primary => DocumentCloseChoice.Save,
                ContentDialogResult.Secondary => DocumentCloseChoice.Discard,
                _ => DocumentCloseChoice.Cancel,
            };
            return await ViewModel.ResolveCloseAsync(choice);
        }
        catch (Exception e)
        {
            AppLog.Error("document editor: asking to save before closing failed", e);
            return false;
        }
        finally
        {
            _askingToClose = false;
        }
    }

    private void OnClosed(object sender, WindowEventArgs args)
    {
        _closed = true;
        OpenWindows.Remove(_documentId);
        var shell = App.Current.Shell;
        if (ReferenceEquals(shell.ActiveWindow, this)) shell.ActiveWindow = null;
        if (ReferenceEquals(_current, this)) _current = OpenWindows.Values.LastOrDefault();
        ViewModel.PropertyChanged -= OnViewModelChanged;
        _channel.Send = null;
        foreach (var view in new[] { SourceView, PreviewView })
        {
            try
            {
                view.Close();
            }
            catch (Exception e)
            {
                AppLog.Error("document editor: closing a web view failed", e);
            }
        }
    }

    public void BringToFront()
    {
        if (AppWindow.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Minimized } presenter) presenter.Restore();
        Activate();
        SetForegroundWindow(WinRT.Interop.WindowNative.GetWindowHandle(this));
    }

    private void SetSize()
    {
        var scale = GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(this)) / 96.0;
        var area = DisplayArea.GetFromWindowId(AppWindow.Id, DisplayAreaFallback.Primary).WorkArea;
        var size = new SizeInt32(Math.Min((int)(1400 * scale), area.Width), Math.Min((int)(880 * scale), area.Height));
        // Windows places a new window by cascade, which can push a large one under the taskbar: keep it inside
        // the work area.
        var position = AppWindow.Position;
        var x = Math.Clamp(position.X, area.X, Math.Max(area.X, area.X + area.Width - size.Width));
        var y = Math.Clamp(position.Y, area.Y, Math.Max(area.Y, area.Y + area.Height - size.Height));
        AppWindow.MoveAndResize(new RectInt32(x, y, size.Width, size.Height));
        if (AppWindow.Presenter is OverlappedPresenter presenter)
        {
            presenter.PreferredMinimumWidth = (int)(820 * scale);
            presenter.PreferredMinimumHeight = (int)(480 * scale);
        }
    }

    [DllImport("user32.dll")]
    private static extern uint GetDpiForWindow(IntPtr hwnd);

    [DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(IntPtr hwnd);
}
