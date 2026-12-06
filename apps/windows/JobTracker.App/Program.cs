using System.Runtime.InteropServices;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.Windows.AppLifecycle;

namespace JobTracker.UI;

/// <summary>
/// Entry point (instead of the XAML-generated one): the app is single-instance per data folder, because the
/// database and the local server port belong to one process. A second launch brings the first window forward.
/// </summary>
public static class Program
{
    [STAThread]
    private static int Main(string[] args)
    {
        WinRT.ComWrappersSupport.InitializeComWrappers();

        var options = LaunchOptions.Parse(args);
        var settings = AppSettings.Load();
        var dataDirectory = DataDirectory.Resolve(options, settings);

        try
        {
            if (RedirectedToRunningInstance(dataDirectory)) return 0;
        }
        catch (Exception e)
        {
            // Without the lifecycle API the app still works; two instances would just share the folder badly.
            AppLog.Error("single-instance check failed", e);
        }

        Application.Start(_ =>
        {
            var context = new DispatcherQueueSynchronizationContext(DispatcherQueue.GetForCurrentThread());
            SynchronizationContext.SetSynchronizationContext(context);
            _ = new App(options, settings, dataDirectory);
        });
        return 0;
    }

    private static bool RedirectedToRunningInstance(string dataDirectory)
    {
        var key = "JobTracker|" + dataDirectory.TrimEnd('\\', '/').ToUpperInvariant();
        var activation = AppInstance.GetCurrent().GetActivatedEventArgs();
        var main = AppInstance.FindOrRegisterForKey(key);
        if (main.IsCurrent) return false;

        // Redirect on another thread and wait while pumping COM: blocking this STA thread would deadlock.
        var done = CreateEvent(IntPtr.Zero, true, false, null);
        Task.Run(() =>
        {
            try
            {
                main.RedirectActivationToAsync(activation).AsTask().Wait();
            }
            finally
            {
                SetEvent(done);
            }
        });
        const uint CWMO_DEFAULT = 0;
        const uint INFINITE = 0xFFFFFFFF;
        _ = CoWaitForMultipleObjects(CWMO_DEFAULT, INFINITE, 1, [done], out _);
        CloseHandle(done);
        return true;
    }

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr CreateEvent(IntPtr attributes, bool manualReset, bool initialState, string? name);

    [DllImport("kernel32.dll")]
    private static extern bool SetEvent(IntPtr handle);

    [DllImport("kernel32.dll")]
    private static extern bool CloseHandle(IntPtr handle);

    [DllImport("ole32.dll")]
    private static extern uint CoWaitForMultipleObjects(uint flags, uint timeout, ulong count, IntPtr[] handles, out uint index);
}
