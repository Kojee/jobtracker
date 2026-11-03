import AppKit
import SwiftUI

/// Building blocks of the Connect screen: a titled card, a copy button with feedback, a code block, a key/value row.

struct ConnectCard<Content: View, Accessory: View>: View {
    let title: String
    let systemImage: String
    var subtitle: String?
    @ViewBuilder var accessory: () -> Accessory
    @ViewBuilder var content: () -> Content

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.m) {
            HStack(alignment: .firstTextBaseline, spacing: Spacing.s) {
                Label(title, systemImage: systemImage).font(TypeScale.section)
                Spacer(minLength: Spacing.s)
                accessory()
            }
            if let subtitle {
                Text(subtitle)
                    .font(TypeScale.secondary)
                    .foregroundStyle(SemanticColor.textSecondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            content()
        }
        .padding(Spacing.l)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(SemanticColor.surface, in: RoundedRectangle(cornerRadius: Radius.panel))
        .overlay(RoundedRectangle(cornerRadius: Radius.panel).strokeBorder(SemanticColor.separator.opacity(0.6)))
    }
}

extension ConnectCard where Accessory == EmptyView {
    init(title: String, systemImage: String, subtitle: String? = nil, @ViewBuilder content: @escaping () -> Content) {
        self.init(title: title, systemImage: systemImage, subtitle: subtitle, accessory: { EmptyView() },
                  content: content)
    }
}

enum Pasteboard {
    @MainActor
    static func copy(_ text: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }
}

/// "Copy" that turns into "Copied" for a moment.
struct CopyButton: View {
    let text: String
    var label: String = "Copy"
    var help: String = "Copy to the clipboard"

    @State private var copied = false

    var body: some View {
        Button {
            Pasteboard.copy(text)
            copied = true
            Task {
                try? await Task.sleep(for: .seconds(1.5))
                copied = false
            }
        } label: {
            Label(copied ? "Copied" : label, systemImage: copied ? "checkmark" : "doc.on.doc")
        }
        .help(help)
        .disabled(text.isEmpty)
    }
}

/// Monospaced, selectable, scrollable code with a copy button in the corner.
struct CodeBlock: View {
    let code: String
    /// What the copy button puts on the clipboard (defaults to `code`; differs when `code` shows a masked token).
    var copyText: String?
    var caption: String?

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.xs) {
            if let caption {
                Text(caption).font(TypeScale.caption).foregroundStyle(SemanticColor.textSecondary)
            }
            ZStack(alignment: .topTrailing) {
                ScrollView(.horizontal) {
                    Text(code)
                        .font(TypeScale.monoSmall)
                        .textSelection(.enabled)
                        .fixedSize()
                        .padding(Spacing.m)
                        .padding(.trailing, 70)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                CopyButton(text: copyText ?? code)
                    .controlSize(.small)
                    .padding(Spacing.s)
            }
            .background(SemanticColor.background, in: RoundedRectangle(cornerRadius: Radius.card))
            .overlay(RoundedRectangle(cornerRadius: Radius.card).strokeBorder(SemanticColor.separator.opacity(0.6)))
        }
    }
}

/// "Label   value   [Copy]" on one line.
struct CopyableRow: View {
    let label: String
    let value: String
    var display: String?
    var copyLabel: String = "Copy"

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Spacing.m) {
            Text(label)
                .foregroundStyle(SemanticColor.textSecondary)
                .frame(width: ConnectLayout.labelWidth, alignment: .leading)
            Text(display ?? value)
                .font(TypeScale.mono)
                .textSelection(.enabled)
                .lineLimit(1)
                .truncationMode(.middle)
            Spacer(minLength: Spacing.s)
            CopyButton(text: value, label: copyLabel).controlSize(.small)
        }
    }
}

/// A numbered step: badge, title, optional detail, then content.
struct ConnectStep<Content: View>: View {
    let number: Int
    let title: String
    @ViewBuilder var content: () -> Content

    var body: some View {
        HStack(alignment: .top, spacing: Spacing.m) {
            Text("\(number)")
                .font(TypeScale.badge)
                .foregroundStyle(.white)
                .frame(width: 20, height: 20)
                .background(SemanticColor.accent, in: Circle())
            VStack(alignment: .leading, spacing: Spacing.s) {
                Text(title).fixedSize(horizontal: false, vertical: true)
                content()
            }
        }
    }
}

extension ConnectStep where Content == EmptyView {
    init(number: Int, title: String) {
        self.init(number: number, title: title, content: { EmptyView() })
    }
}

enum ConnectLayout {
    static let labelWidth: CGFloat = 110
    static let maxContentWidth: CGFloat = 860
}

#Preview {
    VStack(spacing: Spacing.l) {
        ConnectCard(title: "Example", systemImage: "gear", subtitle: "A card with a code block.") {
            CopyableRow(label: "URL", value: "http://127.0.0.1:47831")
            CodeBlock(code: ConnectSnippets.cursorJSON(port: 47831, token: "preview-token"), caption: "~/.cursor/mcp.json")
            ConnectStep(number: 1, title: "Do this first")
        }
    }
    .padding()
    .frame(width: 640)
}
