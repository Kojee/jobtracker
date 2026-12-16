using JobTrackerCore;

namespace JobTracker.ViewModels.Guide;

/// <summary>
/// The steps of the "Get started" page, in the order a new user does them (the order of <c>INSTALL.md</c>). The macOS
/// guide has one more, "move the app to Applications": here the installer decides where the app goes, and the plugin
/// is installed from a copy whose path does not change.
/// </summary>
public enum GuideStep
{
    Server,
    Agent,
    UploadCv,
    Profile,
    Preferences,
    ScanFilters,
    Companies,
    Scan,
    Match,
    Prepare,
}

public enum GuideGroup
{
    Install = 1,
    Connect,
    FirstRun,
}

public enum GuideStepStatus
{
    Todo,
    Done,
    /// <summary>Not done, and something needs fixing first (server off, profile out of date, a scan that kept nothing).</summary>
    Attention,
}

/// <summary>Everything the checklist is computed from: what the core reports, plus the user's own tick.</summary>
public sealed record GuideFacts
{
    public bool ServerRunning { get; init; }
    /// <summary>The user ticked "my agent is connected". The app cannot see an agent until it calls a tool.</summary>
    public bool AgentConfirmed { get; init; }
    public bool HasCv { get; init; }
    /// <summary>The CV is a <c>.tex</c> file, which <c>/tailor</c> and <c>/prep</c> need.</summary>
    public bool CvIsLatex { get; init; }
    public bool ProfileExtracted { get; init; }
    /// <summary>A CV was uploaded after the last <c>/profile</c>.</summary>
    public bool ProfileStale { get; init; }
    public bool HasPreferences { get; init; }
    public bool HasScanFilters { get; init; }
    public int Companies { get; init; }
    public bool HasScanned { get; init; }
    public int Positions { get; init; }
    /// <summary>Open positions with a match score.</summary>
    public int Scored { get; init; }
    /// <summary>Positions that were prepared (Apply queue) or already moved past it.</summary>
    public int Prepared { get; init; }

    /// <summary>Something only an agent writes exists, so one has been connected at some point.</summary>
    public bool AgentEvidence => ProfileExtracted || HasScanned || Scored > 0;

    private static readonly string[] PastPreparation = ["applied", "interviewed", "offer", "rejected"];

    public static GuideFacts From(ProfileRow? profile, CoreStats? stats, ServerStatus? server, bool agentConfirmed)
    {
        var facts = new GuideFacts { ServerRunning = server?.running == true, AgentConfirmed = agentConfirmed };
        if (profile is not null)
        {
            var extracted = profile.profileExtractedAt is not null;
            facts = facts with
            {
                HasCv = profile.cvFile.Length > 0,
                CvIsLatex = profile.cvFile.EndsWith(".tex", StringComparison.OrdinalIgnoreCase),
                ProfileExtracted = extracted,
                ProfileStale = extracted && profile.needsExtraction,
                HasPreferences = !string.IsNullOrWhiteSpace(profile.preferences),
                HasScanFilters = profile.filterKeywords.Count + profile.filterLocations.Count
                    + profile.filterExcludeKeywords.Count + profile.filterExcludeLocations.Count > 0,
            };
        }
        if (stats is not null)
        {
            facts = facts with
            {
                Companies = stats.Companies,
                HasScanned = stats.LastScan is not null,
                Positions = stats.PositionsTotal,
                Scored = Math.Max(0, stats.PositionsOpen - stats.PositionsUnscored),
                Prepared = stats.PositionsReady + stats.PositionsReadyClosed
                    + PastPreparation.Sum(s => stats.ByStatus.GetValueOrDefault(s)),
            };
        }
        return facts;
    }
}

/// <summary>Which steps are done, which one is next, and the progress shown at the top of the page.</summary>
public sealed record GuideChecklist(GuideFacts Facts)
{
    public static readonly IReadOnlyList<GuideStep> Steps = Enum.GetValues<GuideStep>();

    /// <summary>Optional steps never count towards progress and are never "the next step".</summary>
    public static bool IsOptional(GuideStep step) => step == GuideStep.ScanFilters;

    public static readonly IReadOnlyList<GuideStep> Required = Steps.Where(s => !IsOptional(s)).ToList();

    public static GuideGroup Group(GuideStep step) => step switch
    {
        GuideStep.Server => GuideGroup.Install,
        GuideStep.Agent => GuideGroup.Connect,
        _ => GuideGroup.FirstRun,
    };

    public GuideStepStatus Status(GuideStep step) => step switch
    {
        GuideStep.Server => Facts.ServerRunning ? GuideStepStatus.Done : GuideStepStatus.Attention,
        GuideStep.Agent => DoneIf(Facts.AgentConfirmed || Facts.AgentEvidence),
        GuideStep.UploadCv => DoneIf(Facts.HasCv),
        GuideStep.Profile => Facts.ProfileStale ? GuideStepStatus.Attention : DoneIf(Facts.ProfileExtracted),
        GuideStep.Preferences => DoneIf(Facts.HasPreferences),
        GuideStep.ScanFilters => DoneIf(Facts.HasScanFilters),
        GuideStep.Companies => DoneIf(Facts.Companies > 0),
        // A scan that kept nothing is worth pointing at: the filters or the careers URLs are off.
        GuideStep.Scan => Facts.Positions == 0 && Facts.HasScanned ? GuideStepStatus.Attention : DoneIf(Facts.Positions > 0),
        GuideStep.Match => DoneIf(Facts.Scored > 0),
        GuideStep.Prepare => DoneIf(Facts.Prepared > 0),
        _ => throw new ArgumentOutOfRangeException(nameof(step), step, null),
    };

    private static GuideStepStatus DoneIf(bool done) => done ? GuideStepStatus.Done : GuideStepStatus.Todo;

    /// <summary>The first required step that is not done; null when the setup is complete.</summary>
    public GuideStep? Next => Required.Where(s => Status(s) != GuideStepStatus.Done).Select(s => (GuideStep?)s).FirstOrDefault();

    public int DoneCount => Required.Count(s => Status(s) == GuideStepStatus.Done);
    public bool IsComplete => Next is null;

    public bool IsGroupComplete(GuideGroup group) =>
        Required.Where(s => Group(s) == group).All(s => Status(s) == GuideStepStatus.Done);

    /// <summary>"Done", or "2 of 7" over the group's required steps.</summary>
    public string Summary(GuideGroup group)
    {
        var steps = Required.Where(s => Group(s) == group).ToList();
        var done = steps.Count(s => Status(s) == GuideStepStatus.Done);
        return done == steps.Count ? "Done" : $"{done} of {steps.Count}";
    }

    /// <summary>An empty data folder: the app opens on the guide instead of an empty Positions list.</summary>
    public static bool IsFreshInstall(CoreStats stats) => stats.Companies == 0 && stats.PositionsTotal == 0;
}
