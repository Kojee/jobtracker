using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using JobTrackerCore;

namespace JobTracker.ViewModels.Apply;

/// <summary>The CV or the cover letter of a prepared position: compile status, pages, and what can be done with it.</summary>
public sealed partial class ApplyDocumentViewModel : ObservableObject
{
    private readonly IShell _shell;

    /// <param name="document">Null when the position has no document of this kind (or they are still loading).</param>
    /// <param name="loaded">False while the position's documents are loading.</param>
    public ApplyDocumentViewModel(ApplyDocumentKind kind, DocumentRow? document, bool loaded, IShell shell)
    {
        Kind = kind;
        Document = document;
        IsLoaded = loaded;
        _shell = shell;
        var status = ApplyDocumentStatus.Style(document?.status ?? "");
        StatusLabel = status.Label;
        StatusTone = status.Tone;
        PdfPath = document?.pdfPath is { Length: > 0 } pdf && File.Exists(pdf) ? pdf : null;
    }

    public ApplyDocumentKind Kind { get; }
    public DocumentRow? Document { get; }
    public bool IsLoaded { get; }

    public string Label => Kind.Label();
    /// <summary>Segoe Fluent Icons: document for the CV, mail for the cover letter.</summary>
    public string Glyph => Kind == ApplyDocumentKind.Cv ? "" : "";

    public bool HasDocument => Document is not null;
    /// <summary>Loaded and there is none: shows "none".</summary>
    public bool IsMissing => IsLoaded && Document is null;

    public string StatusLabel { get; }
    public StatusTone StatusTone { get; }

    public bool HasPages => Document?.pageCount is not null;
    public string PagesText => Document?.pageCount switch
    {
        null => "",
        1 => "1 page",
        var n => $"{n} pages",
    };

    /// <summary>The compiled PDF when it exists on disk.</summary>
    public string? PdfPath { get; }
    public bool CanShowPdf => PdfPath is not null;
    public string ShowPdfToolTip => PdfPath ?? "No compiled PDF";

    public bool IsCoverLetter => Kind == ApplyDocumentKind.CoverLetter && HasDocument;
    public bool CanCopyText => !string.IsNullOrEmpty(Document?.source);

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CopyLabel))]
    public partial bool Copied { get; set; }

    public string CopyLabel => Copied ? "Copied" : "Copy cover letter text";

    public string AutomationName => HasDocument
        ? $"{Label}: {StatusLabel}{(HasPages ? ", " + PagesText : "")}"
        : IsMissing ? $"{Label}: none" : Label;

    [RelayCommand(CanExecute = nameof(CanShowPdf))]
    private void ShowPdf()
    {
        if (PdfPath is not null) _shell.RevealInFileExplorer(PdfPath);
    }

    [RelayCommand(CanExecute = nameof(CanCopyText))]
    private void CopyText()
    {
        if (!CanCopyText) return;
        _shell.CopyToClipboard(Document!.source);
        Copied = true;
        _ = ResetCopiedAsync();
    }

    [RelayCommand]
    private void OpenEditor()
    {
        if (Document is not null) _shell.OpenDocumentEditor(Document.id);
    }

    private async Task ResetCopiedAsync()
    {
        await Task.Delay(ApplyViewModel.CopiedFeedback);
        Copied = false;
    }
}

/// <summary>One drafted answer with its copy button.</summary>
public sealed partial class ApplyAnswerViewModel(ApplyPrepAnswer answer, IShell shell) : ObservableObject
{
    public string Question => answer.Question;
    public string Answer => answer.Answer;
    public bool HasQuestion => answer.Question.Length > 0;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CopyLabel))]
    public partial bool Copied { get; set; }

    public string CopyLabel => Copied ? "Copied" : "Copy";
    public string CopyAutomationName => HasQuestion ? $"Copy the answer to: {Question}" : "Copy the answer";

    [RelayCommand]
    private void Copy()
    {
        shell.CopyToClipboard(answer.Answer);
        Copied = true;
        _ = ResetCopiedAsync();
    }

    private async Task ResetCopiedAsync()
    {
        await Task.Delay(ApplyViewModel.CopiedFeedback);
        Copied = false;
    }
}
