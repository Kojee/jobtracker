using System.Text.Encodings.Web;
using System.Text.Json;

namespace JobTracker.ViewModels.Profile;

/// <summary>
/// <c>ProfileRow.applicationFieldsJson</c>: the contact details the browser extension types into application forms.
/// Saved as a JSON object of strings with every known key; keys this app does not know are kept as they were.
/// Port of the macOS <c>ProfileApplicationFields</c>.
/// </summary>
public sealed class ProfileApplicationFields
{
    public sealed record Field(string Key, string Label);

    /// <summary>Same keys and order as Django's <c>services.APPLICATION_FIELDS</c>.</summary>
    public static readonly IReadOnlyList<Field> Fields =
    [
        new("first_name", "First name"),
        new("last_name", "Last name"),
        new("email", "Email"),
        new("phone", "Phone"),
        new("city", "City"),
        new("country", "Country"),
        new("linkedin", "LinkedIn URL"),
        new("github", "GitHub URL"),
        new("website", "Website / portfolio"),
        new("current_company", "Current company"),
        new("current_title", "Current title"),
    ];

    public static IReadOnlyList<string> Keys { get; } = Fields.Select(f => f.Key).ToList();

    private readonly Dictionary<string, string> _values;
    private readonly Dictionary<string, JsonElement> _extras;

    public ProfileApplicationFields(IReadOnlyDictionary<string, string>? values = null,
        IReadOnlyDictionary<string, JsonElement>? extras = null)
    {
        _values = Keys.ToDictionary(k => k, k => values?.GetValueOrDefault(k) ?? "");
        _extras = (extras ?? new Dictionary<string, JsonElement>())
            .Where(e => !Keys.Contains(e.Key))
            .ToDictionary(e => e.Key, e => e.Value.Clone());
    }

    /// <summary>Lenient: empty, malformed or non-object JSON gives empty fields. Numbers stored for a known key become text.</summary>
    public static ProfileApplicationFields FromJson(string? json)
    {
        if (ProfileJson.Parse(json) is not { ValueKind: JsonValueKind.Object } obj) return new();
        var values = new Dictionary<string, string>();
        var extras = new Dictionary<string, JsonElement>();
        foreach (var (key, value) in ProfileJson.Members(obj))
        {
            if (Keys.Contains(key)) values[key] = value.ValueKind == JsonValueKind.Null ? "" : ProfileJson.DisplayText(value);
            else extras[key] = value;
        }
        return new(values, extras);
    }

    /// <summary>The value of a known key ("" when unset). Setting an unknown key does nothing.</summary>
    public string this[string key]
    {
        get => _values.GetValueOrDefault(key) ?? "";
        set
        {
            if (_values.ContainsKey(key)) _values[key] = value ?? "";
        }
    }

    public IReadOnlyDictionary<string, JsonElement> Extras => _extras;

    /// <summary>A copy with the same extras and these values for the known keys.</summary>
    public ProfileApplicationFields With(IReadOnlyDictionary<string, string> values) => new(values, _extras);

    private static readonly JsonWriterOptions WriterOptions = new()
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        Indented = false,
    };

    /// <summary>The JSON for <c>ProfilePatch.applicationFieldsJson</c>: keys sorted, values trimmed, slashes unescaped.</summary>
    public string ToJson()
    {
        var all = new SortedDictionary<string, JsonElement?>(StringComparer.Ordinal);
        foreach (var (k, v) in _extras) all[k] = v;
        foreach (var k in Keys) all[k] = null;
        using var stream = new MemoryStream();
        using (var writer = new Utf8JsonWriter(stream, WriterOptions))
        {
            writer.WriteStartObject();
            foreach (var (key, extra) in all)
            {
                writer.WritePropertyName(key);
                if (extra is { } e) e.WriteTo(writer);
                else writer.WriteStringValue(this[key].Trim());
            }
            writer.WriteEndObject();
        }
        return System.Text.Encoding.UTF8.GetString(stream.ToArray());
    }

    /// <summary>Same content once trimmed (what a save would store).</summary>
    public bool IsEquivalent(ProfileApplicationFields other) => ToJson() == other.ToJson();
}
