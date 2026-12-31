// A terminal's screen as the engine tells it (engine/src/terminals/frame.rs), and what is worked out from it.

/// Cells side by side that look the same. `even`: a character a cell; else the text is one shape over all of them.
public struct TerminalRun: Decodable, Equatable, Sendable {
    public let at: Int, cells: Int, text: String, even: Bool
    public let ink: String?, ground: String?
    public let bold: Bool, italic: Bool, underline: Bool

    public init(from decoder: Decoder) throws {
        var part = try decoder.unkeyedContainer()
        at = try part.decode(Int.self)
        cells = try part.decode(Int.self)
        text = try part.decode(String.self)
        even = try part.decode(Bool.self)
        ink = try part.decodeIfPresent(String.self)
        ground = try part.decodeIfPresent(String.self)
        bold = try part.decode(Bool.self)
        italic = try part.decode(Bool.self)
        underline = try part.decode(Bool.self)
    }
}

/// What is new on the screen: the rows that changed, and where the view and the cursor are.
public struct TerminalFrame: Decodable, Equatable, Sendable {
    public struct Row: Decodable, Equatable, Sendable {
        public let row: Int, runs: [TerminalRun]
        public init(from decoder: Decoder) throws {
            var part = try decoder.unkeyedContainer()
            row = try part.decode(Int.self)
            runs = try part.decode([TerminalRun].self)
        }
    }

    /// `shape`: "block", "under" or "bar".
    public struct Cursor: Decodable, Equatable, Sendable {
        public let row: Int, column: Int, shape: String
        public init(from decoder: Decoder) throws {
            var part = try decoder.unkeyedContainer()
            row = try part.decode(Int.self)
            column = try part.decode(Int.self)
            shape = try part.decode(String.self)
        }
    }

    public let rows: Int, cols: Int
    public let changed: [Row]
    public let cursor: Cursor?
    public let back: Int, above: Int
    public let ended: EmptyWords?
}

/// A place in all the terminal has written: a line from its very first, and a column.
public struct TerminalPlace: Comparable, Sendable {
    public var line: Int, column: Int
    public init(_ line: Int, _ column: Int) { (self.line, self.column) = (line, column) }
    public static func < (one: TerminalPlace, other: TerminalPlace) -> Bool { (one.line, one.column) < (other.line, other.column) }
    public var json: JSON { [.int(line), .int(column)] }
}

public struct TerminalScreen: Sendable {
    public private(set) var rows: [[TerminalRun]] = []
    public private(set) var columns = 80
    /// None while it is hidden or the view is further up.
    public private(set) var cursor: TerminalFrame.Cursor?
    /// How many lines above its end the view is, and how many there are.
    public private(set) var back = 0
    public private(set) var above = 0
    /// Why it is over, once it is.
    public private(set) var ended: EmptyWords?

    public init() {}

    /// Takes what is new; which rows it was.
    public mutating func take(_ frame: TerminalFrame) -> [Int] {
        if frame.rows != rows.count { rows = (0..<max(0, frame.rows)).map { rows[safe: $0] ?? [] } }
        columns = max(1, frame.cols)
        for row in frame.changed where rows.indices.contains(row.row) { rows[row.row] = row.runs }
        cursor = frame.cursor.flatMap { rows.indices.contains($0.row) ? $0 : nil }
        (back, above, ended) = (frame.back, frame.above, frame.ended)
        return frame.changed.map(\.row)
    }

    /// The characters of a row by cell; nil where the one before is wider than its cell.
    public func cells(_ row: Int) -> [Character?] {
        var line = [Character?](repeating: " ", count: columns)
        for run in rows[safe: row] ?? [] {
            let text = Array(run.text)
            for at in 0..<run.cells where line.indices.contains(run.at + at) { line[run.at + at] = run.even ? text[safe: at] ?? " " : at == 0 ? text.first : nil }
        }
        return line
    }

    public func words(_ row: Int) -> String {
        var words = String(cells(row).compactMap { $0 })
        while words.last?.isWhitespace == true { words.removeLast() }
        return words
    }

    /// The first and the last column of the word there, as a double-click takes it: a path or an address whole.
    public func word(row: Int, column: Int) -> ClosedRange<Int>? {
        let line = cells(row)
        func part(_ at: Int) -> Bool {
            guard line.indices.contains(at) else { return false }
            return line[at].map { !$0.isWhitespace && !"\"'`()[]{}<>|,;".contains($0) } ?? true
        }
        guard part(column) else { return nil }
        var (from, to) = (column, column)
        while part(to + 1) { to += 1 }
        while part(from - 1) { from -= 1 }
        return from...to
    }
}

/// Keys that type nothing, by their place on the keyboard.
public enum Keyboard {
    private static let names: [UInt16: String] = [
        51: "Backspace", 36: "Enter", 76: "Enter", 48: "Tab", 53: "Escape", 123: "Left", 124: "Right", 125: "Down", 126: "Up", 115: "Home", 119: "End", 116: "PageUp", 121: "PageDown",
        117: "Delete", 114: "Insert", 122: "F1", 120: "F2", 99: "F3", 118: "F4", 96: "F5", 97: "F6", 98: "F7", 100: "F8", 101: "F9", 109: "F10", 103: "F11", 111: "F12",
    ]
    private static let letters: [UInt16: String] = [
        0: "a", 1: "s", 2: "d", 3: "f", 4: "h", 5: "g", 6: "z", 7: "x", 8: "c", 9: "v", 11: "b", 12: "q", 13: "w", 14: "e", 15: "r", 16: "y", 17: "t", 31: "o", 32: "u", 34: "i", 35: "p", 37: "l", 38: "j", 40: "k",
        45: "n", 46: "m",
    ]

    /// Its name as the engine knows it.
    public static func name(_ code: UInt16) -> String? { names[code] }

    /// The letter a shortcut means: what the layout says, or on one without Latin letters what is printed there on others.
    public static func letter(_ code: UInt16, typed: String) -> String { typed.unicodeScalars.allSatisfy(\.isASCII) && !typed.isEmpty ? typed : letters[code] ?? typed }

    /// The number the wire gives it (special_keys.rs).
    public static func special(_ code: UInt16) -> Int? {
        guard let name = names[code] else { return nil }
        if name.hasPrefix("F"), let number = Int(name.dropFirst()) { return 20 + number }
        return ["Backspace": 1, "Tab": 2, "Left": 4, "Up": 5, "Right": 6, "Down": 7, "PageUp": 8, "PageDown": 9, "Home": 10, "End": 11, "Enter": 12, "Delete": 13, "Escape": 14][name]
    }
}

/// Paths as a shell takes them.
public func shellWords(_ paths: [String]) -> String {
    paths.map { path in
        let plain = path.allSatisfy { $0.isLetter || $0.isNumber || "/._-+".contains($0) }
        return plain && !path.isEmpty ? path : "'\(path.replacing("'", with: #"'\''"#))'"
    }
    .joined(separator: " ")
}

/// Where a point of the view is on a picture shown whole in its middle; nil beside it.
public func onPicture(x: Double, y: Double, view: (wide: Double, high: Double), picture: (wide: Int, high: Int)) -> (x: Int, y: Int)? {
    guard picture.wide > 0, picture.high > 0, view.wide >= 1, view.high >= 1 else { return nil }
    let (wide, high) = (Double(picture.wide), Double(picture.high))
    let scale = min(view.wide / wide, view.high / high)
    let (left, top) = ((x - (view.wide - wide * scale) / 2) / scale, (y - (view.high - high * scale) / 2) / scale)
    guard (0...wide).contains(left), (0...high).contains(top) else { return nil }
    return (min(Int(left.rounded()), picture.wide - 1), min(Int(top.rounded()), picture.high - 1))
}

/// What a device's screen window shows now (the engine's `viewer_look`).
public struct ViewerLook: Decodable, Equatable, Sendable {
    public struct Notice: Decodable, Equatable, Sendable {
        public struct Button: Decodable, Equatable, Sendable { public let label: String, action: JSON }
        public let words: String
        public let button: Button?
    }
    public let picture: Bool, control: Bool
    public let heading: String, words: String
    public let over: Bool, askAgain: Bool
    public let notice: Notice?
    public let screen: [Int]?
    public let phoneKeys: Bool, hearing: Bool
}
