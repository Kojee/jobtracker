using JobTracker.ViewModels.Applications;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;

namespace JobTracker.UI.Pages;

/// <summary>
/// Stacked bars of applied / interviewed / rejected events per day, drawn with plain Grids and Rectangles. Every
/// size is a star row or column, so the chart fills whatever space the page gives it. It draws the numbers of
/// <see cref="Data"/> as they are (all scaling is done by <see cref="ApplicationsChartData"/>); colours come from
/// the brush properties, which the page sets with <c>{ThemeResource}</c> so they follow the theme.
/// Screen readers get the chart as text: <see cref="ApplicationsChartData.AccessibleName"/> and the totals.
/// </summary>
public sealed partial class ApplicationsChart : UserControl
{
    private readonly Grid _root = new();

    public ApplicationsChart()
    {
        IsTabStop = false;
        Content = _root;
        // The hundreds of bars and labels are not meaningful one by one: the control's name and help text are the text alternative.
        AutomationProperties.SetAccessibilityView(_root, AccessibilityView.Raw);
        Render();
    }

    public static readonly DependencyProperty DataProperty = DependencyProperty.Register(
        nameof(Data), typeof(ApplicationsChartData), typeof(ApplicationsChart), new PropertyMetadata(null, OnChanged));

    public static readonly DependencyProperty AppliedBrushProperty = DependencyProperty.Register(
        nameof(AppliedBrush), typeof(Brush), typeof(ApplicationsChart), new PropertyMetadata(null, OnChanged));

    public static readonly DependencyProperty InterviewedBrushProperty = DependencyProperty.Register(
        nameof(InterviewedBrush), typeof(Brush), typeof(ApplicationsChart), new PropertyMetadata(null, OnChanged));

    public static readonly DependencyProperty RejectedBrushProperty = DependencyProperty.Register(
        nameof(RejectedBrush), typeof(Brush), typeof(ApplicationsChart), new PropertyMetadata(null, OnChanged));

    public static readonly DependencyProperty GridLineBrushProperty = DependencyProperty.Register(
        nameof(GridLineBrush), typeof(Brush), typeof(ApplicationsChart), new PropertyMetadata(null, OnChanged));

    public static readonly DependencyProperty LabelBrushProperty = DependencyProperty.Register(
        nameof(LabelBrush), typeof(Brush), typeof(ApplicationsChart), new PropertyMetadata(null, OnChanged));

    public ApplicationsChartData? Data
    {
        get => (ApplicationsChartData?)GetValue(DataProperty);
        set => SetValue(DataProperty, value);
    }

    public Brush? AppliedBrush
    {
        get => (Brush?)GetValue(AppliedBrushProperty);
        set => SetValue(AppliedBrushProperty, value);
    }

    public Brush? InterviewedBrush
    {
        get => (Brush?)GetValue(InterviewedBrushProperty);
        set => SetValue(InterviewedBrushProperty, value);
    }

    public Brush? RejectedBrush
    {
        get => (Brush?)GetValue(RejectedBrushProperty);
        set => SetValue(RejectedBrushProperty, value);
    }

    public Brush? GridLineBrush
    {
        get => (Brush?)GetValue(GridLineBrushProperty);
        set => SetValue(GridLineBrushProperty, value);
    }

    public Brush? LabelBrush
    {
        get => (Brush?)GetValue(LabelBrushProperty);
        set => SetValue(LabelBrushProperty, value);
    }

    private static void OnChanged(DependencyObject d, DependencyPropertyChangedEventArgs e) => ((ApplicationsChart)d).Render();

    private static GridLength Star(double value) => new(Math.Max(0, value), GridUnitType.Star);

    private void Render()
    {
        var data = Data ?? ApplicationsChartData.Empty;
        AutomationProperties.SetName(this, data.AccessibleName);
        AutomationProperties.SetHelpText(this, data.Summary);

        _root.Children.Clear();
        _root.RowDefinitions.Clear();
        _root.ColumnDefinitions.Clear();
        _root.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        _root.ColumnDefinitions.Add(new ColumnDefinition { Width = Star(1) });
        _root.RowDefinitions.Add(new RowDefinition { Height = Star(1) });
        _root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

        // Room above the top gridline for its label, which is centred on the line.
        var plotMargin = new Thickness(0, 8, 0, 0);

        // Vertical axis labels and horizontal gridlines: one equal row per tick interval, top to bottom.
        var intervals = Math.Max(1, data.Intervals);
        var axis = new Grid { Margin = new Thickness(0, 8, 8, 0) };
        var lines = new Grid();
        for (var row = 0; row < intervals; row++)
        {
            axis.RowDefinitions.Add(new RowDefinition { Height = Star(1) });
            lines.RowDefinitions.Add(new RowDefinition { Height = Star(1) });
            var line = new Border { BorderBrush = GridLineBrush, BorderThickness = new Thickness(0, 1, 0, 0) };
            Grid.SetRow(line, row);
            lines.Children.Add(line);
            if (intervals - row < data.Ticks.Count)
            {
                var label = AxisText(data.Ticks[intervals - row].Label);
                label.VerticalAlignment = VerticalAlignment.Top;
                label.Margin = new Thickness(0, -8, 0, 0);
                Grid.SetRow(label, row);
                axis.Children.Add(label);
            }
        }
        var baseline = new Border { BorderBrush = GridLineBrush, BorderThickness = new Thickness(0, 0, 0, 1) };
        Grid.SetRow(baseline, intervals - 1);
        lines.Children.Add(baseline);
        var zero = AxisText(data.Ticks.Count > 0 ? data.Ticks[0].Label : "0");
        zero.VerticalAlignment = VerticalAlignment.Bottom;
        zero.Margin = new Thickness(0, 0, 0, -8);
        Grid.SetRow(zero, intervals - 1);
        axis.Children.Add(zero);

        // Bars: one equal column per day; inside, star rows sized by the fractions (empty space on top).
        var bars = new Grid();
        var count = data.Bars.Count;
        var gap = count <= 40 ? 2.0 : count <= 100 ? 1.0 : 0.0;
        var hitArea = new SolidColorBrush(Microsoft.UI.Colors.Transparent);
        for (var i = 0; i < count; i++)
        {
            var bar = data.Bars[i];
            bars.ColumnDefinitions.Add(new ColumnDefinition { Width = Star(1) });
            var column = new Grid { Background = hitArea };
            column.RowDefinitions.Add(new RowDefinition { Height = Star(bar.EmptyFraction) });
            column.RowDefinitions.Add(new RowDefinition { Height = Star(bar.RejectedFraction) });
            column.RowDefinitions.Add(new RowDefinition { Height = Star(bar.InterviewedFraction) });
            column.RowDefinitions.Add(new RowDefinition { Height = Star(bar.AppliedFraction) });
            AddSegment(column, 1, bar.RejectedFraction, RejectedBrush, gap);
            AddSegment(column, 2, bar.InterviewedFraction, InterviewedBrush, gap);
            AddSegment(column, 3, bar.AppliedFraction, AppliedBrush, gap);
            ToolTipService.SetToolTip(column, bar.ToolTip);
            Grid.SetColumn(column, i);
            bars.Children.Add(column);
        }

        var plot = new Grid { Margin = plotMargin };
        plot.Children.Add(lines);
        plot.Children.Add(bars);
        Grid.SetColumn(plot, 1);
        _root.Children.Add(axis);
        _root.Children.Add(plot);

        // Dates under the bars, each spanning the days up to the next label.
        var dates = new Grid { Margin = new Thickness(0, 4, 0, 0) };
        for (var i = 0; i < count; i++) dates.ColumnDefinitions.Add(new ColumnDefinition { Width = Star(1) });
        foreach (var date in data.DateLabels)
        {
            if (date.Index >= count) continue;
            var text = AxisText(date.Text);
            text.HorizontalAlignment = HorizontalAlignment.Left;
            text.TextTrimming = TextTrimming.Clip;
            Grid.SetColumn(text, date.Index);
            Grid.SetColumnSpan(text, Math.Max(1, date.Span));
            dates.Children.Add(text);
        }
        Grid.SetRow(dates, 1);
        Grid.SetColumn(dates, 1);
        _root.Children.Add(dates);
    }

    private static void AddSegment(Grid column, int row, double fraction, Brush? fill, double gap)
    {
        if (fraction <= 0) return;
        var segment = new Rectangle { Fill = fill, RadiusX = 2, RadiusY = 2, Margin = new Thickness(gap, 0, gap, 0) };
        Grid.SetRow(segment, row);
        column.Children.Add(segment);
    }

    private TextBlock AxisText(string text) => new()
    {
        Text = text,
        FontSize = 12,
        Foreground = LabelBrush,
        HorizontalAlignment = HorizontalAlignment.Right,
        TextWrapping = TextWrapping.NoWrap,
    };
}
