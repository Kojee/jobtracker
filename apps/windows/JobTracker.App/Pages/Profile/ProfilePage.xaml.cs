// --detail values (App.Current.Options.Detail), one per section below the fold or collapsed by default:
//   cv                  the CV card (top of the page; same as no value)
//   structured-profile  expands the structured profile and every nested group, scrolled to it
//   preferences         scrolled to Preferences
//   projects            scrolled to Projects
//   scan-filters        scrolled to Scan filters
//   application-fields  scrolled to Application fields
//   saved-answers       scrolled to Saved answers
//   saved-answers-edit  the first saved answer in edit mode, scrolled to it
using JobTracker.ViewModels.Profile;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Navigation;
using VirtualKey = Windows.System.VirtualKey;

namespace JobTracker.UI.Pages;

public sealed partial class ProfilePage : Page
{
    public ProfileViewModel ViewModel { get; }

    public ProfilePage()
    {
        ViewModel = new ProfileViewModel(App.Current.Core, App.Current.Shell);
        InitializeComponent();
    }

    /// <summary>Refreshes the page while it is shown, when an agent or the extension changes the data.</summary>
    private IDisposable? _live;

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        _live?.Dispose();
        _live = null;
    }

    protected override async void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        _live ??= App.Current.Core.OnDataChanged(ViewModel.RefreshAsync);
        await ViewModel.LoadAsync();
        ApplyDetail(App.Current.Options.Detail);
    }

    protected override void OnNavigatingFrom(NavigatingCancelEventArgs e)
    {
        base.OnNavigatingFrom(e);
        // Saves pending texts and asks about unsaved fields/answers; the view model outlives the page for that.
        _ = ViewModel.LeaveAsync();
    }

    private void ApplyDetail(string? detail)
    {
        FrameworkElement? target = detail?.Trim().ToLowerInvariant() switch
        {
            "structured-profile" => StructuredExpander,
            "preferences" => PreferencesCard,
            "projects" => ProjectsCard,
            "scan-filters" => FiltersCard,
            "application-fields" => FieldsCard,
            "saved-answers" or "saved-answers-edit" => AnswersCard,
            _ => null,
        };
        if (target is null) return;
        if (target == StructuredExpander)
        {
            StructuredView.ExpandAll = true;
            ViewModel.IsStructuredExpanded = true;
        }
        if (detail!.Trim().Equals("saved-answers-edit", StringComparison.OrdinalIgnoreCase)) ViewModel.Answers.EditFirst();
        // After the expanded content has been laid out.
        DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () =>
        {
            UpdateLayout();
            target.StartBringIntoView(new BringIntoViewOptions { VerticalAlignmentRatio = 0, AnimationDesired = false });
        });
    }

    // ---- saving

    private async void PreferencesBox_LostFocus(object sender, RoutedEventArgs e) => await ViewModel.Preferences.CommitAsync();

    private async void ProjectsBox_LostFocus(object sender, RoutedEventArgs e) => await ViewModel.Projects.CommitAsync();

    /// <summary>Enter in an application field saves the details.</summary>
    private void FieldBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Enter) return;
        e.Handled = true;
        if (ViewModel.SaveFieldsCommand.CanExecute(null)) ViewModel.SaveFieldsCommand.Execute(null);
    }

    /// <summary>Enter in a filter's text box adds what was typed.</summary>
    private void ChipBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Enter) return;
        if (((FrameworkElement)sender).DataContext is not FilterChipEditorViewModel editor) return;
        e.Handled = true;
        editor.AddCommand.Execute(null);
    }

    private void AnswerRow_DoubleTapped(object sender, DoubleTappedRoutedEventArgs e)
    {
        if (((FrameworkElement)sender).DataContext is SavedAnswerViewModel row) row.EditCommand.Execute(null);
    }

    // ---- keyboard

    /// <summary>Ctrl+S: save every section with unsaved edits.</summary>
    private void SaveAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        ViewModel.SaveAllCommand.Execute(null);
    }

    /// <summary>Ctrl+N: start a new saved answer.</summary>
    private void NewAnswerAccelerator_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        NewQuestionBox.StartBringIntoView(new BringIntoViewOptions { AnimationDesired = true });
        NewQuestionBox.Focus(FocusState.Keyboard);
    }
}
