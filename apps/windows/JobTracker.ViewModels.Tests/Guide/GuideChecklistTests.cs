using JobTracker.ViewModels.Guide;
using JobTrackerCore;

namespace JobTracker.Tests;

/// <summary>The same cases as the macOS <c>GuideTests</c>, so the two checklists keep the same rules.</summary>
public class GuideChecklistTests
{
    private const string Extracted = "2026-10-01T08:05:00.000000Z";

    private static readonly ProfileRow Blank = Fixtures.Profile with
    {
        cvFile = "", preferences = "", filterLocations = [], filterKeywords = [], filterExcludeKeywords = [],
        filterExcludeLocations = [], profileExtractedAt = null, needsExtraction = false,
    };

    private static CoreStats Stats(int companies = 0, int open = 0, int unscored = 0, int ready = 0, bool scanned = false,
        params (string Status, int Count)[] byStatus) => new()
    {
        Companies = companies,
        PositionsOpen = open,
        PositionsUnscored = unscored,
        PositionsReady = ready,
        ByStatus = byStatus.ToDictionary(s => s.Status, s => s.Count),
        LastScan = scanned ? new CoreStats.LastScanInfo { Id = 1, StartedAt = Fixtures.Now } : null,
    };

    private static GuideFacts Facts(ProfileRow? profile = null, CoreStats? stats = null, bool running = true, bool confirmed = false) =>
        GuideFacts.From(profile, stats, Fixtures.ServerStatus with { running = running }, confirmed);

    [Fact]
    public void FactsFromAnEmptyDataFolder()
    {
        Assert.Equal(new GuideFacts { ServerRunning = true }, Facts(Blank, Stats()));
        Assert.False(Facts(Blank, Stats()).AgentEvidence);
        Assert.Equal(new GuideFacts(), GuideFacts.From(null, null, null, false));
    }

    [Fact]
    public void FactsReadTheProfile()
    {
        var pdf = Facts(Blank with { cvFile = "cv/Ada.PDF", preferences = " \n " });
        Assert.True(pdf.HasCv);
        Assert.False(pdf.CvIsLatex);
        Assert.False(pdf.HasPreferences); // whitespace is not a preference

        var tex = Facts(Blank with
        {
            cvFile = "cv/base.TEX", profileExtractedAt = Extracted, preferences = "Remote", filterExcludeKeywords = ["intern"],
        });
        Assert.True(tex.CvIsLatex);
        Assert.True(tex.ProfileExtracted);
        Assert.False(tex.ProfileStale);
        Assert.True(tex.HasPreferences);
        Assert.True(tex.HasScanFilters); // any of the four lists counts
        Assert.True(tex.AgentEvidence);

        Assert.True(Facts(Blank with { cvFile = "a.tex", profileExtractedAt = Extracted, needsExtraction = true }).ProfileStale);
        // Never extracted is to do, not stale.
        Assert.False(Facts(Blank with { cvFile = "a.tex", needsExtraction = true }).ProfileStale);
    }

    [Fact]
    public void FactsReadTheStats()
    {
        var f = Facts(stats: Stats(3, 10, 4, 2, true, ("new", 9), ("applied", 1), ("rejected", 2), ("not_interested", 5)));
        Assert.Equal(3, f.Companies);
        Assert.Equal(17, f.Positions);
        Assert.Equal(6, f.Scored);
        Assert.Equal(5, f.Prepared); // the Apply queue plus applied and rejected
        Assert.True(f.HasScanned);
        Assert.Equal(0, Facts(stats: Stats(open: 1, unscored: 3)).Scored); // never negative
    }

    [Fact]
    public void AFreshInstallStartsAtTheAgentStep()
    {
        var list = new GuideChecklist(Facts(Blank, Stats()));
        Assert.Equal(GuideStep.Agent, list.Next);
        Assert.Equal(1, list.DoneCount);
        Assert.Equal(9, GuideChecklist.Required.Count);
        Assert.False(list.IsComplete);
        Assert.Equal("Done", list.Summary(GuideGroup.Install));
        Assert.Equal("0 of 1", list.Summary(GuideGroup.Connect));
        Assert.Equal("0 of 7", list.Summary(GuideGroup.FirstRun));
        Assert.True(list.IsGroupComplete(GuideGroup.Install));
        Assert.False(list.IsGroupComplete(GuideGroup.FirstRun));
    }

    [Fact]
    public void AStoppedServerNeedsAttentionFirst()
    {
        var list = new GuideChecklist(Facts(running: false));
        Assert.Equal(GuideStepStatus.Attention, list.Status(GuideStep.Server));
        Assert.Equal(GuideStep.Server, list.Next);
    }

    [Fact]
    public void TheAgentStepIsDoneByTheUserOrByEvidence()
    {
        Assert.Equal(GuideStepStatus.Todo, new GuideChecklist(Facts()).Status(GuideStep.Agent));
        Assert.Equal(GuideStepStatus.Done, new GuideChecklist(Facts(confirmed: true)).Status(GuideStep.Agent));
        Assert.Equal(GuideStepStatus.Done, new GuideChecklist(Facts(stats: Stats(scanned: true))).Status(GuideStep.Agent));
    }

    [Fact]
    public void TheOptionalStepIsNeverNext()
    {
        var list = new GuideChecklist(new GuideFacts
        {
            ServerRunning = true, AgentConfirmed = true, HasCv = true, ProfileExtracted = true, HasPreferences = true,
        });
        Assert.Equal(GuideStepStatus.Todo, list.Status(GuideStep.ScanFilters));
        Assert.Equal(GuideStep.Companies, list.Next);
        Assert.DoesNotContain(GuideStep.ScanFilters, GuideChecklist.Required);
    }

    [Fact]
    public void AStaleProfileAndAnEmptyScanNeedAttention()
    {
        var facts = new GuideFacts { ProfileExtracted = true, ProfileStale = true, HasScanned = true };
        var list = new GuideChecklist(facts);
        Assert.Equal(GuideStepStatus.Attention, list.Status(GuideStep.Profile));
        Assert.Equal(GuideStepStatus.Attention, list.Status(GuideStep.Scan)); // a scan ran and kept nothing
        Assert.Equal(GuideStepStatus.Done, new GuideChecklist(facts with { Positions = 4 }).Status(GuideStep.Scan));
    }

    [Fact]
    public void ACompleteSetup()
    {
        var profile = Blank with { cvFile = "cv/base.tex", profileExtractedAt = Extracted, preferences = "Remote" };
        var list = new GuideChecklist(Facts(profile, Stats(2, 5, 1, 1, true, ("new", 5))));
        Assert.Null(list.Next);
        Assert.True(list.IsComplete);
        Assert.Equal(GuideChecklist.Required.Count, list.DoneCount);
        Assert.Equal("Done", list.Summary(GuideGroup.FirstRun));
    }

    [Fact]
    public void AFreshInstallHasNoCompaniesAndNoPositions()
    {
        Assert.True(GuideChecklist.IsFreshInstall(Stats()));
        Assert.False(GuideChecklist.IsFreshInstall(Stats(companies: 1)));
        Assert.False(GuideChecklist.IsFreshInstall(Stats(byStatus: ("new", 1))));
    }
}
