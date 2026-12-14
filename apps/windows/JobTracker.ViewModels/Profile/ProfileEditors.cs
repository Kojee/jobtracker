using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;

namespace JobTracker.ViewModels.Profile;

/// <summary>
/// A multi-line profile text (preferences, projects) as the macOS <c>ProfileTextEditor</c>: edited as a draft, saved
/// when the field loses focus (<see cref="CommitAsync"/>, called by the page) or with Save, never per keystroke.
/// </summary>
public sealed partial class ProfileTextDraft : ObservableObject
{
    private readonly Func<string, Task> _save;
    private bool _saving;

    public ProfileTextDraft(string title, string subtitle, string placeholder, Func<string, Task> save)
    {
        Title = title;
        Subtitle = subtitle;
        Placeholder = placeholder;
        _save = save;
    }

    public string Title { get; }
    public string Subtitle { get; }
    public string Placeholder { get; }
    public string DirtyHint => "Unsaved changes (saved when you leave the field)";

    /// <summary>The draft (TwoWay with the text box).</summary>
    [ObservableProperty] public partial string Text { get; set; } = "";

    /// <summary>The stored value.</summary>
    [ObservableProperty] public partial string Saved { get; set; } = "";

    public bool IsDirty => Text != Saved;

    partial void OnTextChanged(string value) => DirtyChanged();
    partial void OnSavedChanged(string value) => DirtyChanged();

    private void DirtyChanged()
    {
        OnPropertyChanged(nameof(IsDirty));
        SaveCommand.NotifyCanExecuteChanged();
        RevertCommand.NotifyCanExecuteChanged();
    }

    /// <summary>Save the draft when it differs from the stored value (focus left the field, Save, leaving the page).</summary>
    public async Task CommitAsync()
    {
        if (!IsDirty || _saving) return;
        _saving = true;
        try
        {
            await _save(Text);
        }
        finally
        {
            _saving = false;
        }
    }

    [RelayCommand(CanExecute = nameof(IsDirty))]
    private Task SaveAsync() => CommitAsync();

    [RelayCommand(CanExecute = nameof(IsDirty))]
    private void Revert() => Text = Saved;
}

/// <summary>One chip of a filter list; <see cref="RemoveCommand"/> removes it from its editor.</summary>
public sealed partial class FilterChipViewModel
{
    private readonly Func<FilterChipViewModel, Task> _remove;

    public FilterChipViewModel(string text, bool isNegative, Func<FilterChipViewModel, Task> remove)
    {
        Text = text;
        IsNegative = isNegative;
        _remove = remove;
    }

    public string Text { get; }
    public bool IsNegative { get; }
    public bool IsInfo => !IsNegative;
    public string RemoveLabel => $"Remove {Text}";

    [RelayCommand]
    private Task RemoveAsync() => _remove(this);
}

/// <summary>
/// A scan-filter token editor (macOS <c>FilterChipEditor</c>): chips with a remove button and a text box that adds on
/// Enter (comma-separated parts become separate chips). Every change is saved at once through the commit callback;
/// <see cref="SetItems"/> then shows the stored list.
/// </summary>
public sealed partial class FilterChipEditorViewModel : ObservableObject
{
    private readonly Func<IReadOnlyList<string>, Task> _commit;
    private List<string> _items = [];

    public FilterChipEditorViewModel(string key, string title, string help, string placeholder, bool isNegative,
        Func<IReadOnlyList<string>, Task> commit)
    {
        Key = key;
        Title = title;
        Help = help;
        Placeholder = placeholder;
        IsNegative = isNegative;
        _commit = commit;
    }

    /// <summary>"filterKeywords", ... (the <c>ProfilePatch</c> field it edits).</summary>
    public string Key { get; }
    public string Title { get; }
    public string Help { get; }
    public string Placeholder { get; }
    public bool IsNegative { get; }
    public string EmptyText => "Empty: no filtering on this dimension.";
    public string AddLabel => $"Add to {Title.ToLowerInvariant()}";

    public ObservableCollection<FilterChipViewModel> Chips { get; } = [];
    public IReadOnlyList<string> Items => _items;

    [ObservableProperty] public partial bool IsEmpty { get; private set; } = true;

    /// <summary>The text box (TwoWay).</summary>
    [ObservableProperty] public partial string Draft { get; set; } = "";

    public void SetItems(IReadOnlyList<string> items)
    {
        if (_items.SequenceEqual(items)) return;
        _items = [.. items];
        Chips.Clear();
        foreach (var item in _items) Chips.Add(new FilterChipViewModel(item, IsNegative, RemoveAsync));
        IsEmpty = _items.Count == 0;
    }

    /// <summary>Add the draft (Enter). The draft is cleared whether or not it added anything, as on macOS.</summary>
    [RelayCommand]
    private async Task AddAsync()
    {
        var list = new FilterChipList(_items);
        var added = list.AddAll(Draft);
        Draft = "";
        if (added) await _commit(list.Items);
    }

    private async Task RemoveAsync(FilterChipViewModel chip)
    {
        var list = new FilterChipList(_items);
        if (list.Remove(chip.Text)) await _commit(list.Items);
    }
}

/// <summary>One application-field text box.</summary>
public sealed partial class ApplicationFieldViewModel : ObservableObject
{
    private readonly Action _changed;

    public ApplicationFieldViewModel(string key, string label, Action changed)
    {
        Key = key;
        Label = label;
        _changed = changed;
    }

    public string Key { get; }
    public string Label { get; }

    [ObservableProperty] public partial string Value { get; set; } = "";

    partial void OnValueChanged(string value) => _changed();
}
