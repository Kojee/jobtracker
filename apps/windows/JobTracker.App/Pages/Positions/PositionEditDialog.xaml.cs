using JobTracker.ViewModels.Positions;
using Microsoft.UI.Xaml.Controls;

namespace JobTracker.UI.Pages;

/// <summary>The "Edit details…" form of the positions drawer; saving goes through the drawer's view model.</summary>
public sealed partial class PositionEditDialog : ContentDialog
{
    private readonly PositionDrawerViewModel _drawer;

    public PositionEditForm Form { get; }

    public PositionEditDialog(PositionEditForm form, PositionDrawerViewModel drawer)
    {
        Form = form;
        _drawer = drawer;
        InitializeComponent();
    }

    /// <summary>Save; on failure the dialog stays open with the error.</summary>
    private async void PositionEditDialog_PrimaryButtonClick(ContentDialog sender, ContentDialogButtonClickEventArgs args)
    {
        var deferral = args.GetDeferral();
        try
        {
            args.Cancel = !await _drawer.SaveEditAsync(Form);
        }
        finally
        {
            deferral.Complete();
        }
    }
}
