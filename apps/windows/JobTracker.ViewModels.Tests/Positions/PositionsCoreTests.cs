using JobTracker.ViewModels.Positions;

namespace JobTracker.Tests;

/// <summary>The Positions page against the real core: server-side hiding and counts, status dates, patches.</summary>
public class PositionsCoreTests
{
    [Fact]
    public async Task FiltersCountsAndPatchesAgainstTheRealCore()
    {
        await using var data = await TempData.OpenAsync();
        var core = data.Core;
        var company = await core.CreateCompanyAsync("Acme", "https://acme.example/jobs", "https://acme.example");
        var open = await core.CreatePositionAsync(company.id, "Rust Engineer", "https://acme.example/jobs/1", "Berlin");
        var applied = await core.CreatePositionAsync(company.id, "Platform Engineer", "https://acme.example/jobs/2", "Remote");
        var dated = await core.CreatePositionAsync(company.id, "Data Engineer", "https://acme.example/jobs/3", "Paris");
        var nope = await core.CreatePositionAsync(company.id, "Sales Engineer", "https://acme.example/jobs/4", "Munich");
        await core.UpdatePositionAsync(applied.row.id, new JobTrackerCore.PositionPatch(status: "rejected"));
        await core.UpdatePositionAsync(dated.row.id, new JobTrackerCore.PositionPatch(appliedAt: "2026-10-01"));
        await core.UpdatePositionAsync(nope.row.id, new JobTrackerCore.PositionPatch(status: "not_interested"));

        var shell = new FakeShell();
        var vm = new PositionsViewModel(core, shell) { SearchDebounce = TimeSpan.Zero };
        await vm.LoadAsync();

        // The core hides rejected and anything with an application date, plus not interested.
        Assert.Equal([open.row.id], vm.Rows.Select(r => r.Id));
        Assert.Equal(3, vm.HiddenCount);
        Assert.Equal("1 position · 3 hidden", vm.CountText);

        vm.HideNotInterested = false;
        await vm.PendingReload();
        Assert.Equal(2, vm.Rows.Count);
        Assert.Equal(2, vm.HiddenCount);

        vm.StatusFilterIndex = 6; // Rejected: hiding is ignored
        await vm.PendingReload();
        Assert.Equal([applied.row.id], vm.Rows.Select(r => r.Id));
        Assert.Equal(0, vm.HiddenCount);

        vm.StatusFilterIndex = 0;
        vm.HideApplied = false;
        vm.SearchText = "engineer berlin";
        await vm.PendingSearch;
        Assert.Equal([open.row.id], vm.Rows.Select(r => r.Id));

        // Drawer writes go through the real patch rules.
        vm.SelectedItem = vm.Rows[0];
        await vm.Idle();
        Assert.Equal("Rust Engineer", vm.Drawer.Title);
        vm.Drawer.StatusIndex = 3; // interviewed sets interviewed_at to today
        await vm.Drawer.Idle();
        Assert.Equal("interviewed", vm.Drawer.Status);
        Assert.Equal(DateFormatting.Short(DateFormatting.DayString(DateOnly.FromDateTime(DateTime.Now))), vm.Drawer.InterviewedText);
        Assert.Equal("interviewed", vm.Rows[0].Status);

        vm.Drawer.AppliedDate = new DateTimeOffset(2026, 10, 20, 0, 0, 0, TimeSpan.Zero);
        await vm.Drawer.Idle();
        Assert.Equal("2026-10-20", (await core.GetPositionAsync(open.row.id)).row.appliedAt);

        vm.Drawer.Notes = "Prep the system design story";
        await vm.Drawer.SaveNotesCommand.ExecuteAsync(null);
        Assert.Equal("Prep the system design story", (await core.GetPositionAsync(open.row.id)).notes);

        await vm.Drawer.CreateCvCommand.ExecuteAsync(null);
        Assert.False(vm.Drawer.HasActionError, vm.Drawer.ActionErrorMessage);

        vm.Drawer.NewComment = "Spoke to Jane";
        await vm.Drawer.AddCommentCommand.ExecuteAsync(null);
        Assert.Single(vm.Drawer.Comments);

        await vm.DeleteCommand.ExecuteAsync(null);
        Assert.Empty(vm.Rows);
        Assert.Equal(3u, await core.CountPositionsAsync());
    }
}
