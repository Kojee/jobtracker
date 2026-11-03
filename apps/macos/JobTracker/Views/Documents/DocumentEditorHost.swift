import AppKit
import PDFKit
import SwiftUI
import WebKit

extension Notification.Name {
    /// Ask the app to open the document editor. `object` is the document id (`Int64` or `NSNumber`); the special
    /// value `0` opens the base CV. Observed by `DocumentEditorHost` once `install(core:)` ran.
    static let openDocument = Notification.Name("net.marcofilippozzi.jobtracker.openDocument")
}

extension CoreProviding {
    /// Open (or bring to front) the editor window of a document. The hook for other views:
    /// `core.openDocumentEditor(id)`, e.g. `PositionDrawer(onOpenDocument: { core.openDocumentEditor($0) })`.
    func openDocumentEditor(_ documentId: Int64) {
        DocumentEditorHost.shared.open(documentId: documentId, core: self)
    }
}

/// Opens each document in its own AppKit window hosting `DocumentEditorView` (one window per document), and asks
/// about unsaved edits before a window closes or the app quits.
///
/// Shell wiring (optional; `core.openDocumentEditor(id)` works without it):
/// - `DocumentEditorHost.shared.install(core: client)` after the core opened: observes `.openDocument` and handles
///   the debug launch variables below;
/// - `applicationShouldTerminate` → `DocumentEditorHost.shared.shouldTerminate()` to ask about unsaved edits on ⌘Q.
///
/// Debug launch variables (like `DebugLaunchOptions`):
/// - `JOBTRACKER_OPEN_DOCUMENT=<id>|base` opens that document at launch;
/// - `JOBTRACKER_DOCUMENT_SELFTEST=<find>=><replacement>` edits the source, saves (snapshot `<file>-saved.png`),
///   opens the revisions with the previous one selected (snapshot `<file>-revisions.png`), then quits as below;
/// - `JOBTRACKER_DOCUMENT_SNAPSHOT=<file.png>` renders the editor window into that PNG after
///   `JOBTRACKER_DOCUMENT_SNAPSHOT_DELAY` seconds (default 5); `JOBTRACKER_SNAPSHOT_QUIT=1` quits afterwards.
@MainActor
final class DocumentEditorHost: NSObject, NSWindowDelegate {
    static let shared = DocumentEditorHost()

    private struct Entry {
        let window: NSWindow
        let model: DocumentEditorModel
    }

    private var entries: [Int64: Entry] = [:]
    private weak var core: (any CoreProviding)?
    private var observer: NSObjectProtocol?
    /// Windows whose close was confirmed (saved or discarded); `windowShouldClose` lets them go.
    private var confirmedClose: Set<ObjectIdentifier> = []

    var openDocumentIds: [Int64] { Array(entries.keys) }

    // MARK: opening

    func install(core: any CoreProviding) {
        self.core = core
        if observer == nil {
            observer = NotificationCenter.default.addObserver(forName: .openDocument, object: nil, queue: .main) {
                [weak self] note in
                let id = (note.object as? Int64) ?? (note.object as? NSNumber)?.int64Value
                MainActor.assumeIsolated {
                    guard let self, let id else { return }
                    self.openFromNotification(id)
                }
            }
        }
        handleLaunchOptions()
    }

    func open(documentId: Int64, core: any CoreProviding) {
        self.core = core
        if let entry = entries[documentId] {
            entry.window.makeKeyAndOrderFront(nil)
            return
        }
        let model = DocumentEditorModel(documentId: documentId)
        let root = DocumentEditorView(model: model)
            .environment(\.core, core)
            .frame(minWidth: 820, minHeight: 480)
        let hosting = NSHostingController(rootView: root)
        hosting.sceneBridgingOptions = [.title]
        let window = NSWindow(contentViewController: hosting)
        window.styleMask = [.titled, .closable, .miniaturizable, .resizable]
        window.title = "Document"
        window.isReleasedWhenClosed = false
        window.tabbingMode = .preferred
        window.delegate = self
        window.setContentSize(NSSize(width: 1400, height: 880))
        window.setFrameAutosaveName("DocumentEditorWindow")
        if !window.setFrameUsingName("DocumentEditorWindow") { window.center() }
        model.onDirtyChange = { [weak window] dirty in window?.isDocumentEdited = dirty }
        entries[documentId] = Entry(window: window, model: model)
        window.makeKeyAndOrderFront(nil)
    }

    private func openFromNotification(_ id: Int64) {
        guard let core else { return }
        if id != 0 {
            open(documentId: id, core: core)
            return
        }
        Task {
            do {
                if let base = try await core.baseCv() { open(documentId: base.id, core: core) }
            } catch {
                core.report(error)
            }
        }
    }

    // MARK: closing

    func windowShouldClose(_ sender: NSWindow) -> Bool {
        guard let (id, entry) = entries.first(where: { $0.value.window === sender }) else { return true }
        if confirmedClose.contains(ObjectIdentifier(sender)) || !entry.model.isDirty { return true }
        Task {
            guard await entry.model.confirmClose(), entries[id] != nil else { return }
            confirmedClose.insert(ObjectIdentifier(sender))
            sender.performClose(nil)
        }
        return false
    }

    func windowWillClose(_ notification: Notification) {
        guard let window = notification.object as? NSWindow else { return }
        confirmedClose.remove(ObjectIdentifier(window))
        entries = entries.filter { $0.value.window !== window }
    }

    /// For `NSApplicationDelegate.applicationShouldTerminate`: asks about each editor with unsaved edits.
    func shouldTerminate() -> NSApplication.TerminateReply {
        let dirty = entries.values.filter { $0.model.isDirty }
        guard !dirty.isEmpty else { return .terminateNow }
        Task {
            for entry in dirty {
                entry.window.makeKeyAndOrderFront(nil)
                guard await entry.model.confirmClose() else {
                    NSApp.reply(toApplicationShouldTerminate: false)
                    return
                }
            }
            NSApp.reply(toApplicationShouldTerminate: true)
        }
        return .terminateLater
    }

    // MARK: debug launch options

    private func handleLaunchOptions() {
        let env = ProcessInfo.processInfo.environment
        guard let value = env["JOBTRACKER_OPEN_DOCUMENT"], !value.isEmpty else { return }
        openFromNotification(value == "base" ? 0 : Int64(value) ?? -1)
        guard let path = env["JOBTRACKER_DOCUMENT_SNAPSHOT"], !path.isEmpty else { return }
        let delay = env["JOBTRACKER_DOCUMENT_SNAPSHOT_DELAY"].flatMap(Double.init) ?? 5
        let quit = env["JOBTRACKER_SNAPSHOT_QUIT"] == "1"
        let selftest = env["JOBTRACKER_DOCUMENT_SELFTEST"]?.components(separatedBy: "=>")
        Task {
            try? await Task.sleep(for: .seconds(delay))
            let base = (path as NSString).expandingTildeInPath
            await snapshot(to: base)
            if let selftest, selftest.count == 2, let entry = entries.values.first {
                await runSelfTest(entry.model, find: selftest[0], replacement: selftest[1], snapshotBase: base)
            }
            if quit { NSApp.terminate(nil) }
        }
    }

    private func snapshot(to path: String) async {
        let ok = await snapshotFrontEditor(to: URL(fileURLWithPath: path))
        FileHandle.standardError.write(Data("document snapshot \(ok ? "written to" : "FAILED for") \(path)\n".utf8))
    }

    private func runSelfTest(_ model: DocumentEditorModel, find: String, replacement: String,
                             snapshotBase: String) async {
        let log = { (s: String) in FileHandle.standardError.write(Data("selftest: \(s)\n".utf8)) }
        let stem = (snapshotBase as NSString).deletingPathExtension
        let before = model.pdfReloadToken
        let edited = await model.editor.replaceFirst(find, with: replacement)
        try? await Task.sleep(for: .milliseconds(400))
        log("edited=\(edited) dirty=\(model.isDirty)")
        model.note = "selftest edit"
        await model.save()
        log("saved status=\(model.document?.status ?? "-") pages=\(model.document?.pageCount ?? 0) "
            + "pdfReloaded=\(model.pdfReloadToken > before) dirty=\(model.isDirty) error=\(model.actionError?.message ?? "none")")
        try? await Task.sleep(for: .seconds(1.5))
        await snapshot(to: stem + "-saved.png")
        model.showRevisions = true
        await model.loadRevisions()
        log("revisions=\(model.revisions.count) newest=\(model.revisions.first?.note ?? "-")")
        if model.revisions.count > 1 {
            await model.select(revisionId: model.revisions[1].id)
            log("diff +\(LineDiff.stats(model.diffLines).added) -\(LineDiff.stats(model.diffLines).removed)")
        }
        try? await Task.sleep(for: .seconds(1))
        await snapshot(to: stem + "-revisions.png")
    }

    /// Renders the front editor window, compositing the web view (which `cacheDisplay` leaves blank) from
    /// `WKWebView.takeSnapshot`.
    private func snapshotFrontEditor(to url: URL) async -> Bool {
        guard let window = entries.values.map(\.window).first(where: \.isVisible),
              let root = window.contentView?.superview ?? window.contentView,
              let rep = root.bitmapImageRepForCachingDisplay(in: root.bounds) else { return false }
        root.cacheDisplay(in: root.bounds, to: rep)
        let image = NSImage(size: root.bounds.size)
        image.addRepresentation(rep)
        for webView in Self.webViews(in: root) {
            guard let shot = try? await webView.takeSnapshot(configuration: nil) else { continue }
            let frame = webView.convert(webView.bounds, to: root)
            let rect = root.isFlipped ? Self.flip(frame, in: root) : frame
            image.lockFocus()
            shot.draw(in: rect)
            image.unlockFocus()
        }
        // PDFKit draws its pages in tiled layers that `cacheDisplay` misses too: draw the visible pages ourselves.
        for pdfView in Self.subviews(of: PDFView.self, in: root) {
            image.lockFocus()
            if let context = NSGraphicsContext.current?.cgContext {
                let clip = pdfView.convert(pdfView.bounds, to: root)
                context.saveGState()
                context.clip(to: root.isFlipped ? Self.flip(clip, in: root) : clip)
                for page in pdfView.visiblePages {
                    let box = page.bounds(for: .mediaBox)
                    var rect = pdfView.convert(pdfView.convert(box, from: page), to: root)
                    if root.isFlipped { rect = Self.flip(rect, in: root) }
                    context.saveGState()
                    context.setFillColor(NSColor.white.cgColor)
                    context.fill(rect)
                    context.translateBy(x: rect.minX, y: rect.minY)
                    context.scaleBy(x: rect.width / box.width, y: rect.height / box.height)
                    page.draw(with: .mediaBox, to: context)
                    context.restoreGState()
                }
                context.restoreGState()
            }
            image.unlockFocus()
        }
        guard let tiff = image.tiffRepresentation, let bitmap = NSBitmapImageRep(data: tiff),
              let png = bitmap.representation(using: .png, properties: [:]) else { return false }
        return (try? png.write(to: url)) != nil
    }

    private static func webViews(in view: NSView) -> [WKWebView] { subviews(of: WKWebView.self, in: view) }

    private static func subviews<T: NSView>(of type: T.Type, in view: NSView) -> [T] {
        if let match = view as? T { return [match] }
        return view.subviews.flatMap { subviews(of: type, in: $0) }
    }

    private static func flip(_ rect: NSRect, in view: NSView) -> NSRect {
        NSRect(x: rect.minX, y: view.bounds.height - rect.maxY, width: rect.width, height: rect.height)
    }
}
