import SwiftUI

/// LaTeX CV / cover letter editor: CodeMirror source on the left, the compiled PDF (or the revisions) on the right,
/// and a bottom bar with the compile status, page count, save note and actions. Opened in its own window by
/// `DocumentEditorHost` (`core.openDocumentEditor(id)`).
struct DocumentEditorView: View {
    @Environment(\.core) private var core
    @State private var model: DocumentEditorModel

    init(documentId: Int64) {
        _model = State(initialValue: DocumentEditorModel(documentId: documentId))
    }

    /// The host passes its own model so it can ask about unsaved edits before closing the window.
    init(model: DocumentEditorModel) {
        _model = State(initialValue: model)
    }

    var body: some View {
        content
            .navigationTitle(model.title)
            .task { await model.load(core: core) }
    }

    @ViewBuilder
    private var content: some View {
        if let error = model.loadError {
            EmptyState(title: "Could not open the document", systemImage: "doc.badge.ellipsis",
                       message: error.message, actionTitle: "Try again") {
                Task { await model.load(core: core) }
            }
        } else {
            VStack(spacing: 0) {
                if let error = model.actionError {
                    ErrorBanner(error: error, onDismiss: { model.actionError = nil })
                        .padding([.horizontal, .top], Spacing.s)
                }
                HSplitView {
                    sourcePane
                        .frame(minWidth: 360, idealWidth: 700, maxWidth: .infinity, maxHeight: .infinity)
                    rightPane
                        .frame(minWidth: 320, idealWidth: 700, maxWidth: .infinity, maxHeight: .infinity)
                }
                Divider()
                DocumentBottomBar(model: model)
            }
            .overlay {
                if model.document == nil { ProgressView("Loading…") }
            }
        }
    }

    private var sourcePane: some View {
        VStack(spacing: 0) {
            SourceEditorView(controller: model.editor)
            if let doc = model.document, !doc.isCv {
                Divider()
                Text("Plain text. Blank lines separate paragraphs; the letter header (your name, date, company, role) "
                     + "is added automatically.")
                    .font(TypeScale.caption)
                    .foregroundStyle(SemanticColor.textSecondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, Spacing.m)
                    .padding(.vertical, Spacing.xs + 2)
            }
            if model.document?.status == "error" || !model.errors.isEmpty {
                Divider()
                CompileErrorList(errors: model.errors, onSelect: { model.goToLine($0) })
                    .frame(maxHeight: 160)
            }
        }
    }

    @ViewBuilder
    private var rightPane: some View {
        if model.showRevisions {
            RevisionsPanel(revisions: model.revisions, isLoading: model.revisionsLoading,
                           selectedId: model.selectedRevisionId, diff: model.diffLines, isBusy: model.isBusy,
                           onSelect: { id in Task { await model.select(revisionId: id) } },
                           onRestore: { Task { await model.restoreSelectedRevision() } },
                           onRevealPDF: { model.revealPDF($0) })
        } else if let doc = model.document {
            DocumentPreviewPane(document: doc, reloadToken: model.pdfReloadToken)
        } else {
            Color.clear
        }
    }
}

/// Compile errors; clicking one moves the editor to its line.
struct CompileErrorList: View {
    let errors: [CompileError]
    var onSelect: (Int) -> Void

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                if errors.isEmpty {
                    Text("The compile failed without a line number. Check the log in the core's data folder.")
                        .font(TypeScale.caption)
                        .foregroundStyle(SemanticColor.textSecondary)
                        .padding(Spacing.s)
                }
                ForEach(Array(errors.enumerated()), id: \.offset) { _, error in
                    Button {
                        if let line = error.line { onSelect(line) }
                    } label: {
                        HStack(alignment: .firstTextBaseline, spacing: Spacing.s) {
                            StatusBadge(StatusStyle(label: error.label, tone: .negative))
                            Text(error.message)
                                .font(TypeScale.secondary)
                                .foregroundStyle(SemanticColor.textPrimary)
                                .multilineTextAlignment(.leading)
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, Spacing.m)
                        .padding(.vertical, Spacing.xs)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .disabled(error.line == nil)
                    .help(error.line.map { "Go to line \($0)" } ?? "")
                }
            }
            .padding(.vertical, Spacing.xs)
        }
        .background(SemanticColor.negative.opacity(0.06))
    }
}

/// Status, page count, cursor, note field and actions.
struct DocumentBottomBar: View {
    @Bindable var model: DocumentEditorModel

    var body: some View {
        HStack(spacing: Spacing.m) {
            if let doc = model.document {
                StatusBadge(.document(doc.status, compiling: model.isBusy))
                if let pages = doc.pageCount, doc.pdfPath != nil {
                    Text(pages == 1 ? "1 page" : "\(pages) pages")
                        .font(TypeScale.caption)
                        .foregroundStyle(doc.isCv && pages > 1 ? SemanticColor.warning : SemanticColor.textSecondary)
                        .help(doc.isCv && pages > 1 ? "A CV usually fits on one page" : "")
                }
                if !model.errors.isEmpty {
                    Button {
                        if let line = model.errors.first?.line { model.goToLine(line) }
                    } label: {
                        Label(model.errors.count == 1 ? "1 error" : "\(model.errors.count) errors",
                              systemImage: "exclamationmark.triangle.fill")
                    }
                    .buttonStyle(.borderless)
                    .foregroundStyle(SemanticColor.negative)
                    .font(TypeScale.caption)
                    .help("Go to the first error")
                }
                Text("Line \(model.cursorLine)")
                    .font(TypeScale.monoSmall)
                    .foregroundStyle(SemanticColor.textTertiary)
                if model.isDirty {
                    Text("Unsaved changes")
                        .font(TypeScale.caption)
                        .foregroundStyle(SemanticColor.warning)
                }
            }
            Spacer(minLength: Spacing.s)
            TextField("Revision note (optional)", text: $model.note)
                .textFieldStyle(.roundedBorder)
                .frame(minWidth: 140, maxWidth: 240)
                .onSubmit { Task { await model.save() } }
            Button {
                Task { await model.compile() }
            } label: {
                Label("Compile", systemImage: "hammer")
            }
            .keyboardShortcut("b", modifiers: .command)
            .help(model.isDirty ? "Compile the saved version (⌘B); save to compile your edits" : "Compile again (⌘B)")
            Button {
                Task { await model.save() }
            } label: {
                Label(model.isSaving ? "Saving…" : "Save", systemImage: "square.and.arrow.down")
            }
            .keyboardShortcut("s", modifiers: .command)
            .buttonStyle(.borderedProminent)
            .help("Save as a new revision and compile (⌘S)")
            Menu {
                Button("Reveal PDF in Finder") { model.revealPDF(model.document?.pdfPath) }
                    .disabled(model.document?.pdfPath == nil)
            } label: {
                Image(systemName: "ellipsis.circle")
            }
            .menuStyle(.borderlessButton)
            .fixedSize()
            Toggle(isOn: $model.showRevisions) {
                Label("Revisions", systemImage: "clock.arrow.circlepath")
            }
            .toggleStyle(.button)
            .help("Show the revision history and diffs")
        }
        .labelStyle(.titleAndIcon)
        .controlSize(.small)
        .disabled(model.document == nil)
        .padding(.horizontal, Spacing.m)
        .padding(.vertical, Spacing.s)
        .background(.bar)
    }
}

#Preview("CV") {
    DocumentEditorView(model: DocumentEditorModel(preview: Fixtures.documentCv, revisions: Fixtures.documentRevisions))
        .environment(\.core, PreviewCore())
        .frame(width: 1100, height: 680)
}

#Preview("Compile errors") {
    DocumentEditorView(model: DocumentEditorModel(preview: Fixtures.documentCvWithErrors))
        .environment(\.core, PreviewCore())
        .frame(width: 1100, height: 680)
}

#Preview("Error list") {
    CompileErrorList(errors: Fixtures.documentCvWithErrors.errors, onSelect: { _ in })
        .frame(width: 520, height: 120)
}
