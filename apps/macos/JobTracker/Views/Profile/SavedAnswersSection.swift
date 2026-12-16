import SwiftUI

/// Saved answers to recurring application-form questions (`listAnswers`, `saveAnswer`, `deleteAnswer`).
struct SavedAnswersSection: View {
    @Environment(\.core) private var core

    @State private var answers: LoadState<[AnswerRow]> = .idle
    @State private var editingId: Int64?
    @State private var draftQuestion = ""
    @State private var draftAnswer = ""
    @State private var newQuestion = ""
    @State private var newAnswer = ""
    @State private var pendingDelete: AnswerRow?
    @State private var error: AppError?

    var body: some View {
        ProfileGroup(title: "Saved answers",
                     subtitle: "Your answers to recurring form questions. The browser extension fills a field when "
                         + "its label matches the question, and /prep follows your wording when it drafts answers.") {
            VStack(alignment: .leading, spacing: Spacing.m) {
                if let error {
                    ErrorBanner(error: error, onDismiss: { self.error = nil })
                }
                if let rows = answers.value {
                    if rows.isEmpty {
                        Text("No saved answers yet. Typical ones: salary expectations, notice period, right to work, "
                             + "willingness to relocate, how you heard about the role.")
                            .font(TypeScale.secondary)
                            .foregroundStyle(SemanticColor.textSecondary)
                    }
                    ForEach(rows) { row in
                        answerRow(row)
                        Divider()
                    }
                } else if let loadError = answers.error {
                    ErrorBanner(error: loadError, onRetry: { Task { await load() } })
                }
                addRow
            }
            .loadingOverlay(answers.isLoading)
        }
        .task(id: core.dataVersion) { await load() }
        .confirmationDialog(deleteTitle, isPresented: deleteBinding, titleVisibility: .visible) {
            Button("Delete", role: .destructive) {
                if let row = pendingDelete { Task { await delete(row) } }
            }
        }
    }

    // MARK: rows

    @ViewBuilder
    private func answerRow(_ row: AnswerRow) -> some View {
        if editingId == row.id {
            VStack(alignment: .leading, spacing: Spacing.s) {
                TextField("Question", text: $draftQuestion).textFieldStyle(.roundedBorder)
                answerEditor($draftAnswer)
                HStack {
                    Button("Save") { Task { await saveEdit(row) } }
                        .keyboardShortcut(.defaultAction)
                        .disabled(draftQuestion.trimmed.isEmpty || draftAnswer.trimmed.isEmpty)
                    Button("Cancel") { editingId = nil }
                        .keyboardShortcut(.cancelAction)
                }
            }
        } else {
            HStack(alignment: .top, spacing: Spacing.m) {
                VStack(alignment: .leading, spacing: Spacing.xs) {
                    Text(row.question).font(TypeScale.body.weight(.semibold))
                    Text(row.answer)
                        .font(TypeScale.body)
                        .foregroundStyle(SemanticColor.textSecondary)
                        .fixedSize(horizontal: false, vertical: true)
                        .textSelection(.enabled)
                }
                Spacer(minLength: Spacing.s)
                Button("Edit") {
                    draftQuestion = row.question
                    draftAnswer = row.answer
                    editingId = row.id
                }
                Button(role: .destructive) { pendingDelete = row } label: { Image(systemName: "trash") }
                    .help("Delete this answer")
                    .accessibilityLabel("Delete answer")
            }
            .contentShape(Rectangle())
            .onTapGesture(count: 2) {
                draftQuestion = row.question
                draftAnswer = row.answer
                editingId = row.id
            }
        }
    }

    private var addRow: some View {
        VStack(alignment: .leading, spacing: Spacing.s) {
            Text("Add an answer").font(TypeScale.secondary.weight(.medium))
            TextField("Question, as forms usually phrase it (e.g. What are your salary expectations?)",
                      text: $newQuestion)
                .textFieldStyle(.roundedBorder)
            answerEditor($newAnswer)
            Button("Add answer") { Task { await add() } }
                .disabled(newQuestion.trimmed.isEmpty || newAnswer.trimmed.isEmpty)
        }
        .padding(.top, Spacing.xs)
    }

    private func answerEditor(_ text: Binding<String>) -> some View {
        TextEditor(text: text)
            .font(TypeScale.body)
            .frame(minHeight: 60, maxHeight: 140)
            .scrollContentBackground(.hidden)
            .padding(Spacing.xs)
            .background(SemanticColor.surface, in: RoundedRectangle(cornerRadius: Radius.badge))
            .overlay(RoundedRectangle(cornerRadius: Radius.badge).strokeBorder(SemanticColor.separator))
    }

    // MARK: actions

    private var deleteTitle: String {
        pendingDelete.map { "Delete the answer to “\($0.question)”?" } ?? "Delete answer?"
    }

    private var deleteBinding: Binding<Bool> {
        Binding(get: { pendingDelete != nil }, set: { if !$0 { pendingDelete = nil } })
    }

    private func load() async {
        if answers.value == nil { answers = .loading }
        do {
            answers = .loaded(try await core.listAnswers())
        } catch {
            answers = .failed(AppError(error))
        }
    }

    private func add() async {
        do {
            _ = try await core.saveAnswer(id: nil, question: newQuestion.trimmed, answer: newAnswer.trimmed)
            newQuestion = ""
            newAnswer = ""
            error = nil
            await load()
        } catch {
            self.error = AppError(error)
        }
    }

    private func saveEdit(_ row: AnswerRow) async {
        do {
            _ = try await core.saveAnswer(id: row.id, question: draftQuestion.trimmed, answer: draftAnswer.trimmed)
            editingId = nil
            error = nil
            await load()
        } catch {
            self.error = AppError(error)
        }
    }

    private func delete(_ row: AnswerRow) async {
        pendingDelete = nil
        do {
            try await core.deleteAnswer(id: row.id)
            error = nil
            await load()
        } catch {
            self.error = AppError(error)
        }
    }
}

extension String {
    /// Whitespace and newlines trimmed (Profile views).
    fileprivate var trimmed: String { trimmingCharacters(in: .whitespacesAndNewlines) }
}

#Preview {
    ScrollView { SavedAnswersSection().padding() }
        .frame(width: 640, height: 520)
        .environment(\.core, PreviewCore())
}
