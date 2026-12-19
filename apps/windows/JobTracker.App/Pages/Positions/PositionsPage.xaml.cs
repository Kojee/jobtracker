// --detail values (App.Current.Options.Detail), applied once after the first load:
//   first     the drawer of the first listed position
//   prepared  the drawer of the first listed position prepared by /prep (shows the "Prepared application" section)
//   <id>      the drawer of that position id, even when the default filters hide it
// Navigation parameter: a boxed long position id (IShell.ShowPosition) selects it and opens its drawer.
using JobTracker.ViewModels.Positions;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Navigation;
using Windows.System;

namespace JobTracker.UI.Pages;

public sealed partial class PositionsPage : Page
{
    public PositionsViewModel ViewModel { get; }

    private bool _detailApplied;

    public PositionsPage()
    {
        ViewModel = new PositionsViewModel(App.Current.Core, App.Current.Shell);
        InitializeComponent();
        ViewModel.NewPositionRequested += ShowNewPositionDialog;
        ViewModel.Drawer.EditRequested += ShowEditDialog;
        ViewModel.RowsReplaced += ScrollToSelection;
        SizeChanged += PositionsPage_SizeChanged;
    }

    /// <summary>Refreshes the page while it is shown, when an agent or the extension changes the data.</summary>
    private IDisposable? _live;

    protected override async void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        _live ??= App.Current.Core.OnDataChanged(ViewModel.RefreshAsync);
        await ViewModel.LoadAsync();
        if (e.Parameter is long id)
        {
            await ViewModel.ShowPositionAsync(id);
        }
        else if (!_detailApplied)
        {
            _detailApplied = true;
            await ViewModel.ApplyDetailAsync(App.Current.Options.Detail);
        }
        ScrollToSelection();
    }

    protected override async void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        _live?.Dispose();
        _live = null;
        await ViewModel.Drawer.SaveDirtyAsync();
    }

    /// <summary>The drawer takes about 40% of the page, within readable bounds.</summary>
    private void PositionsPage_SizeChanged(object sender, SizeChangedEventArgs e)
    {
        DrawerHost.Width = Math.Clamp(e.NewSize.Width * 0.4, 340, 600);
    }

    /// <summary>With the drawer open in a small window the list hides its secondary columns.</summary>
    private void PositionList_SizeChanged(object sender, SizeChangedEventArgs e) => ViewModel.ListLayout.Fit(e.NewSize.Width);

    private void ScrollToSelection()
    {
        DispatcherQueue.TryEnqueue(() =>
        {
            if (ViewModel.SelectedItem is { } item) PositionList.ScrollIntoView(item);
        });
    }

    // ---- dialogs

    private async void ShowNewPositionDialog(PositionNewForm form)
    {
        var dialog = new PositionNewDialog(form);
        _ = form.LoadAsync();
        if (await App.Current.Shell.ShowDialogAsync(dialog) == ContentDialogResult.Primary && dialog.Created is { } detail)
        {
            await ViewModel.AddCreatedAsync(detail);
            ScrollToSelection();
        }
    }

    private async void ShowEditDialog(PositionEditForm form)
    {
        await App.Current.Shell.ShowDialogAsync(new PositionEditDialog(form, ViewModel.Drawer));
    }

    // ---- keyboard

    private void SearchAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        SearchBox.Focus(FocusState.Keyboard);
        args.Handled = true;
    }

    private void NewAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        ViewModel.NewPositionCommand.Execute(null);
        args.Handled = true;
    }

    private void EscapeAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        if (!ViewModel.IsDrawerOpen) return;
        ViewModel.CloseDrawerCommand.Execute(null);
        args.Handled = true;
    }

    private async void DeleteAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        await ViewModel.DeleteCommand.ExecuteAsync(null);
    }

    private void EnterAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        ViewModel.OpenPostingCommand.Execute(null);
        args.Handled = true;
    }

    // ---- list

    private void PositionList_DoubleTapped(object sender, DoubleTappedRoutedEventArgs e)
    {
        ViewModel.OpenPostingCommand.Execute(null);
    }

    private static PositionRowViewModel? RowOf(object sender) =>
        sender is FrameworkElement element ? (element.Tag ?? element.DataContext) as PositionRowViewModel : null;

    private void RowOpenPosting_Click(object sender, RoutedEventArgs e) => ViewModel.OpenPostingCommand.Execute(RowOf(sender));

    private void RowCopyLink_Click(object sender, RoutedEventArgs e) => ViewModel.CopyLinkCommand.Execute(RowOf(sender));

    private async void RowDelete_Click(object sender, RoutedEventArgs e)
    {
        if (RowOf(sender) is { } row) await ViewModel.DeleteCommand.ExecuteAsync(row);
    }

    // ---- drawer

    private async void NextActionBox_LostFocus(object sender, RoutedEventArgs e) =>
        await ViewModel.Drawer.SaveNextActionCommand.ExecuteAsync(null);

    private async void NextActionBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Enter) return;
        e.Handled = true;
        await ViewModel.Drawer.SaveNextActionCommand.ExecuteAsync(null);
    }

    private async void ContactBox_LostFocus(object sender, RoutedEventArgs e) =>
        await ViewModel.Drawer.SaveContactCommand.ExecuteAsync(null);

    private async void ContactBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Enter) return;
        e.Handled = true;
        await ViewModel.Drawer.SaveContactCommand.ExecuteAsync(null);
    }

    private async void PassReasonBox_LostFocus(object sender, RoutedEventArgs e) =>
        await ViewModel.Drawer.SavePassReasonCommand.ExecuteAsync(null);

    private async void PassReasonBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Enter) return;
        e.Handled = true;
        await ViewModel.Drawer.SavePassReasonCommand.ExecuteAsync(null);
    }

    private async void NotesBox_LostFocus(object sender, RoutedEventArgs e) =>
        await ViewModel.Drawer.SaveNotesCommand.ExecuteAsync(null);

    private async void SaveNotesAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        await ViewModel.Drawer.SaveNotesCommand.ExecuteAsync(null);
    }

    private void DocumentOpen_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { Tag: PositionDocumentItem document }) ViewModel.Drawer.OpenDocumentCommand.Execute(document);
    }

    private async void CommentDelete_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { Tag: PositionCommentItem comment }) await ViewModel.Drawer.DeleteCommentCommand.ExecuteAsync(comment);
    }
}
