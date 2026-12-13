using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Foundation;

namespace JobTracker.UI.Pages;

/// <summary>
/// Lays children out left to right and wraps to a new line when the width runs out (chips). WinUI has no WrapPanel
/// without the Community Toolkit. Candidate for promotion to <c>Controls/</c>.
/// </summary>
public sealed partial class ProfileWrapPanel : Panel
{
    public static readonly DependencyProperty HorizontalSpacingProperty = DependencyProperty.Register(
        nameof(HorizontalSpacing), typeof(double), typeof(ProfileWrapPanel), new PropertyMetadata(4.0, OnLayoutChanged));

    public static readonly DependencyProperty VerticalSpacingProperty = DependencyProperty.Register(
        nameof(VerticalSpacing), typeof(double), typeof(ProfileWrapPanel), new PropertyMetadata(4.0, OnLayoutChanged));

    public double HorizontalSpacing
    {
        get => (double)GetValue(HorizontalSpacingProperty);
        set => SetValue(HorizontalSpacingProperty, value);
    }

    public double VerticalSpacing
    {
        get => (double)GetValue(VerticalSpacingProperty);
        set => SetValue(VerticalSpacingProperty, value);
    }

    private static void OnLayoutChanged(DependencyObject d, DependencyPropertyChangedEventArgs e) =>
        ((ProfileWrapPanel)d).InvalidateMeasure();

    protected override Size MeasureOverride(Size availableSize)
    {
        double x = 0, y = 0, lineHeight = 0, width = 0;
        foreach (var child in Children)
        {
            child.Measure(new Size(availableSize.Width, double.PositiveInfinity));
            var size = child.DesiredSize;
            if (x > 0 && x + size.Width > availableSize.Width)
            {
                y += lineHeight + VerticalSpacing;
                x = 0;
                lineHeight = 0;
            }
            x += size.Width + HorizontalSpacing;
            width = Math.Max(width, x - HorizontalSpacing);
            lineHeight = Math.Max(lineHeight, size.Height);
        }
        return new Size(width, Children.Count == 0 ? 0 : y + lineHeight);
    }

    protected override Size ArrangeOverride(Size finalSize)
    {
        double x = 0, y = 0, lineHeight = 0;
        foreach (var child in Children)
        {
            var size = child.DesiredSize;
            if (x > 0 && x + size.Width > finalSize.Width)
            {
                y += lineHeight + VerticalSpacing;
                x = 0;
                lineHeight = 0;
            }
            child.Arrange(new Rect(x, y, Math.Min(size.Width, finalSize.Width), size.Height));
            x += size.Width + HorizontalSpacing;
            lineHeight = Math.Max(lineHeight, size.Height);
        }
        return finalSize;
    }
}

/// <summary>
/// Children in equal columns, row by row (so the tab order reads left to right): <see cref="MaxColumns"/> columns
/// while each stays at least <see cref="MinColumnWidth"/> wide, fewer on a narrow window. Rows are as tall as their
/// tallest child. Candidate for promotion to <c>Controls/</c>.
/// </summary>
public sealed partial class ProfileColumnsPanel : Panel
{
    public static readonly DependencyProperty MaxColumnsProperty = DependencyProperty.Register(
        nameof(MaxColumns), typeof(int), typeof(ProfileColumnsPanel), new PropertyMetadata(2, OnLayoutChanged));

    public static readonly DependencyProperty MinColumnWidthProperty = DependencyProperty.Register(
        nameof(MinColumnWidth), typeof(double), typeof(ProfileColumnsPanel), new PropertyMetadata(260.0, OnLayoutChanged));

    public static readonly DependencyProperty ColumnSpacingProperty = DependencyProperty.Register(
        nameof(ColumnSpacing), typeof(double), typeof(ProfileColumnsPanel), new PropertyMetadata(12.0, OnLayoutChanged));

    public static readonly DependencyProperty RowSpacingProperty = DependencyProperty.Register(
        nameof(RowSpacing), typeof(double), typeof(ProfileColumnsPanel), new PropertyMetadata(8.0, OnLayoutChanged));

    public int MaxColumns
    {
        get => (int)GetValue(MaxColumnsProperty);
        set => SetValue(MaxColumnsProperty, value);
    }

    public double MinColumnWidth
    {
        get => (double)GetValue(MinColumnWidthProperty);
        set => SetValue(MinColumnWidthProperty, value);
    }

    public double ColumnSpacing
    {
        get => (double)GetValue(ColumnSpacingProperty);
        set => SetValue(ColumnSpacingProperty, value);
    }

    public double RowSpacing
    {
        get => (double)GetValue(RowSpacingProperty);
        set => SetValue(RowSpacingProperty, value);
    }

    private static void OnLayoutChanged(DependencyObject d, DependencyPropertyChangedEventArgs e) =>
        ((ProfileColumnsPanel)d).InvalidateMeasure();

    private int Columns(double width)
    {
        var max = Math.Max(1, MaxColumns);
        if (double.IsInfinity(width)) return max;
        var fit = (int)Math.Floor((width + ColumnSpacing) / (Math.Max(1, MinColumnWidth) + ColumnSpacing));
        return Math.Clamp(fit, 1, max);
    }

    private double ColumnWidth(double width, int columns) =>
        double.IsInfinity(width) ? double.PositiveInfinity : Math.Max(0, (width - ColumnSpacing * (columns - 1)) / columns);

    protected override Size MeasureOverride(Size availableSize)
    {
        var columns = Columns(availableSize.Width);
        var columnWidth = ColumnWidth(availableSize.Width, columns);
        double height = 0, rowHeight = 0, widest = 0;
        for (var i = 0; i < Children.Count; i++)
        {
            Children[i].Measure(new Size(columnWidth, double.PositiveInfinity));
            rowHeight = Math.Max(rowHeight, Children[i].DesiredSize.Height);
            widest = Math.Max(widest, Children[i].DesiredSize.Width);
            if (i % columns == columns - 1 || i == Children.Count - 1)
            {
                height += rowHeight + (height > 0 ? RowSpacing : 0);
                rowHeight = 0;
            }
        }
        var width = double.IsInfinity(availableSize.Width)
            ? widest * columns + ColumnSpacing * (columns - 1)
            : availableSize.Width;
        return new Size(width, height);
    }

    protected override Size ArrangeOverride(Size finalSize)
    {
        var columns = Columns(finalSize.Width);
        var columnWidth = ColumnWidth(finalSize.Width, columns);
        double y = 0;
        for (var row = 0; row * columns < Children.Count; row++)
        {
            double rowHeight = 0;
            for (var c = 0; c < columns && row * columns + c < Children.Count; c++)
                rowHeight = Math.Max(rowHeight, Children[row * columns + c].DesiredSize.Height);
            for (var c = 0; c < columns && row * columns + c < Children.Count; c++)
                Children[row * columns + c].Arrange(new Rect(c * (columnWidth + ColumnSpacing), y, columnWidth, rowHeight));
            y += rowHeight + RowSpacing;
        }
        return finalSize;
    }
}
