namespace JobTracker.ViewModels.Documents;

/// <summary>What happened to one line between two texts.</summary>
public enum DiffKind
{
    Same,
    Added,
    Removed,
}

/// <summary>One line of a diff.</summary>
public readonly record struct DiffLine(DiffKind Kind, string Text);

/// <summary>What the revisions panel renders: a line, or a gap standing for a run of unchanged lines.</summary>
public readonly record struct DiffRow(DiffLine? Line, int Gap)
{
    public static DiffRow Of(DiffLine line) => new(line, 0);
    public static DiffRow GapOf(int count) => new(null, count);
    public bool IsGap => Line is null;
}

public readonly record struct DiffStats(int Added, int Removed)
{
    public bool IsEmpty => Added == 0 && Removed == 0;
}

/// <summary>
/// A line-based diff (longest common subsequence after trimming the common head and tail), shown in the revisions
/// panel as "what changed from that revision to the current text". Port of the macOS <c>LineDiff.swift</c>.
/// </summary>
public static class LineDiff
{
    /// <summary>
    /// The lines of a text. A trailing newline does not start an extra empty line. A <c>\r</c> before each
    /// <c>\n</c> is dropped, so a revision saved with Windows line ends compares equal to the editor's text
    /// (CodeMirror always reports <c>\n</c>).
    /// </summary>
    public static IReadOnlyList<string> Lines(string text)
    {
        var parts = text.Split('\n');
        var count = parts.Length;
        if (count > 0 && parts[count - 1].Length == 0) count--;
        var lines = new string[count];
        for (var i = 0; i < count; i++)
        {
            var part = parts[i];
            lines[i] = part.EndsWith('\r') ? part[..^1] : part;
        }
        return lines;
    }

    /// <summary>Diff of <paramref name="old"/> to <paramref name="new"/>, line by line. Removed lines come before the added lines that replace them.</summary>
    public static List<DiffLine> Diff(string old, string @new) => Diff(Lines(old), Lines(@new));

    public static List<DiffLine> Diff(IReadOnlyList<string> a, IReadOnlyList<string> b)
    {
        var head = 0;
        while (head < a.Count && head < b.Count && a[head] == b[head]) head++;
        var tail = 0;
        while (tail < a.Count - head && tail < b.Count - head && a[a.Count - 1 - tail] == b[b.Count - 1 - tail]) tail++;

        var output = new List<DiffLine>(Math.Max(a.Count, b.Count) + 8);
        for (var i = 0; i < head; i++) output.Add(new DiffLine(DiffKind.Same, a[i]));
        LcsDiff(a, head, a.Count - tail, b, head, b.Count - tail, output);
        for (var i = a.Count - tail; i < a.Count; i++) output.Add(new DiffLine(DiffKind.Same, a[i]));
        return output;
    }

    /// <summary>Classic O(n·m) LCS table on the changed middle; CVs are a few hundred lines, so this stays small.</summary>
    private static void LcsDiff(IReadOnlyList<string> a, int aStart, int aEnd, IReadOnlyList<string> b, int bStart, int bEnd,
        List<DiffLine> output)
    {
        int n = aEnd - aStart, m = bEnd - bStart;
        if (n == 0)
        {
            for (var j = bStart; j < bEnd; j++) output.Add(new DiffLine(DiffKind.Added, b[j]));
            return;
        }
        if (m == 0)
        {
            for (var i = aStart; i < aEnd; i++) output.Add(new DiffLine(DiffKind.Removed, a[i]));
            return;
        }
        // table[i, j] = LCS length of a[i...] and b[j...] (relative to the middle).
        var table = new int[n + 1, m + 1];
        for (var i = n - 1; i >= 0; i--)
        {
            for (var j = m - 1; j >= 0; j--)
            {
                table[i, j] = a[aStart + i] == b[bStart + j]
                    ? table[i + 1, j + 1] + 1
                    : Math.Max(table[i + 1, j], table[i, j + 1]);
            }
        }
        int x = 0, y = 0;
        while (x < n && y < m)
        {
            if (a[aStart + x] == b[bStart + y])
            {
                output.Add(new DiffLine(DiffKind.Same, a[aStart + x]));
                x++;
                y++;
            }
            else if (table[x + 1, y] >= table[x, y + 1])
            {
                output.Add(new DiffLine(DiffKind.Removed, a[aStart + x]));
                x++;
            }
            else
            {
                output.Add(new DiffLine(DiffKind.Added, b[bStart + y]));
                y++;
            }
        }
        for (; x < n; x++) output.Add(new DiffLine(DiffKind.Removed, a[aStart + x]));
        for (; y < m; y++) output.Add(new DiffLine(DiffKind.Added, b[bStart + y]));
    }

    public static DiffStats Stats(IEnumerable<DiffLine> lines)
    {
        int added = 0, removed = 0;
        foreach (var line in lines)
        {
            if (line.Kind == DiffKind.Added) added++;
            else if (line.Kind == DiffKind.Removed) removed++;
        }
        return new DiffStats(added, removed);
    }

    /// <summary>
    /// Collapse unchanged stretches, keeping <paramref name="context"/> lines around each change. A gap shorter
    /// than three lines is not worth collapsing and is shown in full.
    /// </summary>
    public static List<DiffRow> Collapse(IReadOnlyList<DiffLine> lines, int context = 3)
    {
        var rows = new List<DiffRow>();
        var index = 0;
        while (index < lines.Count)
        {
            if (lines[index].Kind != DiffKind.Same)
            {
                rows.Add(DiffRow.Of(lines[index]));
                index++;
                continue;
            }
            var end = index;
            while (end < lines.Count && lines[end].Kind == DiffKind.Same) end++;
            var run = end - index;
            var keepHead = index > 0 ? context : 0;
            var keepTail = end < lines.Count ? context : 0;
            if (run <= keepHead + keepTail + 2)
            {
                for (var i = index; i < end; i++) rows.Add(DiffRow.Of(lines[i]));
            }
            else
            {
                for (var i = index; i < index + keepHead; i++) rows.Add(DiffRow.Of(lines[i]));
                rows.Add(DiffRow.GapOf(run - keepHead - keepTail));
                for (var i = end - keepTail; i < end; i++) rows.Add(DiffRow.Of(lines[i]));
            }
            index = end;
        }
        return rows;
    }
}
