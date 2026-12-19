using System.Diagnostics;
using JobTracker.UI.Pages;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.ApplicationModel.DataTransfer;
using Windows.Storage.Pickers;

namespace JobTracker.UI;

/// <summary><see cref="IShell"/> over WinUI and the Windows shell. Dialogs and pickers belong to the active window.</summary>
public sealed class WindowsShell : IShell
{
    private readonly SemaphoreSlim _dialogGate = new(1, 1);

    /// <summary>The window dialogs and pickers attach to: set by a secondary window (the editor) while it is active.</summary>
    public Window? ActiveWindow { get; set; }

    private Window Owner => ActiveWindow ?? App.Current.MainWindow ?? throw new InvalidOperationException("no window yet");

    private IntPtr OwnerHandle => WinRT.Interop.WindowNative.GetWindowHandle(Owner);

    public async Task<string?> PickFileAsync(IReadOnlyList<string> extensions)
    {
        var picker = new FileOpenPicker { SuggestedStartLocation = PickerLocationId.DocumentsLibrary };
        WinRT.Interop.InitializeWithWindow.Initialize(picker, OwnerHandle);
        if (extensions.Count == 0) picker.FileTypeFilter.Add("*");
        foreach (var extension in extensions) picker.FileTypeFilter.Add(extension.StartsWith('.') ? extension : "." + extension);
        var file = await picker.PickSingleFileAsync();
        return file?.Path;
    }

    public async Task<string?> PickFolderAsync()
    {
        var picker = new FolderPicker { SuggestedStartLocation = PickerLocationId.DocumentsLibrary };
        WinRT.Interop.InitializeWithWindow.Initialize(picker, OwnerHandle);
        picker.FileTypeFilter.Add("*");
        var folder = await picker.PickSingleFolderAsync();
        return folder?.Path;
    }

    public async Task<string?> PickSaveFileAsync(string suggestedName, string extension)
    {
        if (!extension.StartsWith('.')) extension = "." + extension;
        var picker = new FileSavePicker
        {
            SuggestedStartLocation = PickerLocationId.DocumentsLibrary,
            SuggestedFileName = Path.GetFileNameWithoutExtension(suggestedName),
        };
        WinRT.Interop.InitializeWithWindow.Initialize(picker, OwnerHandle);
        picker.FileTypeChoices.Add(extension.TrimStart('.').ToUpperInvariant() + " file", [extension]);
        var file = await picker.PickSaveFileAsync();
        return file?.Path;
    }

    public void CopyToClipboard(string text)
    {
        var package = new DataPackage();
        package.SetText(text);
        Clipboard.SetContent(package);
        // Keep the text available after the app exits.
        try
        {
            Clipboard.Flush();
        }
        catch (Exception)
        {
            // Another process holds the clipboard open for a moment; the content was still set.
        }
    }

    public void Open(string urlOrPath)
    {
        try
        {
            Process.Start(new ProcessStartInfo(urlOrPath) { UseShellExecute = true });
        }
        catch (Exception e)
        {
            App.Current.Core.Report(new AppError(AppErrorKind.Failed, $"Could not open {urlOrPath}: {e.Message}", e));
        }
    }

    public void RevealInFileExplorer(string path)
    {
        try
        {
            if (Directory.Exists(path)) Process.Start(new ProcessStartInfo(path) { UseShellExecute = true });
            else if (File.Exists(path)) Process.Start("explorer.exe", $"/select,\"{path}\"");
            else if (Path.GetDirectoryName(path) is { } parent && Directory.Exists(parent)) Process.Start(new ProcessStartInfo(parent) { UseShellExecute = true });
            else throw new FileNotFoundException("It does not exist.");
        }
        catch (Exception e)
        {
            App.Current.Core.Report(new AppError(AppErrorKind.Failed, $"Could not show {path}: {e.Message}", e));
        }
    }

    public async Task<bool> ConfirmAsync(string title, string message, string confirmLabel, bool destructive = false)
    {
        // WinUI allows one ContentDialog at a time per window.
        await _dialogGate.WaitAsync();
        try
        {
            var dialog = new ContentDialog
            {
                XamlRoot = Owner.Content.XamlRoot,
                Title = title,
                Content = new TextBlock { Text = message, TextWrapping = TextWrapping.Wrap },
                PrimaryButtonText = confirmLabel,
                CloseButtonText = "Cancel",
                DefaultButton = destructive ? ContentDialogButton.Close : ContentDialogButton.Primary,
            };
            return await dialog.ShowAsync() == ContentDialogResult.Primary;
        }
        finally
        {
            _dialogGate.Release();
        }
    }

    public async Task<string?> AskPassReasonAsync(string title)
    {
        var text = new TextBox
        {
            PlaceholderText = "Why not? e.g. France-only remote",
            TextWrapping = TextWrapping.Wrap,
        };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(text, "Why not interested");
        var picks = new VariableSizedWrapGrid { Orientation = Orientation.Horizontal, ItemHeight = 36 };
        var toggles = new List<Microsoft.UI.Xaml.Controls.Primitives.ToggleButton>();
        void Sync()
        {
            var on = PassReason.Picks(text.Text);
            foreach (var t in toggles) t.IsChecked = on.Contains((string)t.Content);
        }
        foreach (var pick in PassReason.QuickPicks)
        {
            var toggle = new Microsoft.UI.Xaml.Controls.Primitives.ToggleButton { Content = pick, Margin = new Thickness(0, 0, 4, 4) };
            toggle.Click += (_, _) =>
            {
                text.Text = PassReason.Toggling(pick, text.Text);
                Sync();
            };
            toggles.Add(toggle);
            picks.Children.Add(toggle);
        }
        text.TextChanged += (_, _) => Sync();
        var content = new StackPanel { Spacing = 8, MinWidth = 380 };
        content.Children.Add(new TextBlock
        {
            Text = "Saying why helps /match score positions like this one lower.",
            TextWrapping = TextWrapping.Wrap,
        });
        content.Children.Add(picks);
        content.Children.Add(text);
        var dialog = new ContentDialog
        {
            Title = $"Not interested in {title}?",
            Content = content,
            PrimaryButtonText = "Not interested",
            SecondaryButtonText = "Skip",
            CloseButtonText = "Cancel",
            DefaultButton = ContentDialogButton.Primary,
        };
        return await ShowDialogAsync(dialog) switch
        {
            ContentDialogResult.Primary => text.Text.Trim(),
            ContentDialogResult.Secondary => "",
            _ => null,
        };
    }

    /// <summary>Show a custom dialog (a form) on the active window, one at a time. Returns the dialog's result.</summary>
    public async Task<ContentDialogResult> ShowDialogAsync(ContentDialog dialog)
    {
        await _dialogGate.WaitAsync();
        try
        {
            dialog.XamlRoot = Owner.Content.XamlRoot;
            return await dialog.ShowAsync();
        }
        finally
        {
            _dialogGate.Release();
        }
    }

    public void OpenDocumentEditor(long documentId) => DocumentEditorWindow.Show(documentId);

    public void Navigate(AppPage page)
    {
        App.Current.MainWindow?.Navigate(page);
        App.Current.MainWindow?.BringToFront();
    }

    public void ShowPosition(long positionId)
    {
        App.Current.MainWindow?.Navigate(AppPage.Positions, positionId);
        App.Current.MainWindow?.BringToFront();
    }
}
