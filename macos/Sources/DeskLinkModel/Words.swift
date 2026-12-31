import Foundation

/// Small sums and words the pages share.
public enum Progress {
    /// How much of what moves is done, for the Dock icon; nil: nothing moves, or nobody knows how much there is.
    public static func words(_ transfers: [Transfer]) -> String? {
        let moving = transfers.filter { $0.total > 0 && !$0.preparing }
        let (done, total) = moving.reduce((0.0, 0.0)) { ($0.0 + Double(min($1.done, $1.total)), $0.1 + Double($1.total)) }
        return total > 0 ? "\(Int(done / total * 100))%" : nil
    }

    public static func words(_ transfer: Transfer) -> (right: String, line: String) {
        let shown = transfer.shown
        return (shown.state ?? shown.part.map { "\(Int($0 * 100))%" } ?? "", shown.pace.isEmpty ? shown.line : "\(shown.line) · \(shown.pace)")
    }
}

public enum Clock {
    /// 65000 ms is "1:05", an hour more "1:01:05".
    public static func words(ms: Int) -> String {
        let all = max(0, ms) / 1000
        let (hours, minutes, seconds) = (all / 3600, all / 60 % 60, all % 60)
        let end = String(format: "%02d", seconds)
        return hours > 0 ? "\(hours):" + String(format: "%02d", minutes) + ":" + end : "\(minutes):" + end
    }

    /// The call's line, its timer running from `since` (milliseconds since 1970).
    public static func line(of call: Call, now: Date) -> String {
        let timer = call.since.map { " · " + words(ms: Int(now.timeIntervalSince1970 * 1000) - $0) } ?? ""
        return call.lead + timer + call.rest
    }
}

/// A button's name in a row, for VoiceOver: what it does, and to which.
public func named(_ does: String, _ what: String) -> String {
    let line = what.split(whereSeparator: \.isNewline).first { !$0.allSatisfy(\.isWhitespace) }?.trimmingCharacters(in: .whitespaces) ?? ""
    return line.isEmpty ? does : "\(does): \(line.prefix(60))"
}

/// Where a picture sits in a view that shows all of it, and what a point of the view is in the picture's own pixels.
public struct Fit: Equatable, Sendable {
    public let width: Double, height: Double
    public let x: Double, y: Double, scale: Double

    public init?(picture: (width: Int, height: Int), in view: (width: Double, height: Double)) {
        guard picture.width > 0, picture.height > 0, view.width >= 1, view.height >= 1 else { return nil }
        scale = min(view.width / Double(picture.width), view.height / Double(picture.height))
        (width, height) = (Double(picture.width), Double(picture.height))
        (x, y) = ((view.width - width * scale) / 2, (view.height - height * scale) / 2)
    }

    /// nil: beside the picture. `y` counts from the top.
    public func pixel(x at: Double, y down: Double) -> (x: Int, y: Int)? {
        let (px, py) = ((at - x) / scale, (down - y) / scale)
        guard px >= 0, py >= 0, px <= width, py <= height else { return nil }
        return (min(Int(px.rounded()), Int(width) - 1), min(Int(py.rounded()), Int(height) - 1))
    }
}

/// Apple's names of four letters, as the number they are.
public func fourCC(_ name: String) -> UInt32 { name.utf8.reduce(0) { $0 << 8 | UInt32($1) } }

/// Rows under headings, each heading where its first row was.
public struct Grouped<Row: Sendable>: Sendable {
    public let title: String
    public var rows: [Row]

    public static func by(_ rows: [Row], _ title: (Row) -> String) -> [Grouped] {
        var (groups, at): ([Grouped], [String: Int]) = ([], [:])
        for row in rows {
            let name = title(row)
            if let known = at[name] { groups[known].rows.append(row) } else {
                at[name] = groups.count
                groups.append(Grouped(title: name, rows: [row]))
            }
        }
        return groups
    }
}

extension Array {
    public subscript(safe at: Int) -> Element? { indices.contains(at) ? self[at] : nil }
}
