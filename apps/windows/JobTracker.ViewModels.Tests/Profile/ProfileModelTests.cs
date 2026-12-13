using System.Text.Json;
using JobTracker.ViewModels.Profile;

namespace JobTracker.Tests;

public class ProfileApplicationFieldsTests
{
    private static Dictionary<string, JsonElement> Object(string json) =>
        JsonSerializer.Deserialize<Dictionary<string, JsonElement>>(json)!;

    [Theory]
    [InlineData("")]
    [InlineData("{}")]
    [InlineData("not json")]
    [InlineData("[1, 2]")]
    [InlineData("null")]
    [InlineData("\"text\"")]
    public void EmptyOrMalformedJsonGivesBlankFields(string json)
    {
        var fields = ProfileApplicationFields.FromJson(json);
        Assert.All(ProfileApplicationFields.Keys, k => Assert.Equal("", fields[k]));
    }

    [Fact]
    public void KeysMatchDjangoApplicationFields()
    {
        Assert.Equal(
            ["first_name", "last_name", "email", "phone", "city", "country", "linkedin", "github", "website",
             "current_company", "current_title"],
            ProfileApplicationFields.Keys);
    }

    [Fact]
    public void RoundTripWritesEveryKnownKeyAsStringAndKeepsUnknownKeys()
    {
        var stored = """{"first_name": "Ada", "email": "ada@example.com", "phone": 4930123456, "pronouns": "she/her", "city": null}""";
        var fields = ProfileApplicationFields.FromJson(stored);
        Assert.Equal("Ada", fields["first_name"]);
        Assert.Equal("4930123456", fields["phone"]);
        Assert.Equal("", fields["city"]);

        fields["city"] = "  Berlin \n";
        fields["unknown"] = "ignored";
        var json = fields.ToJson();
        var decoded = Object(json);
        Assert.Equal(ProfileApplicationFields.Keys.Append("pronouns").Order(), decoded.Keys.Order());
        Assert.All(ProfileApplicationFields.Keys, k => Assert.Equal(JsonValueKind.String, decoded[k].ValueKind));
        Assert.Equal("Berlin", decoded["city"].GetString());
        Assert.Equal("4930123456", decoded["phone"].GetString());
        Assert.Equal("she/her", decoded["pronouns"].GetString());
        Assert.False(decoded.ContainsKey("unknown"));

        var reread = ProfileApplicationFields.FromJson(json);
        Assert.Equal(json, reread.ToJson());
        Assert.True(reread.IsEquivalent(fields));
    }

    [Fact]
    public void JsonIsStableSortedAndUnescaped()
    {
        var fields = new ProfileApplicationFields();
        fields["linkedin"] = "https://www.linkedin.com/in/ada";
        fields["last_name"] = "Lövelace";
        var json = fields.ToJson();
        Assert.Contains("\"linkedin\":\"https://www.linkedin.com/in/ada\"", json);
        Assert.Contains("Lövelace", json);
        Assert.StartsWith("{\"city\":", json);
        Assert.Equal(json, ProfileApplicationFields.FromJson(json).ToJson());
    }

    [Fact]
    public void WhitespaceOnlyEditsAreNotChanges()
    {
        var saved = ProfileApplicationFields.FromJson("""{"email": "ada@example.com"}""");
        var draft = saved.With(new Dictionary<string, string> { ["email"] = "ada@example.com  " });
        Assert.True(draft.IsEquivalent(saved));
        draft["email"] = "grace@example.com";
        Assert.False(draft.IsEquivalent(saved));
    }
}

public class FilterChipListTests
{
    [Fact]
    public void AddTrimsAndRejectsBlankAndDuplicates()
    {
        var list = new FilterChipList();
        Assert.True(list.Add("  engineer "));
        Assert.False(list.Add(""));
        Assert.False(list.Add("   "));
        Assert.False(list.Add("Engineer"));
        Assert.True(list.Add("developer"));
        Assert.Equal(["engineer", "developer"], list.Items);
    }

    [Fact]
    public void AddAllSplitsOnCommas()
    {
        var list = new FilterChipList(["London"]);
        Assert.True(list.AddAll("Remote, london ,  Berlin,,"));
        Assert.Equal(["London", "Remote", "Berlin"], list.Items);
        Assert.False(list.AddAll(" , "));
    }

    [Fact]
    public void RemoveKeepsOrder()
    {
        var list = new FilterChipList(["a", "b", "c"]);
        Assert.True(list.Remove("B"));
        Assert.False(list.Remove("zzz"));
        Assert.Equal(["a", "c"], list.Items);
    }

    [Fact]
    public void InitNormalisesStoredLists()
    {
        Assert.Equal(["Remote", "EU"], new FilterChipList([" Remote", "remote", "", "EU "]).Items);
    }
}

public class StructuredProfileTests
{
    [Fact]
    public void FixtureIsOrderedAndTyped()
    {
        var nodes = StructuredProfile.Build(Fixtures.StructuredProfileJson);
        Assert.Equal(["Name", "Headline", "Location"], nodes.Take(3).Select(n => n.Label));

        var years = nodes.Single(n => n.Label == "Years experience");
        Assert.Equal((StructuredNodeKind.Scalar, "8", 0), (years.Kind, years.Value, years.Depth));

        var tools = nodes.Single(n => n.Label == "Frameworks tools");
        Assert.Equal(StructuredNodeKind.Chips, tools.Kind);
        Assert.Equal(["Django", "Postgres", "Docker"], tools.Chips);

        var gaps = nodes.Single(n => n.Label == "Gaps or risks");
        Assert.Equal(StructuredNodeKind.Chips, gaps.Kind);
        Assert.Empty(gaps.Chips);

        var languages = nodes.Single(n => n.Label == "Languages programming");
        Assert.Equal(StructuredNodeKind.Object, languages.Kind);
        Assert.Equal(["Python", "Rust"], languages.Children.Select(c => c.Label));
        Assert.Equal("expert", languages.Children[0].Value);
        Assert.Equal(1, languages.Children[0].Depth);

        var experience = nodes.Single(n => n.Label == "Experience");
        Assert.Equal((StructuredNodeKind.List, "1"), (experience.Kind, experience.Value));
        var job = Assert.Single(experience.Children);
        Assert.Equal(StructuredNodeKind.Card, job.Kind);
        // Entry fields in the preferred order, unknown ones (highlights) last.
        Assert.Equal(["Title", "Company", "Start", "End", "Highlights"], job.Children.Select(c => c.Label));
        Assert.Equal(["Built the billing pipeline", "Led a team of 4"], job.Children[^1].Chips);

        // Top-level keys known to /profile come before the rest, in its order.
        Assert.True(nodes.ToList().FindIndex(n => n.Label == "Experience") < nodes.ToList().FindIndex(n => n.Label == "Education"));
    }

    [Theory]
    [InlineData("")]
    [InlineData("   ")]
    [InlineData("{}")]
    [InlineData("null")]
    [InlineData("[]")]
    [InlineData("{not json")]
    [InlineData("\"  \"")]
    public void NothingToShowGivesNoRows(string json)
    {
        Assert.Empty(StructuredProfile.Build(json));
    }

    [Fact]
    public void UnknownShapesStillRender()
    {
        var nodes = StructuredProfile.Build("""
            {"zeta": true, "alpha": null, "salary": 12000.0, "ratio": 1.5, "mixed": [1, {"a": 2}],
             "nested": {"deeper": {"x": [1, 2]}}, "name": 42, "name": "Last wins"}
            """);
        Assert.Equal("Name", nodes[0].Label);
        Assert.Equal("Last wins", nodes[0].Value);
        // Unknown keys alphabetically after the known ones.
        Assert.Equal(["Name", "Alpha", "Mixed", "Nested", "Ratio", "Salary", "Zeta"], nodes.Select(n => n.Label));
        Assert.Equal("—", nodes[1].Value);
        Assert.Equal("yes", nodes[6].Value);
        Assert.Equal("12000", nodes[5].Value);
        Assert.Equal("1.5", nodes[4].Value);

        var mixed = nodes[2];
        Assert.Equal(StructuredNodeKind.List, mixed.Kind);
        Assert.Equal("Item", mixed.Children[0].Children.Single().Label);
        Assert.Equal("1", mixed.Children[0].Children.Single().Value);
        Assert.Equal("A", mixed.Children[1].Children.Single().Label);

        var deeper = nodes[3].Children.Single();
        Assert.Equal((StructuredNodeKind.Object, 1), (deeper.Kind, deeper.Depth));
        Assert.Equal((StructuredNodeKind.Chips, 2), (deeper.Children.Single().Kind, deeper.Children.Single().Depth));
    }

    [Fact]
    public void NonObjectDocumentIsShownAsText()
    {
        var node = Assert.Single(StructuredProfile.Build("[\"Python\", 3]"));
        Assert.Equal((StructuredNodeKind.Text, "Python, 3"), (node.Kind, node.Value));
    }

    [Fact]
    public void ScalarFormatting()
    {
        JsonElement E(string json) => ProfileJson.Parse(json)!.Value;
        Assert.Equal("12000", ProfileJson.DisplayText(E("12000")));
        Assert.Equal("12000", ProfileJson.DisplayText(E("12000.0")));
        Assert.Equal("1.5", ProfileJson.DisplayText(E("1.5")));
        Assert.Equal("no", ProfileJson.DisplayText(E("false")));
        Assert.Equal("{…}", ProfileJson.DisplayText(E("{\"a\":1}")));
        Assert.Null(ProfileJson.Parse(""));
        Assert.Null(ProfileJson.Parse("{"));
    }

    [Fact]
    public void VersionNoticeMentionsVersionAndMatch()
    {
        var text = ProfileNotice.VersionChanged("Preferences", 1234);
        Assert.Contains("v1234", text);
        Assert.Contains("/match", text);
        Assert.StartsWith("Preferences saved", text);
    }
}
