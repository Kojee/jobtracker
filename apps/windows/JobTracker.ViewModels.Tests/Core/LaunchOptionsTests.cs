namespace JobTracker.Tests;

public class LaunchOptionsTests
{
    private static Func<string, string?> Env(params (string, string)[] values) =>
        name => values.FirstOrDefault(v => v.Item1 == name).Item2;

    [Fact]
    public void DefaultsWhenNothingIsGiven()
    {
        var o = LaunchOptions.Parse([], Env());
        Assert.Null(o.DataDirectory);
        Assert.Null(o.Section);
        Assert.Null(o.SnapshotPath);
        Assert.Equal(3, o.SnapshotDelaySeconds);
        Assert.False(o.QuitAfterSnapshot);
        Assert.False(o.NoServer);
    }

    [Fact]
    public void ReadsTheEnvironment()
    {
        var o = LaunchOptions.Parse([], Env(("JOBTRACKER_DATA_DIR", "C:\\data"), ("JOBTRACKER_SECTION", "apply"),
            ("JOBTRACKER_SNAPSHOT", "out.png"), ("JOBTRACKER_SNAPSHOT_DELAY", "1.5"), ("JOBTRACKER_SNAPSHOT_QUIT", "1"),
            ("JOBTRACKER_NO_SERVER", "1")));
        Assert.Equal("C:\\data", o.DataDirectory);
        Assert.Equal("apply", o.Section);
        Assert.Equal("out.png", o.SnapshotPath);
        Assert.Equal(1.5, o.SnapshotDelaySeconds);
        Assert.True(o.QuitAfterSnapshot);
        Assert.True(o.NoServer);
    }

    [Fact]
    public void TheCommandLineWinsAndAcceptsBothForms()
    {
        var o = LaunchOptions.Parse(
            ["--data-dir", "D:\\jobs", "--section=skills", "--snapshot", "s.png", "--snapshot-delay=0", "--quit", "--no-server",
             "--document", "12"],
            Env(("JOBTRACKER_DATA_DIR", "C:\\data"), ("JOBTRACKER_SECTION", "apply")));
        Assert.Equal("D:\\jobs", o.DataDirectory);
        Assert.Equal("skills", o.Section);
        Assert.Equal("s.png", o.SnapshotPath);
        Assert.Equal(0, o.SnapshotDelaySeconds);
        Assert.True(o.QuitAfterSnapshot);
        Assert.True(o.NoServer);
        Assert.Equal(12, o.Document);
    }

    [Fact]
    public void IgnoresABadDelayAndUnknownArguments()
    {
        var o = LaunchOptions.Parse(["positional", "--snapshot-delay", "soon", "--unknown"], Env());
        Assert.Equal(3, o.SnapshotDelaySeconds);
    }

    [Fact]
    public void DataDirectoryResolutionOrder()
    {
        var settings = AppSettings.Load(Path.Combine(Path.GetTempPath(), Guid.NewGuid().ToString("N"), "settings.json"));
        Assert.Equal(DataDirectory.Default, DataDirectory.Resolve(new LaunchOptions(), settings));

        var saved = Path.Combine(Path.GetTempPath(), "jt-saved");
        settings.DataDirectory = saved;
        Assert.Equal(Path.GetFullPath(saved), DataDirectory.Resolve(new LaunchOptions(), settings));

        var given = Path.Combine(Path.GetTempPath(), "jt-given");
        Assert.Equal(Path.GetFullPath(given), DataDirectory.Resolve(new LaunchOptions { DataDirectory = given }, settings));
    }
}
