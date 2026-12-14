using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using JobTrackerCore;

namespace JobTracker.ViewModels.Profile;

/// <summary>
/// Saved answers to recurring application-form questions (macOS <c>SavedAnswersSection</c>): list, add, edit in
/// place, delete (confirmed), copy. Saves are explicit (Add answer, Save); the section reloads the list after each
/// write. Failures show inline in the section.
/// </summary>
public sealed partial class SavedAnswersViewModel : ObservableObject
{
    private readonly ICoreClient _core;
    private readonly IShell _shell;
    private readonly Action<string> _notice;

    public SavedAnswersViewModel(ICoreClient core, IShell shell, Action<string>? notice = null)
    {
        _core = core;
        _shell = shell;
        _notice = notice ?? (_ => { });
    }

    public const string EmptyText = "No saved answers yet. Typical ones: salary expectations, notice period, right to "
        + "work, willingness to relocate, how you heard about the role.";

    public ObservableCollection<SavedAnswerViewModel> Answers { get; } = [];

    [ObservableProperty] public partial bool IsLoading { get; private set; }
    [ObservableProperty] public partial bool IsLoaded { get; private set; }
    /// <summary>Loading the list failed (shown with a retry instead of the list).</summary>
    [ObservableProperty] public partial string? LoadError { get; private set; }
    /// <summary>A write failed (dismissable banner above the list).</summary>
    [ObservableProperty] public partial string? Error { get; private set; }
    [ObservableProperty] public partial bool IsEmpty { get; private set; }

    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(AddCommand))]
    public partial string NewQuestion { get; set; } = "";

    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(AddCommand))]
    public partial string NewAnswer { get; set; } = "";

    public bool HasLoadError => LoadError is not null;
    public bool HasError => Error is not null;
    public string LoadErrorText => LoadError ?? "";
    public string ErrorText => Error ?? "";
    public string EmptyMessage => EmptyText;
    public string NewQuestionPlaceholder => "Question, as forms usually phrase it (e.g. What are your salary expectations?)";

    partial void OnLoadErrorChanged(string? value)
    {
        OnPropertyChanged(nameof(HasLoadError));
        OnPropertyChanged(nameof(LoadErrorText));
    }

    partial void OnErrorChanged(string? value)
    {
        OnPropertyChanged(nameof(HasError));
        OnPropertyChanged(nameof(ErrorText));
    }

    /// <summary>Drafts that would be lost: an answer being edited with changes, or a filled-in new answer.</summary>
    public bool HasUnsavedDrafts =>
        CanAdd() || Answers.Any(a => a.IsEditing && a.IsChanged && a.CanSave());

    public string UnsavedDraftsDescription
    {
        get
        {
            var parts = Answers.Where(a => a.IsEditing && a.IsChanged && a.CanSave())
                .Select(a => $"the answer to “{a.Question}”").ToList();
            if (CanAdd()) parts.Add("the new answer");
            return string.Join(", ", parts);
        }
    }

    public async Task LoadAsync()
    {
        if (!IsLoaded) IsLoading = true;
        try
        {
            var rows = await _core.ListAnswersAsync();
            var editing = Answers.FirstOrDefault(a => a.IsEditing);
            Answers.Clear();
            foreach (var row in rows)
            {
                var vm = new SavedAnswerViewModel(row, this);
                // A reload keeps an edit in progress on a row that still exists.
                if (editing is not null && editing.Id == row.id) vm.ContinueEdit(editing.DraftQuestion, editing.DraftAnswer);
                Answers.Add(vm);
            }
            IsEmpty = Answers.Count == 0;
            IsLoaded = true;
            LoadError = null;
        }
        catch (Exception e)
        {
            LoadError = AppError.From(e).Message;
        }
        finally
        {
            IsLoading = false;
        }
    }

    [RelayCommand]
    private Task RetryAsync() => LoadAsync();

    [RelayCommand]
    private void DismissError() => Error = null;

    private bool CanAdd() => NewQuestion.Trim().Length > 0 && NewAnswer.Trim().Length > 0;

    [RelayCommand(CanExecute = nameof(CanAdd))]
    private async Task AddAsync()
    {
        try
        {
            await _core.SaveAnswerAsync(null, NewQuestion.Trim(), NewAnswer.Trim());
            NewQuestion = "";
            NewAnswer = "";
            Error = null;
            await LoadAsync();
        }
        catch (Exception e)
        {
            Error = AppError.From(e).Message;
        }
    }

    internal void BeginEdit(SavedAnswerViewModel row)
    {
        // One row in edit mode at a time, as on macOS.
        foreach (var other in Answers)
            if (!ReferenceEquals(other, row)) other.IsEditing = false;
        row.ContinueEdit(row.Question, row.Answer);
    }

    internal async Task SaveEditAsync(SavedAnswerViewModel row)
    {
        try
        {
            await _core.SaveAnswerAsync(row.Id, row.DraftQuestion.Trim(), row.DraftAnswer.Trim());
            row.IsEditing = false;
            Error = null;
            await LoadAsync();
        }
        catch (Exception e)
        {
            Error = AppError.From(e).Message;
        }
    }

    internal async Task DeleteAsync(SavedAnswerViewModel row)
    {
        if (!await _shell.ConfirmAsync($"Delete the answer to “{row.Question}”?", "This cannot be undone.", "Delete",
                destructive: true)) return;
        try
        {
            await _core.DeleteAnswerAsync(row.Id);
            Error = null;
            await LoadAsync();
        }
        catch (Exception e)
        {
            Error = AppError.From(e).Message;
        }
    }

    internal void Copy(SavedAnswerViewModel row)
    {
        _shell.CopyToClipboard(row.Answer);
        _notice("Answer copied");
    }

    /// <summary>Save every unsaved draft (leaving the page after the user chose Save).</summary>
    public async Task SaveDraftsAsync()
    {
        foreach (var row in Answers.Where(a => a.IsEditing && a.IsChanged && a.CanSave()).ToList())
            await SaveEditAsync(row);
        if (CanAdd()) await AddAsync();
    }

    /// <summary>Drop every draft (leaving the page after the user chose not to save).</summary>
    public void DiscardDrafts()
    {
        foreach (var row in Answers) row.IsEditing = false;
        NewQuestion = "";
        NewAnswer = "";
    }

    /// <summary>Put the first answer in edit mode (the <c>saved-answers-edit</c> screenshot).</summary>
    public void EditFirst()
    {
        if (Answers.FirstOrDefault() is { } first) BeginEdit(first);
    }
}

/// <summary>One saved answer, shown read-only or in edit mode.</summary>
public sealed partial class SavedAnswerViewModel : ObservableObject
{
    private readonly SavedAnswersViewModel _owner;

    public SavedAnswerViewModel(AnswerRow row, SavedAnswersViewModel owner)
    {
        Id = row.id;
        Question = row.question;
        Answer = row.answer;
        _owner = owner;
    }

    public long Id { get; }
    public string Question { get; }
    public string Answer { get; }
    public string DeleteLabel => $"Delete the answer to {Question}";
    public string CopyLabel => $"Copy the answer to {Question}";

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsNotEditing))]
    public partial bool IsEditing { get; set; }

    public bool IsNotEditing => !IsEditing;

    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(SaveCommand))]
    public partial string DraftQuestion { get; set; } = "";

    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(SaveCommand))]
    public partial string DraftAnswer { get; set; } = "";

    public bool IsChanged => DraftQuestion.Trim() != Question || DraftAnswer.Trim() != Answer;

    internal void ContinueEdit(string question, string answer)
    {
        DraftQuestion = question;
        DraftAnswer = answer;
        IsEditing = true;
    }

    internal bool CanSave() => DraftQuestion.Trim().Length > 0 && DraftAnswer.Trim().Length > 0;

    [RelayCommand]
    private void Edit() => _owner.BeginEdit(this);

    [RelayCommand(CanExecute = nameof(CanSave))]
    private Task SaveAsync() => _owner.SaveEditAsync(this);

    [RelayCommand]
    private void Cancel() => IsEditing = false;

    [RelayCommand]
    private Task DeleteAsync() => _owner.DeleteAsync(this);

    [RelayCommand]
    private void Copy() => _owner.Copy(this);
}
