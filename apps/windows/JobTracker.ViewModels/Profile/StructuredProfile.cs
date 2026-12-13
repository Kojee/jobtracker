using System.Text.Json;

namespace JobTracker.ViewModels.Profile;

public enum StructuredNodeKind
{
    /// <summary>Label and a text value (strings, numbers, booleans, null).</summary>
    Scalar,
    /// <summary>Label and a list of short values shown as chips (<see cref="StructuredProfileNode.Chips"/>; empty shows "—").</summary>
    Chips,
    /// <summary>A list of objects (experience, education): label, count in <see cref="StructuredProfileNode.Value"/>, one <see cref="Card"/> per item. Collapsed by default.</summary>
    List,
    /// <summary>A nested object: label and its entries as children. Collapsed by default.</summary>
    Object,
    /// <summary>One item of a <see cref="List"/>: its entries as children.</summary>
    Card,
    /// <summary>The whole document when it is not an object: shown as monospaced text.</summary>
    Text,
}

/// <summary>One row of the read-only structured profile view. Depth 0 is a top-level key.</summary>
public sealed record StructuredProfileNode(
    StructuredNodeKind Kind,
    string Label,
    string Value,
    IReadOnlyList<string> Chips,
    IReadOnlyList<StructuredProfileNode> Children,
    int Depth)
{
    public bool IsTopLevel => Depth == 0;
}

/// <summary>
/// <c>ProfileRow.dataJson</c> (what <c>/profile</c> writes) turned into display rows, as the macOS
/// <c>StructuredProfileView</c>: scalars as label/value, lists of scalars as chips, lists of objects as cards, nested
/// objects indented. Keys are humanized ("years_experience" becomes "Years experience"). Anything unexpected (a
/// missing field, an unknown key, a number where text was expected, malformed JSON) still renders.
/// </summary>
public static class StructuredProfile
{
    public const string EmptyText = "Empty. Run /profile in your agent to extract it from the CV.";

    /// <summary>The rows to show; empty when there is nothing (then show <see cref="EmptyText"/>).</summary>
    public static IReadOnlyList<StructuredProfileNode> Build(string? dataJson)
    {
        if (ProfileJson.Parse(dataJson) is not { } root || ProfileJson.IsEmpty(root)) return [];
        if (root.ValueKind != JsonValueKind.Object)
            return [new StructuredProfileNode(StructuredNodeKind.Text, "", ProfileJson.DisplayText(root), [], [], 0)];
        return ProfileJson.Sorted(root).Select(e => Entry(e.Key, e.Value, 0)).ToList();
    }

    private static StructuredProfileNode Entry(string key, JsonElement value, int depth)
    {
        var label = StatusStyle.Humanize(key);
        switch (value.ValueKind)
        {
            case JsonValueKind.Array when value.EnumerateArray().All(ProfileJson.IsScalar):
                return new(StructuredNodeKind.Chips, label, "",
                    value.EnumerateArray().Select(ProfileJson.DisplayText).ToList(), [], depth);
            case JsonValueKind.Array:
            {
                var items = value.EnumerateArray().Select(item => Card(item, depth + 1)).ToList();
                return new(StructuredNodeKind.List, label, items.Count.ToString(), [], items, depth);
            }
            case JsonValueKind.Object:
                return new(StructuredNodeKind.Object, label, "", [],
                    ProfileJson.Sorted(value, ProfileJson.EntryPreferredOrder)
                        .Select(e => Entry(e.Key, e.Value, depth + 1)).ToList(), depth);
            default:
                return new(StructuredNodeKind.Scalar, label, ProfileJson.DisplayText(value), [], [], depth);
        }
    }

    private static StructuredProfileNode Card(JsonElement item, int depth)
    {
        var children = item.ValueKind == JsonValueKind.Object
            ? ProfileJson.Sorted(item, ProfileJson.EntryPreferredOrder).Select(e => Entry(e.Key, e.Value, depth)).ToList()
            : [Entry("item", item, depth)];
        return new(StructuredNodeKind.Card, "", "", [], children, depth);
    }
}
