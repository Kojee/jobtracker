using JobTracker.ViewModels.Connect;

namespace JobTracker.Tests;

public sealed class SettingsViewModelTests : IDisposable
{
    private readonly string _dir = Path.Combine(Path.GetTempPath(), "jt-settings-vm-" + Guid.NewGuid().ToString("N"));

    public void Dispose()
    {
        if (Directory.Exists(_dir)) Directory.Delete(_dir, recursive: true);
    }

    private string SettingsPath => Path.Combine(_dir, "settings.json");

    private (SettingsViewModel Vm, FakeCoreClient Core, FakeShell Shell, AppSettings Settings) Make(
        AppInfo? info = null, Dictionary<string, string>? env = null, HashSet<string>? files = null)
    {
        var core = new FakeCoreClient();
        var shell = new FakeShell();
        var settings = AppSettings.Load(SettingsPath);
        var vm = new SettingsViewModel(core, shell, info ?? new AppInfo { Version = "0.1.0" }, settings, "0.1.0-core",
            environment: name => env?.GetValueOrDefault(name),
            fileExists: path => files?.Contains(path) == true,
            logDirectory: Path.Combine(_dir, "logs"));
        return (vm, core, shell, settings);
    }

    [Fact]
    public async Task LaunchToggleIsSaved()
    {
        var (vm, _, _, settings) = Make();
        await vm.LoadAsync();
        Assert.True(vm.LaunchServerAtStartup);
        Assert.False(File.Exists(SettingsPath));

        vm.LaunchServerAtStartup = false;

        Assert.False(settings.LaunchServerAtStartup);
        Assert.False(AppSettings.Load(SettingsPath).LaunchServerAtStartup);
    }

    [Fact]
    public async Task ChoosingADataFolderAppliesAtTheNextStart()
    {
        var (vm, core, shell, _) = Make();
        core.DataDirectory = DataDirectory.Default;
        await vm.LoadAsync();
        Assert.False(vm.HasChosenDirectory);
        Assert.StartsWith("Default (", vm.ChosenDirectoryText);
        Assert.False(vm.HasPendingNote);

        shell.FolderToPick = null;
        await vm.ChangeDataDirectoryCommand.ExecuteAsync(null);
        Assert.False(vm.HasChosenDirectory);

        var chosen = Path.Combine(_dir, "jobs");
        shell.FolderToPick = chosen;
        await vm.ChangeDataDirectoryCommand.ExecuteAsync(null);

        Assert.True(vm.HasChosenDirectory);
        Assert.Equal(chosen, vm.ChosenDirectoryText);
        Assert.Equal(chosen, AppSettings.Load(SettingsPath).DataDirectory);
        Assert.Equal(DataDirectory.Default, vm.CurrentDataDirectory); // nothing hot-swapped
        Assert.Equal($"Restart JobTracker to use {chosen}. Until then the app keeps using the folder above.", vm.PendingNote);

        vm.UseDefaultDataDirectoryCommand.Execute(null);
        Assert.False(vm.HasChosenDirectory);
        Assert.Equal("", AppSettings.Load(SettingsPath).DataDirectory);
        Assert.False(vm.HasPendingNote);

        vm.RevealDataDirectoryCommand.Execute(null);
        Assert.Equal([DataDirectory.Default], shell.Revealed);
    }

    [Fact]
    public void TheEnvironmentVariableOverridesTheSetting()
    {
        var (vm, _, _, _) = Make(env: new() { [DataDirectory.OverrideKey] = _dir });
        Assert.Equal($"JOBTRACKER_DATA_DIR is set in the environment ({_dir}); it overrides this setting.", vm.PendingNote);
        Assert.Equal(Path.GetFullPath(_dir), vm.NextDataDirectory);
    }

    [Fact]
    public async Task PortFailureIsShownInline()
    {
        var (vm, core, _, _) = Make();
        await vm.LoadAsync();
        Assert.Equal("47831", vm.PortText);
        Assert.False(vm.CanApplyPort);

        vm.PortText = "123";
        Assert.True(vm.HasPortError);

        vm.PortText = "50001";
        Assert.True(vm.CanApplyPort);
        core.FailNext = new AppError(AppErrorKind.Failed, "port in use");
        await vm.ApplyPortCommand.ExecuteAsync(null);
        Assert.Equal("port in use", vm.ServerError);
        Assert.False(vm.IsBusy);
        Assert.Equal("47831", vm.PortText); // back to the port in use

        vm.DismissServerErrorCommand.Execute(null);
        vm.PortText = "50001";
        await vm.ApplyPortCommand.ExecuteAsync(null);
        Assert.False(vm.HasServerError);
        Assert.Equal((ushort)50001, core.ServerStatus!.port);
        Assert.Equal("50001", vm.PortText);
    }

    [Fact]
    public void LatexEngineIsBundledFromEnvironmentOnPathOrMissing()
    {
        var bundled = Make(info: new AppInfo { TectonicPath = @"C:\Program Files\JobTracker\tectonic\tectonic.exe" }).Vm;
        Assert.Equal("Bundled", bundled.LatexLabel);
        Assert.Equal(StatusTone.Positive, bundled.LatexTone);
        Assert.Equal(@"C:\Program Files\JobTracker\tectonic\tectonic.exe", bundled.LatexPath);

        var custom = Make(env: new() { ["JOBTRACKER_TECTONIC"] = @"D:\tools\tectonic.exe" }).Vm;
        Assert.Equal("Custom", custom.LatexLabel);
        Assert.Equal(@"D:\tools\tectonic.exe", custom.LatexPath);

        var bin = Path.Combine(_dir, "bin");
        var onPath = Path.Combine(bin, "tectonic.exe");
        var found = Make(env: new() { ["PATH"] = string.Join(Path.PathSeparator, Path.Combine(_dir, "other"), bin) },
            files: [onPath]).Vm;
        Assert.Equal("Found on PATH", found.LatexLabel);
        Assert.Equal(onPath, found.LatexPath);
        Assert.False(found.LatexMissing);

        var missing = Make(env: new() { ["PATH"] = bin }).Vm;
        Assert.True(missing.LatexMissing);
        Assert.Equal("Not found", missing.LatexLabel);
        Assert.Equal(StatusTone.Negative, missing.LatexTone);
        Assert.False(missing.HasLatexPath);
        Assert.Contains("JOBTRACKER_TECTONIC", missing.LatexHelp);
    }

    [Fact]
    public void AboutShowsVersionsAndOpensFolders()
    {
        var plugin = Path.Combine(_dir, "plugin");
        var (vm, _, shell, _) = Make(info: new AppInfo { Version = "0.2.0", IsPackaged = true, PluginDirectory = plugin });
        Assert.Equal("0.2.0", vm.AppVersion);
        Assert.Equal("0.1.0-core", vm.CoreVersion);
        Assert.Equal("Installed package (MSIX)", vm.InstallKind);

        vm.OpenLogFolderCommand.Execute(null);
        Assert.True(Directory.Exists(vm.LogDirectory));
        vm.OpenPluginFolderCommand.Execute(null);
        vm.OpenPluginDocsCommand.Execute(null);
        vm.OpenMcpSiteCommand.Execute(null);
        vm.OpenTectonicSiteCommand.Execute(null);
        vm.OpenConnectCommand.Execute(null);
        Assert.Equal([vm.LogDirectory, plugin, SettingsViewModel.PluginDocsUrl, SettingsViewModel.McpSiteUrl,
            SettingsViewModel.TectonicSite], shell.Opened);
        Assert.Equal([AppPage.Connect], shell.Navigations);

        var (unpackaged, _, shell2, _) = Make();
        Assert.Equal("Unpackaged build", unpackaged.InstallKind);
        Assert.False(unpackaged.HasPlugin);
        unpackaged.OpenPluginFolderCommand.Execute(null);
        Assert.Empty(shell2.Opened);
    }
}
