namespace JobTracker.Tests;

public class PassReasonTests
{
    [Fact]
    public void PicksAreAddedInTheirOwnOrderAndRemoved()
    {
        var text = PassReason.Toggling("Salary", "");
        Assert.Equal("Salary", text);
        text = PassReason.Toggling("Location", text);
        Assert.Equal("Location, Salary", text);
        text = PassReason.Toggling("Salary", text);
        Assert.Equal("Location", text);
        Assert.Equal("", PassReason.Toggling("Location", text));
    }

    [Fact]
    public void DetailTypedByTheUserIsKept()
    {
        Assert.Equal("Location: France-only remote", PassReason.Toggling("Location", "France-only remote"));
        Assert.Equal("Location, Company: France-only remote", PassReason.Toggling("Company", "Location: France-only remote"));
        Assert.Equal("France-only remote", PassReason.Toggling("Location", "Location: France-only remote"));
        Assert.Equal(["Location", "Company"], PassReason.Picks("Location, Company: France-only remote"));
        Assert.Empty(PassReason.Picks("Too far away"));
    }
}
