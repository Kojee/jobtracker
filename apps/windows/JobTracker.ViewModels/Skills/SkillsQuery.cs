using JobTrackerCore;

namespace JobTracker.ViewModels.Skills;

/// <summary><c>SkillLevel</c> values (types::domain) with the labels the Skills page uses.</summary>
public static class SkillLevelOption
{
    public static readonly IReadOnlyList<string> All = ["unknown", "learning", "known"];

    public static string Label(string level) => level switch
    {
        "unknown" => "Don't know",
        "learning" => "Learning",
        "known" => "Know",
        _ => StatusStyle.Humanize(level),
    };

    public static StatusTone Tone(string level) => level switch
    {
        "known" => StatusTone.Positive,
        "learning" => StatusTone.Attention,
        _ => StatusTone.Muted,
    };
}

/// <summary>Columns of the Skills ranking that can be sorted.</summary>
public enum SkillSortColumn
{
    Positions,
    Name,
    Category,
    Required,
    GoodFit,
}

/// <summary>
/// Filters and order of the Skills ranking. The default answers "what should I learn next": unknown skills only,
/// the most requested first.
/// </summary>
public sealed record SkillsQuery(string Search = "", string? Category = null, bool UnknownOnly = true)
{
    /// <summary>Skills passing the filters. Search matches the name and the aliases.</summary>
    public List<SkillRow> Filter(IEnumerable<SkillRow> skills)
    {
        var q = Search.Trim();
        return skills.Where(s =>
                (!UnknownOnly || s.level == "unknown")
                && (Category is null || s.category == Category)
                && (q.Length == 0
                    || s.aliases.Prepend(s.name).Any(n => n.Contains(q, StringComparison.CurrentCultureIgnoreCase))))
            .ToList();
    }

    /// <summary>Filter, then sort by the column; ties fall back to positions (desc), then name.</summary>
    public List<SkillRow> Apply(IEnumerable<SkillRow> skills, SkillSortColumn column = SkillSortColumn.Positions,
        bool descending = true)
    {
        var rows = Filter(skills);
        rows.Sort((a, b) =>
        {
            var c = column switch
            {
                SkillSortColumn.Name => StringComparer.CurrentCultureIgnoreCase.Compare(a.name, b.name),
                SkillSortColumn.Category => StringComparer.Ordinal.Compare(a.category, b.category),
                SkillSortColumn.Required => a.required.CompareTo(b.required),
                SkillSortColumn.GoodFit => a.goodFit.CompareTo(b.goodFit),
                _ => a.positions.CompareTo(b.positions),
            };
            if (c != 0) return descending ? -c : c;
            if (a.positions != b.positions) return b.positions.CompareTo(a.positions);
            return StringComparer.CurrentCultureIgnoreCase.Compare(a.name, b.name);
        });
        return rows;
    }

    /// <summary>Distinct non-empty categories, alphabetical.</summary>
    public static List<string> Categories(IEnumerable<SkillRow> skills) =>
        skills.Select(s => s.category).Where(c => c.Length > 0).Distinct().Order(StringComparer.Ordinal).ToList();

    /// <summary>The most requested skill the user does not know yet (name order breaks ties).</summary>
    public static SkillRow? BiggestGap(IEnumerable<SkillRow> skills) =>
        skills.Where(s => s.level == "unknown")
            .OrderByDescending(s => s.positions)
            .ThenBy(s => s.name, StringComparer.CurrentCultureIgnoreCase)
            .FirstOrDefault();

    /// <summary>"ai_ml" becomes "ai/ml", as the categories are shown.</summary>
    public static string CategoryDisplay(string category) => category.Replace('_', '/');
}
