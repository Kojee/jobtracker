using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using JobTrackerCore;

namespace JobTracker.ViewModels.Apply;

/// <summary>
/// The Apply queue (macOS ApplyView): positions <c>/prep</c> prepared that are still new/looking, in the core's order
/// (open first, best priority first; prepared positions whose posting closed stay in the queue, dimmed, at the end).
/// Each has a prep note, drafted answers and documents. The selected one is shown in full; Ctrl+Enter marks it as
/// applied (after a confirmation), "Not interested" drops it.
/// </summary>
public sealed partial class ApplyViewModel : ObservableObject
{
    /// <summary>How long a copy button says "Copied".</summary>
    internal static TimeSpan CopiedFeedback { get; set; } = TimeSpan.FromSeconds(1.5);

    public const string MarkAppliedMessage = "This freezes the CV and cover letter as the sent versions.";

    private readonly ICoreClient _core;
    private readonly IShell _shell;
    /// <summary>Bumped by every load, so the extras of an older load stop.</summary>
    private int _generation;

    public ApplyViewModel(ICoreClient core, IShell shell)
    {
        _core = core;
        _shell = shell;
    }

    /// <summary>"Now" for the posting ages (tests pin it).</summary>
    public Func<DateTimeOffset> Clock { get; init; } = () => DateTimeOffset.Now;
    public TimeZoneInfo TimeZone { get; init; } = TimeZoneInfo.Local;

    /// <summary>The queue, in display order. The page binds to it once: its contents are replaced, never the object.</summary>
    public ObservableCollection<ApplyCardViewModel> Cards { get; } = [];

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(SelectedItem), nameof(HasSelection))]
    [NotifyCanExecuteChangedFor(nameof(MarkSelectedAppliedCommand))]
    public partial ApplyCardViewModel? Selected { get; set; }

    /// <summary><see cref="Selected"/> typed for <c>ListView.SelectedItem</c> (TwoWay).</summary>
    public object? SelectedItem
    {
        get => Selected;
        set
        {
            // The list clears its selection while its items are replaced: keep ours.
            if (value is ApplyCardViewModel card) Selected = card;
        }
    }

    public bool HasSelection => Selected is not null;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ShowsLoading))]
    public partial bool IsLoading { get; private set; }

    /// <summary>True once a load succeeded (the empty state needs a loaded, empty queue).</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsEmpty))]
    public partial bool IsLoaded { get; private set; }

    /// <summary>Loading the queue failed (shown with a retry).</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasLoadError))]
    public partial string? LoadError { get; private set; }

    /// <summary>A write, or loading a card's extras, failed (dismissable).</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasWriteError))]
    public partial string? WriteError { get; private set; }

    [ObservableProperty]
    [NotifyCanExecuteChangedFor(nameof(MarkSelectedAppliedCommand))]
    public partial bool IsBusy { get; private set; }

    public bool HasLoadError => LoadError is not null;
    public bool HasWriteError => WriteError is not null;
    public bool HasCards => Cards.Count > 0;
    public bool IsEmpty => IsLoaded && Cards.Count == 0;
    /// <summary>The spinner only covers a first load; reloads keep the cards visible.</summary>
    public bool ShowsLoading => IsLoading && Cards.Count == 0;
    public string CountText => Cards.Count.ToString();

    /// <summary>The data changed elsewhere. Cards keep their selection; the overlay only shows on an empty queue.</summary>
    public Task RefreshAsync() => LoadAsync();

    [RelayCommand]
    public async Task LoadAsync()
    {
        var generation = ++_generation;
        IsLoading = true;
        List<PositionRow> rows;
        try
        {
            rows = await _core.ApplyQueueAsync();
        }
        catch (Exception e)
        {
            if (generation == _generation)
            {
                LoadError = AppError.From(e).Message;
                IsLoading = false;
            }
            return;
        }
        if (generation != _generation) return;

        LoadError = null;
        var existing = Cards.ToDictionary(c => c.Id);
        var selectedId = Selected?.Id;
        var cards = rows.Select(row =>
        {
            if (!existing.TryGetValue(row.id, out var card)) return new ApplyCardViewModel(row, this, _shell);
            card.Row = row;
            return card;
        }).ToList();
        Cards.Clear();
        foreach (var card in cards) Cards.Add(card);
        Selected = cards.FirstOrDefault(c => c.Id == selectedId) ?? cards.FirstOrDefault();
        IsLoaded = true;
        IsLoading = false;
        OnPropertyChanged(nameof(HasCards));
        OnPropertyChanged(nameof(IsEmpty));
        OnPropertyChanged(nameof(CountText));

        await LoadExtrasAsync(cards, generation);
    }

    /// <summary>Prep note, answers and documents of each card, one position at a time: the selected one first, then queue order.</summary>
    private async Task LoadExtrasAsync(List<ApplyCardViewModel> cards, int generation)
    {
        var order = Selected is { } selected ? cards.OrderBy(c => c == selected ? 0 : 1).ToList() : cards;
        foreach (var card in order)
        {
            if (generation != _generation) return;
            try
            {
                var detail = await _core.GetPositionAsync(card.Id);
                var documents = await _core.PositionDocumentsAsync(card.Id);
                if (generation != _generation) return;
                card.SetExtras(detail, documents);
            }
            catch (Exception e)
            {
                if (generation == _generation) WriteError = AppError.From(e).Message;
            }
        }
    }

    private bool CanMarkSelected => Selected is not null && !IsBusy;

    /// <summary>Ctrl+Enter.</summary>
    [RelayCommand(CanExecute = nameof(CanMarkSelected))]
    private Task MarkSelectedAppliedAsync() => Selected is { } card ? MarkAppliedAsync(card) : Task.CompletedTask;

    [RelayCommand]
    private void DismissWriteError() => WriteError = null;

    /// <summary>Ask why (the user may skip), then set the status to not interested with the reason.</summary>
    public async Task NotInterestedAsync(ApplyCardViewModel card)
    {
        Selected = card;
        var reason = await _shell.AskPassReasonAsync($"{card.Title} at {card.CompanyName}");
        if (reason is null) return;
        await SetStatusAsync(card, "not_interested", reason.Trim().Length > 0 ? reason.Trim() : null);
    }

    /// <summary>Ask, then set the status to applied (the core freezes the documents as the sent versions).</summary>
    public async Task MarkAppliedAsync(ApplyCardViewModel card)
    {
        Selected = card;
        var confirmed = await _shell.ConfirmAsync($"Mark {card.CompanyName} — {card.Title} as applied?",
            MarkAppliedMessage, "Mark as applied");
        if (confirmed) await SetStatusAsync(card, "applied");
    }

    /// <summary>Write the status, take the card out of the queue (selecting the next one) and reload.</summary>
    public async Task SetStatusAsync(ApplyCardViewModel card, string status, string? passReason = null)
    {
        if (IsBusy) return;
        IsBusy = true;
        card.IsBusy = true;
        try
        {
            await _core.UpdatePositionAsync(card.Id, new PositionPatch(status: status, passReason: passReason));
            var next = ApplySelection.AfterRemoving(card.Id, Cards.Select(c => c.Id).ToList());
            Cards.Remove(card);
            Selected = Cards.FirstOrDefault(c => c.Id == next);
            OnPropertyChanged(nameof(HasCards));
            OnPropertyChanged(nameof(CountText));
            await _core.RefreshStatsAsync();
        }
        catch (Exception e)
        {
            WriteError = AppError.From(e).Message;
            return;
        }
        finally
        {
            card.IsBusy = false;
            IsBusy = false;
        }
        await LoadAsync();
    }

    /// <summary>
    /// <c>--detail</c> values for screenshots: <c>answers</c> selects the first card with drafted answers and unfolds
    /// them. Call after <see cref="LoadAsync"/>; unknown values are ignored.
    /// </summary>
    public void ShowDetail(string? detail)
    {
        if (!string.Equals(detail?.Trim(), "answers", StringComparison.OrdinalIgnoreCase)) return;
        if (Cards.FirstOrDefault(c => c.HasAnswers) is not { } card) return;
        Selected = card;
        card.IsAnswersExpanded = true;
    }
}
