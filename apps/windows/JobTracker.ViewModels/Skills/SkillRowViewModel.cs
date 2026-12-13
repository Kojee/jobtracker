using CommunityToolkit.Mvvm.ComponentModel;
using JobTrackerCore;

namespace JobTracker.ViewModels.Skills;

/// <summary>
/// One skill in the ranking: name and aliases, category, the user's level (a ComboBox bound to
/// <see cref="LevelIndex"/>), and the demand: positions with a bar relative to the most requested skill, the share of
/// analysed positions, required and good-fit counts.
/// </summary>
public sealed partial class SkillRowViewModel : ObservableObject
{
    private readonly SkillsViewModel _owner;
    private readonly bool _ready;

    public SkillRowViewModel(SkillsViewModel owner, SkillRow row, int rank, uint maxPositions, uint positionsAnalysed,
        int goodFitScore)
    {
        _owner = owner;
        Row = row;
        Rank = rank;
        BarValue = maxPositions == 0 ? 0 : Math.Round(100.0 * row.positions / maxPositions, 1);
        PercentText = Percent(row.positions, positionsAnalysed);
        GoodFitToolTip = $"Positions with match score {goodFitScore}+ asking for {row.name}";
        LevelIndex = IndexOf(row.level);
        _ready = true;
    }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(Level), nameof(LevelLabel), nameof(LevelTone), nameof(IsLevelSetByUser),
        nameof(LevelToolTip), nameof(LevelPlaceholder))]
    public partial SkillRow Row { get; set; }

    public long Id => Row.id;
    public int Rank { get; }
    public string RankText => Rank.ToString();
    public string Name => Row.name;
    public bool HasAliases => Row.aliases.Count > 0;
    public string AliasesText => string.Join(", ", Row.aliases);
    public string NameToolTip => HasAliases ? $"Also known as: {AliasesText}" : Row.name;

    public string Category => Row.category;
    public string CategoryDisplay => SkillsQuery.CategoryDisplay(Row.category);
    public bool HasCategory => Row.category.Length > 0;

    public string Level => Row.level;
    public string LevelLabel => SkillLevelOption.Label(Row.level);
    public StatusTone LevelTone => SkillLevelOption.Tone(Row.level);
    public bool IsLevelSetByUser => Row.levelSetByUser;
    public string LevelToolTip => Row.levelSetByUser ? "Set by you: /skills keeps it" : "Guessed from your profile by /skills";
    /// <summary>Shown by the ComboBox when the core sends a level this app does not list.</summary>
    public string LevelPlaceholder => LevelLabel;
    public string LevelAccessibleName => $"Your level in {Row.name}";

    /// <summary>Index into <see cref="SkillLevelOption.All"/>; -1 for a level this app does not know.</summary>
    [ObservableProperty]
    public partial int LevelIndex { get; set; }

    partial void OnLevelIndexChanged(int value)
    {
        // -1 comes from the control (items not ready, recycling): never a choice of the user.
        if (!_ready || value < 0 || value >= SkillLevelOption.All.Count) return;
        var level = SkillLevelOption.All[value];
        if (level != Row.level) _ = _owner.SetLevelAsync(this, level);
    }

    /// <summary>Put the selector back on the stored level (after a failed save).</summary>
    internal void ResetLevelIndex() => LevelIndex = IndexOf(Row.level);

    private static int IndexOf(string level) => SkillLevelOption.All.ToList().IndexOf(level);

    public string PositionsText => Row.positions.ToString();
    /// <summary>0 to 100: the bar's length relative to the most requested skill.</summary>
    public double BarValue { get; }
    public string PercentText { get; }
    public string DemandAccessibleName => $"{Row.positions} positions, {PercentText}";

    public string RequiredText => Row.required.ToString();
    public bool HasRequired => Row.required > 0;
    public string RequiredToolTip => $"Positions listing {Row.name} as a requirement, not a nice-to-have";

    public string GoodFitText => Row.goodFit.ToString();
    public bool HasGoodFit => Row.goodFit > 0;
    public string GoodFitToolTip { get; }

    /// <summary>Zero counts are dimmed.</summary>
    public double RequiredOpacity => HasRequired ? 1 : 0.45;
    public double GoodFitOpacity => HasGoodFit ? 1 : 0.45;

    public static string Percent(uint n, uint total) =>
        total == 0 ? "0%" : $"{(int)Math.Round(100.0 * n / total, MidpointRounding.AwayFromZero)}%";
}
