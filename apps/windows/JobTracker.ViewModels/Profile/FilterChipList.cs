namespace JobTracker.ViewModels.Profile;

/// <summary>
/// The editing rules of a scan-filter list: trimmed, no empty entries, no duplicates (case-insensitive, since the
/// filters match case-insensitively), insertion order kept. Port of the macOS <c>FilterChipList</c>.
/// </summary>
public sealed class FilterChipList
{
    private readonly List<string> _items = [];

    public FilterChipList(IEnumerable<string>? items = null)
    {
        foreach (var item in items ?? []) Add(item);
    }

    public IReadOnlyList<string> Items => _items;

    /// <summary>Adds <paramref name="raw"/> trimmed; false (and no change) when it is blank or already present.</summary>
    public bool Add(string? raw)
    {
        var value = raw?.Trim() ?? "";
        if (value.Length == 0 || Contains(value)) return false;
        _items.Add(value);
        return true;
    }

    /// <summary>Adds every comma-separated part of <paramref name="raw"/> (pasting "London, Remote" adds two). True if anything was added.</summary>
    public bool AddAll(string? raw)
    {
        var added = false;
        foreach (var part in (raw ?? "").Split(',')) added |= Add(part);
        return added;
    }

    public bool Remove(string item)
    {
        var i = _items.FindIndex(x => string.Equals(x, item, StringComparison.OrdinalIgnoreCase));
        if (i < 0) return false;
        _items.RemoveAt(i);
        return true;
    }

    public bool Contains(string item) =>
        _items.Exists(x => string.Equals(x, item.Trim(), StringComparison.OrdinalIgnoreCase));
}
