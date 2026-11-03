import SwiftUI
import WebKit

/// Talks to the CodeMirror editor in `Resources/DocumentEditor.html` (bridge described at the top of that file).
/// Commands sent before the page is ready are queued and replayed once it reports `ready`.
@MainActor
final class SourceEditorController {
    var onDirtyChange: ((Bool) -> Void)?
    var onCursorLine: ((Int) -> Void)?
    var onSaveShortcut: (() -> Void)?
    var onCompileShortcut: (() -> Void)?

    fileprivate weak var webView: WKWebView?
    private(set) var isReady = false
    private var pending: [(String, [String: Any])] = []
    /// The text last handed to `setText`, served by `currentText()` until the page is ready.
    private var lastSetText = ""

    func setText(_ text: String, latex: Bool) {
        lastSetText = text
        // Only the latest document matters: drop queued commands that referred to the previous one.
        if !isReady { pending.removeAll() }
        call("editor.setText(text, latex)", ["text": text, "latex": latex])
    }

    func markSaved(_ text: String) { call("editor.markSaved(text)", ["text": text]) }
    func setErrorLines(_ lines: [Int]) { call("editor.setErrorLines(lines)", ["lines": lines]) }
    func goToLine(_ line: Int) { call("editor.goToLine(line)", ["line": line]) }
    func focus() { call("editor.focus()", [:]) }

    /// Replace the first occurrence of `find`, as an undoable edit. Returns false when not found or not ready.
    func replaceFirst(_ find: String, with replacement: String) async -> Bool {
        guard isReady, let webView else { return false }
        let result = try? await webView.callAsyncJavaScript("return editor.replaceFirst(find, replacement)",
                                                           arguments: ["find": find, "replacement": replacement],
                                                           in: nil, contentWorld: .page)
        return (result as? Bool) ?? (result as? NSNumber)?.boolValue ?? false
    }

    /// The editor's current text.
    func currentText() async -> String {
        guard isReady, let webView else { return lastSetText }
        do {
            return try await webView.callAsyncJavaScript("return editor.getText()", arguments: [:], in: nil,
                                                         contentWorld: .page) as? String ?? lastSetText
        } catch {
            return lastSetText
        }
    }

    private func call(_ body: String, _ arguments: [String: Any]) {
        guard isReady, let webView else {
            pending.append((body, arguments))
            return
        }
        webView.callAsyncJavaScript(body, arguments: arguments, in: nil, in: .page) { result in
            if case let .failure(error) = result {
                FileHandle.standardError.write(Data("editor JS failed (\(body)): \(error)\n".utf8))
            }
        }
    }

    fileprivate func handle(_ message: [String: Any]) {
        switch message["type"] as? String {
        case "ready":
            isReady = true
            let queued = pending
            pending.removeAll()
            for (body, args) in queued { call(body, args) }
        case "dirty":
            onDirtyChange?(message["dirty"] as? Bool ?? false)
        case "cursor":
            if let line = (message["line"] as? NSNumber)?.intValue { onCursorLine?(line) }
        case "save":
            onSaveShortcut?()
        case "compile":
            onCompileShortcut?()
        default:
            break
        }
    }

    /// When the page is reloaded (web content process crash), commands queue again until the next `ready`.
    fileprivate func pageWillReload() { isReady = false }
}

/// CodeMirror 6 in a `WKWebView`, driven through a `SourceEditorController`.
struct SourceEditorView: NSViewRepresentable {
    let controller: SourceEditorController

    func makeCoordinator() -> Coordinator { Coordinator(controller: controller) }

    func makeNSView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.userContentController.add(WeakMessageHandler(context.coordinator), name: "editor")
        let webView = WKWebView(frame: .zero, configuration: config)
        webView.navigationDelegate = context.coordinator
        webView.setValue(false, forKey: "drawsBackground")
        webView.allowsMagnification = false
        controller.webView = webView
        if let url = Bundle.main.url(forResource: "DocumentEditor", withExtension: "html") {
            webView.loadFileURL(url, allowingReadAccessTo: url.deletingLastPathComponent())
        } else {
            webView.loadHTMLString("<p style='font:13px -apple-system;padding:12px'>DocumentEditor.html is missing "
                                   + "from the app bundle.</p>", baseURL: nil)
        }
        return webView
    }

    func updateNSView(_ nsView: WKWebView, context: Context) {
        controller.webView = nsView
    }

    static func dismantleNSView(_ nsView: WKWebView, coordinator: Coordinator) {
        nsView.configuration.userContentController.removeScriptMessageHandler(forName: "editor")
    }

    @MainActor
    final class Coordinator: NSObject, WKScriptMessageHandler, WKNavigationDelegate {
        let controller: SourceEditorController

        init(controller: SourceEditorController) {
            self.controller = controller
        }

        func userContentController(_ userContentController: WKUserContentController,
                                   didReceive message: WKScriptMessage) {
            guard let body = message.body as? [String: Any] else { return }
            controller.handle(body)
        }

        func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
            controller.pageWillReload()
            webView.reload()
        }

        func webView(_ webView: WKWebView, decidePolicyFor navigationAction: WKNavigationAction,
                     decisionHandler: @escaping @MainActor (WKNavigationActionPolicy) -> Void) {
            // Only the bundled page; links typed in the source never navigate the editor away.
            decisionHandler(navigationAction.request.url?.isFileURL == true ? .allow : .cancel)
        }
    }
}

/// Breaks the retain cycle `WKUserContentController` -> handler -> coordinator -> web view.
private final class WeakMessageHandler: NSObject, WKScriptMessageHandler {
    weak var target: (any WKScriptMessageHandler)?

    init(_ target: any WKScriptMessageHandler) {
        self.target = target
    }

    func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        target?.userContentController(userContentController, didReceive: message)
    }
}
