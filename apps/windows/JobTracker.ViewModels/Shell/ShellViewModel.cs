using System.Collections.ObjectModel;
using System.ComponentModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;

namespace JobTracker.ViewModels;

/// <summary>One sidebar entry with its live badge.</summary>
public sealed partial class NavigationEntry(AppPageInfo info) : ObservableObject
{
    public AppPageInfo Info { get; } = info;
    public string Title => Info.Title;
    public string Glyph => Info.Glyph;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasBadge))]
    public partial int Badge { get; set; }

    public bool HasBadge => Badge > 0;
}

/// <summary>State of the main window around the pages: sidebar badges, server indicator, global error banner.</summary>
public sealed partial class ShellViewModel : ObservableObject
{
    private readonly ICoreClient _core;

    public ShellViewModel(ICoreClient core)
    {
        _core = core;
        Entries = new ObservableCollection<NavigationEntry>(AppPages.All.Select(p => new NavigationEntry(p)));
        _core.PropertyChanged += OnCoreChanged;
        Update();
    }

    public ICoreClient Core => _core;

    /// <summary>One entry per page, in <see cref="AppPage"/> order.</summary>
    public ObservableCollection<NavigationEntry> Entries { get; }

    public bool IsReady => _core.IsReady;
    public bool IsOpening => !_core.IsReady && _core.OpenError is null;
    public bool HasOpenError => _core.OpenError is not null;
    public string OpeningText => $"Opening {_core.DataDirectory}";
    public string OpenErrorText => _core.OpenError is { } e ? $"{e.Message}\n\nData folder: {_core.DataDirectory}" : "";

    public bool ServerRunning => _core.ServerStatus?.running == true;
    public string ServerText => _core.ServerStatus is { running: true } s ? $"Server on :{s.port}" : "Server off";
    public string ServerToolTip => _core.ServerStatus is { running: true } s
        ? $"MCP: {s.mcpUrl}"
        : "The local extension/MCP server is not running";

    public bool HasError => _core.LastError is not null;
    public string ErrorTitle => _core.LastError?.Title ?? "";
    public string ErrorMessage => _core.LastError?.Message ?? "";

    [RelayCommand]
    private void DismissError() => _core.LastError = null;

    [RelayCommand]
    private async Task RefreshAsync()
    {
        if (!_core.IsReady) return;
        await _core.RefreshStatsAsync();
        await _core.RefreshServerStatusAsync();
    }

    private void OnCoreChanged(object? sender, PropertyChangedEventArgs e) => Update();

    private void Update()
    {
        foreach (var entry in Entries) entry.Badge = AppPages.Badge(entry.Info.Page, _core.Stats);
        OnPropertyChanged(string.Empty);
    }
}
