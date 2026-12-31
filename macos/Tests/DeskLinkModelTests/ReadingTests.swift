import XCTest

@testable import DeskLinkModel

/// Reading what the engine says, and writing what it is asked.
final class ReadingTests: XCTestCase {
    private func read<T: Decodable>(_ type: T.Type, _ text: String) throws -> T { try Wire.read(type, from: Data(text.utf8)) }

    /// A field the engine leaves out, or says is null, must not cost the whole message.
    func testWhatIsLeftOutIsEmpty() throws {
        let state = try read(DeskState.self, #"{"phones":"known","devices":[{"id":"a","name":"Pixel","shown":{"title":"Pix"},"blocked":null}],"tray":{"mark":"offline","words":"DeskLink"},"files_mark":null}"#)
        XCTAssertTrue(state.known)
        XCTAssertEqual(state.transfers, [])
        XCTAssertEqual(state.filesMark, "")
        XCTAssertFalse(state.devices[0].trusted)
        XCTAssertNil(state.devices[0].blocker("files"))
        XCTAssertNil(state.pairingCode)
    }

    /// Names are the engine's, with underscores; the keys of a table are words of their own and stay as they are.
    func testNamesAndTables() throws {
        let device = try read(Device.self, #"{"id":"a","device_type":"laptop","feature_transport_ready":true,"shown":{"title_accent":"9"},"blocked":{"hand-off":{"id":"x_y","title":"No","on_phone":true}},"media_status":{"title":"Song","is_playing":true,"volume":40,"controls":{"next":false}},"notifications":[{"id":"n","is_clearable":true,"request_reply_id":"r","shown":{"app":"Chat"}}]}"#)
        XCTAssertTrue(device.featureTransportReady && device.isComputer)
        XCTAssertEqual(device.shown.titleAccent, "9")
        XCTAssertEqual(device.blocker("hand-off")?.id, "x_y")
        XCTAssertEqual(device.mediaStatus?.volume, 40)
        XCTAssertEqual(device.mediaStatus?.controls?.next, false)
        XCTAssertNil(device.mediaStatus?.controls?.play)
        XCTAssertEqual(device.notifications[0].requestReplyId, "r")
    }

    func testAnswers() throws {
        XCTAssertEqual(try read(Answer<String>.self, #"{"ok":"yes"}"#).ok, "yes")
        XCTAssertEqual(try read(Answer<JSON>.self, #"{"error":"No device"}"#).error, "No device")
        XCTAssertNil(try read(Answer<JSON>.self, #"{"ok":null}"#).error)
        let look = try read(NoteLook.self, #"{"count":"3 words","lines":[{"kind":"todo","detail":1,"hidden":[[0,6]],"spans":[[6,9,"bold",null]]}]}"#)
        XCTAssertEqual(look.lines?[0].spans[0][2].string, "bold")
        XCTAssertEqual(look.lines?[0].hidden, [[0, 6]])
    }

    func testCommands() throws {
        XCTAssertEqual(Wire.command("Discover", []), "Discover")
        XCTAssertEqual(Wire.command("SendPing", ["a"]), ["SendPing": "a"])
        XCTAssertEqual(Wire.command("SendFile", ["a", "/b"]), ["SendFile": ["a", "/b"]])
        let sent = try JSONDecoder().decode(JSON.self, from: Wire.request("command", ["SetPeerPref": ["a", "Clipboard", true]]))
        XCTAssertEqual(sent["with"]?["SetPeerPref"]?[2]?.bool, true)
    }

    func testNumbersStayWhatTheyAre() throws {
        let read = try JSONDecoder().decode(JSON.self, from: Data(#"[1,true,1.5,9007199254740993,null]"#.utf8))
        XCTAssertEqual(read, [1, true, 1.5, 9_007_199_254_740_993, nil])
        XCTAssertEqual(read[0]?.number, 1)
        XCTAssertNil(read[1]?.int)
    }

    func testDeedsComeBackFromANotification() {
        let deed = Deed("reply", ["phone", 3, ["x_y": nil]])
        XCTAssertEqual(Deed(text: deed.text), deed)
        XCTAssertNil(Deed(text: "not one"))
    }

    func testMessages() throws {
        let message = try read(Message.self, #"{"id":"n","title":"Ana","body":"Hi","weight":"high","icon":{"app":"ab12"},"buttons":[{"label":"Mark as read","action":"act","args":["a"]}],"answer":{"action":"reply","args":["a"]}}"#)
        XCTAssertEqual(message.appIcon, "ab12")
        XCTAssertFalse(message.isQuiet)
        XCTAssertEqual(message.category, "reply\u{1f}Mark as read")
        let call = try read(Message.self, #"{"id":"c","title":"Ana","weight":"high","icon":"call","buttons":[]}"#)
        XCTAssertTrue(call.isCall)
        XCTAssertNotEqual(call.category, message.category)
    }

    func testTheLineUnderADevice() throws {
        XCTAssertEqual(try read(Shown.self, #"{"tone":"good","word":"Connected","short":"Wi-Fi"}"#).line, "Connected · Wi-Fi")
        XCTAssertEqual(try read(Shown.self, #"{"tone":"good","word":"Connected","short":"Wi-Fi · 80%"}"#).line, "Wi-Fi · 80%")
        XCTAssertEqual(try read(Shown.self, #"{"tone":"warn","word":"Can't reach","short":"Wi-Fi"}"#).line, "Can't reach")
    }
}
