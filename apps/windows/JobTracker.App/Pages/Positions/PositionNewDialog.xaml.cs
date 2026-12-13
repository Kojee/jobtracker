using JobTracker.ViewModels.Positions;
using JobTrackerCore;
using Microsoft.UI.Xaml.Controls;

namespace JobTracker.UI.Pages;

/// <summary>The "New position" form. After a primary result, <see cref="Created"/> holds the new position.</summary>
public sealed partial class PositionNewDialog : ContentDialog
{
    public PositionNewForm Form { get; }

    public PositionDetail? Created { get; private set; }

    public PositionNewDialog(PositionNewForm form)
    {
        Form = form;
        InitializeComponent();
    }

    /// <summary>Create the position; on failure the dialog stays open with the error.</summary>
    private async void PositionNewDialog_PrimaryButtonClick(ContentDialog sender, ContentDialogButtonClickEventArgs args)
    {
        var deferral = args.GetDeferral();
        try
        {
            Created = await Form.CreateAsync();
            args.Cancel = Created is null;
        }
        finally
        {
            deferral.Complete();
        }
    }
}
