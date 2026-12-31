import CDeskLink
import DeskLinkModel
import Foundation
import Observation

/// The engine's C functions. Nothing else in the app touches the library.
private enum Native {
    static let version: UInt32 = 1
    /// Gets every message, on the engine's own thread. Set once, before the engine starts.
    nonisolated(unsafe) static var said: ((Data) -> Void)?

    static func start(_ onSaid: @escaping (Data) -> Void) -> Bool {
        said = onSaid
        return desklink_start { text, length in
            guard let text else { return }
            Native.said?(Data(bytes: text, count: length))
        }
    }

    static func call(_ request: Data) -> Data {
        let answer = request.withUnsafeBytes { bytes in
            desklink_call(bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count)
        }
        guard let answer else { return Data(#"{"error":"DeskLink could not do that"}"#.utf8) }
        defer { desklink_free(answer) }
        return Data(bytes: answer, count: strlen(answer))
    }
}

/// The running engine as the screens see it. What there is to show is replaced whole, on the main thread.
@MainActor @Observable
final class Desk {
    private(set) var state = DeskState()
    /// It runs and answers.
    private(set) var running = false
    /// It has started, or has said why it does not.
    private(set) var begun = false
    /// The device a person chose, and the one the window is about without that.
    private var chosen: String?
    private var settled: String?
    @ObservationIgnored private var stopped = false
    /// Something that happened once: its name and what it carries.
    @ObservationIgnored var happened: @MainActor (String, JSON) -> Void = { _, _ in }
    /// Called after every new state, for what is not a view: notifications' badge, the media keys, the pairing question.
    @ObservationIgnored var followers: [@MainActor () -> Void] = []

    var paired: [Device] { state.devices.filter(\.trusted) }
    /// The device the window is about.
    var current: Device? { known(chosen) ?? known(settled) }
    func known(_ id: String?) -> Device? { id.flatMap { id in paired.first { $0.id == id } } }

    func choose(_ id: String) {
        chosen = id
        do { try Data(id.utf8).write(to: Desk.last) } catch { Log.write("The chosen device was not written down: \(error)") }
        tellFollowers()
    }

    /// Where the last chosen device is kept, beside the engine's own files.
    private static let last = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        .appending(path: "desklink/last-device")

    /// Without a choice the window stays with the device it is about for as long as that can be reached: another that
    /// connects meanwhile does not take its place.
    private func settle() {
        if known(settled)?.reached == true { return }
        settled = (paired.first(where: \.reached) ?? known(settled) ?? paired.first)?.id ?? settled
    }

    /// Beside the window: the first start reads the keys and every part of GStreamer, which can take a while.
    func start() async {
        chosen = (try? String(contentsOf: Desk.last, encoding: .utf8))?.trimmingCharacters(in: .whitespacesAndNewlines)
        guard desklink_version() == Native.version else {
            begun = true
            happened("error", ["words": "Some of DeskLink's files do not fit together. Install DeskLink again to mend it.", "lasting": true])
            return
        }
        running = await Task.detached {
            Native.start { data in DispatchQueue.main.async { MainActor.assumeIsolated { desk.take(data) } } }
        }.value
        begun = true
        if !running { Log.write("The engine did not start") }
    }

    /// Puts everything back. What the engine still says is not shown: the pages, and soon the window, are going.
    func stop() {
        stopped = true
        if running { desklink_stop() }
    }

    private func take(_ data: Data) {
        if stopped { return }
        do {
            if data.starts(with: Data(#"{"state":"#.utf8)) {
                struct Said: Decodable { let state: DeskState }
                state = try Wire.read(Said.self, from: data).state
                settle()
                tellFollowers()
            } else {
                for (what, value) in try JSONDecoder().decode(JSON.self, from: data).object ?? [:] { happened(what, value) }
            }
        } catch { Log.write("A message from the engine could not be read: \(error)") }
    }

    private func tellFollowers() { followers.forEach { $0() } }

    /// Asks the engine; throws its words when it cannot. Quick calls only: this is the window's thread.
    @discardableResult
    func call(_ name: String, _ with: JSON = .null) throws -> JSON {
        let answer = try JSONDecoder().decode(JSON.self, from: Native.call(Wire.request(name, with)))
        if let reason = answer["error"]?.string { throw EngineError(reason) }
        return answer["ok"] ?? .null
    }

    /// The same, read as one of the engine's shapes.
    func ask<T: Decodable>(_ type: T.Type, _ name: String, _ with: JSON = .null) throws -> T { try Desk.asked(type, name, with) }

    /// The same where the engine may answer with nothing: a note that is gone, a key that changes nothing.
    func maybe<T: Decodable>(_ type: T.Type, _ name: String, _ with: JSON = .null) throws -> T? {
        let answer = try call(name, with)
        return answer == .null ? nil : try answer.read(type)
    }

    /// The same for what takes a while: not on the window's thread.
    func later<T: Decodable & Sendable>(_ type: T.Type, _ name: String, _ with: JSON = .null) async throws -> T {
        try await Task.detached(priority: .userInitiated) { try Desk.asked(type, name, with) }.value
    }

    nonisolated static func asked<T: Decodable>(_ type: T.Type, _ name: String, _ with: JSON) throws -> T {
        let answer = try Wire.read(Answer<T>.self, from: Native.call(Wire.request(name, with)))
        // Done, with nothing to say about it.
        guard let ok = answer.ok ?? (answer.error == nil ? JSON.null as? T : nil) else { throw EngineError(answer.error ?? "DeskLink could not do that") }
        return ok
    }

    /// One of the engine's commands: `send("SendPing", id)`. That it could not be given is said.
    func send(_ command: String, _ with: JSON...) { attempt { try call("command", Wire.command(command, with)) } }

    /// Does it, or says why it could not. The answer, or nil.
    @discardableResult
    func attempt<T>(_ what: () throws -> T) -> T? {
        do { return try what() } catch {
            shell.say(error)
            return nil
        }
    }

    /// Looks for news now, after something was changed.
    func look() { attempt { try call("look") } }
}

/// The one engine of this process.
@MainActor let desk = Desk()

/// For whoever looks for a fault: Console shows it under DeskLink's name.
enum Log {
    static func write(_ words: String) { NSLog("%@", words) }
}
