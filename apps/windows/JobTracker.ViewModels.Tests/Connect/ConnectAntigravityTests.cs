using JobTracker.ViewModels.Connect;

namespace JobTracker.Tests;

public sealed class ConnectAntigravityTests : IDisposable
{
    private readonly string _root = Path.Combine(Path.GetTempPath(), "jobtracker-tests", "agy-" + Guid.NewGuid().ToString("N"));
    private string Home => Path.Combine(_root, "home");
    private string PluginDir => Path.Combine(_root, "plugin");
    private string Source => AntigravityPlugin.Source(PluginDir);

    public ConnectAntigravityTests()
    {
        Write(Source, "plugin.json", "{\"name\":\"jobtracker\"}");
        Write(Source, Path.Combine("skills", "scan", "SKILL.md"), "scan v2");
    }

    public void Dispose()
    {
        try { Directory.Delete(_root, recursive: true); } catch (IOException) { }
    }

    private static void Write(string root, string path, string text)
    {
        var file = Path.Combine(root, path);
        Directory.CreateDirectory(Path.GetDirectoryName(file)!);
        File.WriteAllText(file, text);
    }

    private ConnectViewModel Make() =>
        new(new FakeCoreClient(), new FakeShell(), new AppInfo { PluginDirectory = PluginDir }, home: Home);

    [Fact]
    public void TheCardFollowsTheInstalledCopy()
    {
        var vm = Make();
        Assert.Equal(AntigravityPlugin.State.NoAntigravity, vm.AntigravityState);
        Assert.Equal("Install in Antigravity", vm.AntigravityButtonText);
        Assert.True(vm.AntigravityNeedsAttention);

        vm.InstallAntigravityCommand.Execute(null);
        Assert.Equal(AntigravityPlugin.State.Current, vm.AntigravityState);
        Assert.Equal("Installed", vm.AntigravityButtonText);
        Assert.False(vm.InstallAntigravityCommand.CanExecute(null));
        Assert.True(vm.AntigravityIsCurrent);

        Write(Source, Path.Combine("skills", "scan", "SKILL.md"), "scan v3");
        Assert.Equal(AntigravityPlugin.State.Outdated, Make().AntigravityState);
    }

    [Fact]
    public void InstallReplacesAnOlderCopyAndDropsRemovedFiles()
    {
        var destination = AntigravityPlugin.Destination(Home);
        Write(destination, "plugin.json", "old");
        Write(destination, Path.Combine("skills", "gone", "SKILL.md"), "removed in this version");
        var vm = Make();
        Assert.Equal(AntigravityPlugin.State.Outdated, vm.AntigravityState);
        Assert.Equal("Update the plugin", vm.AntigravityButtonText);

        vm.InstallAntigravityCommand.Execute(null);

        Assert.Equal("{\"name\":\"jobtracker\"}", File.ReadAllText(Path.Combine(destination, "plugin.json")));
        Assert.False(Directory.Exists(Path.Combine(destination, "skills", "gone")));
        Assert.Equal(AntigravityPlugin.State.Current, vm.AntigravityState);
    }

    [Fact]
    public void NoPluginFolderMeansNoInstallButton()
    {
        var vm = new ConnectViewModel(new FakeCoreClient(), new FakeShell(), new AppInfo(), home: Home);
        Assert.Null(vm.AntigravityState);
        Assert.False(vm.InstallAntigravityCommand.CanExecute(null));
    }

    [Fact]
    public void ThePowerShellCommandCopiesTheBundledFolder()
    {
        var command = AntigravityPlugin.InstallCommand(@"C:\Users\Marco Rossi\AppData\Local\JobTracker\plugin");
        Assert.Contains("New-Item -ItemType Directory -Force \"$env:USERPROFILE\\.gemini\\config\\plugins\"", command);
        Assert.Contains("Copy-Item -Recurse -Force \"C:\\Users\\Marco Rossi\\AppData\\Local\\JobTracker\\plugin", command);
        Assert.EndsWith("\"$env:USERPROFILE\\.gemini\\config\\plugins\"", command);
    }
}
