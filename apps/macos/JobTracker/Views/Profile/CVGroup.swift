import AppKit
import SwiftUI
import UniformTypeIdentifiers

/// CV file, upload, base CV editor entry point, extraction status and the structured profile.
struct CVGroup: View {
    let profile: ProfileRow
    let isUploading: Bool
    let isOpeningEditor: Bool
    let onUpload: (URL) -> Void
    let onOpenEditor: () -> Void

    @State private var showStructured = false

    static let allowedExtensions = ["tex", "pdf", "txt", "docx"]

    var body: some View {
        ProfileGroup(title: "CV",
                     subtitle: "The base CV is the starting point for every tailored CV; editing it does not change "
                         + "CVs already tailored.") {
            VStack(alignment: .leading, spacing: Spacing.m) {
                fileLine
                HStack(spacing: Spacing.s) {
                    Button("Upload CV…", action: chooseFile)
                        .disabled(isUploading)
                    Button("Open base CV editor", action: onOpenEditor)
                        .disabled(isOpeningEditor)
                    if isUploading || isOpeningEditor { ProgressView().controlSize(.small) }
                }
                Text("Accepts .tex, .pdf, .txt or .docx. A .tex file also becomes the editable base CV.")
                    .font(TypeScale.caption)
                    .foregroundStyle(SemanticColor.textSecondary)
                extractionBanner
                DisclosureGroup(isExpanded: $showStructured) {
                    StructuredProfileView(dataJson: profile.dataJson)
                        .padding(.top, Spacing.s)
                } label: {
                    Text(structuredLabel).font(TypeScale.secondary.weight(.medium))
                }
            }
        }
    }

    private var fileLine: some View {
        Group {
            if profile.cvFile.isEmpty {
                Text("No CV uploaded yet.").foregroundStyle(SemanticColor.textSecondary)
            } else {
                HStack(alignment: .firstTextBaseline, spacing: Spacing.s) {
                    Image(systemName: "doc.text").foregroundStyle(SemanticColor.textSecondary)
                    Text(fileName).font(TypeScale.body.weight(.medium)).textSelection(.enabled)
                    Text(fileDetails).font(TypeScale.secondary).foregroundStyle(SemanticColor.textSecondary)
                }
            }
        }
    }

    /// "base.tex" from "cv/base.tex".
    private var fileName: String {
        profile.cvFile.split(separator: "/").last.map(String.init) ?? profile.cvFile
    }

    private var fileDetails: String {
        var parts = ["uploaded " + DateFormatting.shortDateTime(profile.cvUploadedAt)]
        if !profile.cvText.isEmpty { parts.append(String(profile.cvText.count) + " characters extracted") }
        return parts.joined(separator: " · ")
    }

    private var structuredLabel: String {
        var label = "Structured profile (v" + String(profile.version) + ")"
        if let extracted = profile.profileExtractedAt {
            label += ", extracted " + DateFormatting.shortDateTime(extracted)
        }
        return label
    }

    @ViewBuilder
    private var extractionBanner: some View {
        if profile.needsExtraction || profile.cvFile.isEmpty {
            HStack(alignment: .firstTextBaseline, spacing: Spacing.s) {
                Image(systemName: "sparkles").foregroundStyle(SemanticColor.warning)
                Text(profile.cvFile.isEmpty
                     ? "Upload a CV, then run /profile in your agent to build the structured profile."
                     : "The CV changed since the last extraction. Run /profile in your agent to rebuild the "
                         + "structured profile.")
                    .font(TypeScale.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(Spacing.m)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(SemanticColor.warning.opacity(0.12), in: RoundedRectangle(cornerRadius: Radius.card))
            .overlay(RoundedRectangle(cornerRadius: Radius.card).strokeBorder(SemanticColor.warning.opacity(0.35)))
            .accessibilityIdentifier("profile-needs-extraction")
        }
    }

    private func chooseFile() {
        let panel = NSOpenPanel()
        panel.title = "Upload CV"
        panel.prompt = "Upload"
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        panel.allowedContentTypes = Self.allowedExtensions.compactMap { UTType(filenameExtension: $0) }
        panel.begin { response in
            guard response == .OK, let url = panel.url else { return }
            onUpload(url)
        }
    }
}

/// Stand-in for the document editor (package 19) until it lands.
struct ProfileDocumentPlaceholder: View {
    let document: DocumentRow
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.m) {
            Text("Base CV").font(TypeScale.pageTitle)
            Text("Document " + String(document.id) + " · " + String(document.source.count) + " characters · status "
                 + document.status)
                .font(TypeScale.secondary)
                .foregroundStyle(SemanticColor.textSecondary)
            Text("The CV editor is not available yet.")
            HStack {
                Spacer()
                Button("Close") { dismiss() }.keyboardShortcut(.defaultAction)
            }
        }
        .padding(Spacing.xl)
        .frame(width: 420)
    }
}

#Preview {
    ScrollView {
        CVGroup(profile: Fixtures.filledProfile, isUploading: false, isOpeningEditor: false, onUpload: { _ in },
                onOpenEditor: {})
            .padding()
    }
    .frame(width: 640, height: 400)
}
