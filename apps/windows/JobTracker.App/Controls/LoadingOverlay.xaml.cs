using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace JobTracker.UI.Controls;

/// <summary>
/// A spinner over content while it loads. Put it last in the Grid that holds the content, spanning it; the content
/// stays visible underneath so reloads do not flash:
/// <code>&lt;controls:LoadingOverlay IsLoading="{x:Bind ViewModel.IsLoading, Mode=OneWay}" Label="Loading positions" /&gt;</code>
/// </summary>
public sealed partial class LoadingOverlay : UserControl
{
    public LoadingOverlay()
    {
        InitializeComponent();
    }

    public static readonly DependencyProperty IsLoadingProperty = DependencyProperty.Register(
        nameof(IsLoading), typeof(bool), typeof(LoadingOverlay), new PropertyMetadata(false, OnChanged));

    public static readonly DependencyProperty LabelProperty = DependencyProperty.Register(
        nameof(Label), typeof(string), typeof(LoadingOverlay), new PropertyMetadata("", OnChanged));

    public bool IsLoading
    {
        get => (bool)GetValue(IsLoadingProperty);
        set => SetValue(IsLoadingProperty, value);
    }

    public string Label
    {
        get => (string)GetValue(LabelProperty);
        set => SetValue(LabelProperty, value);
    }

    private static void OnChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        var overlay = (LoadingOverlay)d;
        overlay.Visibility = overlay.IsLoading ? Visibility.Visible : Visibility.Collapsed;
        overlay.Ring.IsActive = overlay.IsLoading;
        overlay.LabelText.Text = overlay.Label ?? "";
        overlay.LabelText.Visibility = string.IsNullOrEmpty(overlay.Label) ? Visibility.Collapsed : Visibility.Visible;
    }
}
