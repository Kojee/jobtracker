using System.Globalization;

namespace JobTracker.Tests;

public class DateFormattingTests
{
    private static readonly CultureInfo Gb = CultureInfo.GetCultureInfo("en-GB");
    private static readonly CultureInfo Us = CultureInfo.GetCultureInfo("en-US");

    private static DateTimeOffset Utc(int y, int mo, int d, int h = 0, int mi = 0, int s = 0) =>
        new(y, mo, d, h, mi, s, TimeSpan.Zero);

    [Fact]
    public void ParsesCoreTimestampWithMicroseconds()
    {
        var date = DateFormatting.ParseTimestamp("2025-10-01T12:34:56.920667Z");
        Assert.NotNull(date);
        Assert.Equal(Utc(2025, 10, 1, 12, 34, 56).AddTicks(9206670), date.Value);
    }

    [Fact]
    public void ParsesTimestampWithoutFractionWithOffsetAndWithManyDigits()
    {
        Assert.Equal(Utc(2025, 10, 1, 12, 34, 56), DateFormatting.ParseTimestamp("2025-10-01T12:34:56Z"));
        Assert.Equal(Utc(2025, 10, 1, 12, 34, 56), DateFormatting.ParseTimestamp("2025-10-01T14:34:56+02:00"));
        Assert.Equal(Utc(2025, 10, 1, 12, 34, 56).AddMilliseconds(500), DateFormatting.ParseTimestamp("2025-10-01T12:34:56.5Z"));
        Assert.Equal(Utc(2025, 10, 1, 12, 34, 56).AddTicks(1234567), DateFormatting.ParseTimestamp("2025-10-01 12:34:56.123456789Z"));
    }

    [Theory]
    [InlineData("")]
    [InlineData("yesterday")]
    [InlineData("2025-10-01")]
    [InlineData("2025-10-01T12:34:56.Z")]
    [InlineData("2025-10-01T12:34:56")]
    public void RejectsGarbageTimestamps(string text) => Assert.Null(DateFormatting.ParseTimestamp(text));

    [Fact]
    public void ParsesDayAsMidnightInTheZone()
    {
        // The night the clocks go forward in Rome: midnight still exists and is the start of that day.
        var rome = TimeZoneInfo.FindSystemTimeZoneById("Europe/Rome");
        var date = DateFormatting.Parse("2026-03-29", rome);
        Assert.NotNull(date);
        var local = TimeZoneInfo.ConvertTime(date.Value, rome);
        Assert.Equal((2026, 3, 29, 0, 0), (local.Year, local.Month, local.Day, local.Hour, local.Minute));
    }

    [Theory]
    [InlineData("2026-02-30")]
    [InlineData("2026-2-3")]
    [InlineData("03/11/2026")]
    [InlineData("2026-13-01")]
    public void RejectsInvalidDays(string text) => Assert.Null(DateFormatting.ParseDay(text));

    [Theory]
    [InlineData("Pacific/Auckland")]
    [InlineData("America/Los_Angeles")]
    [InlineData("UTC")]
    [InlineData("Asia/Kolkata")]
    public void DayRoundTripsInAnyTimeZone(string id)
    {
        var zone = TimeZoneInfo.FindSystemTimeZoneById(id);
        var date = DateFormatting.Parse("2026-11-03", zone);
        Assert.NotNull(date);
        Assert.Equal("2026-11-03", DateFormatting.DayString(date.Value, zone));
        Assert.Equal(new DateOnly(2026, 11, 3), DateFormatting.ParseAsDay("2026-11-03", zone));
    }

    [Fact]
    public void ParseAcceptsEitherFormat()
    {
        Assert.NotNull(DateFormatting.Parse("2026-11-03T09:15:00.000000Z"));
        Assert.NotNull(DateFormatting.Parse("2026-11-03"));
        Assert.Null(DateFormatting.Parse(null));
        Assert.Null(DateFormatting.Parse(""));
        Assert.Null(DateFormatting.Parse("soon"));
    }

    [Fact]
    public void TimestampAsDayUsesTheZone()
    {
        var auckland = TimeZoneInfo.FindSystemTimeZoneById("Pacific/Auckland");
        Assert.Equal(new DateOnly(2026, 11, 4), DateFormatting.ParseAsDay("2026-11-03T20:00:00Z", auckland));
        Assert.Equal(new DateOnly(2026, 11, 3), DateFormatting.ParseAsDay("2026-11-03T20:00:00Z", TimeZoneInfo.Utc));
    }

    [Fact]
    public void ShortDisplayFollowsTheCulture()
    {
        var date = Utc(2026, 11, 3, 9, 15);
        Assert.Equal("3 Nov 2026", DateFormatting.Short(date, Gb, TimeZoneInfo.Utc));
        Assert.Equal("Nov 3, 2026", DateFormatting.Short(date, Us, TimeZoneInfo.Utc));
        Assert.Equal("3 Nov 2026", DateFormatting.Short(new DateOnly(2026, 11, 3), Gb));
        Assert.Contains("09:15", DateFormatting.ShortDateTime(date, Gb, TimeZoneInfo.Utc));
        Assert.Equal("—", DateFormatting.Short((string?)null));
        Assert.Equal("n/a", DateFormatting.Short("not a date", "n/a"));
    }

    [Fact]
    public void RelativeDisplay()
    {
        var now = Utc(2026, 11, 3, 12);
        Assert.Equal("just now", DateFormatting.Relative(now.AddSeconds(-10), now));
        Assert.Equal("5 minutes ago", DateFormatting.Relative(now.AddMinutes(-5), now));
        Assert.Equal("1 hour ago", DateFormatting.Relative(now.AddHours(-1), now));
        Assert.Equal("2 days ago", DateFormatting.Relative(now.AddDays(-2), now));
        Assert.Equal("in 3 hours", DateFormatting.Relative(now.AddHours(3), now));
        Assert.Equal("2 months ago", DateFormatting.Relative(now.AddDays(-61), now));
        Assert.Equal("—", DateFormatting.Relative((string?)null));
    }

    [Fact]
    public void DaysSinceCountsCalendarDaysAndIsNeverNegative()
    {
        var now = Utc(2026, 11, 3, 12);
        Assert.Equal(3, DateFormatting.DaysSince(Utc(2026, 10, 31, 23), now, TimeZoneInfo.Utc));
        Assert.Equal(0, DateFormatting.DaysSince(Utc(2026, 11, 5), now, TimeZoneInfo.Utc));
    }
}
