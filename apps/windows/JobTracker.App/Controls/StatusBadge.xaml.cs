using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Windows.UI.Text;

namespace JobTracker.UI.Controls;

/// <summary>
/// Small rounded label showing a status. Set <see cref="PositionStatus"/> or <see cref="ScrapeStatus"/> to a
/// status string from the core, or <see cref="Label"/> and <see cref="Tone"/> directly:
/// <code>&lt;controls:StatusBadge PositionStatus="{x:Bind status}" Struck="{x:Bind IsClosed}" /&gt;</code>
/// </summary>
public sealed partial class StatusBadge : UserControl
{
    public StatusBadge()
    {
        InitializeComponent();
        Loaded += (_, _) => Apply();
    }

    public static readonly DependencyProperty LabelProperty = DependencyProperty.Register(
        nameof(Label), typeof(string), typeof(StatusBadge), new PropertyMetadata("", OnChanged));

    public static readonly DependencyProperty ToneProperty = DependencyProperty.Register(
        nameof(Tone), typeof(StatusTone), typeof(StatusBadge), new PropertyMetadata(StatusTone.Muted, OnChanged));

    public static readonly DependencyProperty StruckProperty = DependencyProperty.Register(
        nameof(Struck), typeof(bool), typeof(StatusBadge), new PropertyMetadata(false, OnChanged));

    public static readonly DependencyProperty PositionStatusProperty = DependencyProperty.Register(
        nameof(PositionStatus), typeof(string), typeof(StatusBadge), new PropertyMetadata(null, OnStatusChanged));

    public static readonly DependencyProperty ScrapeStatusProperty = DependencyProperty.Register(
        nameof(ScrapeStatus), typeof(string), typeof(StatusBadge), new PropertyMetadata(null, OnStatusChanged));

    public string Label
    {
        get => (string)GetValue(LabelProperty);
        set => SetValue(LabelProperty, value);
    }

    public StatusTone Tone
    {
        get => (StatusTone)GetValue(ToneProperty);
        set => SetValue(ToneProperty, value);
    }

    /// <summary>Strike through and dim, e.g. a closed posting.</summary>
    public bool Struck
    {
        get => (bool)GetValue(StruckProperty);
        set => SetValue(StruckProperty, value);
    }

    /// <summary>A <c>PositionStatus</c> string: new, looking, applied, interviewed, offer, rejected, not_interested.</summary>
    public string? PositionStatus
    {
        get => (string?)GetValue(PositionStatusProperty);
        set => SetValue(PositionStatusProperty, value);
    }

    /// <summary>A company's <c>ScrapeStatus</c> string: untested, ok, unscrapable, ...</summary>
    public string? ScrapeStatus
    {
        get => (string?)GetValue(ScrapeStatusProperty);
        set => SetValue(ScrapeStatusProperty, value);
    }

    private static void OnStatusChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        var badge = (StatusBadge)d;
        if (e.NewValue is not string status) return;
        var style = e.Property == PositionStatusProperty ? StatusStyle.Position(status) : StatusStyle.Scrape(status);
        badge.Label = style.Label;
        badge.Tone = style.Tone;
    }

    private static void OnChanged(DependencyObject d, DependencyPropertyChangedEventArgs e) => ((StatusBadge)d).Apply();

    private void Apply()
    {
        LabelText.Text = Label;
        LabelText.TextDecorations = Struck ? TextDecorations.Strikethrough : TextDecorations.None;
        Opacity = Struck ? 0.7 : 1;
        VisualStateManager.GoToState(this, Tone.ToString(), false);
        AutomationProperties.SetName(this, $"Status: {Label}");
    }
}
