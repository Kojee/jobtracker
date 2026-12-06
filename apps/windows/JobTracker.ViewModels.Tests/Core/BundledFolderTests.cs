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
}
