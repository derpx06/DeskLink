import Foundation
import XCTest

@testable import DeskLinkModel

final class NoteTextTests: XCTestCase {
    private func line(_ json: String) throws -> NoteLine { try Wire.read(NoteLine.self, from: Data(json.utf8)) }

    /// "Hi\n- **big** é😀\n---"
    private func note() throws -> NoteText {
        NoteText("Hi\n- **big** \u{e9}\u{1F600}\n---", [
            try line(#"{"kind":"text","prefix":0}"#),
            try line(#"{"kind":"bullet","prefix":2,"hidden":[[0,2],[2,4],[7,9]],"spans":[[4,7,"bold"]]}"#),
            try line(#"{"kind":"rule","prefix":0}"#),
        ])
    }

    func testRows() throws {
        let note = try note()
        XCTAssertEqual(note.rows.map(\.start), [0, 3, 17])
        XCTAssertEqual([0, 2, 3, 16, 17, 20].map(note.row), [0, 0, 1, 1, 2, 2])
        XCTAssertEqual(note.spans(at: 8).map(\.style), ["bold"])
        XCTAssertTrue(note.spans(at: 7).isEmpty)
        XCTAssertEqual(note.spans(at: 7, edges: true).count, 1)
        // Lines that do not fit the text are not used.
        XCTAssertTrue(NoteText("a\nb", note.lines).lines.isEmpty)
        XCTAssertEqual(NoteText("").rows.count, 1)
    }

    func testTheCaretIsNeverAmongTheMarks() throws {
        let note = try note()
        // Into the bullet's marks from the right: on to the end of the line before.
        XCTAssertEqual(note.seen(4, from: 5), 2)
        // From the left: over them.
        XCTAssertEqual(note.seen(3, from: 2), 5)
        XCTAssertEqual(note.seen(6, from: 5), 7)
        XCTAssertEqual(note.seen(6, from: 8), 5)
        XCTAssertEqual(note.seen(9, from: 8), 9)
    }

    func testALineOfMarksKeepsOne() throws {
        let note = try note()
        XCTAssertEqual(note.hidden(row: 2), [17..<19])
        XCTAssertEqual(note.hidden(row: 1), [3..<5, 5..<7, 10..<12])
        XCTAssertEqual(NoteText("- ", [try line(#"{"kind":"bullet","prefix":2,"hidden":[[0,2]]}"#)]).hidden(row: 0), [0..<1])
    }

    func testOnlyWhatChangedIsDrawnAgain() throws {
        let (one, two) = (NoteText("a\nb\nc"), NoteText("a\nx\ny\nc"))
        XCTAssertEqual(two.changed(since: one), 1..<3)
        XCTAssertEqual(one.changed(since: one), 3..<3)
        XCTAssertEqual(one.changed(since: NoteText("")), 0..<3)
        let cut = NoteText.difference("one two three", "one 2 three")
        XCTAssertEqual([cut.at, cut.length], [4, 3])
        XCTAssertEqual(cut.words, "2")
        // Two emoji with the same first half.
        XCTAssertEqual(NoteText.difference("\u{1F600}", "\u{1F601}").words, "\u{1F601}")
        XCTAssertEqual(NoteText.difference("aa", "aaa").words, "a")
    }

    func testFinding() {
        XCTAssertEqual(NoteText.places(of: "a", in: "A b\u{1F600} \u{e1}").map(\.location), [0, 6])
        XCTAssertTrue(NoteText.places(of: "", in: "abc").isEmpty)
    }
}
