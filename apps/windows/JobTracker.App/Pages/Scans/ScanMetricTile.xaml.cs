using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace JobTracker.UI.Pages;

/// <summary>
/// Summary tile for the Scans and Skills pages: label, value, optional detail, and a tone colouring the value.
/// <code>&lt;local:ScanMetricTile Label="Errors" Value="{x:Bind ...}" Tone="{x:Bind ...}" /&gt;</code>
/// Set <see cref="IsLarge"/> for the bigger number of the Skills page.
/// </summary>
public sealed partial class ScanMetricTile : UserControl
{
    public ScanMetricTile()
    {
        InitializeComponent();
        Loaded += (_, _) => Apply();
    }

    public static readonly DependencyProperty LabelProperty = DependencyProperty.Register(
        nameof(Label), typeof(string), typeof(ScanMetricTile), new PropertyMetadata("", OnChanged));

    public static readonly DependencyProperty ValueProperty = DependencyProperty.Register(
        nameof(Value), typeof(string), typeof(ScanMetricTile), new PropertyMetadata("", OnChanged));

    public static readonly DependencyProperty DetailProperty = DependencyProperty.Register(
        nameof(Detail), typeof(string), typeof(ScanMetricTile), new PropertyMetadata("", OnChanged));

    public static readonly DependencyProperty ToneProperty = DependencyProperty.Register(
        nameof(Tone), typeof(StatusTone), typeof(ScanMetricTile), new PropertyMetadata(StatusTone.Muted, OnChanged));

    public static readonly DependencyProperty IsLargeProperty = DependencyProperty.Register(
        nameof(IsLarge), typeof(bool), typeof(ScanMetricTile), new PropertyMetadata(false, OnChanged));

    public string Label
    {
        get => (string)GetValue(LabelProperty);
        set => SetValue(LabelProperty, value);
    }

    public string Value
    {
        get => (string)GetValue(ValueProperty);
        set => SetValue(ValueProperty, value);
    }

    public string Detail
    {
        get => (string)GetValue(DetailProperty);
        set => SetValue(DetailProperty, value);
    }

    /// <summary>Colour family of the value; Muted keeps the normal text colour.</summary>
    public StatusTone Tone
    {
        get => (StatusTone)GetValue(ToneProperty);
        set => SetValue(ToneProperty, value);
    }

    public bool IsLarge
    {
        get => (bool)GetValue(IsLargeProperty);
        set => SetValue(IsLargeProperty, value);
    }

    private static void OnChanged(DependencyObject d, DependencyPropertyChangedEventArgs e) => ((ScanMetricTile)d).Apply();

    private void Apply()
    {
        LabelText.Text = Label ?? "";
        ValueText.Text = Value ?? "";
        ValueText.FontSize = IsLarge ? 30 : 22;
        DetailText.Text = Detail ?? "";
        DetailText.Visibility = string.IsNullOrEmpty(Detail) ? Visibility.Collapsed : Visibility.Visible;
        VisualStateManager.GoToState(this, Tone.ToString(), false);
        AutomationProperties.SetName(this, string.IsNullOrEmpty(Detail) ? $"{Label}: {Value}" : $"{Label}: {Value}, {Detail}");
        ToolTipService.SetToolTip(this, string.IsNullOrEmpty(Detail) ? $"{Label}: {Value}" : $"{Label}: {Value}\n{Detail}");
    }
}
