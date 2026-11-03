import PDFKit
import SwiftUI

/// The compiled PDF. Reloads when `reloadToken` changes (the file is rewritten in place after every compile) and
/// keeps the page and the scroll position across reloads.
struct PDFPreviewView: NSViewRepresentable {
    let url: URL?
    /// Bumped by the editor after a save / compile / restore.
    let reloadToken: Int

    func makeCoordinator() -> Coordinator { Coordinator() }

    func makeNSView(context: Context) -> PDFView {
        let view = PDFView()
        view.autoScales = true
        view.displayMode = .singlePageContinuous
        view.displaysPageBreaks = true
        view.backgroundColor = .underPageBackgroundColor
        load(into: view, context: context)
        return view
    }

    func updateNSView(_ view: PDFView, context: Context) {
        if context.coordinator.loadedURL != url || context.coordinator.loadedToken != reloadToken {
            load(into: view, context: context)
        }
    }

    private func load(into view: PDFView, context: Context) {
        let coordinator = context.coordinator
        let sameFile = coordinator.loadedURL == url && view.document != nil
        // Where the reader was: the page and the point of that page at the top-left of the visible area.
        var restore: (page: Int, point: CGPoint, scale: CGFloat, autoScales: Bool)?
        if sameFile, let doc = view.document, let destination = view.currentDestination,
           let page = destination.page {
            restore = (doc.index(for: page), destination.point, view.scaleFactor, view.autoScales)
        }
        coordinator.loadedURL = url
        coordinator.loadedToken = reloadToken
        // Read the bytes: PDFDocument(url:) may serve a cached copy of a file rewritten at the same path.
        guard let url, let data = try? Data(contentsOf: url), let document = PDFDocument(data: data) else {
            view.document = nil
            return
        }
        view.document = document
        guard let restore, document.pageCount > 0 else { return }
        let page = document.page(at: min(restore.page, document.pageCount - 1))
        if !restore.autoScales {
            view.autoScales = false
            view.scaleFactor = restore.scale
        }
        if let page {
            // After layout, otherwise PDFView scrolls back to the top when it first sizes the document.
            DispatchQueue.main.async {
                view.go(to: PDFDestination(page: page, at: restore.point))
            }
        }
    }

    final class Coordinator {
        var loadedURL: URL?
        var loadedToken: Int?
    }
}

/// The preview pane: the PDF, a note when it is stale, or an empty state.
struct DocumentPreviewPane: View {
    let document: DocumentRow
    let reloadToken: Int

    var body: some View {
        VStack(spacing: 0) {
            if document.status == "error", document.pdfPath != nil {
                Label("Showing the last successful compile. Fix the errors and save to update.",
                      systemImage: "exclamationmark.triangle")
                    .font(TypeScale.caption)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, Spacing.m)
                    .padding(.vertical, Spacing.xs + 2)
                    .background(SemanticColor.warning.opacity(0.15))
            }
            if let url = document.pdfURL {
                PDFPreviewView(url: url, reloadToken: reloadToken)
            } else {
                EmptyState(title: "No PDF yet", systemImage: "doc.richtext",
                           message: document.status == "error"
                               ? "The document does not compile. Fix the errors listed below the source."
                               : "Save or compile (⌘B) to produce the PDF.")
            }
        }
    }
}
