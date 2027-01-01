// The shapes behind the pages: files, photos, notes, clipboard, people, terminals, settings.

/// What came from and went to a device (the engine's `files`).
public struct History: Decodable, Equatable, Sendable {
    public let any: Bool
    public let filters: [HistoryFilter]
    public let empty: EmptyWords
    public let files: [HistoryFile]
}

public struct HistoryFilter: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let label: String
}

public struct HistoryFile: Decodable, Equatable, Identifiable, Sendable {
    public let ts: Int
    public let name: String
    public let path: String
    public let incoming: Bool
    public let here: Bool
    public let size: String
    public let when: String
    public let kind: String
    public let `extension`: String?

    public var id: String { "\(ts) \(incoming) \(path)" }
    public var badge: String { if let known = self.extension, (1...5).contains(known.count) { known } else { "FILE" } }
    public var line: String { here ? "\(size) · \(when)" : "Moved or deleted" }
    public var way: String { incoming ? "Received" : "Sent" }
    public var spoken: String { "\(name), \(way.lowercased()) \(when), \(here ? size : "moved or deleted")" }
}

/// What a device sent by itself; not `on`: it may no longer, and these are still kept.
public struct Photos: Decodable, Equatable, Sendable {
    public let on: Bool
    public let files: [HistoryFile]
}

/// What the Notes page shows of one view: cards, or to-dos, or reminders.
public struct NoteList: Decodable, Equatable, Sendable {
    public let views: [NoteView]
    public let view: String
    public let any: Bool
    public let elsewhere: Bool
    public let books: [Notebook]
    public let book: String
    public let tags: [String]
    public let tag: String?
    public let none: EmptyWords
    public let copies: NoteCopies
    public let cards: [NoteCard]
    public let tasks: [NoteTask]
    public let reminders: [NoteReminder]
    public var isEmpty: Bool { cards.isEmpty && tasks.isEmpty && reminders.isEmpty }
}

public struct NoteView: Decodable, Equatable, Sendable {
    public let key: String
    public let title: String
}

public struct Notebook: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let name: String
    public let paired: Bool
    public let notes: Int
}

public struct NoteCopies: Decodable, Equatable, Sendable {
    public let same: Int
    public let different: Int
}

public struct NoteChip: Decodable, Equatable, Sendable {
    public let words: String
    public let late: Bool
}

public struct NoteCard: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let title: String
    public let icon: String
    public let cover: String
    public let preview: String
    public let more: Bool
    public let pinned: Bool
    public let archived: Bool
    public let trashed: Bool
    public let when: String
    public let reminder: NoteChip?
    public let picture: String?

    public var headline: String { icon.isEmpty ? title : "\(icon) \(title)" }
    public var gist: String { preview.split(whereSeparator: \.isNewline).joined(separator: "  ") }
    public var spoken: String { [title, pinned ? "pinned" : "", reminder?.words ?? "", when].filter { !$0.isEmpty }.joined(separator: ", ") }
}

public struct NoteTask: Decodable, Equatable, Identifiable, Sendable {
    public let note: String
    public let line: Int
    public let done: Bool
    public let words: String
    public let from: String
    public var id: String { "\(note) \(line)" }
}

public struct NoteReminder: Decodable, Equatable, Sendable {
    public let note: String
    public let group: String?
    public let words: String
    public let from: String
    public let chip: NoteChip
}

/// A note as the editor opens it. `trash`: it is in the trash, and what that means.
public struct Note: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let title: String
    public let body: String
    public let modified: Int
    public let pinned: Bool
    public let archived: Bool
    public let trash: String?
    public let icon: String
    public let cover: String
    public let font: String
    public let wide: Bool
    public let small: Bool
    public let reminder: NoteChip?
    public let saved: String
    public let files: [NoteFile]
    public let filesLine: String?
    public let filesFailed: Bool
}

public struct NoteFile: Decodable, Equatable, Sendable {
    public let hash: String
    public let name: String
    public let image: Bool
    public let size: String
    public let here: Bool

    /// One the note names, and nothing more is known of.
    public init(hash: String, name: String, image: Bool) { (self.hash, self.name, self.image, size, here) = (hash, name, image, "", false) }
}

public struct NoteSaved: Decodable, Equatable, Sendable {
    public let modified: Int
    public let saved: String
}

public struct NoteAttached: Decodable, Equatable, Sendable {
    public let line: String
    public let fillingUp: Bool
}

public struct ReminderForm: Decodable, Equatable, Sendable {
    public let isSet: Bool
    public let reminder: Reminder
    public let repeats: [Choice]
    public let leads: [Lead]
    public let lengths: [Int]
    public let tomorrow: Int?
}

public struct Reminder: Decodable, Equatable, Sendable {
    public let at: Int
    public let kind: String
    public let text: String
    public let `repeat`: String
    public let lead: [Int]
    public let minutes: Int?
    public let place: String
}

public struct Choice: Decodable, Hashable, Sendable {
    public let key: String
    public let words: String
}

public struct Lead: Decodable, Hashable, Sendable {
    public let minutes: Int
    public let words: String
}

/// How a note's text is drawn, line by line; no lines when it is too long to style. Positions are UTF-16 units.
public struct NoteLook: Decodable, Equatable, Sendable {
    public let lines: [NoteLine]?
    public let count: String
    public let outline: [NoteHeading]?
}

/// One line. `hidden`: its Markdown marks, [from, to]. `spans`: [from, to, style, what it leads to].
public struct NoteLine: Decodable, Equatable, Sendable {
    public let kind: String
    public let detail: Int
    public let depth: Int
    public let number: String?
    public let prefix: Int
    public let hidden: [[Int]]
    public let spans: [[JSON]]
    public let file: String?
    public let image: Bool
    public let name: String?
}

public struct NoteHeading: Decodable, Equatable, Sendable {
    public let line: Int
    public let level: Int
    public let words: String
}

/// Replace `start..end` with `text`, then select `from..to`.
public struct NoteEdit: Decodable, Equatable, Sendable {
    public let start: Int
    public let end: Int
    public let text: String
    public let from: Int
    public let to: Int
}

public struct Completion: Decodable, Equatable, Sendable {
    public let kind: String
    public let id: String
    public let words: String
}

/// The clipboard as shared with the device, newest first.
public struct Clips: Decodable, Equatable, Sendable {
    public let on: Bool
    public let about: String
    public let unchecked: String?
    public let items: [Clip]
    public let none: EmptyWords
    public let step: Need?
}

public struct Clip: Decodable, Equatable, Sendable {
    public let text: String
    public let here: Bool
    public let line: String
}

public struct Snippet: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let label: String
    public let text: String
}

/// A device's contacts as they are listed. `noCall` and `noRefresh` say why not; nil when it can be done.
public struct ContactList: Decodable, Equatable, Sendable {
    public let total: Int
    public let line: String
    public let rows: [ContactRow]
    public let empty: String
    public let step: Need?
    public let answers: Int
    public let noRefresh: String?
    public let noCall: String?
}

/// One of them; the first of its letter carries it.
public struct ContactRow: Decodable, Equatable, Identifiable, Sendable {
    public let name: String
    public let under: String?
    public let number: String?
    public let letter: String?
    public let picture: ContactFace
    public var id: String { picture.uid }
    public var spoken: String { under.map { "\(name), \($0)" } ?? name }
}

/// Its photo is asked for by the uid. No initials: the name starts with no letter.
public struct ContactFace: Decodable, Equatable, Sendable {
    public let uid: String
    public let initials: String?
    public let slot: Int
    public let photo: Bool
}

public struct Contact: Decodable, Equatable, Sendable {
    public let name: String
    public let title: String
    public let titleAccent: String
    public let org: String?
    public let phones: [ContactPhone]
    public let emails: [String]
    public let note: String?
    public let picture: ContactFace
}

public struct ContactPhone: Decodable, Hashable, Sendable {
    public let kind: String
    public let number: String
}

/// What the dial pad offers: who matches what is typed, and the last numbers.
public struct DialPadOffer: Decodable, Equatable, Sendable {
    public let found: [DialMatch]
    public let recent: [String]
}

public struct DialMatch: Decodable, Hashable, Sendable {
    public let name: String
    public let number: String
}

public struct TerminalList: Decodable, Equatable, Sendable {
    public let noAccess: NoAccess?
    public let note: String
    public let folders: [String]
    public let sessions: [TerminalSession]
}

/// Why the device cannot open the terminals, and whether there is a switch for it.
public struct NoAccess: Decodable, Equatable, Sendable {
    public let title: String
    public let words: String
    public let canAllow: Bool
}

/// A shared terminal. `tint` is the ground of its picture, `label` what VoiceOver says of it.
public struct TerminalSession: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let label: String
    public let title: String
    public let tab: String
    public let origin: String
    public let state: String
    public let tone: String
    public let tint: String
    public let running: Bool
    public let lines: [[TerminalSpan]]
    public let size: String
    public let phoneSize: Bool
    public let foot: String
    public let shared: Bool
    public let on: [TerminalUser]
    public let `public`: Bool
    public let hint: String?
    public let facts: [[String]]
}

public struct TerminalSpan: Decodable, Equatable, Sendable {
    public let text: String
    public let color: String?
    public let bold: Bool
    public let italic: Bool
    public let underline: Bool
    public let dim: Bool
}

public struct TerminalUser: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let name: String
}

/// One of the settings' sections: its name, how it is now in a line, and its parts with their rows.
public struct SettingSection: Decodable, Equatable, Sendable {
    public let title: String
    public let line: String?
    public let parts: [SettingPart]
}

public struct SettingPart: Decodable, Equatable, Sendable {
    public let title: String
    public let line: String
    public let rows: [SettingRow]
}

/// `kind`: "switch", "open" (it leads somewhere), "button", "note", "step" (something is missing for it), "device",
/// "edge" (where a device sits) or "look".
public struct SettingRow: Decodable, Equatable, Sendable {
    public let key: String
    public let kind: String
    public let title: String
    public let line: String
    public let on: Bool
    public let blocked: Bool
    public let button: String?
    public let bad: Bool
    public let under: Bool
    public let deviceType: String?
    public let chip: String?
    public let step: Need?
    public let edges: [EdgeChoice]
}

public struct EdgeChoice: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let words: String
    public let on: Bool
}

/// How DeskLink looks, what there is to choose from, and the colours that are not as they are drawn.
public struct Appearance: Decodable, Equatable, Sendable {
    public let style: String
    public let serif: Bool
    public let compact: Bool
    public let custom: String?
    public let ownAccent: Bool
    public let themes: [ThemeChoice]
    public let swatches: [Swatch]
    public let light: [String: String]
    public let dark: [String: String]
}

public struct ThemeChoice: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let name: String
    public let on: Bool
    public let light: LookColours
    public let dark: LookColours
}

/// What a small picture of the window needs.
public struct LookColours: Decodable, Equatable, Sendable {
    public let ground: String
    public let side: String
    public let page: String
    public let text: String
    public let dim: String
    public let accent: String
}

public struct Swatch: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let name: String
    public let on: Bool
    public let light: String?
    public let dark: String?
}

public struct PasswordWords: Decodable, Equatable, Sendable {
    public let title: String
    public let words: String
    public let problem: String?
    public let ready: Bool
}

/// What connected and when, by day.
public struct Past: Decodable, Equatable, Sendable {
    public let days: [PastDay]
    public let older: Int
    public let empty: EmptyWords
}

public struct PastDay: Decodable, Equatable, Sendable {
    public let title: String
    public let rows: [PastRow]
}

public struct PastRow: Decodable, Equatable, Sendable {
    public let event: String
    public let title: String
    public let line: String
    public let time: String
    public let full: String
    public let bad: Bool
}

public struct Checks: Decodable, Equatable, Sendable {
    public let rows: [CheckRow]
    public let report: String
}

public struct CheckRow: Decodable, Equatable, Sendable {
    public let title: String
    public let line: String
    public let tech: String
    public let tone: String
}

public struct AboutWords: Decodable, Equatable, Sendable {
    public let version: String
    public let by: String
    public let profile: String
    public let copyright: String
    public let website: String
    public let repo: String
    public let contribute: String
    public let issues: String
    public let privacy: String
    public let news: NewsWords
    public let notices: [Licence]
    public let details: String
}

public struct NewsWords: Decodable, Equatable, Sendable {
    public let lead: String
    public let lines: [String]
}

public struct Licence: Decodable, Equatable, Sendable {
    public let name: String
    public let whose: String?
    public let licence: String
}

/// One of the things macOS lets DeskLink do. `allowed` is nil when macOS does not say.
public struct Permission: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let title: String
    public let line: String
    public let allowed: Bool?
}

public struct QRCode: Decodable, Equatable, Sendable {
    public let side: Int
    /// A digit for each square, row by row: 1 is dark.
    public let dark: String
}

/// A kind of block that can be put into a note.
public struct NoteBlock: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let words: String
}
