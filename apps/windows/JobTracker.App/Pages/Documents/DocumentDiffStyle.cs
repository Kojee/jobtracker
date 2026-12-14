using JobTracker.ViewModels.Documents;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;
using Windows.UI.Text;

namespace JobTracker.UI.Pages;

/// <summary>
/// <c>{x:Bind}</c> functions for the document editor (diff rows, page count): brushes from the tone tokens in
/// <c>Styles/Tokens.xaml</c>, looked up for the theme active when the row is created.
/// </summary>
public static class DocumentDiffStyle
{
    /// <summary>The same lookup as <c>MainWindow</c> uses (the indexer searches merged and theme dictionaries).</summary>
    private static Brush? Resource(string key)
    {
        try
        {
            return Application.Current.Resources[key] as Brush;
        }
        catch (Exception e)
        {
            AppLog.Error($"document editor: resource {key} not found", e);
            return null;
        }
    }

    /// <summary>Null (no background) for unchanged lines.</summary>
    public static Brush? RowBackground(DocumentDiffRowKind kind) => kind switch
    {
        DocumentDiffRowKind.Added => Resource("TonePositiveBackgroundBrush"),
        DocumentDiffRowKind.Removed => Resource("ToneNegativeBackgroundBrush"),
        DocumentDiffRowKind.Gap => Resource("CardBackgroundFillColorSecondaryBrush"),
        _ => null,
    };

    public static Brush? MarkerForeground(DocumentDiffRowKind kind) => kind switch
    {
        DocumentDiffRowKind.Added => Foreground("TonePositiveForegroundBrush"),
        DocumentDiffRowKind.Removed => Foreground("ToneNegativeForegroundBrush"),
        _ => Foreground("TextFillColorTertiaryBrush"),
    };

    /// <summary>A text brush, never null (a null Foreground would hide the text).</summary>
    private static Brush? Foreground(string key) => Resource(key) ?? Resource("TextFillColorPrimaryBrush");

    /// <summary>Changed lines in the primary text colour, unchanged ones dimmed.</summary>
    public static Brush? TextForeground(DocumentDiffRowKind kind) =>
        Foreground(kind is DocumentDiffRowKind.Added or DocumentDiffRowKind.Removed ? "TextFillColorPrimaryBrush" : "TextFillColorSecondaryBrush");

    /// <summary>Removed lines are struck through, so the change reads without colour too.</summary>
    public static TextDecorations Decorations(DocumentDiffRowKind kind) =>
        kind == DocumentDiffRowKind.Removed ? TextDecorations.Strikethrough : TextDecorations.None;

    /// <summary>A CV longer than one page is flagged in the attention colour.</summary>
    public static Brush? PageCountForeground(bool warning) =>
        Foreground(warning ? "ToneAttentionForegroundBrush" : "TextFillColorSecondaryBrush");
}
