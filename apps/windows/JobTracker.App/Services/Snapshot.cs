using System.Runtime.InteropServices.WindowsRuntime;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Graphics.Imaging;
using Windows.Storage.Streams;

namespace JobTracker.UI;

/// <summary>
/// Development aid (see <see cref="LaunchOptions"/>): render a window's XAML content into a PNG, so scripts and
/// agents can check a screen without driving the UI. Popups (dialogs, flyouts) and WebView2 content are not part
/// of the XAML tree a render captures; use a screen capture for those.
/// </summary>
public static class Snapshot
{
    public static void ScheduleIfRequested(Window window, LaunchOptions options)
    {
        if (string.IsNullOrEmpty(options.SnapshotPath)) return;
        var timer = window.DispatcherQueue.CreateTimer();
        timer.Interval = TimeSpan.FromSeconds(Math.Max(0.1, options.SnapshotDelaySeconds));
        timer.IsRepeating = false;
        timer.Tick += async (_, _) =>
        {
            var path = Path.GetFullPath(options.SnapshotPath);
            try
            {
                // With --document the editor window is the subject, when it is open.
                var subject = options.Document is not null ? Pages.DocumentEditorWindow.Current ?? window : window;
                await SaveAsync(subject, path);
                AppLog.Info($"snapshot written to {path}");
            }
            catch (Exception e)
            {
                AppLog.Error($"snapshot FAILED for {path}", e);
                try
                {
                    File.WriteAllText(path + ".error.txt", e.ToString());
                }
                catch (IOException)
                {
                }
            }
            if (options.QuitAfterSnapshot)
            {
                // Close the window the normal way (its Closed handler stops the server and closes the database),
                // then let WinUI end the message loop. Environment.Exit from inside a dispatcher callback tears
                // the loop down under CoreMessaging and the process fail-fasts (0xC0000602) on Windows 10.
                window.Close();
                Application.Current.Exit();
            }
        };
        timer.Start();
    }

    public static async Task SaveAsync(Window window, string path)
    {
        if (window.Content is not FrameworkElement root) throw new InvalidOperationException("the window has no content");
        var bitmap = new RenderTargetBitmap();
        // On the CI runner the render of the editor's longest diff now and then never completes; give up with a
        // logged reason instead of waiting until the script kills the app.
        var render = bitmap.RenderAsync(root).AsTask();
        if (await Task.WhenAny(render, Task.Delay(TimeSpan.FromSeconds(20))) != render)
            throw new TimeoutException("the render did not finish within 20 s");
        await render;
        var pixels = (await bitmap.GetPixelsAsync()).ToArray();

        using var stream = new InMemoryRandomAccessStream();
        var encoder = await BitmapEncoder.CreateAsync(BitmapEncoder.PngEncoderId, stream);
        encoder.SetPixelData(BitmapPixelFormat.Bgra8, BitmapAlphaMode.Premultiplied, (uint)bitmap.PixelWidth,
            (uint)bitmap.PixelHeight, 96, 96, pixels);
        await encoder.FlushAsync();

        var bytes = new byte[stream.Size];
        using (var reader = new DataReader(stream.GetInputStreamAt(0)))
        {
            await reader.LoadAsync((uint)stream.Size);
            reader.ReadBytes(bytes);
        }
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        await File.WriteAllBytesAsync(path, bytes);
    }
}
