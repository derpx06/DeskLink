import AppKit
import DeskLinkModel
import Observation
import SwiftUI

/// A shared terminal in the window: draws what the engine says is on it and hands over what is typed. It is only one of
/// those looking at the terminal: closing it ends nothing.
@MainActor
final class TerminalView: KeyCatcher, NSMenuItemValidation {
    static let shared = TerminalView()

    /// Why the terminal is over, for the words on top of it.
    @Observable final class End { fileprivate(set) var words: EmptyWords? }
    let end = End()

    private static let usual: CGFloat = 14
    /// Around the letters; the scroller is in the right one.
    private static let edge = NSEdgeInsets(top: 8, left: 12, bottom: 8, right: 18)
    private var screen = TerminalScreen()
    private var font = TerminalFont(14, scale: 2)
    private var colours: [String: CGColor] = [:]
    private let bar = NSScroller(frame: NSRect(x: 0, y: 0, width: 14, height: 100))

    private var id = ""
    private var room = (rows: 0, columns: 0)
    /// Asked for, shown, and refused.
    private var (joined, ready, failed) = (false, false, false)
    private var opening: Set<String> = []
    /// Typed before the terminal was there.
    private var early: [() -> Void] = []
    private var settling: Task<Void, Never>?

    private var chosen: ClosedRange<TerminalPlace>?
    private var chosenWords = ""
    private var anchor: TerminalPlace?
    /// The button that the program in the terminal was told is down.
    private var held: Int?
    private var pointed = (row: -1, column: -1)
    private var turned: CGFloat = 0

    private init() {
        super.init(frame: .zero)
        (bar.scrollerStyle, bar.controlSize, bar.isEnabled, bar.isHidden) = (.legacy, .small, true, true)
        (bar.target, bar.action) = (self, #selector(pulled))
        bar.setAccessibilityLabel("Earlier output")
        addSubview(bar)
        appearance = NSAppearance(named: .darkAqua)
        registerForDraggedTypes([.fileURL])
        setAccessibilityElement(true)
        setAccessibilityRole(.textArea)
    }

    @available(*, unavailable) required init?(coder _: NSCoder) { fatalError() }

    // MARK: Which terminal

    func show(_ terminal: String, _ name: String) {
        setAccessibilityLabel("Terminal \(name). What you type goes to it")
        if terminal != id {
            leave()
            id = terminal
        }
        settle()
        window?.makeFirstResponder(self)
    }

    /// No longer shown here. It lives on.
    func leave() {
        settling?.cancel()
        if ready { call("terminal_close", .string(id)) }
        (joined, ready, failed) = (false, false, false)
        early = []
        choose(nil)
        screen = TerminalScreen()
        end.words = nil
        needsDisplay = true
    }

    /// The same one once more.
    func again() {
        leave()
        settle()
        window?.makeFirstResponder(self)
    }

    /// Shown nowhere, another place that looks at the terminal decides its size.
    func seen(_ visible: Bool) {
        if id.isEmpty || window == nil || end.words != nil { return }
        if visible { settle() } else { leave() }
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        guard window != nil else {
            leave()
            return id = ""
        }
        measure()
        if !id.isEmpty { window?.makeFirstResponder(self) }
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        measure()
    }

    private func measure() {
        font = TerminalFont(font.size, scale: window?.backingScaleFactor ?? 2)
        settle()
        needsDisplay = true
    }

    override func setFrameSize(_ size: NSSize) {
        super.setFrameSize(size)
        bar.frame = NSRect(x: bounds.width - 15, y: 2, width: 13, height: max(0, bounds.height - 4))
        settle()
    }

    /// A moment after the size stopped changing.
    private func settle() {
        settling?.cancel()
        if id.isEmpty || window == nil { return }
        settling = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(60))
            if !Task.isCancelled { self?.fit() }
        }
    }

    private var paper: NSRect { NSRect(x: TerminalView.edge.left, y: TerminalView.edge.top, width: bounds.width - TerminalView.edge.left - TerminalView.edge.right, height: bounds.height - TerminalView.edge.top - TerminalView.edge.bottom) }

    private func fit() {
        if paper.width < 20 || paper.height < 20 { return }
        let now = (rows: max(2, Int(paper.height / font.cell.height)), columns: max(10, Int(paper.width / font.cell.width)))
        if joined, now == room { return }
        room = now
        if ready { call("terminal_size", [.string(id), .int(room.rows), .int(room.columns)]) } else if !joined { join() }
    }

    private func join() {
        (joined, failed) = (true, false)
        guard opening.insert(id).inserted else { return }
        let (asked, first) = (id, room)
        Task {
            do {
                _ = try await desk.later(JSON.self, "terminal_open", [.string(asked), .int(first.rows), .int(first.columns)])
                opening.remove(asked)
            } catch {
                opening.remove(asked)
                if asked == id {
                    (joined, failed) = (false, true)
                    early = []
                }
                return shell.say(error)
            }
            // Another one is on show by now.
            if !joined || asked != id {
                call("terminal_close", .string(asked))
                // Left and come back to meanwhile: that one could not ask, because this was still under way.
                if joined, !ready, !opening.contains(id) { join() }
                return
            }
            ready = true
            if room != first { call("terminal_size", [.string(id), .int(room.rows), .int(room.columns)]) }
            follow(all: true)
            let typed = early
            early = []
            typed.forEach { $0() }
        }
    }

    /// A terminal that is just gone is no news: the page says so.
    @discardableResult
    private func call(_ what: String, _ with: JSON) -> JSON? {
        do { return try desk.call(what, with) } catch {
            Log.write("\(what): \(error)")
            return nil
        }
    }

    private func send(_ what: @escaping () -> Void) { if ready { what() } else if !failed { early.append(what) } }

    // MARK: What is on it

    /// Something new is to be drawn.
    func heard(_ terminal: String?) { if ready, terminal == id { follow() } }

    private func follow(all: Bool = false) {
        guard let frame = try? desk.ask(TerminalFrame.self, "terminal_frame", [.string(id), .bool(all)]) else { return }
        let changed = screen.take(frame)
        // What was chosen is something else now.
        if let chosen, !changed.isEmpty, words(chosen) != chosenWords { choose(nil) }
        bar.isHidden = screen.above == 0
        bar.knobProportion = CGFloat(screen.rows.count) / CGFloat(max(1, screen.above + screen.rows.count))
        bar.doubleValue = screen.above == 0 ? 1 : 1 - Double(screen.back) / Double(screen.above)
        if end.words != screen.ended { end.words = screen.ended }
        needsDisplay = true
        speak(changed)
    }

    /// What is new, said: only when there is somebody to hear it, and not a whole screen.
    private func speak(_ changed: [Int]) {
        guard NSWorkspace.shared.isVoiceOverEnabled, window?.firstResponder === self, (1...12).contains(changed.count) else { return }
        let words = changed.map { screen.words($0).trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }.joined(separator: "\n")
        if !words.isEmpty { AccessibilityNotification.Announcement(words).post() }
    }

    override func accessibilityValue() -> Any? { screen.rows.indices.map { screen.words($0) }.joined(separator: "\n") }

    /// The part on show when the terminal is larger than the window: the one with the cursor.
    private var corner: (row: Int, column: Int) {
        let (row, column) = (screen.cursor?.row ?? 0, screen.cursor?.column ?? 0)
        return (min(max(row - room.rows + 1, 0), max(0, screen.rows.count - room.rows)), min(max(column - room.columns + 1, 0), max(0, screen.columns - room.columns)))
    }

    private func place(_ row: Int, _ column: Int, _ cells: Int = 1) -> NSRect {
        let corner = corner
        return NSRect(x: paper.minX + CGFloat(column - corner.column) * font.cell.width, y: paper.minY + CGFloat(row - corner.row) * font.cell.height, width: CGFloat(cells) * font.cell.width, height: font.cell.height)
    }

    override var typingPlace: NSRect { screen.cursor.map { place($0.row, $0.column) } ?? paper }

    private func colour(_ hex: String) -> CGColor {
        if let known = colours[hex] { return known }
        // A picture made of letters has thousands.
        if colours.count > 512 { colours = [:] }
        let made = NSColor(hex: hex).cgColor
        colours[hex] = made
        return made
    }

    private static let ground = "#0E0F11", text = "#D9DBE0", mark = "#FF7A62"

    override var isOpaque: Bool { true }

    override func draw(_: NSRect) {
        guard let to = NSGraphicsContext.current?.cgContext else { return }
        to.setFillColor(colour(TerminalView.ground))
        to.fill(bounds)
        to.clip(to: bounds)
        to.setShouldAntialias(false)
        for (row, runs) in screen.rows.enumerated() {
            for run in runs { if let ground = run.ground { fill(to, place(row, run.at, run.cells), ground) } }
        }
        if let chosen {
            to.setFillColor(CGColor(srgbRed: 0.357, green: 0.408, blue: 0.941, alpha: 0.5))
            for row in screen.rows.indices {
                let line = row + screen.above - screen.back
                guard (chosen.lowerBound.line...chosen.upperBound.line).contains(line) else { continue }
                let from = line == chosen.lowerBound.line ? chosen.lowerBound.column : 0
                let last = line == chosen.upperBound.line ? chosen.upperBound.column : screen.columns - 1
                to.fill(place(row, from, max(1, last - from + 1)))
            }
        }
        for (row, runs) in screen.rows.enumerated() { for run in runs { draw(to, row, run, run.ink ?? TerminalView.text) } }
        drawCursor(to)
        if composes {
            let words = NSAttributedString(string: composing, attributes: [.font: font.faces[0], .foregroundColor: NSColor.white, .underlineStyle: NSUnderlineStyle.single.rawValue, .backgroundColor: NSColor(hex: TerminalView.ground)])
            words.draw(at: typingPlace.origin)
        }
    }

    private func fill(_ to: CGContext, _ part: NSRect, _ hex: String) {
        to.setFillColor(colour(hex))
        to.fill(part)
    }

    private func drawCursor(_ to: CGContext) {
        guard let at = screen.cursor else { return }
        let cell = place(at.row, at.column)
        guard window?.firstResponder === self, window?.isKeyWindow == true else {
            to.setStrokeColor(colour(TerminalView.mark))
            return to.stroke(cell.insetBy(dx: 0.5, dy: 0.5), width: 1)
        }
        switch at.shape {
        case "bar": fill(to, NSRect(x: cell.minX, y: cell.minY, width: 2, height: cell.height), TerminalView.mark)
        case "under": fill(to, NSRect(x: cell.minX, y: cell.maxY - 2, width: cell.width, height: 2), TerminalView.mark)
        default:
            // The letter under it is drawn again, in the ground's colour; a wide one has a wide cursor.
            let under = screen.rows[at.row].first { $0.at <= at.column && at.column < $0.at + $0.cells }
            fill(to, under.map { $0.even ? cell : place(at.row, $0.at, $0.cells) } ?? cell, TerminalView.mark)
            guard let under else { return }
            to.saveGState()
            to.clip(to: under.even ? cell : place(at.row, under.at, under.cells))
            draw(to, at.row, under, TerminalView.ground)
            to.restoreGState()
        }
    }

    private func draw(_ to: CGContext, _ row: Int, _ run: TerminalRun, _ ink: String) {
        let place = place(row, run.at, run.cells)
        if place.maxX < 0 || place.minX > bounds.width || place.maxY < 0 || place.minY > bounds.height { return }
        to.setFillColor(colour(ink))
        if run.even { font.draw(to, run.text, place.origin, bold: run.bold, italic: run.italic, colour(ink)) } else { font.shape(to, run.text, place, bold: run.bold, italic: run.italic, colour(ink)) }
        if run.underline { to.fill(NSRect(x: place.minX, y: place.minY + font.baseline + 2, width: place.width, height: 1)) }
    }

    // MARK: Keys

    override func becomeFirstResponder() -> Bool {
        needsDisplay = true
        return super.becomeFirstResponder()
    }

    override func resignFirstResponder() -> Bool {
        needsDisplay = true
        return super.resignFirstResponder()
    }

    override func typed(_ words: String) {
        choose(nil)
        send { [self] in call("terminal_type", [.string(id), .string(words)]) }
    }

    override func keyDown(with event: NSEvent) {
        if composes { return type(event) }
        let held = event.modifierFlags.intersection([.shift, .control, .option, .command])
        let name = Keyboard.name(event.keyCode)
        switch (name, held) {
        // Tab alone is the terminal's; with Control it leaves it.
        case ("Tab", .control): window?.selectNextKeyView(nil); return
        case ("Tab", [.control, .shift]): window?.selectPreviousKeyView(nil); return
        case ("PageUp", .shift): scroll(screen.rows.count - 1); return
        case ("PageDown", .shift): scroll(1 - screen.rows.count); return
        case ("Home", .command): scroll(screen.above); return
        case ("End", .command): scroll(-screen.above); return
        default: break
        }
        if held.contains(.command) { return super.keyDown(with: event) }
        // Option types what macOS has on it; only a key without a letter takes it along.
        var key = name
        if key == nil, held.contains(.control) { key = Keyboard.letter(event.keyCode, typed: event.charactersIgnoringModifiers ?? "") }
        guard let key, !key.isEmpty else { return type(event) }
        choose(nil)
        let body: JSON = ["key": .string(key), "shift": .bool(held.contains(.shift)), "alt": .bool(held.contains(.option)), "ctrl": .bool(held.contains(.control))]
        send { [self] in call("terminal_key", [.string(id), body]) }
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        guard window?.firstResponder === self else { return super.performKeyEquivalent(with: event) }
        let held = event.modifierFlags.intersection([.shift, .control, .option, .command])
        guard held == .command || held == [.command, .shift] else { return super.performKeyEquivalent(with: event) }
        switch event.charactersIgnoringModifiers {
        case "+", "=": zoom(font.size + 1)
        case "-": zoom(font.size - 1)
        case "0": zoom(TerminalView.usual)
        default: return super.performKeyEquivalent(with: event)
        }
        return true
    }

    private func zoom(_ to: CGFloat) {
        font = TerminalFont(min(max(to, 8), 32), scale: window?.backingScaleFactor ?? 2)
        fit()
        needsDisplay = true
    }

    // MARK: Words chosen, copied, pasted

    private func words(_ of: ClosedRange<TerminalPlace>) -> String { call("terminal_words", [.string(id), of.lowerBound.json, of.upperBound.json])?.string ?? "" }

    private func choose(_ words: ClosedRange<TerminalPlace>?) {
        if words == nil, chosen == nil { return }
        chosen = words
        chosenWords = words.map { ready ? self.words($0) : "" } ?? ""
        needsDisplay = true
    }

    override func selectAll(_: Any?) { if !screen.rows.isEmpty { choose(TerminalPlace(0, 0)...TerminalPlace(screen.above + screen.rows.count - 1, screen.columns - 1)) } }

    @objc func copy(_: Any?) {
        if chosenWords.isEmpty { return }
        Pasteboard.put(chosenWords)
        choose(nil)
    }

    @objc func paste(_: Any?) {
        let files = Files.dropped(on: .general)
        paste(files.isEmpty ? Pasteboard.words ?? "" : shellWords(files.map { $0.path(percentEncoded: false) }), to: id)
    }

    func validateMenuItem(_ item: NSMenuItem) -> Bool { item.action == #selector(copy(_:)) ? !chosenWords.isEmpty : true }

    private func paste(_ words: String, to: String) {
        if words.isEmpty || to != id { return }
        guard ready else { return send { [self] in paste(words, to: to) } }
        // Several lines would run at once: the engine has a question first.
        if let question = call("terminal_paste", [.string(id), .string(words), false]).flatMap({ $0 == .null ? nil : try? $0.read(Question.self) }) {
            Dialogs.ask(question) { [self] in
                if ready, to == id { call("terminal_paste", [.string(id), .string(words), true]) }
                window?.makeFirstResponder(self)
            }
        }
        window?.makeFirstResponder(self)
    }

    // A file let go here writes its path.
    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation { Files.dropped(on: sender.draggingPasteboard).isEmpty ? [] : .copy }
    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        paste(shellWords(Files.dropped(on: sender.draggingPasteboard).map { $0.path(percentEncoded: false) }), to: id)
        return true
    }

    // MARK: The mouse

    private func cell(_ event: NSEvent) -> (row: Int, column: Int) {
        let (at, corner) = (convert(event.locationInWindow, from: nil), corner)
        let (row, column) = (Int(((at.y - paper.minY) / font.cell.height).rounded(.down)) + corner.row, Int(((at.x - paper.minX) / font.cell.width).rounded(.down)) + corner.column)
        return (min(max(row, 0), max(0, screen.rows.count - 1)), min(max(column, 0), screen.columns - 1))
    }

    private func line(_ cell: (row: Int, column: Int)) -> TerminalPlace { TerminalPlace(cell.row + screen.above - screen.back, cell.column) }

    /// Tells the program in the terminal, when it wants the mouse. With Shift it is always ours.
    private func tell(_ what: String, _ cell: (row: Int, column: Int), _ button: Int?, _ event: NSEvent) -> Bool {
        if !ready || event.modifierFlags.contains(.shift) { return false }
        return call("terminal_mouse", [.string(id), [
            "what": .string(what), "row": .int(cell.row), "col": .int(cell.column), "button": JSON(button),
            "alt": .bool(event.modifierFlags.contains(.option)), "ctrl": .bool(event.modifierFlags.contains(.control)),
        ]])?.bool == true
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        if screen.rows.isEmpty { return }
        // Control and a click is macOS' other right-click.
        if event.modifierFlags.contains(.control) { return rightMouseDown(with: event) }
        let cell = cell(event)
        if press(event, 0, cell) { return }
        if event.clickCount == 2, let word = screen.word(row: cell.row, column: cell.column) { return choose(line((cell.row, word.lowerBound))...line((cell.row, word.upperBound))) }
        if event.clickCount == 3 { return choose(line((cell.row, 0))...line((cell.row, screen.columns - 1))) }
        choose(nil)
        anchor = line(cell)
    }

    private func press(_ event: NSEvent, _ button: Int, _ cell: (row: Int, column: Int)) -> Bool {
        guard tell("press", cell, button, event) else { return false }
        (held, pointed) = (button, cell)
        choose(nil)
        return true
    }

    override func rightMouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        if !screen.rows.isEmpty, press(event, 2, cell(event)) { return }
        let menu = NSMenu()
        for (title, action, key) in [("Copy", #selector(copy(_:)), "c"), ("Paste", #selector(paste(_:)), "v"), ("Select All", #selector(selectAll(_:)), "a")] {
            menu.addItem(withTitle: title, action: action, keyEquivalent: key).target = self
        }
        NSMenu.popUpContextMenu(menu, with: event, for: self)
    }

    override func otherMouseDown(with event: NSEvent) { if event.buttonNumber == 2, !screen.rows.isEmpty { _ = press(event, 1, cell(event)) } }

    override func mouseDragged(with event: NSEvent) {
        guard let anchor else { return moved(event) }
        let y = convert(event.locationInWindow, from: nil).y
        if y < 0 { scroll(1) } else if y > bounds.height { scroll(-1) }
        let to = line(cell(event))
        if to != anchor || chosen != nil { choose(min(anchor, to)...max(anchor, to)) }
    }

    override func mouseMoved(with event: NSEvent) { moved(event) }
    override func rightMouseDragged(with event: NSEvent) { moved(event) }
    override func otherMouseDragged(with event: NSEvent) { moved(event) }

    private func moved(_ event: NSEvent) {
        let cell = cell(event)
        if screen.rows.isEmpty || cell == pointed { return }
        pointed = cell
        _ = tell("move", cell, held, event)
    }

    override func mouseUp(with event: NSEvent) { release(event) }
    override func rightMouseUp(with event: NSEvent) { release(event) }
    override func otherMouseUp(with event: NSEvent) { release(event) }

    private func release(_ event: NSEvent) {
        if let held { _ = tell("release", cell(event), held, event) }
        (anchor, held) = (nil, nil)
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .activeInKeyWindow, .inVisibleRect, .cursorUpdate], owner: self, userInfo: nil))
    }

    override func cursorUpdate(with _: NSEvent) { NSCursor.iBeam.set() }

    override func scrollWheel(with event: NSEvent) {
        if screen.rows.isEmpty { return }
        let by = event.scrollingDeltaY
        // A trackpad says how far, a wheel how many notches.
        turned += event.hasPreciseScrollingDeltas ? by / font.cell.height : by == 0 ? 0 : (by > 0 ? max(by, 1) : min(by, -1)) * 3
        let lines = Int(turned)
        if lines == 0 { return }
        turned -= CGFloat(lines)
        let cell = cell(event)
        for _ in 0..<max(1, abs(lines) / 3) where !tell(lines > 0 ? "up" : "down", cell, nil, event) { return scroll(lines) }
    }

    /// Back up through what was written, or down again.
    private func scroll(_ lines: Int) {
        if !ready || lines == 0 { return }
        call("terminal_scroll", [.string(id), .int(lines)])
        follow()
    }

    @objc private func pulled() {
        switch bar.hitPart {
        case .decrementPage: scroll(screen.rows.count - 1)
        case .incrementPage: scroll(1 - screen.rows.count)
        default: scroll(Int((Double(screen.above) * (1 - bar.doubleValue)).rounded()) - screen.back)
        }
    }
}

/// The letters of a terminal in cells of whole pixels.
@MainActor
final class TerminalFont {
    let size: CGFloat, cell: CGSize, baseline: CGFloat
    /// Plain, bold, italic, both.
    let faces: [NSFont]
    private let pixel: CGFloat
    private var known: [[UniChar: CGGlyph]] = [[:], [:], [:], [:]]

    init(_ size: CGFloat, scale: CGFloat) {
        (self.size, pixel) = (size, 1 / scale)
        let upright = [NSFont.monospacedSystemFont(ofSize: size, weight: .regular), .monospacedSystemFont(ofSize: size, weight: .bold)]
        faces = upright + upright.map { NSFont(descriptor: $0.fontDescriptor.withSymbolicTraits($0.fontDescriptor.symbolicTraits.union(.italic)), size: size) ?? $0 }
        func whole(_ length: CGFloat) -> CGFloat { max(1, (length * scale).rounded()) / scale }
        let (up, down) = (upright[0].ascender, -upright[0].descender)
        cell = CGSize(width: whole(("M" as NSString).size(withAttributes: [.font: upright[0]]).width), height: whole((up + down) * 1.05))
        baseline = whole(up + (cell.height - up - down) / 2)
    }

    /// Text with a character a cell. What the font does not have is drawn as a shape of its own.
    func draw(_ to: CGContext, _ text: String, _ at: CGPoint, bold: Bool, italic: Bool, _ ink: CGColor) {
        let look = (bold ? 1 : 0) + (italic ? 2 : 0)
        var (glyphs, places): ([CGGlyph], [CGPoint]) = ([], [])
        for (index, character) in text.enumerated() {
            let x = at.x + CGFloat(index) * cell.width
            if character == " " { continue }
            if TerminalLines.draw(to, character, CGRect(origin: CGPoint(x: x, y: at.y), size: cell), pixel) { continue }
            if let glyph = glyph(character, look) {
                glyphs.append(glyph)
                // The letters' own measure goes up, the view's goes down.
                places.append(CGPoint(x: x, y: -(at.y + baseline)))
            } else { shape(to, String(character), CGRect(origin: CGPoint(x: x, y: at.y), size: cell), bold: bold, italic: italic, ink) }
        }
        if glyphs.isEmpty { return }
        to.setShouldAntialias(true)
        to.textMatrix = CGAffineTransform(scaleX: 1, y: -1)
        CTFontDrawGlyphs(faces[look] as CTFont, glyphs, places, glyphs.count, to)
        to.setShouldAntialias(false)
    }

    private func glyph(_ character: Character, _ look: Int) -> CGGlyph? {
        guard character.utf16.count == 1, var unit = character.utf16.first else { return nil }
        if let glyph = known[look][unit] { return glyph == 0 ? nil : glyph }
        var glyph: CGGlyph = 0
        CTFontGetGlyphsForCharacters(faces[look] as CTFont, &unit, &glyph, 1)
        known[look][unit] = glyph
        return glyph == 0 ? nil : glyph
    }

    /// One picture over its cells, from whatever font has it.
    func shape(_ to: CGContext, _ text: String, _ place: CGRect, bold: Bool, italic: Bool, _ ink: CGColor) {
        let face = faces[(bold ? 1 : 0) + (italic ? 2 : 0)]
        let line = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: [.font: face, .foregroundColor: NSColor(cgColor: ink) ?? .white]))
        let wide = CTLineGetTypographicBounds(line, nil, nil, nil)
        to.setShouldAntialias(true)
        to.textMatrix = CGAffineTransform(scaleX: 1, y: -1)
        to.textPosition = CGPoint(x: place.minX + (place.width - CGFloat(wide)) / 2, y: place.minY + baseline)
        CTLineDraw(line, to)
        to.setShouldAntialias(false)
    }
}

/// Straight box lines and blocks, drawn as shapes: a font's own leave gaps between the cells.
enum TerminalLines {
    /// Which arms a line character has, from its middle: left, up, right, down; 2 is a thick one.
    private static let arms: [Character: (left: Int, up: Int, right: Int, down: Int)] = [
        "─": (1, 0, 1, 0), "│": (0, 1, 0, 1), "┌": (0, 0, 1, 1), "┐": (1, 0, 0, 1), "└": (0, 1, 1, 0), "┘": (1, 1, 0, 0), "├": (0, 1, 1, 1), "┤": (1, 1, 0, 1), "┬": (1, 0, 1, 1), "┴": (1, 1, 1, 0), "┼": (1, 1, 1, 1),
        "━": (2, 0, 2, 0), "┃": (0, 2, 0, 2), "┏": (0, 0, 2, 2), "┓": (2, 0, 0, 2), "┗": (0, 2, 2, 0), "┛": (2, 2, 0, 0), "┣": (0, 2, 2, 2), "┫": (2, 2, 0, 2), "┳": (2, 0, 2, 2), "┻": (2, 2, 2, 0), "╋": (2, 2, 2, 2),
        "╴": (1, 0, 0, 0), "╵": (0, 1, 0, 0), "╶": (0, 0, 1, 0), "╷": (0, 0, 0, 1),
    ]

    /// The part of its cell a block fills, in eighths.
    private static func block(_ character: Character) -> CGRect? {
        guard let code = character.unicodeScalars.first?.value, character.unicodeScalars.count == 1 else { return nil }
        let part: (Int, Int, Int, Int)
        switch code {
        case 0x2588: part = (0, 0, 8, 8)
        case 0x2580: part = (0, 0, 8, 4)
        case 0x2581...0x2587: part = (0, 8 - Int(code - 0x2580), 8, Int(code - 0x2580))
        case 0x2589...0x258F: part = (0, 0, 8 - Int(code - 0x2588), 8)
        case 0x2590: part = (4, 0, 4, 8)
        case 0x2594: part = (0, 0, 8, 1)
        case 0x2595: part = (7, 0, 1, 8)
        case 0x2596: part = (0, 4, 4, 4)
        case 0x2597: part = (4, 4, 4, 4)
        case 0x2598: part = (0, 0, 4, 4)
        case 0x259D: part = (4, 0, 4, 4)
        default: return nil
        }
        return CGRect(x: part.0, y: part.1, width: part.2, height: part.3)
    }

    /// Fills it into `cell`; false, and nothing drawn, when it is no line or block.
    static func draw(_ to: CGContext, _ character: Character, _ cell: CGRect, _ pixel: CGFloat) -> Bool {
        // Whole pixels, so that a bar and the one under it meet.
        func snap(_ length: CGFloat) -> CGFloat { (length / pixel).rounded() * pixel }
        func box(_ left: CGFloat, _ top: CGFloat, _ right: CGFloat, _ bottom: CGFloat) { to.fill(CGRect(x: left, y: top, width: right - left, height: bottom - top)) }
        if let block = block(character) {
            let (wide, high) = (cell.width / 8, cell.height / 8)
            box(snap(cell.minX + wide * block.minX), snap(cell.minY + high * block.minY), snap(cell.minX + wide * block.maxX), snap(cell.minY + high * block.maxY))
            return true
        }
        guard let arms = arms[character] else { return false }
        func thick(_ arm: Int) -> CGFloat { max(1, (CGFloat(arm) * cell.width / 9 / pixel).rounded()) * pixel }
        func middle(_ from: CGFloat, _ length: CGFloat, _ thick: CGFloat) -> CGFloat { snap(from + (length - thick) / 2) }
        let most = thick(max(arms.left, arms.right, arms.up, arms.down))
        let (x, y) = (middle(cell.minX, cell.width, most), middle(cell.minY, cell.height, most))
        for (arm, from, to) in [(arms.left, cell.minX, x + most), (arms.right, x, cell.maxX)] where arm > 0 {
            let top = middle(cell.minY, cell.height, thick(arm))
            box(from, top, to, top + thick(arm))
        }
        for (arm, from, to) in [(arms.up, cell.minY, y + most), (arms.down, y, cell.maxY)] where arm > 0 {
            let left = middle(cell.minX, cell.width, thick(arm))
            box(left, from, left + thick(arm), to)
        }
        return true
    }
}

/// The one terminal view, where the page has room for it.
struct TerminalPane: NSViewRepresentable {
    func makeNSView(context _: Context) -> NSView {
        let place = NSView()
        let terminal = TerminalView.shared
        (terminal.frame, terminal.autoresizingMask) = (place.bounds, [.width, .height])
        place.addSubview(terminal)
        return place
    }
    func updateNSView(_: NSView, context _: Context) {}
}
