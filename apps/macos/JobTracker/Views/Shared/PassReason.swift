import SwiftUI

/// Why the user passed on a position (status Not interested). Free text, started from quick picks; /match reads it
/// so positions like the ones turned down score lower.
enum PassReason {
    static let quickPicks = ["Location", "Company", "Role type", "Seniority", "Stack", "Salary"]

    /// The comma-separated picks at the start of `text` (the part before any ": " detail).
    static func picks(in text: String) -> [String] {
        let head = text.components(separatedBy: ": ").first ?? ""
        return head.split(separator: ",")
            .map { $0.trimmingCharacters(in: .whitespaces) }
            .filter { quickPicks.contains($0) }
    }

    /// `text` with `pick` added to or removed from the leading picks, keeping whatever detail follows them.
    static func toggling(_ pick: String, in text: String) -> String {
        let trimmed = text.trimmingCharacters(in: .whitespaces)
        var picks = picks(in: trimmed)
        let detail: String
        if picks.isEmpty {
            detail = trimmed
        } else if let range = trimmed.range(of: ": ") {
            detail = String(trimmed[range.upperBound...])
        } else {
            detail = ""
        }
        if let i = picks.firstIndex(of: pick) { picks.remove(at: i) } else { picks.append(pick) }
        let ordered = quickPicks.filter(picks.contains)
        switch (ordered.isEmpty, detail.isEmpty) {
        case (true, _): return detail
        case (false, true): return ordered.joined(separator: ", ")
        case (false, false): return ordered.joined(separator: ", ") + ": " + detail
        }
    }
}

/// Quick-pick chips over a text field for the reason.
struct PassReasonField: View {
    @Binding var text: String
    var onSubmit: () -> Void = {}

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.s) {
            FlowLayout(spacing: Spacing.xs) {
                let picked = PassReason.picks(in: text)
                ForEach(PassReason.quickPicks, id: \.self) { pick in
                    Toggle(pick, isOn: Binding(get: { picked.contains(pick) },
                                               set: { _ in text = PassReason.toggling(pick, in: text) }))
                        .toggleStyle(.button)
                        .controlSize(.small)
                }
            }
            TextField("Why not? e.g. France-only remote", text: $text, axis: .vertical)
                .textFieldStyle(.roundedBorder)
                .lineLimit(1...3)
                .onSubmit(onSubmit)
        }
    }
}

/// Asked when a position is marked Not interested outside the drawer (the Apply queue).
struct PassReasonSheet: View {
    let title: String
    var onDone: (_ reason: String?) -> Void

    @State private var text = ""
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.m) {
            Text("Not interested in \(title)?").font(TypeScale.section)
            Text("Saying why helps /match score positions like this one lower.")
                .font(TypeScale.secondary)
                .foregroundStyle(SemanticColor.textSecondary)
            PassReasonField(text: $text, onSubmit: save)
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }
                    .keyboardShortcut(.cancelAction)
                Button("Skip") { finish(nil) }
                Button("Not interested") { save() }
                    .keyboardShortcut(.defaultAction)
            }
        }
        .padding(Spacing.l)
        .frame(width: 420)
    }

    private func save() {
        let reason = text.trimmingCharacters(in: .whitespacesAndNewlines)
        finish(reason.isEmpty ? nil : reason)
    }

    private func finish(_ reason: String?) {
        onDone(reason)
        dismiss()
    }
}
