using JobTrackerCore;

namespace JobTracker.ViewModels.Documents;

/// <summary>A revision in the revisions list.</summary>
public sealed class DocumentRevisionItem(RevisionRow row)
{
    public RevisionRow Row { get; } = row;
    public long Id => Row.id;
    public string DateText => DateFormatting.ShortDateTime(Row.createdAt);
    public string Note => Row.note;
    public bool HasNote => !string.IsNullOrWhiteSpace(Row.note);
    public bool IsSent => Row.sent;
    public bool HasPdf => Row.pdfPath is not null;
    public string? PdfPath => Row.pdfPath;
    /// <summary>"12 Oct 2026, 10:05, sent, tailored for Acme": the list item's accessible name.</summary>
    public string AccessibleName =>
        string.Join(", ", new[] { DateText, IsSent ? "sent" : null, HasPdf ? "PDF kept" : null, HasNote ? Note : null }
            .Where(s => s is not null));
}

/// <summary>How a row of the diff view is drawn.</summary>
public enum DocumentDiffRowKind
{
    Same,
    Added,
    Removed,
    Gap,
}

/// <summary>A row of the diff view: a line with its marker, or a collapsed run of unchanged lines.</summary>
public sealed class DocumentDiffRow
{
    public DocumentDiffRow(DiffRow row)
    {
        if (row.Line is { } line)
        {
            Kind = line.Kind switch
            {
                DiffKind.Added => DocumentDiffRowKind.Added,
                DiffKind.Removed => DocumentDiffRowKind.Removed,
                _ => DocumentDiffRowKind.Same,
            };
            // A blank line still needs height.
            Text = line.Text.Length == 0 ? " " : line.Text;
        }
        else
        {
            Kind = DocumentDiffRowKind.Gap;
            Text = row.Gap == 1 ? "⋯ 1 unchanged line ⋯" : $"⋯ {row.Gap} unchanged lines ⋯";
        }
    }

    public DocumentDiffRowKind Kind { get; }
    public string Text { get; }
    public bool IsGap => Kind == DocumentDiffRowKind.Gap;
    public bool IsLine => !IsGap;
    public bool IsChange => Kind is DocumentDiffRowKind.Added or DocumentDiffRowKind.Removed;
    public string Marker => Kind switch
    {
        DocumentDiffRowKind.Added => "+",
        DocumentDiffRowKind.Removed => "−",
        _ => " ",
    };
    /// <summary>For screen readers, which do not see the colours.</summary>
    public string AccessibleName => Kind switch
    {
        DocumentDiffRowKind.Added => "Added: " + Text,
        DocumentDiffRowKind.Removed => "Removed: " + Text,
        _ => Text,
    };
}

/// <summary>A compile error in the error list; clicking it moves the editor to its line.</summary>
public sealed class CompileErrorItem(CompileError error)
{
    public CompileError Error { get; } = error;
    public int? Line => Error.Line;
    public string Label => Error.Label;
    public string Message => Error.Message;
    public bool HasLine => Error.Line is not null;
    public string ToolTip => Error.Line is { } line ? $"Go to line {line}" : "No line number";
}

/// <summary>The answer to "save the changes before closing?".</summary>
public enum DocumentCloseChoice
{
    Save,
    Discard,
    Cancel,
}
