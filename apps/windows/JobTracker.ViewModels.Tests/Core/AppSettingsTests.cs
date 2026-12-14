namespace JobTracker.Tests;

public class AppSettingsTests
{
    [Fact]
    public void MissingFileGivesDefaultsAndSaveRoundTrips()
    {
        var path = Path.Combine(Path.GetTempPath(), "jt-settings-" + Guid.NewGuid().ToString("N"), "settings.json");
        try
        {
            var settings = AppSettings.Load(path);
            Assert.True(settings.LaunchServerAtStartup);
            Assert.Equal("", settings.DataDirectory);

            settings.LaunchServerAtStartup = false;
            settings.DataDirectory = "D:\\jobs";
            settings.LastPage = "skills";
            settings.Save();

            var again = AppSettings.Load(path);
            Assert.False(again.LaunchServerAtStartup);
            Assert.Equal("D:\\jobs", again.DataDirectory);
            Assert.Equal("skills", again.LastPage);
        }
        finally
        {
            Directory.Delete(Path.GetDirectoryName(path)!, recursive: true);
        }
    }

    [Fact]
    public void ABrokenFileGivesDefaults()
    {
        var path = Path.Combine(Path.GetTempPath(), "jt-settings-" + Guid.NewGuid().ToString("N") + ".json");
        File.WriteAllText(path, "{ not json");
        try
        {
            Assert.True(AppSettings.Load(path).LaunchServerAtStartup);
        }
        finally
        {
            File.Delete(path);
        }
    }
}
