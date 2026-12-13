using JobTracker.ViewModels.Positions;
using JobTrackerCore;

namespace JobTracker.Tests;

/// <summary>Ports macOS PositionsTests: score bands, options to filter, prep answers, freshness, documents.</summary>
public class PositionFormattingTests
{
    [Fact]
    public void ScoreBands()
    {
        Assert.Equal(ScoreBand.None, JobTracker.ViewModels.Positions.ScoreBands.Of(null));
        Assert.Equal(ScoreBand.Low, JobTracker.ViewModels.Positions.ScoreBands.Of(0));
        Assert.Equal(ScoreBand.Low, JobTracker.ViewModels.Positions.ScoreBands.Of(44));
        Assert.Equal(ScoreBand.WorthALook, JobTracker.ViewModels.Positions.ScoreBands.Of(45));
        Assert.Equal(ScoreBand.WorthALook, JobTracker.ViewModels.Positions.ScoreBands.Of(69));
        Assert.Equal(ScoreBand.Strong, JobTracker.ViewModels.Positions.ScoreBands.Of(70));
        Assert.Equal(ScoreBand.Strong, JobTracker.ViewModels.Positions.ScoreBands.Of(100));
        Assert.Equal("Worth a look", ScoreBand.WorthALook.Label());
        Assert.Equal(StatusTone.Positive, ScoreBand.Strong.Tone());
        Assert.Equal(StatusTone.Muted, ScoreBand.None.Tone());
    }

    [Fact]
    public void DefaultOptionsMapToOpenOnlyPrioritySortAndHiding()
    {
        var f = PositionListOptions.Default.Filter;
        Assert.True(f.openOnly);
        Assert.Null(f.status);
        Assert.Null(f.search);
        Assert.Null(f.sort);
        Assert.Null(f.limit);
        Assert.Null(f.offset);
        Assert.False(f.preparedOnly);
        Assert.True(f.hideApplied);
        Assert.True(f.hideNotInterested);
        Assert.True(PositionListOptions.Default.Hides);
        var unhidden = PositionListOptions.Default.FilterWithoutHiding;
        Assert.False(unhidden.hideApplied);
        Assert.False(unhidden.hideNotInterested);
        Assert.True(unhidden.openOnly);
    }

    [Fact]
    public void OptionsMapStatusSearchAndSort()
    {
        var o = PositionListOptions.Default with { Status = "applied", OpenOnly = false, Search = "  rust berlin \n", Sort = "first_seen" };
        var f = o.Filter;
        Assert.Equal("applied", f.status);
        Assert.False(f.openOnly);
        Assert.Equal("rust berlin", f.search);
        Assert.Equal("first_seen", f.sort);
        Assert.False(f.hideApplied);
        Assert.False(f.hideNotInterested);
        Assert.False(o.HideTogglesApply);
        Assert.False(o.Hides);

        Assert.Null((o with { Search = "   " }).Filter.search);
        Assert.Equal(["priority", "score", "first_seen", "company", "title"], PositionSort.All.Select(s => s.Key));
    }

    [Fact]
    public void PrepAnswersDecoding()
    {
        const string json = """
            [{"question":"Why us?","answer":"Agents."},{"question":"Notice","answer":""},
             {"question":"  ","answer":"dropped"},{"answer":"no question"},{"question":"No answer"}, 3]
            """;
        Assert.Equal(
            [new PrepAnswer("Why us?", "Agents."), new PrepAnswer("Notice", ""), new PrepAnswer("No answer", "")],
            PrepAnswer.Decode(json));
        Assert.Empty(PrepAnswer.Decode("[]"));
        Assert.Empty(PrepAnswer.Decode(""));
        Assert.Empty(PrepAnswer.Decode(null));
        Assert.Empty(PrepAnswer.Decode("{not json"));
        Assert.Empty(PrepAnswer.Decode("""{"question":"x"}"""));
    }

    [Fact]
    public void FreshnessPrefersPostedAtOverFirstSeen()
    {
        var now = DateFormatting.Parse("2026-11-03T09:15:00Z")!.Value;
        var posted = Fixtures.Positions[0]; // posted 2026-10-31
        Assert.True(PositionFormatting.Freshness(posted).IsPosted);
        Assert.True(PositionFormatting.IsFresh(posted, now));

        var unposted = Fixtures.Positions[3]; // first seen 2026-10-01
        Assert.False(PositionFormatting.Freshness(unposted).IsPosted);
        Assert.False(PositionFormatting.IsFresh(unposted, now));
    }

    [Fact]
    public void SkillLevelTonesAndDocumentLabels()
    {
        Assert.Equal(StatusTone.Positive, PositionFormatting.SkillLevelTone("known"));
        Assert.Equal(StatusTone.Attention, PositionFormatting.SkillLevelTone("learning"));
        Assert.Equal(StatusTone.Muted, PositionFormatting.SkillLevelTone("unknown"));
        Assert.Equal("Tailored CV", PositionFormatting.DocumentLabel("cv"));
        Assert.Equal("Cover letter", PositionFormatting.DocumentLabel("cover_letter"));
        Assert.Equal("Reference letter", PositionFormatting.DocumentLabel("reference_letter"));
        Assert.Equal("Compiled", PositionFormatting.DocumentStatus("ok").Label);
        Assert.Equal(StatusTone.Negative, PositionFormatting.DocumentStatus("error").Tone);
        Assert.Equal("Not compiled", PositionFormatting.DocumentStatus("never").Label);
    }

    [Fact]
    public void DocumentsSortCvFirst()
    {
        static DocumentRow Doc(long id, string kind) => Fixtures.BaseCv with { id = id, kind = kind, positionId = 1, isBase = false };
        var sorted = PositionFormatting.SortedDocuments([Doc(5, "cover_letter"), Doc(9, "cv"), Doc(2, "other")]);
        Assert.Equal(["cv", "cover_letter", "other"], sorted.Select(d => d.kind));
    }

    [Fact]
    public void RowViewModelShowsScoreFreshnessAndDocuments()
    {
        var now = DateFormatting.Parse("2026-11-03T09:15:00Z")!.Value;
        var row = new PositionRowViewModel(Fixtures.Positions[0], () => now);
        Assert.Equal("88", row.ScoreText);
        Assert.Equal(StatusTone.Positive, row.ScoreTone);
        Assert.Equal("Strong fit", row.ScoreToolTip);
        Assert.Equal("93", row.PriorityText);
        Assert.True(row.IsFresh);
        Assert.Equal("3 days ago", row.FreshnessText);
        Assert.StartsWith("Posted ", row.FreshnessToolTip);
        Assert.True(row.HasTailoredCv);
        Assert.Equal("Tailored CV and cover letter", row.DocumentsToolTip);
        Assert.False(row.IsClosed);

        var unscored = new PositionRowViewModel(Fixtures.Positions[3] with { scoreStale = true }, () => now);
        Assert.Equal("–", unscored.ScoreText);
        Assert.Equal(StatusTone.Muted, unscored.ScoreTone);
        Assert.Equal("Not scored (scored against an older profile)", unscored.ScoreToolTip);
        Assert.StartsWith("First seen ", unscored.FreshnessToolTip);
        Assert.Equal(0.25, unscored.CvOpacity);

        var closed = new PositionRowViewModel(Fixtures.Positions[4], () => now);
        Assert.True(closed.IsClosed);
        Assert.Contains("no longer listed", closed.TitleToolTip);
        Assert.Contains("closed", closed.AccessibleName);

        var changes = new List<string?>();
        row.PropertyChanged += (_, e) => changes.Add(e.PropertyName);
        row.Row = row.Row with { status = "applied" };
        Assert.Equal("applied", row.Status);
        Assert.Contains("", changes);
    }
}

public class PositionListLayoutTests
{
    [Fact]
    public void ANarrowListHidesTheSecondaryColumns()
    {
        var layout = new PositionListLayout();
        Assert.True(layout.ShowSecondaryColumns);
        layout.Fit(PositionListLayout.CompactBelow - 1);
        Assert.False(layout.ShowSecondaryColumns);
        layout.Fit(0); // not measured yet: unchanged
        Assert.False(layout.ShowSecondaryColumns);
        layout.Fit(PositionListLayout.CompactBelow);
        Assert.True(layout.ShowSecondaryColumns);
    }

    [Fact]
    public void RowsShareTheListsLayout()
    {
        var layout = new PositionListLayout();
        var row = new PositionRowViewModel(Fixtures.Positions[0], null, layout);
        Assert.Same(layout, row.Layout);
    }
}
