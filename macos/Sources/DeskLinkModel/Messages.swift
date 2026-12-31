import Foundation

/// What is asked before something that cannot be taken back lightly.
public struct Question: Decodable, Equatable, Sendable {
    public let id: String?
    public let title: String
    public let words: String
    public let yes: String
    public let no: String?
    public let deed: Deed?
    public let refusal: Deed?

    public init(_ title: String, _ words: String, yes: String) {
        (self.title, self.words, self.yes) = (title, words, yes)
        (id, no, deed, refusal) = (nil, nil, nil, nil)
    }
}

/// What a press does: a name the engine knows, and what it is about.
public struct Deed: Codable, Equatable, Sendable {
    public let action: String
    public let args: [JSON]

    public init(_ action: String, _ args: [JSON] = []) { (self.action, self.args) = (action, args) }

    public func json(typed: String? = nil) -> JSON { ["action": .string(action), "args": .array(args), "typed": JSON(typed)] }
    /// As it is kept with a notification: macOS keeps strings, numbers and lists only.
    public var text: String { (try? Wire.write(json())).flatMap { String(bytes: $0, encoding: .utf8) } ?? "" }
    public init?(text: String) {
        guard let read = try? Wire.read(Deed.self, from: Data(text.utf8)) else { return nil }
        self = read
    }
}

public struct MessageButton: Decodable, Equatable, Sendable {
    public let label: String
    public let action: String
    public let args: [JSON]
    public var deed: Deed { Deed(action, args) }
    public init(_ label: String, _ deed: Deed) { (self.label, action, args) = (label, deed.action, deed.args) }
}

/// Something DeskLink says outside its window (the engine's `present::messages`).
public struct Message: Decodable, Equatable, Sendable {
    public let id: String
    public let title: String
    public let body: String
    public let weight: String
    public let icon: JSON?
    public let buttons: [MessageButton]
    public let click: Deed?
    public let answer: Deed?

    /// DeskLink's own words; a press shows the window.
    public init(id: String, _ words: String) {
        (self.id, title, body, weight) = (id, "DeskLink", words, "normal")
        (icon, buttons, click, answer) = (nil, [], Deed("show-window"), nil)
    }

    /// The icon of an app on the device, by its hash.
    public var appIcon: String? { icon?["app"]?.string }
    public var isCall: Bool { icon?.string == "call" }
    /// There to be looked up, without popping up.
    public var isQuiet: Bool { weight == "low" }

    /// Notifications with the same buttons share one set of them, by this name: macOS wants them named beforehand.
    public var category: String { ([answer == nil ? "" : "reply"] + buttons.map(\.label)).joined(separator: "\u{1f}") }
}

/// A newer DeskLink with every word about it, and how this copy is updated.
public struct Offer: Decodable, Equatable, Identifiable, Sendable {
    public let asked: Bool
    public let required: Bool
    public let version: String
    public let title: String
    public let from: String
    public let to: String
    public let spoken: String
    public let body: String?
    public let installedWith: String
    public let notes: [OfferNote]
    public let how: String
    public let later: String
    public let skip: String
    public let done: String
    public let run: String?
    public let command: String?
    public let commandNote: String?
    public let copy: String
    public let copied: String
    public let text: String?
    public let lag: String?
    public let promise: String
    public let page: String
    public let pageButton: String
    public var id: String { version }
}

public struct OfferNote: Decodable, Equatable, Sendable {
    public let icon: String
    public let title: String
    public let detail: String?
}

/// What "Find anything" finds. `opening` goes back with the row that is chosen: a newer list has another.
public struct Found: Decodable, Equatable, Sendable {
    public let opening: Int
    public let scope: String
    public let count: String
    public let nothing: [String]?
    public let groups: [FoundGroup]
    public var rows: [FoundRow] { groups.flatMap(\.rows) }
}

public struct FoundGroup: Decodable, Equatable, Sendable {
    public let title: String
    public let rows: [FoundRow]
}

/// `blocked`: it cannot be done now, and choosing it tells why.
public struct FoundRow: Decodable, Equatable, Identifiable, Sendable {
    public let at: Int
    public let title: [FoundPart]
    public let line: [FoundPart]
    public let icon: String
    public let action: Bool
    public let keys: String?
    public let blocked: Bool
    public var id: Int { at }
}

/// A piece of a result's words, and whether it is what was typed.
public struct FoundPart: Decodable, Equatable, Sendable {
    public let text: String
    public let hit: Bool
}

/// The words of the dialog that sends a link, and whether what is typed is one.
public struct LinkWords: Decodable, Equatable, Sendable {
    public let title: String
    public let words: String
    public let hint: String
    public let ready: Bool
}

/// "Get started": what DeskLink does, a card for each.
public struct Guide: Decodable, Equatable, Sendable {
    public let title: String
    public let line: String
    public let cards: [GuideCard]
}

/// `notNow`: why it cannot be used now; its buttons are then what mends that.
public struct GuideCard: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let icon: String
    public let title: String
    public let how: String
    public let notNow: String?
    public let buttons: [String]
}
