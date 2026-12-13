using JobTrackerCore;

namespace JobTracker.ViewModels.Positions;

/// <summary>
/// Everything the toolbar controls, turned into the core query. All filtering is server-side: the core's
/// <c>hide_applied</c> hides applied/interviewed/offer/rejected and anything with an application date, and both hide
/// toggles are ignored while a status is picked (as in the macOS app).
/// </summary>
public sealed record PositionListOptions
{
    /// <summary>Null: all statuses.</summary>
    public string? Status { get; init; }
    public bool OpenOnly { get; init; } = true;
    public bool HideApplied { get; init; } = true;
    public bool HideNotInterested { get; init; } = true;
    public string Search { get; init; } = "";
    /// <summary>A <see cref="PositionSort.Key"/>.</summary>
    public string Sort { get; init; } = "priority";

    public static readonly PositionListOptions Default = new();

    /// <summary>True when the hide toggles have any effect (no status picked).</summary>
    public bool HideTogglesApply => Status is null;

    /// <summary>The core query. Search is trimmed and dropped when empty; the default sort is sent as null.</summary>
    public PositionFilter Filter
    {
        get
        {
            var query = Search.Trim();
            return new PositionFilter(
                status: Status,
                openOnly: OpenOnly,
                hideApplied: HideTogglesApply && HideApplied,
                hideNotInterested: HideTogglesApply && HideNotInterested,
                search: query.Length == 0 ? null : query,
                sort: Sort == "priority" ? null : Sort);
        }
    }

    /// <summary>The same query without the hide toggles: the difference in count is what they hide.</summary>
    public PositionFilter FilterWithoutHiding => Filter with { hideApplied = false, hideNotInterested = false };

    /// <summary>True when the hide toggles currently remove anything from the query.</summary>
    public bool Hides => HideTogglesApply && (HideApplied || HideNotInterested);
}
