using JobTracker.ViewModels.Companies;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace JobTracker.UI.Pages;

/// <summary>The add/edit company form. Show it with <c>App.Current.Shell.ShowDialogAsync</c>.</summary>
public sealed partial class CompanyEditDialog : ContentDialog
{
    public CompanyFormViewModel Form { get; }

    public CompanyEditDialog(CompanyFormViewModel form)
    {
        Form = form;
        InitializeComponent();
        PrimaryButtonClick += CompanyEditDialog_PrimaryButtonClick;
        Opened += CompanyEditDialog_Opened;
    }

    private void CompanyEditDialog_Opened(ContentDialog sender, ContentDialogOpenedEventArgs args)
    {
        NameBox.Focus(FocusState.Programmatic);
    }

    /// <summary>Save before closing; a failed save keeps the dialog open with the error shown.</summary>
    private async void CompanyEditDialog_PrimaryButtonClick(ContentDialog sender, ContentDialogButtonClickEventArgs args)
    {
        var deferral = args.GetDeferral();
        try
        {
            args.Cancel = !await Form.SaveAsync();
        }
        finally
        {
            deferral.Complete();
        }
    }
}
