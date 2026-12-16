using JobTracker.ViewModels.Connect;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace JobTracker.UI.Controls;

/// <summary>
/// Commands in a frame with a copy button: <code>&lt;controls:CodeBlock Snippet="{x:Bind ViewModel.UpdatePlugin}" /&gt;</code>
/// </summary>
public sealed partial class CodeBlock : UserControl
{
    public CodeBlock() => InitializeComponent();

    public static readonly DependencyProperty SnippetProperty = DependencyProperty.Register(
        nameof(Snippet), typeof(ConnectSnippet), typeof(CodeBlock), new PropertyMetadata(null, OnSnippetChanged));

    public ConnectSnippet? Snippet
    {
        get => (ConnectSnippet?)GetValue(SnippetProperty);
        set => SetValue(SnippetProperty, value);
    }

    private static void OnSnippetChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (e.NewValue is ConnectSnippet snippet) AutomationProperties.SetName(((CodeBlock)d).CopyButton, $"Copy {snippet.Name}");
    }
}
