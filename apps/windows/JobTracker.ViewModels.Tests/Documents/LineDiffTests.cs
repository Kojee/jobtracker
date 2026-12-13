using JobTracker.ViewModels.Documents;

namespace JobTracker.Tests.Documents;

public class LineDiffTests
{
    private static List<string> Render(IEnumerable<DiffLine> lines) =>
        lines.Select(l => l.Kind switch
        {
            DiffKind.Same => " " + l.Text,
            DiffKind.Added => "+" + l.Text,
            _ => "-" + l.Text,
        }).ToList();

    private static List<string> Render(IEnumerable<DiffRow> rows) =>
        rows.Select(r => r.Line is { } l ? Render([l])[0] : "…" + r.Gap).ToList();

    [Fact]
    public void IdenticalTextsHaveNoChanges()
    {
        var diff = LineDiff.Diff("a\nb\nc\n", "a\nb\nc\n");
        Assert.Equal([" a", " b", " c"], Render(diff));
        Assert.Equal(new DiffStats(0, 0), LineDiff.Stats(diff));
        Assert.True(LineDiff.Stats(diff).IsEmpty);
    }

    [Fact]
    public void ChangedLineIsRemovedThenAdded()
    {
        var diff = LineDiff.Diff("a\nb\nc", "a\nB\nc");
        Assert.Equal([" a", "-b", "+B", " c"], Render(diff));
        Assert.Equal(new DiffStats(1, 1), LineDiff.Stats(diff));
    }

    [Fact]
    public void InsertionsAndDeletionsInTheMiddle()
    {
        Assert.Equal([" 1", "-2", " 3", " 4", "+x", " 5"], Render(LineDiff.Diff("1\n2\n3\n4\n5", "1\n3\n4\nx\n5")));
    }

    [Fact]
    public void ChangesAtBothEnds()
    {
        Assert.Equal(["-a", "+A", " b", " c", "-d", "+D"], Render(LineDiff.Diff("a\nb\nc\nd", "A\nb\nc\nD")));
        Assert.Equal(["+new", " a"], Render(LineDiff.Diff("a", "new\na")));
        Assert.Equal([" a", "+new"], Render(LineDiff.Diff("a", "a\nnew")));
    }

    [Fact]
    public void EmptySides()
    {
        Assert.Equal(["+a", "+b"], Render(LineDiff.Diff("", "a\nb")));
        Assert.Equal(["-a", "-b"], Render(LineDiff.Diff("a\nb\n", "")));
        Assert.Empty(LineDiff.Diff("", ""));
    }

    [Fact]
    public void TrailingNewlineDoesNotCountAsALine()
    {
        Assert.Equal(["a", "b"], LineDiff.Lines("a\nb\n"));
        Assert.Equal(["a", "", "b"], LineDiff.Lines("a\n\nb"));
        Assert.Equal(["a", ""], LineDiff.Lines("a\n\n"));
        Assert.Empty(LineDiff.Lines(""));
        // Only one trailing newline is dropped: a final blank line still counts.
        Assert.DoesNotContain(LineDiff.Diff("a\n", "a"), l => l.Kind != DiffKind.Same);
    }

    [Fact]
    public void WindowsLineEndsCompareEqualToUnixOnes()
    {
        Assert.Equal(["a", "b"], LineDiff.Lines("a\r\nb\r\n"));
        var diff = LineDiff.Diff("\\begin{document}\r\nHello\r\n\\end{document}\r\n", "\\begin{document}\nHello\n\\end{document}\n");
        Assert.True(LineDiff.Stats(diff).IsEmpty);
        // A lone \r inside a line is content, not a line end.
        Assert.Equal(["a\rb"], LineDiff.Lines("a\rb"));
    }

    [Fact]
    public void RepeatedLinesAreMatchedOnce()
    {
        var diff = LineDiff.Diff("x\nx\nx", "x\nx");
        Assert.Equal(new DiffStats(0, 1), LineDiff.Stats(diff));
        diff = LineDiff.Diff("}\n}\n", "}\nitem\n}\n");
        Assert.Equal([" }", "+item", " }"], Render(diff));
    }

    [Fact]
    public void CollapseKeepsContextAroundChanges()
    {
        var old = string.Join("\n", Enumerable.Range(1, 20));
        var @new = old.Replace("\n10\n", "\nten\n");
        var rows = LineDiff.Collapse(LineDiff.Diff(old, @new), context: 2);
        Assert.Equal(["…7", " 8", " 9", "-10", "+ten", " 11", " 12", "…8"], Render(rows));
    }

    [Fact]
    public void CollapseWithTheDefaultContext()
    {
        var old = string.Join("\n", Enumerable.Range(1, 30));
        var @new = old.Replace("\n15\n", "\nfifteen\n");
        var rows = LineDiff.Collapse(LineDiff.Diff(old, @new));
        Assert.Equal(["…11", " 12", " 13", " 14", "-15", "+fifteen", " 16", " 17", " 18", "…12"], Render(rows));
    }

    [Fact]
    public void ShortUnchangedRunsAreNotCollapsed()
    {
        var rows = LineDiff.Collapse(LineDiff.Diff("a\nb\nc\nd", "A\nb\nc\nD"), context: 3);
        Assert.DoesNotContain(rows, r => r.IsGap);
        // Between two changes: context on both sides plus up to two more lines stay visible.
        List<string> Numbers(int count) => Enumerable.Range(1, count).Select(i => i.ToString()).ToList();
        var old = Numbers(10);
        var @new = Numbers(10);
        @new[0] = "one";
        @new[9] = "ten";
        var between = LineDiff.Collapse(LineDiff.Diff(old, @new), context: 3);
        Assert.Equal(["-1", "+one", " 2", " 3", " 4", " 5", " 6", " 7", " 8", " 9", "-10", "+ten"], Render(between));
        old = Numbers(12);
        @new = Numbers(12);
        @new[0] = "one";
        @new[11] = "twelve";
        var collapsed = LineDiff.Collapse(LineDiff.Diff(old, @new), context: 3);
        Assert.Equal(["-1", "+one", " 2", " 3", " 4", "…4", " 9", " 10", " 11", "-12", "+twelve"], Render(collapsed));
    }

    [Fact]
    public void CollapseOfIdenticalTextIsOneGap()
    {
        var text = string.Join("\n", Enumerable.Range(1, 50));
        var rows = LineDiff.Collapse(LineDiff.Diff(text, text));
        Assert.Equal(["…50"], Render(rows));
        Assert.Empty(LineDiff.Collapse([]));
    }

    [Fact]
    public void LargeInputStaysCorrect()
    {
        var old = Enumerable.Range(0, 400).Select(i => $"line {i}").ToList();
        var @new = old.ToList();
        @new.RemoveAt(100);
        @new.Insert(300, "inserted");
        var diff = LineDiff.Diff(old, @new);
        Assert.Equal(new DiffStats(1, 1), LineDiff.Stats(diff));
        Assert.Equal(@new, diff.Where(l => l.Kind != DiffKind.Removed).Select(l => l.Text));
        Assert.Equal(old, diff.Where(l => l.Kind != DiffKind.Added).Select(l => l.Text));
    }

    [Fact]
    public void RandomEditsAlwaysReconstructBothSides()
    {
        var random = new Random(27);
        for (var round = 0; round < 200; round++)
        {
            var old = Enumerable.Range(0, random.Next(0, 30)).Select(_ => ((char)('a' + random.Next(5))).ToString()).ToList();
            var @new = old.ToList();
            for (var edit = random.Next(0, 6); edit > 0; edit--)
            {
                if (@new.Count > 0 && random.Next(2) == 0) @new.RemoveAt(random.Next(@new.Count));
                else @new.Insert(random.Next(@new.Count + 1), ((char)('a' + random.Next(7))).ToString());
            }
            var diff = LineDiff.Diff(old, @new);
            Assert.Equal(old, diff.Where(l => l.Kind != DiffKind.Added).Select(l => l.Text));
            Assert.Equal(@new, diff.Where(l => l.Kind != DiffKind.Removed).Select(l => l.Text));
            // Minimal: the unchanged lines are a longest common subsequence.
            Assert.Equal(Lcs(old, @new), diff.Count(l => l.Kind == DiffKind.Same));
            // Collapsing hides only unchanged lines.
            var rows = LineDiff.Collapse(diff, context: random.Next(0, 4));
            Assert.Equal(diff.Count, rows.Sum(r => r.IsGap ? r.Gap : 1));
            Assert.Equal(diff.Where(l => l.Kind != DiffKind.Same), rows.Where(r => !r.IsGap && r.Line!.Value.Kind != DiffKind.Same).Select(r => r.Line!.Value));
        }
    }

    private static int Lcs(IReadOnlyList<string> a, IReadOnlyList<string> b)
    {
        var t = new int[a.Count + 1, b.Count + 1];
        for (var i = 1; i <= a.Count; i++)
        for (var j = 1; j <= b.Count; j++)
            t[i, j] = a[i - 1] == b[j - 1] ? t[i - 1, j - 1] + 1 : Math.Max(t[i - 1, j], t[i, j - 1]);
        return t[a.Count, b.Count];
    }

    [Fact]
    public void DiffRowItemsCarryMarkersAndGapText()
    {
        var rows = LineDiff.Collapse(LineDiff.Diff("a\n\n1\n2\n3\n4\n5\n6\n7\n8", "b\n\n1\n2\n3\n4\n5\n6\n7\n8"), context: 1)
            .Select(r => new DocumentDiffRow(r)).ToList();
        Assert.Equal(["−", "+", " ", " "], rows.Select(r => r.Marker));
        Assert.Equal(DocumentDiffRowKind.Removed, rows[0].Kind);
        Assert.Equal(DocumentDiffRowKind.Added, rows[1].Kind);
        Assert.Equal(" ", rows[2].Text);
        Assert.True(rows[3].IsGap);
        Assert.Equal("⋯ 8 unchanged lines ⋯", rows[3].Text);
        Assert.Equal("Removed: a", rows[0].AccessibleName);
        Assert.Equal("⋯ 1 unchanged line ⋯", new DocumentDiffRow(DiffRow.GapOf(1)).Text);
    }
}
