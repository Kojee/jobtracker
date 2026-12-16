using JobTracker.ViewModels.Guide;

namespace JobTracker;

/// <summary>
/// The pages of the main window. The order gives the Ctrl+number shortcuts, so append new pages;
/// <see cref="AppPages.InGroup"/> gives the sidebar order. Adding a page: add a value here, an entry in
/// <see cref="AppPages.All"/>, and map it to a WinUI page type in the app's <c>MainWindow</c>.
/// </summary>
public enum AppPage
{
    Positions,
    Apply,
    Companies,
    Scans,
    Skills,
    Applications,
    Profile,
    Connect,
    Guide,
}

/// <summary>Sidebar groups.</summary>
public enum AppPageGroup
{
    Work,
    Sources,
    You,
    Setup,
}

/// <param name="Key">Stable lower-case name: the <c>--section</c> value and what the settings remember.</param>
/// <param name="Glyph">A Segoe Fluent Icons code point.</param>
public sealed record AppPageInfo(AppPage Page, string Key, string Title, string Glyph, AppPageGroup Group)
{
    /// <summary>The page's Ctrl+number shortcut, from 1.</summary>
    public int Number => (int)Page + 1;
}

public static class AppPages
{
    public static readonly IReadOnlyList<AppPageInfo> All =
    [
        new(AppPage.Positions, "positions", "Positions", "", AppPageGroup.Work),
        new(AppPage.Apply, "apply", "Apply", "", AppPageGroup.Work),
        new(AppPage.Companies, "companies", "Companies", "", AppPageGroup.Sources),
        new(AppPage.Scans, "scans", "Scans", "", AppPageGroup.Sources),
        new(AppPage.Skills, "skills", "Skills", "", AppPageGroup.Sources),
        new(AppPage.Applications, "applications", "Applications", "", AppPageGroup.Work),
        new(AppPage.Profile, "profile", "Profile", "", AppPageGroup.You),
        new(AppPage.Connect, "connect", "Connect", "", AppPageGroup.Setup),
        new(AppPage.Guide, "guide", "Get started", "\uE9D5", AppPageGroup.Setup),
    ];

    public static AppPageInfo Info(this AppPage page) => All[(int)page];

    public static string GroupTitle(AppPageGroup group) => group switch
    {
        AppPageGroup.Work => "Job search",
        AppPageGroup.Sources => "Sources",
        AppPageGroup.You => "You",
        _ => "Setup",
    };

    /// <summary>The group's pages, top to bottom: the guide comes before the Connect page it leads to.</summary>
    public static IEnumerable<AppPageInfo> InGroup(AppPageGroup group) =>
        All.Where(p => p.Group == group).OrderBy(p => p.Page == AppPage.Guide ? 0 : 1);

    /// <summary>
    /// The page to show at launch: the one asked for on the command line, the guide while the data folder is empty,
    /// else the last one used.
    /// </summary>
    public static AppPage Initial(string? section, string? lastPage, CoreStats? stats) =>
        FromKey(section)
        ?? (stats is not null && GuideChecklist.IsFreshInstall(stats) ? AppPage.Guide : FromKey(lastPage))
        ?? AppPage.Positions;

    /// <summary>The page with that key ("apply"), case-insensitive; null when unknown or empty.</summary>
    public static AppPage? FromKey(string? key) =>
        All.FirstOrDefault(p => string.Equals(p.Key, key?.Trim(), StringComparison.OrdinalIgnoreCase))?.Page;

    /// <summary>The badge next to a page in the sidebar: counts from the stats; 0 hides it.</summary>
    public static int Badge(AppPage page, CoreStats? stats) => stats is null
        ? 0
        : page switch
        {
            AppPage.Positions => stats.PositionsNew,
            AppPage.Apply => stats.PositionsReady + stats.PositionsReadyClosed,
            AppPage.Scans => stats.SnapshotsNeedingReview + stats.CapturesPending,
            _ => 0,
        };
}
