using JobTracker.ViewModels.Profile;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace JobTracker.UI.Pages;

/// <summary>
/// Read-only view of the structured profile (<see cref="StructuredProfileNode"/> rows from
/// <see cref="ProfileViewModel.StructuredNodes"/>): scalars as label/value, lists of scalars as chips, lists of objects
/// as cards and nested objects inside Expanders (collapsed unless <see cref="ExpandAll"/>), as the macOS view.
///
/// The tree is recursive and of any shape, which nested DataTemplates express poorly, so the elements are built here.
/// The look comes from styles the page passes in (they use ThemeResource brushes, so themes still apply).
/// </summary>
public sealed partial class ProfileStructuredView : UserControl
{
    public ProfileStructuredView()
    {
        IsTabStop = false;
    }

    public static readonly DependencyProperty NodesProperty = DependencyProperty.Register(
        nameof(Nodes), typeof(object), typeof(ProfileStructuredView), new PropertyMetadata(null, OnChanged));

    public static readonly DependencyProperty ExpandAllProperty = DependencyProperty.Register(
        nameof(ExpandAll), typeof(bool), typeof(ProfileStructuredView), new PropertyMetadata(false, OnChanged));

    public static readonly DependencyProperty LabelStyleProperty = DependencyProperty.Register(
        nameof(LabelStyle), typeof(Style), typeof(ProfileStructuredView), new PropertyMetadata(null, OnChanged));

    public static readonly DependencyProperty SubLabelStyleProperty = DependencyProperty.Register(
        nameof(SubLabelStyle), typeof(Style), typeof(ProfileStructuredView), new PropertyMetadata(null, OnChanged));

    public static readonly DependencyProperty ValueStyleProperty = DependencyProperty.Register(
        nameof(ValueStyle), typeof(Style), typeof(ProfileStructuredView), new PropertyMetadata(null, OnChanged));

    public static readonly DependencyProperty PlaceholderStyleProperty = DependencyProperty.Register(
        nameof(PlaceholderStyle), typeof(Style), typeof(ProfileStructuredView), new PropertyMetadata(null, OnChanged));

    public static readonly DependencyProperty MonoStyleProperty = DependencyProperty.Register(
        nameof(MonoStyle), typeof(Style), typeof(ProfileStructuredView), new PropertyMetadata(null, OnChanged));

    public static readonly DependencyProperty ChipStyleProperty = DependencyProperty.Register(
        nameof(ChipStyle), typeof(Style), typeof(ProfileStructuredView), new PropertyMetadata(null, OnChanged));

    public static readonly DependencyProperty ChipTextStyleProperty = DependencyProperty.Register(
        nameof(ChipTextStyle), typeof(Style), typeof(ProfileStructuredView), new PropertyMetadata(null, OnChanged));

    public static readonly DependencyProperty CardStyleProperty = DependencyProperty.Register(
        nameof(CardStyle), typeof(Style), typeof(ProfileStructuredView), new PropertyMetadata(null, OnChanged));

    /// <summary>An <c>IReadOnlyList&lt;StructuredProfileNode&gt;</c>.</summary>
    public object? Nodes
    {
        get => GetValue(NodesProperty);
        set => SetValue(NodesProperty, value);
    }

    /// <summary>Open every nested Expander (the <c>structured-profile</c> screenshot).</summary>
    public bool ExpandAll
    {
        get => (bool)GetValue(ExpandAllProperty);
        set => SetValue(ExpandAllProperty, value);
    }

    /// <summary>Top-level key labels (TextBlock).</summary>
    public Style? LabelStyle { get => (Style?)GetValue(LabelStyleProperty); set => SetValue(LabelStyleProperty, value); }
    /// <summary>Nested key labels (TextBlock).</summary>
    public Style? SubLabelStyle { get => (Style?)GetValue(SubLabelStyleProperty); set => SetValue(SubLabelStyleProperty, value); }
    /// <summary>Scalar values (TextBlock).</summary>
    public Style? ValueStyle { get => (Style?)GetValue(ValueStyleProperty); set => SetValue(ValueStyleProperty, value); }
    /// <summary>"—" for an empty list, and the count next to a list (TextBlock).</summary>
    public Style? PlaceholderStyle { get => (Style?)GetValue(PlaceholderStyleProperty); set => SetValue(PlaceholderStyleProperty, value); }
    /// <summary>A document that is not an object (TextBlock).</summary>
    public Style? MonoStyle { get => (Style?)GetValue(MonoStyleProperty); set => SetValue(MonoStyleProperty, value); }
    /// <summary>A chip (Border).</summary>
    public Style? ChipStyle { get => (Style?)GetValue(ChipStyleProperty); set => SetValue(ChipStyleProperty, value); }
    /// <summary>A chip's text (TextBlock).</summary>
    public Style? ChipTextStyle { get => (Style?)GetValue(ChipTextStyleProperty); set => SetValue(ChipTextStyleProperty, value); }
    /// <summary>One item of a list of objects (Border).</summary>
    public Style? CardStyle { get => (Style?)GetValue(CardStyleProperty); set => SetValue(CardStyleProperty, value); }

    private static void OnChanged(DependencyObject d, DependencyPropertyChangedEventArgs e) => ((ProfileStructuredView)d).Rebuild();

    private void Rebuild()
    {
        var panel = new StackPanel { Spacing = 12 };
        if (Nodes is IReadOnlyList<StructuredProfileNode> nodes)
            foreach (var node in nodes)
                panel.Children.Add(Build(node));
        Content = panel;
    }

    private TextBlock Text(string text, Style? style, bool selectable = false)
    {
        var block = new TextBlock { Text = text, TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = selectable };
        if (style is not null) block.Style = style;
        return block;
    }

    private TextBlock Label(StructuredProfileNode node) => Text(node.Label, node.IsTopLevel ? LabelStyle : SubLabelStyle);

    private UIElement Build(StructuredProfileNode node)
    {
        switch (node.Kind)
        {
            case StructuredNodeKind.Text:
                return Text(node.Value, MonoStyle, selectable: true);

            case StructuredNodeKind.Scalar:
            {
                var grid = new Grid { ColumnSpacing = 8 };
                grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(160) });
                grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                grid.Children.Add(Label(node));
                var value = Text(node.Value, ValueStyle, selectable: true);
                Grid.SetColumn(value, 1);
                grid.Children.Add(value);
                return grid;
            }

            case StructuredNodeKind.Chips:
            {
                var stack = new StackPanel { Spacing = 4 };
                stack.Children.Add(Label(node));
                if (node.Chips.Count == 0)
                {
                    stack.Children.Add(Text("—", PlaceholderStyle));
                }
                else
                {
                    var wrap = new ProfileWrapPanel { HorizontalSpacing = 4, VerticalSpacing = 4 };
                    foreach (var chip in node.Chips)
                    {
                        var border = new Border { Child = Text(chip, ChipTextStyle, selectable: true) };
                        if (ChipStyle is not null) border.Style = ChipStyle;
                        wrap.Children.Add(border);
                    }
                    stack.Children.Add(wrap);
                }
                return stack;
            }

            case StructuredNodeKind.List:
            {
                var header = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
                header.Children.Add(Label(node));
                header.Children.Add(Text(node.Value, PlaceholderStyle));
                var items = new StackPanel { Spacing = 8 };
                foreach (var child in node.Children) items.Children.Add(Build(child));
                return Expander(header, items, node.Label);
            }

            case StructuredNodeKind.Object:
            {
                var entries = new StackPanel { Spacing = 8, Margin = new Thickness(8, 0, 0, 0) };
                foreach (var child in node.Children) entries.Children.Add(Build(child));
                return Expander(Label(node), entries, node.Label);
            }

            case StructuredNodeKind.Card:
            default:
            {
                var entries = new StackPanel { Spacing = 4 };
                foreach (var child in node.Children) entries.Children.Add(Build(child));
                var card = new Border { Child = entries };
                if (CardStyle is not null) card.Style = CardStyle;
                return card;
            }
        }
    }

    private Expander Expander(UIElement header, UIElement content, string name)
    {
        var expander = new Expander
        {
            Header = header,
            Content = content,
            IsExpanded = ExpandAll,
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
        };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(expander, name);
        return expander;
    }
}
