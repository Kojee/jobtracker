using JobTracker.ViewModels.Positions;
using JobTrackerCore;

namespace JobTracker.Tests;

public class LiveRefreshTests
{
    [Fact]
    public async Task TheRealCoreReportsWritesOnceAndReadsNever()
    {
        await using var data = await TempData.OpenAsync();
        var core = data.Core;
        Assert.False(await core.CheckForChangesAsync()); // records the counter
        await core.ListCompaniesAsync();
        Assert.False(await core.CheckForChangesAsync());

        await core.CreateCompanyAsync("Acme", "", "");
        Assert.True(await core.CheckForChangesAsync());
        Assert.Equal(1, core.DataVersion);
        Assert.Equal(1, core.Stats!.Companies);
        Assert.False(await core.CheckForChangesAsync());
    }

    [Fact]
    public async Task RefreshesUntilDisposedAndCoalescesChangesDuringARefresh()
    {
        var core = new FakeCoreClient();
        var gate = new TaskCompletionSource();
        var runs = 0;
        var live = core.OnDataChanged(async () =>
        {
            runs++;
            if (runs == 1) await gate.Task;
        });

        core.DataVersion++;
        core.DataVersion++;
        core.DataVersion++;
        Assert.Equal(1, runs);
        gate.SetResult();
        await Task.Yield();
        Assert.Equal(2, runs);

        live.Dispose();
        core.DataVersion++;
        Assert.Equal(2, runs);
    }

    [Fact]
    public async Task TheDrawerShowsAnAgentsEditAndKeepsUnsavedNotes()
    {
        var core = new FakeCoreClient();
        var drawer = new PositionDrawerViewModel(core, new FakeShell());
        await drawer.LoadAsync(1);
        drawer.Notes = "half-typed";

        // An agent sets the status and the contact.
        core.Positions[0] = core.Positions[0] with { status = "applied" };
        core.Details[1] = Fixtures.Detail(core.Positions[0]) with { contact = "Jane" };
        await drawer.RefreshAsync();

        Assert.Equal("applied", drawer.Status);
        Assert.Equal("Jane", drawer.Contact);
        Assert.Equal("half-typed", drawer.Notes);
        Assert.True(drawer.NotesDirty);

        // ...then deletes the position.
        core.Positions.RemoveAt(0);
        await drawer.RefreshAsync();
        Assert.Equal(AppErrorKind.NotFound, drawer.LoadError?.Kind);
        Assert.Equal("Position not found", drawer.LoadErrorTitle);
    }
}
