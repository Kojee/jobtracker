using JobTrackerCore;

namespace JobTracker.Tests;

/// <summary>The real Rust core through the bindings: proves the native library loads and the wrapper maps results and errors.</summary>
public class CoreClientTests
{
    [Fact]
    public async Task CallsBeforeOpeningAreUnavailable()
    {
        var client = new CoreClient(Path.Combine(Path.GetTempPath(), "jobtracker-tests", "never-opened"));
        Assert.False(client.IsReady);
        var error = await Assert.ThrowsAsync<AppError>(() => client.ListCompaniesAsync());
        Assert.Equal(AppErrorKind.Unavailable, error.Kind);
    }

    [Fact]
    public async Task OpensAFreshDataFolderAndReportsEmptyStats()
    {
        await using var data = await TempData.OpenAsync();
        Assert.True(data.Core.IsReady);
        Assert.Null(data.Core.OpenError);
        Assert.True(File.Exists(Path.Combine(data.Directory, "jobtracker.sqlite3")));
        Assert.NotNull(data.Core.Stats);
        Assert.Equal(0, data.Core.Stats!.Companies);
        Assert.Equal(0, data.Core.Stats.PositionsTotal);
        Assert.NotNull(data.Core.ServerStatus);
        Assert.False(data.Core.ServerStatus!.running);
        Assert.NotEmpty(data.Core.ServerStatus.token);
        Assert.Matches(@"^\d+\.\d+\.\d+", CoreClient.CoreVersion);
    }

    [Fact]
    public async Task CompaniesAndPositionsRoundTrip()
    {
        await using var data = await TempData.OpenAsync();
        var core = data.Core;

        var company = await core.CreateCompanyAsync("Acme", "https://acme.example/careers", "https://acme.example");
        Assert.Equal("Acme", company.name);
        Assert.Equal("untested", company.scrapeStatus);

        var created = await core.CreatePositionAsync(company.id, "Backend Engineer", "https://acme.example/jobs/1", "Remote");
        Assert.Equal("manual", created.row.source);
        Assert.Equal("new", created.row.status);

        var updated = await core.UpdatePositionAsync(created.row.id,
            new PositionPatch(status: "applied", appliedAt: "2026-11-03", notes: "sent by email"));
        Assert.Equal("applied", updated.row.status);
        Assert.Equal("2026-11-03", updated.row.appliedAt);
        Assert.Equal("sent by email", updated.notes);

        var comment = await core.AddCommentAsync(created.row.id, "Recruiter replied");
        Assert.Contains((await core.GetPositionAsync(created.row.id)).comments, c => c.id == comment.id);

        Assert.Single(await core.ListPositionsAsync(new PositionFilter(search: "backend")));
        Assert.Empty(await core.ListPositionsAsync(new PositionFilter(status: "rejected")));
        Assert.Equal(1u, await core.CountPositionsAsync());
        Assert.Single(await core.ApplicationsAsync());

        await core.RefreshStatsAsync();
        Assert.Equal(1, core.Stats!.Companies);
        Assert.Equal(1, core.Stats.ByStatus["applied"]);

        await core.DeleteCompanyAsync(company.id);
        Assert.Empty(await core.ListCompaniesAsync());
    }

    [Fact]
    public async Task CoreErrorsKeepTheirKind()
    {
        await using var data = await TempData.OpenAsync();
        var missing = await Assert.ThrowsAsync<AppError>(() => data.Core.GetPositionAsync(4242));
        Assert.Equal(AppErrorKind.NotFound, missing.Kind);
        Assert.Equal("Not found", missing.Title);

        var company = await data.Core.CreateCompanyAsync("Acme", "", "");
        var position = await data.Core.CreatePositionAsync(company.id, "Engineer", "", "");
        var invalid = await Assert.ThrowsAsync<AppError>(() =>
            data.Core.UpdatePositionAsync(position.row.id, new PositionPatch(appliedAt: "03/11/2026")));
        Assert.Equal(AppErrorKind.Invalid, invalid.Kind);
        Assert.Contains("applied_at", invalid.Message);
    }

    [Fact]
    public async Task ProfileAnswersAndServerSettings()
    {
        await using var data = await TempData.OpenAsync();
        var core = data.Core;

        var profile = await core.UpdateProfileAsync(new ProfilePatch(preferences: "Remote", filterKeywords: ["rust", "agents"]));
        Assert.Equal("Remote", profile.preferences);
        Assert.Equal(["rust", "agents"], profile.filterKeywords);

        var answer = await core.SaveAnswerAsync(null, "Notice period", "One month");
        answer = await core.SaveAnswerAsync(answer.id, "Notice period", "Two months");
        Assert.Equal("Two months", Assert.Single(await core.ListAnswersAsync()).answer);

        var before = core.ServerStatus!.token;
        var status = await core.RegenerateTokenAsync();
        Assert.NotEqual(before, status.token);
        Assert.Same(status, core.ServerStatus);
        Assert.Equal((ushort)47999, (await core.SetServerPortAsync(47999)).port);
    }

    [Fact]
    public async Task ChangesRaisePropertyChanged()
    {
        await using var data = await TempData.OpenAsync();
        var changed = new List<string?>();
        data.Core.PropertyChanged += (_, e) => changed.Add(e.PropertyName);
        await data.Core.RefreshStatsAsync();
        data.Core.Report(new InvalidOperationException("boom"));
        Assert.Contains(nameof(CoreClient.Stats), changed);
        Assert.Contains(nameof(CoreClient.LastError), changed);
        Assert.Equal(AppErrorKind.Failed, data.Core.LastError!.Kind);
        Assert.Equal("boom", data.Core.LastError.Message);
    }
}
