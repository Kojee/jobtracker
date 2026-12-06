using Microsoft.UI.Xaml;

namespace JobTracker.UI;

/// <summary>
/// Static functions for <c>{x:Bind}</c> in XAML (<c>xmlns:ui="using:JobTracker.UI"</c>):
/// <code>Text="{x:Bind ui:Fmt.ShortDate(postedAt)}"  Visibility="{x:Bind ui:Fmt.VisibleIfText(notes), Mode=OneWay}"</code>
/// Anything with logic belongs in the view model; these only adapt values to what XAML properties take.
/// </summary>
public static class Fmt
{
    /// <summary>A core date string (timestamp or day) as a short date; "—" when missing.</summary>
    public static string ShortDate(string? text) => DateFormatting.Short(text);

    public static string ShortDateTime(string? text) => DateFormatting.ShortDateTime(text);

    /// <summary>"2 days ago"; "—" when missing.</summary>
    public static string Relative(string? text) => DateFormatting.Relative(text);

    public static Visibility Visible(bool value) => value ? Visibility.Visible : Visibility.Collapsed;

    public static Visibility Collapsed(bool value) => value ? Visibility.Collapsed : Visibility.Visible;

    public static Visibility VisibleIfText(string? text) => string.IsNullOrWhiteSpace(text) ? Visibility.Collapsed : Visibility.Visible;

    public static Visibility VisibleIfNull(object? value) => value is null ? Visibility.Visible : Visibility.Collapsed;

    public static Visibility VisibleIfNotNull(object? value) => value is null ? Visibility.Collapsed : Visibility.Visible;

    public static Visibility VisibleIfPositive(int value) => value > 0 ? Visibility.Visible : Visibility.Collapsed;

    public static bool Not(bool value) => !value;

    public static double Opacity(bool dimmed) => dimmed ? 0.5 : 1;

    /// <summary>An integer, or "—" when null (a missing score).</summary>
    public static string Number(int? value) => value?.ToString() ?? "—";
}
