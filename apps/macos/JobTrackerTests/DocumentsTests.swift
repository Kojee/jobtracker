import XCTest
@testable import JobTracker

final class DocumentsLineDiffTests: XCTestCase {
    private func render(_ lines: [LineDiff.Line]) -> [String] {
        lines.map { line in
            switch line.kind {
            case .same: " \(line.text)"
            case .added: "+\(line.text)"
            case .removed: "-\(line.text)"
            }
        }
    }

    func testIdenticalTextsHaveNoChanges() {
        let diff = LineDiff.diff(old: "a\nb\nc\n", new: "a\nb\nc\n")
        XCTAssertEqual(render(diff), [" a", " b", " c"])
        XCTAssertEqual(LineDiff.stats(diff), LineDiff.Stats(added: 0, removed: 0))
    }

    func testChangedLineIsRemovedThenAdded() {
        let diff = LineDiff.diff(old: "a\nb\nc", new: "a\nB\nc")
        XCTAssertEqual(render(diff), [" a", "-b", "+B", " c"])
        XCTAssertEqual(LineDiff.stats(diff), LineDiff.Stats(added: 1, removed: 1))
    }

    func testInsertionsAndDeletionsInTheMiddle() {
        let diff = LineDiff.diff(old: "1\n2\n3\n4\n5", new: "1\n3\n4\nx\n5")
        XCTAssertEqual(render(diff), [" 1", "-2", " 3", " 4", "+x", " 5"])
    }

    func testEmptySides() {
        XCTAssertEqual(render(LineDiff.diff(old: "", new: "a\nb")), ["+a", "+b"])
        XCTAssertEqual(render(LineDiff.diff(old: "a\nb\n", new: "")), ["-a", "-b"])
        XCTAssertEqual(LineDiff.diff(old: "", new: ""), [])
    }

    func testTrailingNewlineDoesNotCountAsALine() {
        XCTAssertEqual(LineDiff.lines(of: "a\nb\n"), ["a", "b"])
        XCTAssertEqual(LineDiff.lines(of: "a\n\nb"), ["a", "", "b"])
    }

    func testCollapseKeepsContextAroundChanges() {
        let old = (1...20).map(String.init).joined(separator: "\n")
        let new = old.replacingOccurrences(of: "\n10\n", with: "\nten\n")
        let rows = LineDiff.collapse(LineDiff.diff(old: old, new: new), context: 2)
        let rendered: [String] = rows.map { row in
            switch row {
            case let .gap(count): "…\(count)"
            case let .line(line): (line.kind == .same ? " " : line.kind == .added ? "+" : "-") + line.text
            }
        }
        XCTAssertEqual(rendered, ["…7", " 8", " 9", "-10", "+ten", " 11", " 12", "…8"])
    }

    func testShortUnchangedRunsAreNotCollapsed() {
        let rows = LineDiff.collapse(LineDiff.diff(old: "a\nb\nc\nd", new: "A\nb\nc\nD"), context: 3)
        XCTAssertFalse(rows.contains { if case .gap = $0 { return true } else { return false } })
    }

    func testLargeInputStaysCorrect() {
        let old = (0..<400).map { "line \($0)" }
        var new = old
        new.remove(at: 100)
        new.insert("inserted", at: 300)
        let diff = LineDiff.diff(old: old, new: new)
        XCTAssertEqual(LineDiff.stats(diff), LineDiff.Stats(added: 1, removed: 1))
        XCTAssertEqual(diff.filter { $0.kind != .removed }.map(\.text), new)
        XCTAssertEqual(diff.filter { $0.kind != .added }.map(\.text), old)
    }
}

final class DocumentsCompileErrorTests: XCTestCase {
    func testDecodesLinesAndNullLines() {
        let errors = CompileError.decodeList(
            #"[{"line": 12, "message": "Undefined control sequence."}, {"line": null, "message": "Emergency stop."}]"#)
        XCTAssertEqual(errors, [
            CompileError(line: 12, message: "Undefined control sequence."),
            CompileError(line: nil, message: "Emergency stop."),
        ])
        XCTAssertEqual(errors.map(\.label), ["line 12", "error"])
    }

    func testMissingLineKeyIsNil() {
        XCTAssertEqual(CompileError.decodeList(#"[{"message": "oops"}]"#), [CompileError(line: nil, message: "oops")])
    }

    func testEmptyOrMalformedGivesNoErrors() {
        XCTAssertEqual(CompileError.decodeList(""), [])
        XCTAssertEqual(CompileError.decodeList("[]"), [])
        XCTAssertEqual(CompileError.decodeList("not json"), [])
        XCTAssertEqual(CompileError.decodeList(#"{"line": 1}"#), [])
    }

    func testDocumentRowHelpers() {
        let doc = Fixtures.documentCvWithErrors
        XCTAssertTrue(doc.isCv)
        XCTAssertEqual(doc.errors.compactMap(\.line), [3])
        XCTAssertNil(doc.pdfURL)
        XCTAssertEqual(StatusStyle.document("error").tone, .negative)
        XCTAssertEqual(StatusStyle.document("ok").label, "Compiled")
        XCTAssertEqual(StatusStyle.document("never").label, "Not compiled")
        XCTAssertEqual(StatusStyle.document("ok", compiling: true).tone, .progress)
    }
}
