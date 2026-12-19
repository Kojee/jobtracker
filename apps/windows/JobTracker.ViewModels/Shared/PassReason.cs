namespace JobTracker;

/// <summary>
/// Why the user passed on a position (status Not interested), like the macOS <c>PassReason</c>. Free text, started
/// from quick picks ("Location, Company: France-only remote"); /match reads it so positions like the ones turned
/// down score lower.
/// </summary>
public static class PassReason
{
    public static IReadOnlyList<string> QuickPicks { get; } = ["Location", "Company", "Role type", "Seniority", "Stack", "Salary"];

    /// <summary>The comma-separated picks at the start of <paramref name="text"/> (before any ": " detail).</summary>
    public static IReadOnlyList<string> Picks(string text)
    {
        var colon = text.IndexOf(": ", StringComparison.Ordinal);
        var head = colon >= 0 ? text[..colon] : text;
        return head.Split(',').Select(p => p.Trim()).Where(p => QuickPicks.Contains(p)).ToList();
    }

    /// <summary><paramref name="text"/> with <paramref name="pick"/> added to or removed from the leading picks, keeping the detail.</summary>
    public static string Toggling(string pick, string text)
    {
        var trimmed = text.Trim();
        var picks = Picks(trimmed).ToList();
        string detail;
        if (picks.Count == 0) detail = trimmed;
        else
        {
            var colon = trimmed.IndexOf(": ", StringComparison.Ordinal);
            detail = colon >= 0 ? trimmed[(colon + 2)..] : "";
        }
        if (!picks.Remove(pick)) picks.Add(pick);
        var ordered = QuickPicks.Where(picks.Contains).ToList();
        if (ordered.Count == 0) return detail;
        var head = string.Join(", ", ordered);
        return detail.Length == 0 ? head : $"{head}: {detail}";
    }
}

/// <summary>One quick pick in the reason editor: a toggle button bound to <see cref="IsOn"/>.</summary>
public sealed partial class PassReasonPick(string label, Func<string> text, Action<string> setText)
    : CommunityToolkit.Mvvm.ComponentModel.ObservableObject
{
    public string Label { get; } = label;

    public bool IsOn
    {
        get => PassReason.Picks(text()).Contains(Label);
        set
        {
            if (value == IsOn) return;
            setText(PassReason.Toggling(Label, text()));
        }
    }

    public void Refresh() => OnPropertyChanged(nameof(IsOn));
}
