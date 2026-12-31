import XCTest

@testable import DeskLinkModel

final class WordsTests: XCTestCase {
    func testClock() {
        XCTAssertEqual(Clock.words(ms: 0), "0:00")
        XCTAssertEqual(Clock.words(ms: 65_400), "1:05")
        XCTAssertEqual(Clock.words(ms: 3_665_000), "1:01:05")
        XCTAssertEqual(Clock.words(ms: -5), "0:00")
    }

    func testTheTimerOfACall() throws {
        let call = try Wire.read(Call.self, from: Data(#"{"lead":"On a call","since":1000000,"rest":" · Pixel"}"#.utf8))
        XCTAssertEqual(Clock.line(of: call, now: Date(timeIntervalSince1970: 1061)), "On a call · 1:01 · Pixel")
        // The device's clock is ahead: it starts at nothing, not below it.
        XCTAssertEqual(Clock.line(of: call, now: Date(timeIntervalSince1970: 990)), "On a call · 0:00 · Pixel")
    }

    func testNames() {
        XCTAssertEqual(named("Copy", "\n  hello \nthere"), "Copy: hello")
        XCTAssertEqual(named("Copy", " \n"), "Copy")
        XCTAssertEqual(named("Copy", String(repeating: "a", count: 90)).count, 66)
    }

    func testDockProgress() throws {
        let moving = try Wire.read([Transfer].self, from: Data(#"[{"id":"a","done":50,"total":100,"shown":{}},{"id":"b","done":0,"total":100,"shown":{}},{"id":"c","done":0,"total":0,"shown":{}},{"id":"d","total":900,"preparing":true,"shown":{}}]"#.utf8))
        XCTAssertEqual(Progress.words(moving), "25%")
        XCTAssertNil(Progress.words([]))
        XCTAssertNil(Progress.words([moving[2]]))
    }

    func testAPointInThePicture() throws {
        // A phone's picture in a wide window: bars at the sides.
        let fit = try XCTUnwrap(Fit(picture: (1080, 2400), in: (1000, 1200)))
        XCTAssertEqual(fit.scale, 0.5)
        XCTAssertEqual(fit.x, 230)
        XCTAssertTrue(fit.pixel(x: 230, y: 0)! == (0, 0))
        XCTAssertTrue(fit.pixel(x: 500, y: 600)! == (540, 1200))
        // The very edge is the last pixel, not one past it.
        XCTAssertTrue(fit.pixel(x: 770, y: 1200)! == (1079, 2399))
        XCTAssertNil(fit.pixel(x: 229, y: 10))
        XCTAssertNil(Fit(picture: (0, 10), in: (10, 10)))
        XCTAssertNil(Fit(picture: (10, 10), in: (0, 0)))
    }

    func testKeysOfACall() throws {
        let button = try Wire.read(CallButton.self, from: Data(#"{"action":"answer","keys":"A or Enter"}"#.utf8))
        XCTAssertTrue(button.takes("A") && button.takes("Enter"))
        XCTAssertFalse(button.takes("E") || button.takes(""))
    }

    func testColours() {
        XCTAssertEqual(RGBA("#3B47D1")?.alpha, 1)
        XCTAssertEqual(RGBA("#80FFFFFF")?.alpha, 128.0 / 255)
        XCTAssertNil(RGBA("red"))
        XCTAssertNil(RGBA("#12345"))
        XCTAssertEqual(RGBA.hex(0x3B / 255.0, 0x47 / 255.0, 0xD1 / 255.0), "#3B47D1")
        XCTAssertEqual(Tint.ink("orange"), .inkOrange)
        XCTAssertNil(Tint.ink("pink"))
        for tint in Tint.allCases { XCTAssertTrue(RGBA(tint.light) != nil && RGBA(tint.dark) != nil, tint.rawValue) }
    }

    func testGroups() {
        let groups = Grouped.by(["a1", "b1", "a2"]) { String($0.prefix(1)) }
        XCTAssertEqual(groups.map(\.title), ["a", "b"])
        XCTAssertEqual(groups[0].rows, ["a1", "a2"])
    }

    func testFourLetters() { XCTAssertEqual(fourCC("why?"), 0x7768_793F) }
}
