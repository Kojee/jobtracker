import AppKit
import Observation

/// State and actions of one document editor window. The source text lives in the CodeMirror page; the model asks
/// the `SourceEditorController` for it when saving or diffing.
@MainActor
@Observable
final class DocumentEditorModel {
    let documentId: Int64
    @ObservationIgnored let editor = SourceEditorController()
    @ObservationIgnored private var core: (any CoreProviding)?
    /// Told whenever `isDirty` changes (the host mirrors it in the window's close button).
    @ObservationIgnored var onDirtyChange: ((Bool) -> Void)?

    private(set) var document: DocumentRow?
    private(set) var loadError: AppError?
    /// Failure of the last action (save, compile, restore...), shown in a banner above the panes.
    var actionError: AppError?
    private(set) var title = "Document"
    private(set) var isDirty = false {
        didSet { if isDirty != oldValue { onDirtyChange?(isDirty) } }
    }
    private(set) var isSaving = false
    private(set) var isCompiling = false
    private(set) var cursorLine = 1
    /// Optional note for the next save's revision ("save" when empty).
    var note = ""
    /// Bumped after each compile so the preview re-reads the PDF written at the same path.
    private(set) var pdfReloadToken = 0

    var showRevisions = false {
        didSet {
            if showRevisions != oldValue, showRevisions { Task { await loadRevisions() } }
            if !showRevisions { selectedRevisionId = nil; diffLines = [] }
        }
    }
    private(set) var revisions: [RevisionRow] = []
    private(set) var revisionsLoading = false
    private(set) var selectedRevisionId: Int64?
    /// Diff from the selected revision to the current editor text.
    private(set) var diffLines: [LineDiff.Line] = []

    var isBusy: Bool { isSaving || isCompiling }
    var errors: [CompileError] { document?.errors ?? [] }
    var selectedRevision: RevisionRow? { revisions.first { $0.id == selectedRevisionId } }

    init(documentId: Int64) {
        self.documentId = documentId
        editor.onDirtyChange = { [weak self] in self?.isDirty = $0 }
        editor.onCursorLine = { [weak self] in self?.cursorLine = $0 }
        editor.onSaveShortcut = { [weak self] in Task { await self?.save() } }
        editor.onCompileShortcut = { [weak self] in Task { await self?.compile() } }
    }

    /// For previews: a model already showing `document`, with `revisions`.
    convenience init(preview document: DocumentRow, revisions: [RevisionRow] = []) {
        self.init(documentId: document.id)
        self.document = document
        self.revisions = revisions
        title = Self.title(for: document, position: nil)
        editor.setText(document.source, latex: document.isCv)
        editor.setErrorLines(document.errors.compactMap(\.line))
    }

    // MARK: loading

    func load(core: any CoreProviding) async {
        self.core = core
        guard document == nil else { return }
        do {
            let doc = try await core.getDocument(id: documentId)
            var position: PositionRow?
            if let positionId = doc.positionId {
                position = try? await core.getPosition(id: positionId).row
            }
            apply(doc, resetText: true)
            title = Self.title(for: doc, position: position)
            loadError = nil
        } catch {
            loadError = AppError(error)
        }
    }

    static func title(for doc: DocumentRow, position: PositionRow?) -> String {
        let kind = doc.isCv ? "CV" : "Cover letter"
        if doc.isBase { return "Base \(kind)" }
        guard let position else { return kind }
        return "\(kind) · \(position.companyName) — \(position.title)"
    }

    private func apply(_ doc: DocumentRow, resetText: Bool) {
        document = doc
        if resetText { editor.setText(doc.source, latex: doc.isCv) }
        editor.setErrorLines(doc.errors.compactMap(\.line))
        pdfReloadToken += 1
    }

    // MARK: actions

    /// Save the editor text as a new revision (the core compiles it), then reload the PDF.
    func save() async {
        guard let core, document != nil, !isBusy else { return }
        isSaving = true
        defer { isSaving = false }
        let text = await editor.currentText()
        do {
            let doc = try await core.saveDocument(id: documentId, source: text, note: note.trimmingCharacters(in: .whitespacesAndNewlines))
            editor.markSaved(text)
            isDirty = false  // the page re-reports within ~120 ms if the text changed during the compile
            note = ""
            apply(doc, resetText: false)
            actionError = nil
            if showRevisions { await loadRevisions() }
        } catch {
            actionError = AppError(error)
        }
    }

    /// Compile the saved source again (unsaved edits are not compiled; the button says so).
    func compile() async {
        guard let core, document != nil, !isBusy else { return }
        isCompiling = true
        defer { isCompiling = false }
        do {
            apply(try await core.compileDocument(id: documentId), resetText: false)
            actionError = nil
        } catch {
            actionError = AppError(error)
        }
    }

    func goToLine(_ line: Int) { editor.goToLine(line) }

    // MARK: revisions

    func loadRevisions() async {
        guard let core else { return }
        revisionsLoading = true
        defer { revisionsLoading = false }
        do {
            revisions = try await core.listRevisions(documentId: documentId)
            if let id = selectedRevisionId {
                if revisions.contains(where: { $0.id == id }) { await select(revisionId: id) } else { selectedRevisionId = nil }
            }
        } catch {
            actionError = AppError(error)
        }
    }

    func select(revisionId: Int64?) async {
        selectedRevisionId = revisionId
        guard let revisionId, let core else { diffLines = []; return }
        do {
            let old = try await core.revisionSource(revisionId: revisionId)
            let current = await editor.currentText()
            guard selectedRevisionId == revisionId else { return }
            diffLines = LineDiff.diff(old: old, new: current)
        } catch {
            actionError = AppError(error)
        }
    }

    /// Restore the selected revision as a new revision (asks first when there are unsaved edits).
    func restoreSelectedRevision() async {
        guard let core, let revision = selectedRevision, !isBusy else { return }
        if isDirty {
            let alert = NSAlert()
            alert.messageText = "Discard your unsaved edits?"
            alert.informativeText = "Restoring the revision from \(DateFormatting.shortDateTime(revision.createdAt)) "
                + "replaces the text in the editor."
            alert.addButton(withTitle: "Restore")
            alert.addButton(withTitle: "Cancel")
            guard alert.runModal() == .alertFirstButtonReturn else { return }
        }
        isSaving = true
        defer { isSaving = false }
        do {
            let doc = try await core.restoreRevision(revisionId: revision.id)
            apply(doc, resetText: true)
            selectedRevisionId = nil
            diffLines = []
            actionError = nil
            await loadRevisions()
        } catch {
            actionError = AppError(error)
        }
    }

    func revealPDF(_ path: String?) {
        guard let path else { return }
        NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)])
    }

    // MARK: closing

    /// Whether the window may close: asks to save, discard or cancel when there are unsaved edits.
    func confirmClose() async -> Bool {
        guard isDirty else { return true }
        let alert = NSAlert()
        alert.messageText = "Save the changes to “\(title)”?"
        alert.informativeText = "Your edits are lost if you close without saving."
        alert.addButton(withTitle: "Save")
        alert.addButton(withTitle: "Cancel")
        alert.addButton(withTitle: "Don’t Save")
        switch alert.runModal() {
        case .alertFirstButtonReturn:
            await save()
            return actionError == nil
        case .alertThirdButtonReturn:
            return true
        default:
            return false
        }
    }
}
