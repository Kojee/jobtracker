import SwiftUI

/// Building blocks of the "Get started" page: a numbered section header, a panel, a checklist row.

/// Jump to another sidebar page: `@Environment(\.navigate) private var navigate`, then `navigate(.profile)`.
struct NavigateAction {
    var go: @MainActor (SidebarItem) -> Void = { _ in }

    @MainActor
    func callAsFunction(_ item: SidebarItem) { go(item) }
}

private struct NavigateKey: EnvironmentKey {
    static let defaultValue = NavigateAction()
}

extension EnvironmentValues {
    var navigate: NavigateAction {
        get { self[NavigateKey.self] }
        set { self[NavigateKey.self] = newValue }
    }
}

/// "1  Install the app                      Done"
struct GuideSectionHeader: View {
    let number: Int?
    let title: String
    var summary: String?
    var isDone = false

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Spacing.s) {
            if let number {
                Text("\(number)")
                    .font(TypeScale.badge)
                    .foregroundStyle(.white)
                    .frame(width: 20, height: 20)
                    .background(isDone ? SemanticColor.positive : SemanticColor.accent, in: Circle())
            }
            Text(title).font(TypeScale.section)
            Spacer(minLength: Spacing.s)
            if let summary {
                Text(summary)
                    .font(TypeScale.secondary)
                    .foregroundStyle(isDone ? SemanticColor.positive : SemanticColor.textSecondary)
            }
        }
        .accessibilityElement(children: .combine)
    }
}

/// The same surface as a Connect card, without a title.
struct GuidePanel<Content: View>: View {
    @ViewBuilder var content: () -> Content

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.m) {
            content()
        }
        .padding(Spacing.l)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(SemanticColor.surface, in: RoundedRectangle(cornerRadius: Radius.panel))
        .overlay(RoundedRectangle(cornerRadius: Radius.panel).strokeBorder(SemanticColor.separator.opacity(0.6)))
    }
}

/// One step: a status mark, the title, what to do, and the buttons that do it.
struct GuideRow<Actions: View>: View {
    let status: GuideStepStatus
    /// The step to do now: its mark and title stand out.
    var isNext = false
    var isOptional = false
    let title: String
    var detail: String?
    @ViewBuilder var actions: () -> Actions

    var body: some View {
        HStack(alignment: .top, spacing: Spacing.m) {
            mark
                .font(.system(size: 17))
                .frame(width: 20)
                .padding(.top, 1)
            VStack(alignment: .leading, spacing: Spacing.xs) {
                HStack(alignment: .firstTextBaseline, spacing: Spacing.s) {
                    Text(title)
                        .font(isNext ? TypeScale.body.weight(.semibold) : TypeScale.body)
                        .foregroundStyle(status == .done ? SemanticColor.textSecondary : SemanticColor.textPrimary)
                    if isOptional {
                        Text("Optional")
                            .font(TypeScale.badge)
                            .padding(.horizontal, Spacing.s - 2)
                            .padding(.vertical, Spacing.xxs)
                            .background(StatusTone.muted.background, in: RoundedRectangle(cornerRadius: Radius.badge))
                            .foregroundStyle(StatusTone.muted.foreground)
                    }
                }
                if let detail {
                    Text(detail)
                        .font(TypeScale.secondary)
                        .foregroundStyle(status == .attention ? SemanticColor.textPrimary : SemanticColor.textSecondary)
                        .fixedSize(horizontal: false, vertical: true)
                        .textSelection(.enabled)
                }
                if Actions.self != EmptyView.self {
                    HStack(spacing: Spacing.s) { actions() }
                        .controlSize(.small)
                        .padding(.top, Spacing.xxs)
                }
            }
            Spacer(minLength: 0)
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(title), \(accessibilityStatus)")
    }

    @ViewBuilder
    private var mark: some View {
        switch status {
        case .done:
            Image(systemName: "checkmark.circle.fill").foregroundStyle(SemanticColor.positive)
        case .attention:
            Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(SemanticColor.warning)
        case .todo:
            Image(systemName: isNext ? "arrow.right.circle.fill" : "circle")
                .foregroundStyle(isNext ? SemanticColor.accent : SemanticColor.textTertiary)
        }
    }

    private var accessibilityStatus: String {
        switch status {
        case .done: "done"
        case .attention: "needs attention"
        case .todo: isNext ? "next step" : "to do"
        }
    }
}

extension GuideRow where Actions == EmptyView {
    init(status: GuideStepStatus, isNext: Bool = false, isOptional: Bool = false, title: String,
         detail: String? = nil) {
        self.init(status: status, isNext: isNext, isOptional: isOptional, title: title, detail: detail,
                  actions: { EmptyView() })
    }
}

/// A line of secondary text with a leading symbol, for notes inside a panel.
struct GuideNote: View {
    let text: String
    var systemImage = "info.circle"
    var tint: Color = SemanticColor.textSecondary

    var body: some View {
        Label {
            Text(text)
                .fixedSize(horizontal: false, vertical: true)
                .textSelection(.enabled)
        } icon: {
            Image(systemName: systemImage).foregroundStyle(tint)
        }
        .font(TypeScale.secondary)
        .foregroundStyle(SemanticColor.textSecondary)
    }
}

#Preview {
    VStack(alignment: .leading, spacing: Spacing.l) {
        GuideSectionHeader(number: 3, title: "First run", summary: "2 of 7")
        GuidePanel {
            GuideRow(status: .done, title: "Upload your CV", detail: "base.tex uploaded.")
            GuideRow(status: .attention, title: "Run /profile in your agent",
                     detail: "The CV changed after the profile was written: run /profile again.") {
                CopyButton(text: "/profile", label: "Copy /profile")
            }
            GuideRow(status: .todo, isNext: true, title: "Write your preferences",
                     detail: "Free text: where you want to work, seniority, salary floor.") {
                Button("Open Profile") {}
            }
            GuideRow(status: .todo, isOptional: true, title: "Set scan filters")
            Divider()
            GuideNote(text: "The first time a CV is compiled, the app downloads about 55 MB of LaTeX packages.")
        }
    }
    .padding()
    .frame(width: 640)
}
