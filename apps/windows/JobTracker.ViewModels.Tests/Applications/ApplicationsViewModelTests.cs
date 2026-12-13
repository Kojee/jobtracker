using System.Globalization;
using JobTracker.ViewModels.Applications;
using JobTrackerCore;

namespace JobTracker.Tests;

public class ApplicationsBucketingTests
{
    private static ApplicationRow Row(long id, string status, string? applied = null, string? interviewed = null,
        string? rejected = null, string company = "Acme", string title = "Engineer") =>
        new(id, title, company, status, applied, interviewed, rejected);

    private static DateOnly Day(string s) => DateOnly.ParseExact(s, "yyyy-MM-dd", CultureInfo.InvariantCulture);

    [Fact]
    public void ThirtyDayRangeIsZeroFilledAndEndsToday()
    {
        var buckets = ApplicationsBucketing.Buckets([], ApplicationsRange.Days30, Day("2026-11-03"));
        Assert.Equal(30, buckets.Count);
        Assert.Equal("2026-10-05", buckets[0].Key);
        Assert.Equal("2026-11-03", buckets[^1].Key);
        Assert.All(buckets, b => Assert.Equal(0, b.Total));
        Assert.Equal(90, ApplicationsBucketing.Buckets([], ApplicationsRange.Days90, Day("2026-11-03")).Count);
    }

    [Fact]
    public void EventsCountOnTheirOwnDayPerSeries()
    {
        ApplicationRow[] rows =
        [
            Row(1, "applied", applied: "2026-11-01"),
            Row(2, "rejected", applied: "2026-11-01", rejected: "2026-11-03"),
            Row(3, "interviewed", applied: "2026-10-20", interviewed: "2026-11-03"),
            Row(4, "interviewed", interviewed: "2026-11-02"), // no applied date: still an interview event
        ];
        var byKey = ApplicationsBucketing.Buckets(rows, ApplicationsRange.Days30, Day("2026-11-03")).ToDictionary(b => b.Key);
        Assert.Equal(2, byKey["2026-11-01"].Applied);
        Assert.Equal(1, byKey["2026-11-02"].Interviewed);
        Assert.Equal(1, byKey["2026-11-03"].Rejected);
        Assert.Equal(1, byKey["2026-11-03"].Interviewed);
        Assert.Equal(2, byKey["2026-11-03"].Total);
        Assert.Equal(1, byKey["2026-10-20"].Count(ApplicationEvent.Applied));
        Assert.Equal(6, byKey.Values.Sum(b => b.Total));
    }

    [Fact]
    public void EventsOutsideTheRangeAreDroppedAndAllStartsAtTheFirstEvent()
    {
        ApplicationRow[] rows = [Row(1, "applied", applied: "2026-06-30"), Row(2, "applied", applied: "2026-11-02")];
        var today = Day("2026-11-03");
        Assert.Equal(1, ApplicationsBucketing.Buckets(rows, ApplicationsRange.Days30, today).Sum(b => b.Applied));
        var all = ApplicationsBucketing.Buckets(rows, ApplicationsRange.All, today);
        Assert.Equal("2026-06-30", all[0].Key);
        Assert.Equal("2026-11-03", all[^1].Key);
        Assert.Equal(127, all.Count);
        Assert.Equal(2, all.Sum(b => b.Applied));
    }

    [Fact]
    public void AllWithoutEventsIsJustToday()
    {
        Assert.Equal(["2026-11-03"], ApplicationsBucketing.Buckets([], ApplicationsRange.All, Day("2026-11-03")).Select(b => b.Key));
        // An event dated in the future does not move the start after today.
        Assert.Equal(["2026-11-03"],
            ApplicationsBucketing.Buckets([Row(1, "applied", applied: "2026-12-01")], ApplicationsRange.All, Day("2026-11-03"))
                .Select(b => b.Key));
    }

    [Fact]
    public void UnparsableDaysAreIgnored()
    {
        ApplicationRow[] rows = [Row(1, "applied", applied: "yesterday"), Row(2, "applied", applied: "")];
        Assert.Equal(0, ApplicationsBucketing.Buckets(rows, ApplicationsRange.Days30, Day("2026-11-03")).Sum(b => b.Total));
    }

    [Fact]
    public void StatsCountStatusesAndResponseRate()
    {
        ApplicationRow[] rows =
        [
            Row(1, "applied", applied: "2026-11-03"),
            Row(2, "applied", applied: "2026-10-28"),
            Row(3, "interviewed", applied: "2026-10-27", interviewed: "2026-11-01"),
            Row(4, "offer", applied: "2026-10-01"),
            Row(5, "rejected", applied: "2026-09-01", rejected: "2026-09-20"),
        ];
        var stats = ApplicationsStats.From(rows, Day("2026-11-03"));
        Assert.Equal(5, stats.Applied);
        Assert.Equal(1, stats.Interviewed);
        Assert.Equal(1, stats.Offers);
        Assert.Equal(1, stats.Rejected);
        // 2026-10-28 ... 2026-11-03 inclusive: ids 1 and 2; 10-27 is the 8th day back.
        Assert.Equal(2, stats.AppliedLast7Days);
        Assert.Equal(0.4, stats.ResponseRate!.Value, 9);
        Assert.Equal("40%", stats.ResponseRateText);
    }

    [Fact]
    public void ResponseRateIsMissingWithoutApplications()
    {
        var stats = ApplicationsStats.From([], Day("2026-11-03"));
        Assert.Equal(new ApplicationsStats(0, 0, 0, 0, 0), stats);
        Assert.Null(stats.ResponseRate);
        Assert.Equal("–", stats.ResponseRateText);
    }

    [Fact]
    public void SortedOldestApplicationFirstWithUndatedLast()
    {
        ApplicationRow[] rows =
        [
            Row(5, "interviewed", interviewed: "2026-10-01"),
            Row(3, "applied", applied: "2026-10-10"),
            Row(1, "applied", applied: "2026-09-01"),
            Row(2, "applied", applied: "2026-10-10"),
            Row(4, "rejected", rejected: "2026-10-02"),
        ];
        Assert.Equal([1L, 2L, 3L, 4L, 5L], ApplicationsBucketing.SortedOldestFirst(rows).Select(r => r.id));
    }

    [Fact]
    public void SearchMatchesCompanyOrTitleIgnoringCaseAndAccents()
    {
        ApplicationRow[] rows =
        [
            Row(1, "applied", company: "Société Générale", title: "Data Engineer"),
            Row(2, "applied", company: "Stripe", title: "Backend Engineer"),
        ];
        Assert.Equal([1L], ApplicationsBucketing.Filter(rows, "societe").Select(r => r.id));
        Assert.Equal([2L], ApplicationsBucketing.Filter(rows, "BACKEND").Select(r => r.id));
        Assert.Equal([1L, 2L], ApplicationsBucketing.Filter(rows, "  ").Select(r => r.id));
        Assert.Empty(ApplicationsBucketing.Filter(rows, "acme"));
    }
}

public class ApplicationsChartDataTests
{
    private static readonly CultureInfo English = CultureInfo.GetCultureInfo("en-GB");
    private static readonly CultureInfo American = CultureInfo.GetCultureInfo("en-US");

    private static DayBucket Bucket(string day, int applied, int interviewed = 0, int rejected = 0) =>
        new(DateOnly.ParseExact(day, "yyyy-MM-dd", CultureInfo.InvariantCulture), applied, interviewed, rejected);

    [Theory]
    [InlineData(0, 4, 1)]
    [InlineData(1, 1, 1)]
    [InlineData(3, 3, 1)]
    [InlineData(4, 4, 1)]
    [InlineData(5, 6, 2)]
    [InlineData(7, 8, 2)]
    [InlineData(9, 10, 5)]
    [InlineData(18, 20, 5)]
    [InlineData(23, 30, 10)]
    [InlineData(40, 40, 10)]
    [InlineData(41, 60, 20)]
    [InlineData(130, 150, 50)]
    public void AxisUsesNiceStepsAndCoversTheMaximum(int max, int axisMax, int step)
    {
        Assert.Equal((axisMax, step), ApplicationsChartData.Axis(max));
    }

    [Fact]
    public void BarsAreFractionsOfTheAxisAndStackTheVisibleSeries()
    {
        DayBucket[] buckets = [Bucket("2026-11-01", 2, 1, 0), Bucket("2026-11-02", 0), Bucket("2026-11-03", 1, 0, 2)];
        var chart = ApplicationsChartData.Build(buckets, ApplicationEvents.All, ApplicationsRange.Days30, English);

        Assert.Equal(3, chart.MaxTotal);
        Assert.Equal(3, chart.AxisMax);
        Assert.Equal(1, chart.TickStep);
        Assert.Equal(3, chart.Intervals);
        Assert.Equal([0, 1, 2, 3], chart.Ticks.Select(t => t.Value));
        Assert.Equal(["0", "1", "2", "3"], chart.Ticks.Select(t => t.Label));
        Assert.Equal([0, 1 / 3.0, 2 / 3.0, 1], chart.Ticks.Select(t => t.Fraction));

        var first = chart.Bars[0];
        Assert.Equal(2 / 3.0, first.AppliedFraction, 9);
        Assert.Equal(1 / 3.0, first.InterviewedFraction, 9);
        Assert.Equal(0, first.RejectedFraction);
        Assert.Equal(0, first.EmptyFraction, 9);
        Assert.Equal(3, first.VisibleTotal);
        Assert.Equal(1, chart.Bars[1].EmptyFraction);
        Assert.Equal("Sun 1 Nov\n2 applied\n1 interviewed\n0 rejected", first.ToolTip);
    }

    [Fact]
    public void HiddenSeriesLeaveTheBarsAndTheScale()
    {
        DayBucket[] buckets = [Bucket("2026-11-01", 1, 0, 6), Bucket("2026-11-02", 2)];
        var chart = ApplicationsChartData.Build(buckets, [ApplicationEvent.Applied, ApplicationEvent.Interviewed],
            ApplicationsRange.Days30, English);

        Assert.Equal(2, chart.MaxTotal);
        Assert.Equal(2, chart.AxisMax);
        Assert.Equal(0, chart.Bars[0].RejectedFraction);
        Assert.Equal(0.5, chart.Bars[0].AppliedFraction);
        Assert.Equal("Sun 1 Nov\n1 applied\n0 interviewed", chart.Bars[0].ToolTip);
        // The text alternative still counts every event in the range.
        Assert.Equal("3 applied, 0 interviewed, 6 rejected", chart.Summary);
    }

    [Fact]
    public void AnEmptyRangeStillHasGridlines()
    {
        var chart = ApplicationsChartData.Build([Bucket("2026-11-03", 0)], ApplicationEvents.All, ApplicationsRange.Days30, English);
        Assert.Equal(0, chart.MaxTotal);
        Assert.Equal(4, chart.AxisMax);
        Assert.Equal(5, chart.Ticks.Count);
        Assert.Equal(1, chart.Bars[0].EmptyFraction);
    }

    [Fact]
    public void DateLabelsAreSpreadEvenlyInTheCulturesOrder()
    {
        var start = new DateOnly(2026, 10, 5);
        var buckets = Enumerable.Range(0, 30).Select(i => new DayBucket(start.AddDays(i), 0, 0, 0)).ToList();

        var labels = ApplicationsChartData.BuildDateLabels(buckets, English);
        Assert.Equal([0, 4, 8, 12, 16, 20, 24, 28], labels.Select(l => l.Index));
        Assert.Equal([4, 4, 4, 4, 4, 4, 4, 2], labels.Select(l => l.Span));
        Assert.Equal("5 Oct", labels[0].Text);
        Assert.Equal("Oct 5", ApplicationsChartData.BuildDateLabels(buckets, American)[0].Text);

        Assert.Equal([0, 1, 2], ApplicationsChartData.BuildDateLabels(buckets.Take(3).ToList(), English).Select(l => l.Index));
        Assert.Empty(ApplicationsChartData.BuildDateLabels([], English));
    }

    [Fact]
    public void AccessibleNameSaysTheRange()
    {
        DayBucket[] buckets = [Bucket("2026-06-30", 1), Bucket("2026-07-01", 0)];
        Assert.Equal("Applications per day, last 90 days",
            ApplicationsChartData.Build(buckets, ApplicationEvents.All, ApplicationsRange.Days90, English).AccessibleName);
        Assert.Equal("Applications per day, since 30 Jun 2026",
            ApplicationsChartData.Build(buckets, ApplicationEvents.All, ApplicationsRange.All, English).AccessibleName);
    }
}

public class ApplicationsViewModelTests
{
    private static readonly DateTimeOffset Now = new(2026, 11, 3, 9, 15, 0, TimeSpan.Zero);

    private static ApplicationsViewModel Model(FakeCoreClient core, FakeShell? shell = null) =>
        new(core, shell ?? new FakeShell())
        {
            Clock = () => Now,
            TimeZone = TimeZoneInfo.Utc,
            Culture = CultureInfo.GetCultureInfo("en-GB"),
        };

    [Fact]
    public async Task LoadsCountersChartAndListOldestFirst()
    {
        var core = new FakeCoreClient();
        core.Details[3] = Fixtures.Detail(core.Positions[2]) with { interviewedAt = "2026-10-24" };
        var vm = Model(core);

        await vm.LoadAsync();

        Assert.True(vm.HasRows);
        Assert.False(vm.IsEmpty);
        Assert.Equal("3", vm.CountText);
        // Fixtures: 5 applied 2026-09-15 (rejected), 3 applied 2026-10-10 (interviewed), 2 applied 2026-10-28.
        Assert.Equal([5L, 3L, 2L], vm.Listed.Select(r => r.Id));
        Assert.Equal("3", vm.AppliedText);
        Assert.Equal("1 in the last 7 days", vm.AppliedDetail);
        Assert.Equal("1", vm.InterviewingText);
        Assert.Equal("0", vm.OffersText);
        Assert.Equal("1", vm.RejectedText);
        Assert.Equal("33%", vm.ResponseRateText);

        Assert.Equal(30, vm.Chart.Bars.Count);
        Assert.Equal("2026-11-03", vm.Chart.Bars[^1].Bucket.Key);
        Assert.Equal("2 applied, 1 interviewed, 0 rejected", vm.Chart.Summary); // 10-10 and 10-28 applied, 10-24 interviewed

        var interviewed = vm.Listed[1];
        Assert.Equal("Mistral AI", interviewed.CompanyName);
        Assert.Equal("interviewed", interviewed.Status);
        Assert.False(interviewed.AppliedMissing);
        Assert.False(interviewed.InterviewedMissing);
        Assert.True(interviewed.RejectedMissing);
        Assert.Equal("—", interviewed.RejectedText);
    }

    [Fact]
    public async Task RangeChangesTheChartOnly()
    {
        var vm = Model(new FakeCoreClient());
        await vm.LoadAsync();

        vm.RangeIndex = 1;
        Assert.Equal(ApplicationsRange.Days90, vm.Range);
        Assert.Equal(90, vm.Chart.Bars.Count);
        Assert.Equal("3 applied, 0 interviewed, 0 rejected", vm.Chart.Summary);

        vm.RangeIndex = 2;
        Assert.Equal("2026-09-15", vm.Chart.Bars[0].Bucket.Key);
        Assert.Equal(3, vm.Listed.Count);
    }

    [Fact]
    public async Task TheLegendHidesSeriesButNeverTheLastOne()
    {
        var vm = Model(new FakeCoreClient());
        await vm.LoadAsync();
        Assert.Equal("Hide applied", vm.AppliedLegendToolTip);

        vm.ToggleSeriesCommand.Execute("applied");
        Assert.True(vm.AppliedHidden);
        Assert.Equal("Show applied", vm.AppliedLegendToolTip);
        Assert.Equal(0, vm.Chart.MaxTotal);

        vm.ToggleSeriesCommand.Execute("interviewed");
        vm.ToggleSeriesCommand.Execute("rejected"); // the last visible series stays
        Assert.True(vm.RejectedShown);
        Assert.True(vm.InterviewedHidden);

        vm.ToggleSeriesCommand.Execute("applied");
        Assert.True(vm.AppliedShown);
        vm.ToggleSeriesCommand.Execute("bogus");
        Assert.True(vm.AppliedShown && vm.RejectedShown && vm.InterviewedHidden);
    }

    [Fact]
    public async Task SearchFiltersTheListAndSaysWhenNothingMatches()
    {
        var vm = Model(new FakeCoreClient());
        await vm.LoadAsync();

        vm.Search = "mistral";
        Assert.Equal([3L], vm.Listed.Select(r => r.Id));
        Assert.False(vm.HasNoResults);

        vm.Search = "nobody";
        Assert.Empty(vm.Listed);
        Assert.True(vm.HasNoResults);
        Assert.Equal("No applications match “nobody”.", vm.NoResultsText);
        Assert.Equal("3", vm.AppliedText); // counters and chart ignore the search

        vm.Search = "";
        Assert.Equal(3, vm.Listed.Count);
    }

    [Fact]
    public async Task ActivatingARowShowsThePosition()
    {
        var shell = new FakeShell();
        var vm = Model(new FakeCoreClient(), shell);
        await vm.LoadAsync();

        vm.ShowPositionCommand.Execute(vm.Listed[0]);
        vm.ShowPositionCommand.Execute(null);

        Assert.Equal([5L], shell.PositionsShown);
    }

    [Fact]
    public async Task EmptyAndFailedStates()
    {
        var empty = Model(new FakeCoreClient(empty: true));
        await empty.LoadAsync();
        Assert.True(empty.IsEmpty);
        Assert.False(empty.HasRows);
        Assert.Equal("–", empty.ResponseRateText);

        var core = new FakeCoreClient { FailNext = new AppError(AppErrorKind.Failed, "database is locked") };
        var failed = Model(core);
        await failed.LoadAsync();
        Assert.True(failed.HasLoadError);
        Assert.Equal("database is locked", failed.LoadError);
        Assert.False(failed.IsEmpty, "a failed load is not an empty list");
        Assert.False(failed.IsLoading);

        await failed.LoadCommand.ExecuteAsync(null);
        Assert.False(failed.HasLoadError);
        Assert.Equal(3, failed.Listed.Count);
    }

    [Fact]
    public async Task ReloadKeepsSearchAndRange()
    {
        var vm = Model(new FakeCoreClient());
        await vm.LoadAsync();
        vm.Search = "anthropic";
        vm.RangeIndex = 1;

        await vm.LoadAsync();

        Assert.Equal([2L], vm.Listed.Select(r => r.Id));
        Assert.Equal(90, vm.Chart.Bars.Count);
    }

    [Fact]
    public async Task DetailValuesPickTheRangeOrASearch()
    {
        var vm = Model(new FakeCoreClient());
        await vm.LoadAsync();

        vm.ShowDetail("range-all");
        Assert.Equal(ApplicationsRange.All, vm.Range);
        vm.ShowDetail("range-90");
        Assert.Equal(ApplicationsRange.Days90, vm.Range);
        vm.ShowDetail("search:zzz");
        Assert.True(vm.HasNoResults);
        vm.ShowDetail("unknown");
        Assert.Equal(ApplicationsRange.Days90, vm.Range);
    }

    [Fact]
    public async Task TodayFollowsTheTimeZone()
    {
        // 23:30 UTC on 2 Nov is already 3 Nov in Rome.
        var rome = TimeZoneInfo.FindSystemTimeZoneById("Europe/Rome");
        var vm = new ApplicationsViewModel(new FakeCoreClient(), new FakeShell())
        {
            Clock = () => new DateTimeOffset(2026, 11, 2, 23, 30, 0, TimeSpan.Zero),
            TimeZone = rome,
        };
        await vm.LoadAsync();
        Assert.Equal("2026-11-03", vm.Chart.Bars[^1].Bucket.Key);
    }

    [Fact]
    public async Task RealCoreCountsInterviewAndRejectionDays()
    {
        await using var data = await TempData.OpenAsync();
        var core = data.Core;
        var company = await core.CreateCompanyAsync("Acme", "https://acme.example/careers", "");
        async Task<long> Position(string title, PositionPatch patch)
        {
            var created = await core.CreatePositionAsync(company.id, title, $"https://acme.example/jobs/{title.Length}", "");
            await core.UpdatePositionAsync(created.row.id, patch);
            return created.row.id;
        }
        await Position("Backend", new PositionPatch(status: "applied", appliedAt: "2026-11-01"));
        await Position("Platform", new PositionPatch(status: "interviewed", appliedAt: "2026-10-20", interviewedAt: "2026-11-02"));
        await Position("Data", new PositionPatch(status: "rejected", appliedAt: "2026-10-25", rejectedAt: "2026-11-03"));
        await Position("Recruiter call", new PositionPatch(status: "interviewed", interviewedAt: "2026-11-03"));
        await core.CreatePositionAsync(company.id, "Not applied", "https://acme.example/jobs/x", "");

        var vm = new ApplicationsViewModel(core, new FakeShell())
        {
            Clock = () => Now,
            TimeZone = TimeZoneInfo.Utc,
            Culture = CultureInfo.GetCultureInfo("en-GB"),
        };
        await vm.LoadAsync();

        // Every position with an application, interview or rejection date; undated applications last.
        Assert.Equal(["Platform", "Data", "Backend", "Recruiter call"], vm.Listed.Select(r => r.Title));
        Assert.Equal("4", vm.AppliedText);
        Assert.Equal("2", vm.InterviewingText);
        Assert.Equal("1", vm.RejectedText);
        Assert.Equal("1 in the last 7 days", vm.AppliedDetail); // 10-28 ... 11-03: only 11-01
        var byKey = vm.Chart.Bars.ToDictionary(b => b.Bucket.Key, b => b.Bucket);
        Assert.Equal(1, byKey["2026-11-01"].Applied);
        Assert.Equal(1, byKey["2026-11-02"].Interviewed);
        Assert.Equal(1, byKey["2026-11-03"].Interviewed);
        Assert.Equal(1, byKey["2026-11-03"].Rejected);
        Assert.Equal("3 applied, 2 interviewed, 1 rejected", vm.Chart.Summary);
    }
}
