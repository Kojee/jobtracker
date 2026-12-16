using System.ComponentModel;

namespace JobTracker;

/// <summary>Refresh a page when the data changes elsewhere (an agent, the browser extension, the CLI).</summary>
public static class LiveRefresh
{
    /// <summary>
    /// Call <paramref name="refresh"/> each time <see cref="ICoreClient.DataVersion"/> moves, until disposed. Changes
    /// that arrive while a refresh runs give one more refresh after it, not one each.
    /// </summary>
    public static IDisposable OnDataChanged(this ICoreClient core, Func<Task> refresh) => new Subscription(core, refresh);

    private sealed class Subscription : IDisposable
    {
        private readonly ICoreClient _core;
        private readonly Func<Task> _refresh;
        private bool _running, _again, _disposed;

        public Subscription(ICoreClient core, Func<Task> refresh)
        {
            _core = core;
            _refresh = refresh;
            _core.PropertyChanged += OnCoreChanged;
        }

        public void Dispose()
        {
            _disposed = true;
            _core.PropertyChanged -= OnCoreChanged;
        }

        private async void OnCoreChanged(object? sender, PropertyChangedEventArgs e)
        {
            if (e.PropertyName != nameof(ICoreClient.DataVersion)) return;
            if (_running)
            {
                _again = true;
                return;
            }
            _running = true;
            try
            {
                do
                {
                    _again = false;
                    if (_disposed) return;
                    try
                    {
                        await _refresh();
                    }
                    catch (Exception error)
                    {
                        _core.Report(error);
                    }
                } while (_again);
            }
            finally
            {
                _running = false;
            }
        }
    }
}
