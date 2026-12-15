using System.Windows.Input;
using CommunityToolkit.Mvvm.ComponentModel;

namespace JobTracker.ViewModels.Guide;

/// <summary>A button under a step. The label and visibility change with the checklist; the button itself stays, so it keeps the focus.</summary>
public sealed partial class GuideAction(string label, ICommand command) : ObservableObject
{
    [ObservableProperty] public partial string Label { get; set; } = label;
    [ObservableProperty] public partial bool IsVisible { get; set; } = true;
    public ICommand Command { get; } = command;
}

/// <summary>One step of the checklist as the page shows it.</summary>
public sealed partial class GuideRowViewModel(GuideStep step, params GuideAction[] actions) : ObservableObject
{
    public GuideStep Step { get; } = step;
    public IReadOnlyList<GuideAction> Actions { get; } = actions;
    public bool IsOptional { get; } = GuideChecklist.IsOptional(step);

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(AccessibleTitle))]
    public partial string Title { get; set; } = "";

    [ObservableProperty] public partial string Detail { get; set; } = "";

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsDone), nameof(IsTodo), nameof(NeedsAttention), nameof(HasBadge), nameof(BadgeLabel),
        nameof(BadgeTone), nameof(AccessibleTitle))]
    public partial GuideStepStatus Status { get; set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasBadge), nameof(BadgeLabel), nameof(BadgeTone), nameof(AccessibleTitle))]
    public partial bool IsNext { get; set; }

    public bool IsDone => Status == GuideStepStatus.Done;
    public bool IsTodo => Status == GuideStepStatus.Todo;
    public bool NeedsAttention => Status == GuideStepStatus.Attention;

    public string BadgeLabel => IsDone ? "" : NeedsAttention ? "Needs attention" : IsNext ? "Next" : IsOptional ? "Optional" : "";
    public bool HasBadge => BadgeLabel.Length > 0;
    public StatusTone BadgeTone => NeedsAttention ? StatusTone.Attention : IsNext ? StatusTone.Info : StatusTone.Muted;

    /// <summary>The title with the state, which sighted users get from the icon: "Upload your CV, done".</summary>
    public string AccessibleTitle => $"{Title}, {(IsDone ? "done" : HasBadge ? BadgeLabel.ToLowerInvariant() : "to do")}";
}
