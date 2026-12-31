import Foundation

/// A note's text with how it is drawn: where its lines are, what is hidden, and where the caret may rest.
/// Every position is in UTF-16 units, as the engine's and AppKit's are.
public struct NoteText: Equatable, Sendable {
    public let text: String
    /// Where each line begins, and how long it is without its end.
    public let rows: [Row]
    /// Empty when the text is too long to style.
    public let lines: [NoteLine]

    public struct Row: Equatable, Sendable {
        public let start: Int
        public let length: Int
        public let words: String
        public var end: Int { start + length }
    }

    public init(_ text: String, _ lines: [NoteLine] = []) {
        var (rows, start): ([Row], Int) = ([], 0)
        for words in text.components(separatedBy: "\n") {
            let length = words.utf16.count
            rows.append(Row(start: start, length: length, words: words))
            start += length + 1
        }
        (self.text, self.rows, self.lines) = (text, rows, lines.count == rows.count ? lines : [])
    }

    /// The line a position is in.
    public func row(at position: Int) -> Int {
        var (low, high) = (0, rows.count - 1)
        while low < high {
            let middle = (low + high + 1) / 2
            if rows[middle].start <= position { low = middle } else { high = middle - 1 }
        }
        return low
    }

    public func line(at position: Int) -> NoteLine? { lines[safe: row(at: position)] }

    /// The styles a position is inside of, and what a link there leads to.
    public func spans(at position: Int, edges: Bool = false) -> [(style: String, leads: String?)] {
        let row = row(at: position)
        guard let line = lines[safe: row] else { return [] }
        let column = position - rows[row].start
        return line.spans.compactMap { span in
            guard span.count >= 3, let from = span[0].int, let to = span[1].int, let style = span[2].string else { return nil }
            let inside = edges ? from <= column && column <= to : from < column && column < to
            return inside ? (style, span[safe: 3]?.string) : nil
        }
    }

    /// The nearest place the caret may rest: never between Markdown's marks, which are not seen. `from` is where it was.
    public func seen(_ position: Int, from: Int) -> Int {
        let row = row(at: position)
        guard let line = lines[safe: row], line.kind != "file", line.kind != "edge" else { return position }
        let (start, left) = (rows[row].start, position < from)
        let column = position - start
        if column < line.prefix { return left && row > 0 && from == start + line.prefix ? start - 1 : start + line.prefix }
        for hidden in line.hidden where hidden.count == 2 && hidden[0] < column && column < hidden[1] { return start + hidden[left ? 0 : 1] }
        return position
    }

    /// What is not drawn, as ranges of the whole text. A line of marks alone keeps its last one, unseen: with nothing in
    /// it a line has no height.
    public func hidden(row: Int) -> [Range<Int>] {
        guard let line = lines[safe: row] else { return [] }
        let at = rows[row]
        var ranges = line.kind == "rule" ? [0..<at.length] : line.hidden.compactMap { $0.count == 2 && $0[0] < $0[1] ? $0[0]..<min($0[1], at.length) : nil }
        if ranges.reduce(0, { $0 + $1.count }) >= at.length, let last = ranges.popLast(), last.count > 1 { ranges.append(last.lowerBound..<last.upperBound - 1) }
        return ranges.map { at.start + $0.lowerBound..<at.start + $0.upperBound }
    }

    /// The lines that are not drawn as they are in `before`: the ones between what is the same at both ends.
    public func changed(since before: NoteText) -> Range<Int> {
        func same(_ mine: Int, _ theirs: Int) -> Bool { rows[mine].words == before.rows[theirs].words && lines[safe: mine] == before.lines[safe: theirs] }
        let least = min(rows.count, before.rows.count)
        var (head, tail) = (0, 0)
        while head < least, same(head, head) { head += 1 }
        while tail < least - head, same(rows.count - 1 - tail, before.rows.count - 1 - tail) { tail += 1 }
        return head..<rows.count - tail
    }

    /// The smallest replacement that makes `old` into `new`.
    public static func difference(_ old: String, _ new: String) -> (at: Int, length: Int, words: String) {
        let (was, now) = (Array(old.utf16), Array(new.utf16))
        let least = min(was.count, now.count)
        var (head, tail) = (0, 0)
        while head < least, was[head] == now[head] { head += 1 }
        while tail < least - head, was[was.count - 1 - tail] == now[now.count - 1 - tail] { tail += 1 }
        // Not through the middle of an emoji.
        if head > 0, UTF16.isLeadSurrogate(now[head - 1]) { head -= 1 }
        if tail > 0, UTF16.isTrailSurrogate(now[now.count - tail]) { tail -= 1 }
        return (head, was.count - tail - head, String(decoding: now[head..<now.count - tail], as: UTF16.self))
    }

    /// Where `words` are, whatever their case.
    public static func places(of words: String, in text: String) -> [NSRange] {
        guard !words.isEmpty else { return [] }
        let all = text as NSString
        var (found, from) = ([NSRange](), 0)
        while from < all.length {
            let next = all.range(of: words, options: [.caseInsensitive, .diacriticInsensitive], range: NSRange(location: from, length: all.length - from))
            if next.location == NSNotFound { break }
            found.append(next)
            from = next.location + max(next.length, 1)
        }
        return found
    }
}
