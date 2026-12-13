using JobTracker.ViewModels.Connect;

namespace JobTracker.Tests;

public class ConnectExtensionTests
{
    [Fact]
    public void BundledExtensionFolderIsShownRevealedAndCopied()
    {
        var shell = new FakeShell();
        var folder = Path.Combine(Path.GetTempPath(), "JobTracker", "extension");
        var vm = new ConnectViewModel(new FakeCoreClient(), shell, new AppInfo { ExtensionDirectory = folder });

        Assert.True(vm.HasExtension);
        Assert.False(vm.NoExtension);
        Assert.Equal(folder, vm.ExtensionDirectory);
        Assert.Contains("the extension folder above", vm.LoadUnpackedText);

        vm.ShowExtensionFolderCommand.Execute(null);
        vm.CopyExtensionPathCommand.Execute(null);
        Assert.Equal([folder], shell.Revealed);
        Assert.Equal([folder], shell.Clipboard);
    }

    [Fact]
    public void WithoutABundledExtensionThePageSaysWhereToGetIt()
    {
        var shell = new FakeShell();
        var vm = new ConnectViewModel(new FakeCoreClient(), shell, new AppInfo());

        Assert.False(vm.HasExtension);
        Assert.True(vm.NoExtension);
        Assert.Contains("repository", ConnectViewModel.ExtensionFolderText);
        vm.ShowExtensionFolderCommand.Execute(null);
        Assert.Empty(shell.Revealed);
    }
}
