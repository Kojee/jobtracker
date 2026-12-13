namespace JobTracker.Tests;

public class BundledFolderTests
{
    [Fact]
    public void CopiesOnFirstRunAndOnANewStampOnly()
    {
        var root = Path.Combine(Path.GetTempPath(), "jt-bundled-" + Guid.NewGuid().ToString("N"));
        var source = Path.Combine(root, "app", "plugin");
        var destination = Path.Combine(root, "data", "plugin");
        Directory.CreateDirectory(Path.Combine(source, "skills", "scan"));
        File.WriteAllText(Path.Combine(source, "skills", "scan", "SKILL.md"), "v1");
        try
        {
            Assert.Null(BundledFolder.Sync(Path.Combine(root, "missing"), destination, "1"));

            Assert.Equal(destination, BundledFolder.Sync(source, destination, "1"));
            Assert.Equal("v1", File.ReadAllText(Path.Combine(destination, "skills", "scan", "SKILL.md")));

            // Same stamp: left alone, even if the source changed.
            File.WriteAllText(Path.Combine(source, "skills", "scan", "SKILL.md"), "v2");
            File.WriteAllText(Path.Combine(destination, "stale.txt"), "old");
            BundledFolder.Sync(source, destination, "1");
            Assert.Equal("v1", File.ReadAllText(Path.Combine(destination, "skills", "scan", "SKILL.md")));

            // New stamp: replaced, stale files gone.
            BundledFolder.Sync(source, destination, "2");
            Assert.Equal("v2", File.ReadAllText(Path.Combine(destination, "skills", "scan", "SKILL.md")));
            Assert.False(File.Exists(Path.Combine(destination, "stale.txt")));

            // keepExisting: adds what is missing, keeps what is there.
            File.WriteAllText(Path.Combine(destination, "skills", "scan", "SKILL.md"), "mine");
            File.WriteAllText(Path.Combine(source, "new.txt"), "new");
            BundledFolder.Sync(source, destination, "3", keepExisting: true);
            Assert.Equal("mine", File.ReadAllText(Path.Combine(destination, "skills", "scan", "SKILL.md")));
            Assert.Equal("new", File.ReadAllText(Path.Combine(destination, "new.txt")));
        }
        finally
        {
            Directory.Delete(root, recursive: true);
        }
    }

    [Fact]
    public void UnpacksAZipOnceAndKeepsExistingFiles()
    {
        var root = Path.Combine(Path.GetTempPath(), "jt-bundled-" + Guid.NewGuid().ToString("N"));
        var source = Path.Combine(root, "source");
        var zip = Path.Combine(root, "cache.zip");
        var destination = Path.Combine(root, "data", "cache");
        Directory.CreateDirectory(Path.Combine(source, "files", "ab"));
        File.WriteAllText(Path.Combine(source, "files", "ab", "https%3A%2F%2Fexample.com%2Fbundle.tar"), "bundle");
        File.WriteAllText(Path.Combine(source, "index.txt"), "v1");
        try
        {
            Assert.Null(BundledFolder.SyncZip(zip, destination, "1"));
            System.IO.Compression.ZipFile.CreateFromDirectory(source, zip);

            Directory.CreateDirectory(destination);
            File.WriteAllText(Path.Combine(destination, "index.txt"), "mine");
            Assert.Equal(destination, BundledFolder.SyncZip(zip, destination, "1"));
            Assert.Equal("mine", File.ReadAllText(Path.Combine(destination, "index.txt")));
            Assert.Equal("bundle", File.ReadAllText(Path.Combine(destination, "files", "ab", "https%3A%2F%2Fexample.com%2Fbundle.tar")));

            // Same stamp: nothing is unpacked again.
            File.Delete(Path.Combine(destination, "files", "ab", "https%3A%2F%2Fexample.com%2Fbundle.tar"));
            BundledFolder.SyncZip(zip, destination, "1");
            Assert.False(File.Exists(Path.Combine(destination, "files", "ab", "https%3A%2F%2Fexample.com%2Fbundle.tar")));
            BundledFolder.SyncZip(zip, destination, "2");
            Assert.True(File.Exists(Path.Combine(destination, "files", "ab", "https%3A%2F%2Fexample.com%2Fbundle.tar")));
        }
        finally
        {
            Directory.Delete(root, recursive: true);
        }
    }
}
