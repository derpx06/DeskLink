import XCTest

@testable import DeskLinkModel

final class TerminalFrameTests: XCTestCase {
    private func frame(_ text: String) throws -> TerminalFrame { try Wire.read(TerminalFrame.self, from: Data(text.utf8)) }

    func testAFrameChangesOnlyItsRows() throws {
        var screen = TerminalScreen()
        XCTAssertEqual(
            screen.take(
                try frame(
                    ##"{"rows":2,"cols":12,"changed":[[0,[[0,5,"ls /a",true,"#FF0000",null,true,false,false],[6,2,"漢",false,null,"#0000FF",false,false,true]]],[1,[]]],"cursor":[1,3,"bar"],"back":0,"above":7,"ended":null}"##)), [0, 1])
        XCTAssertEqual(screen.rows[0][0].ink, "#FF0000")
        XCTAssertNil(screen.rows[0][0].ground)
        XCTAssertEqual(screen.words(0), "ls /a 漢")
        XCTAssertEqual(screen.cursor?.shape, "bar")
        XCTAssertEqual(screen.word(row: 0, column: 4), 3...4)
        XCTAssertEqual(screen.word(row: 0, column: 7), 6...7)
        XCTAssertNil(screen.word(row: 0, column: 2))
        XCTAssertNil(screen.word(row: 5, column: 40))
        // Smaller now, and over; a cursor or a row outside of it does no harm.
        _ = screen.take(try frame(#"{"rows":1,"cols":12,"changed":[[4,[]]],"cursor":[3,0,"block"],"back":0,"above":0,"ended":{"title":"Over","words":"Done"}}"#))
        XCTAssertEqual(screen.words(0), "ls /a 漢")
        XCTAssertNil(screen.cursor)
        XCTAssertEqual(screen.ended?.title, "Over")
    }

    func testKeysHaveTheirNamesAndNumbers() {
        XCTAssertEqual(Keyboard.name(116), "PageUp")
        XCTAssertEqual(Keyboard.special(122), 21)
        XCTAssertEqual(Keyboard.special(111), 32)
        XCTAssertEqual(Keyboard.special(36), 12)
        XCTAssertNil(Keyboard.special(0))
        XCTAssertEqual(Keyboard.letter(8, typed: "с"), "c")
        XCTAssertEqual(Keyboard.letter(0, typed: "q"), "q")
    }

    func testPathsAreSafeInAShell() {
        XCTAssertEqual(shellWords(["/a/b.txt", "/My Files/it's $HOME"]), #"/a/b.txt '/My Files/it'\''s $HOME'"#)
    }

    func testAPointOnThePicture() {
        // 100 x 200 shown in 400 x 400: twice as large, with 100 beside it.
        let at = { (x: Double, y: Double) in onPicture(x: x, y: y, view: (400, 400), picture: (100, 200)) }
        XCTAssertNil(at(99, 10))
        XCTAssertEqual(at(100, 0)?.x, 0)
        XCTAssertEqual(at(300, 400)?.x, 99)
        XCTAssertEqual(at(300, 400)?.y, 199)
        XCTAssertNil(onPicture(x: 1, y: 1, view: (0, 0), picture: (100, 200)))
    }
}
