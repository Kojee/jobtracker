using System.Globalization;
using System.Text.Json;

namespace JobTracker.ViewModels.Profile;

/// <summary>
/// Lenient reading of the profile's JSON strings (<c>ProfileRow.dataJson</c>, <c>applicationFieldsJson</c>), as the
/// macOS app's <c>ProfileJSON</c>: malformed input is "nothing", never an exception.
/// </summary>
public static class ProfileJson
{
    /// <summary>The parsed document, or null for empty or malformed input.</summary>
    public static JsonElement? Parse(string? json)
    {
        var trimmed = json?.Trim();
        if (string.IsNullOrEmpty(trimmed)) return null;
        try
        {
            using var document = JsonDocument.Parse(trimmed);
            return document.RootElement.Clone();
        }
        catch (JsonException)
        {
            return null;
        }
    }

    public static bool IsScalar(JsonElement value) =>
        value.ValueKind is not (JsonValueKind.Array or JsonValueKind.Object);

    /// <summary>True for null, blank strings, [] and {}.</summary>
    public static bool IsEmpty(JsonElement value) => value.ValueKind switch
    {
        JsonValueKind.Null or JsonValueKind.Undefined => true,
        JsonValueKind.String => string.IsNullOrWhiteSpace(value.GetString()),
        JsonValueKind.Array => value.GetArrayLength() == 0,
        JsonValueKind.Object => !value.EnumerateObject().Any(),
        _ => false,
    };

    /// <summary>Plain text for a value. Numbers are never grouped ("12000", not "12,000"); booleans are yes/no.</summary>
    public static string DisplayText(JsonElement value) => value.ValueKind switch
    {
        JsonValueKind.String => value.GetString() ?? "",
        JsonValueKind.Number => NumberText(value),
        JsonValueKind.True => "yes",
        JsonValueKind.False => "no",
        JsonValueKind.Array => string.Join(", ", value.EnumerateArray().Select(DisplayText)),
        JsonValueKind.Object => "{…}",
        _ => "—",
    };

    private static string NumberText(JsonElement value)
    {
        if (value.TryGetInt64(out var i)) return i.ToString(CultureInfo.InvariantCulture);
        if (!value.TryGetDouble(out var d)) return value.GetRawText();
        return Math.Round(d) == d && Math.Abs(d) < 1e15
            ? ((long)d).ToString(CultureInfo.InvariantCulture)
            : d.ToString("R", CultureInfo.InvariantCulture);
    }

    /// <summary>The members of an object, the last one winning when a key repeats.</summary>
    public static Dictionary<string, JsonElement> Members(JsonElement obj)
    {
        var members = new Dictionary<string, JsonElement>(StringComparer.Ordinal);
        if (obj.ValueKind != JsonValueKind.Object) return members;
        foreach (var p in obj.EnumerateObject()) members[p.Name] = p.Value;
        return members;
    }

    // ---- key order

    /// <summary>Order of the structured profile's keys as <c>/profile</c> writes them; unknown keys follow alphabetically.</summary>
    public static readonly IReadOnlyList<string> PreferredOrder =
    [
        "name", "headline", "location", "work_authorization", "years_experience", "seniority", "roles_held",
        "languages_programming", "frameworks_tools", "domains", "strengths", "experience", "projects", "education",
        "spoken_languages", "ideal_roles", "gaps_or_risks",
    ];

    /// <summary>Fields shown first inside one entry of a list (an experience item, a degree).</summary>
    public static readonly IReadOnlyList<string> EntryPreferredOrder =
    [
        "title", "role", "company", "employer", "degree", "institution", "school", "name", "location", "start", "end",
        "dates", "period", "years",
    ];

    public static List<KeyValuePair<string, JsonElement>> Sorted(JsonElement obj, IReadOnlyList<string>? preferred = null)
    {
        preferred ??= PreferredOrder;
        int Rank(string key)
        {
            for (var i = 0; i < preferred.Count; i++)
                if (preferred[i] == key) return i;
            return int.MaxValue;
        }
        var list = Members(obj).ToList();
        list.Sort((a, b) =>
        {
            var (ra, rb) = (Rank(a.Key), Rank(b.Key));
            return ra != rb ? ra.CompareTo(rb) : string.CompareOrdinal(a.Key, b.Key);
        });
        return list;
    }
}
