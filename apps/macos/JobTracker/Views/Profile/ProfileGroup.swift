import SwiftUI

/// A titled card grouping one part of the profile form.
struct ProfileGroup<Content: View, Accessory: View>: View {
    let title: String
    var subtitle: String?
    @ViewBuilder var content: Content
    @ViewBuilder var accessory: Accessory

    init(title: String, subtitle: String? = nil, @ViewBuilder content: () -> Content,
         @ViewBuilder accessory: () -> Accessory) {
        self.title = title
        self.subtitle = subtitle
        self.content = content()
        self.accessory = accessory()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.m) {
            HStack(alignment: .firstTextBaseline) {
                VStack(alignment: .leading, spacing: Spacing.xxs) {
                    Text(title).font(TypeScale.section)
                    if let subtitle {
                        Text(subtitle)
                            .font(TypeScale.caption)
                            .foregroundStyle(SemanticColor.textSecondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                Spacer(minLength: Spacing.s)
                accessory
            }
            content
        }
        .padding(Spacing.l)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(SemanticColor.surface, in: RoundedRectangle(cornerRadius: Radius.panel))
        .overlay(RoundedRectangle(cornerRadius: Radius.panel).strokeBorder(SemanticColor.separator.opacity(0.6)))
    }
}

extension ProfileGroup where Accessory == EmptyView {
    init(title: String, subtitle: String? = nil, @ViewBuilder content: () -> Content) {
        self.init(title: title, subtitle: subtitle, content: content, accessory: { EmptyView() })
    }
}

/// Multi-line text that saves when it loses focus or with the Save button, never per keystroke.
struct ProfileTextEditor: View {
    @Binding var text: String
    let saved: String
    var placeholder: String
    var minHeight: CGFloat = 100
    var monospaced = false
    let onCommit: () -> Void

    @FocusState private var focused: Bool

    private var isDirty: Bool { text != saved }

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.s) {
            ZStack(alignment: .topLeading) {
                TextEditor(text: $text)
                    .font(monospaced ? TypeScale.mono : TypeScale.body)
                    .scrollContentBackground(.hidden)
                    .focused($focused)
                if text.isEmpty {
                    Text(placeholder)
                        .font(monospaced ? TypeScale.mono : TypeScale.body)
                        .foregroundStyle(SemanticColor.textTertiary)
                        .padding(.leading, 5)
                        .allowsHitTesting(false)
                }
            }
            .frame(minHeight: minHeight, maxHeight: 360)
            .padding(Spacing.xs)
            .background(SemanticColor.background, in: RoundedRectangle(cornerRadius: Radius.badge))
            .overlay(RoundedRectangle(cornerRadius: Radius.badge)
                .strokeBorder(focused ? SemanticColor.accent.opacity(0.6) : SemanticColor.separator))
            HStack(spacing: Spacing.s) {
                Button("Save", action: onCommit)
                    .disabled(!isDirty)
                Button("Revert") { text = saved }
                    .disabled(!isDirty)
                if isDirty {
                    Text("Unsaved changes (saved when you leave the field)")
                        .font(TypeScale.caption)
                        .foregroundStyle(SemanticColor.textSecondary)
                }
            }
        }
        .onChange(of: focused) { _, isFocused in
            if !isFocused, isDirty { onCommit() }
        }
    }
}

#Preview {
    ProfileGroup(title: "Preferences", subtitle: "Free text, used by /match on top of the CV.") {
        ProfileTextEditor(text: .constant("Remote or London"), saved: "Remote", placeholder: "e.g. …",
                             onCommit: {})
    }
    .padding()
    .frame(width: 600)
}
