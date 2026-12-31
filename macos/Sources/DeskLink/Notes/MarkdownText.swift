import AppKit
import DeskLinkModel
import SwiftUI

extension NSAttributedString.Key {
    /// Markdown's marks: in the text, and not drawn.
    static let unseen = NSAttributedString.Key("DeskLinkUnseen")
}

/// Where a note is written: plain text with Markdown, drawn as it means. The engine says how each line looks and what a
/// key or a button does to it; undo, spelling, input methods and VoiceOver are the text view's own.
@MainActor
final class MarkdownText: NSTextView {
    /// AppKit keeps neither of the two for us.
    private let words: NSTextStorage
    private let helper = Helper()
    fileprivate let steps = UndoManager()

    private(set) var look = NoteText("")
    private(set) var count = ""
    private(set) var outline: [NoteHeading] = []
    private var files: [NoteFile] = []
    private var note = ""
    private var letters = (kind: "", small: false)
    private var drawing = false
    /// The change is the engine's: nothing was typed that could be completed.
    private var pressed = false
    private var checks: [NSButton] = []
    private var cards: [NSHostingView<NoteFileCard>] = []
    /// What could complete what is typed, and which of it Return takes.
    private(set) var offers: [Completion] = []
    private(set) var offered = 0

    /// The text is another one; the caret moved, or what is offered changed.
    var changed: () -> Void = {}
    var moved: () -> Void = {}
    /// A link was followed: its kind and what it leads to.
    var followed: (String, String) -> Void = { _, _ in }
    var filesGiven: ([URL]) -> Void = { _ in }
    var pictureGiven: (Data) -> Void = { _ in }
    /// The widest the text gets.
    var widest: CGFloat = 820 { didSet { if widest != oldValue { fit() } } }

    private static let marker: CGFloat = 28, step: CGFloat = 24

    init(named: String) {
        // Marks are hidden glyph by glyph, which only the older of AppKit's two text systems lets one do.
        let (words, layout) = (NSTextStorage(), NSLayoutManager())
        self.words = words
        words.addLayoutManager(layout)
        let room = NSTextContainer(size: NSSize(width: 0, height: CGFloat.greatestFiniteMagnitude))
        room.widthTracksTextView = true
        room.lineFragmentPadding = 0
        layout.addTextContainer(room)
        super.init(frame: .zero, textContainer: room)
        (layout.delegate, delegate, helper.text) = (helper, helper, self)
        (isRichText, allowsUndo, drawsBackground, isVerticallyResizable) = (false, true, false, true)
        (isAutomaticQuoteSubstitutionEnabled, isAutomaticDashSubstitutionEnabled, isAutomaticTextReplacementEnabled) = (false, false, false)
        (isAutomaticSpellingCorrectionEnabled, isAutomaticLinkDetectionEnabled, isAutomaticDataDetectionEnabled) = (false, false, false)
        (isContinuousSpellCheckingEnabled, usesFindBar, usesFontPanel, usesRuler) = (true, false, false, false)
        (minSize, maxSize) = (.zero, NSSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude))
        autoresizingMask = .width
        setAccessibilityLabel(named)
    }

    @available(*, unavailable) required init?(coder _: NSCoder) { fatalError() }

    // MARK: What is in it

    func load(_ text: String, note: String) {
        self.note = note
        replaceAll(text.replacing("\r\n", with: "\n"))
        setSelectedRange(NSRange(location: 0, length: 0))
        scroll(.zero)
    }

    /// The same note as another device has it now: the caret stays where it was.
    func refresh(_ text: String) {
        let at = selectedRange()
        replaceAll(text)
        let length = words.length
        setSelectedRange(NSRange(location: min(at.location, length), length: min(at.length, length - min(at.location, length))))
    }

    /// Steps back would put words where the text is another one now: they end here.
    private func replaceAll(_ text: String) {
        let part = NoteText.difference(string, text)
        drawing = true
        words.replaceCharacters(in: NSRange(location: part.at, length: part.length), with: part.words)
        drawing = false
        steps.removeAllActions()
        offer([])
        restyle()
    }

    func dress(files: [NoteFile], letters: (kind: String, small: Bool)) {
        if self.files == files, self.letters == letters { return }
        (self.files, self.letters) = (files, letters)
        redraw()
    }

    /// All of it: the colours or the letters are others.
    func redraw() {
        look = NoteText("")
        restyle()
    }

    func select(_ range: NSRange) {
        setSelectedRange(range)
        scrollRangeToVisible(range)
    }

    func go(to line: Int) {
        guard let row = look.rows[safe: line] else { return }
        window?.makeFirstResponder(self)
        select(NSRange(location: row.start, length: 0))
    }

    // MARK: Changes

    /// Lets the engine change the text: "bold", {"heading": 1}. False: it changes nothing there.
    @discardableResult
    func change(_ what: JSON) -> Bool {
        guard isEditable, !hasMarkedText() else { return false }
        let at = selectedRange()
        guard let edit = desk.attempt({ try desk.maybe(NoteEdit.self, "note_change", [.string(string), .int(at.location), .int(NSMaxRange(at)), what]) }) ?? nil else { return false }
        put(edit.text, over: NSRange(location: edit.start, length: edit.end - edit.start), then: NSRange(location: edit.from, length: edit.to - edit.from))
        return true
    }

    /// The way AppKit wants it, so that it is a step to undo.
    private func put(_ text: String, over range: NSRange, then selection: NSRange) {
        guard NSMaxRange(range) <= words.length, shouldChangeText(in: range, replacementString: text) else { return }
        breakUndoCoalescing()
        pressed = true
        words.replaceCharacters(in: range, with: text)
        didChangeText()
        pressed = false
        breakUndoCoalescing()
        let length = words.length
        select(NSRange(location: min(selection.location, length), length: max(0, min(selection.length, length - selection.location))))
    }

    fileprivate func typed() {
        // An input method is in the middle of a character.
        if drawing || hasMarkedText() { return }
        restyle()
        changed()
        if !pressed { complete() }
    }

    override func unmarkText() {
        super.unmarkText()
        if look.text != string { typed() }
    }

    override func insertText(_ text: Any, replacementRange: NSRange) {
        let typed = (text as? NSAttributedString)?.string ?? text as? String
        if typed == " ", replacementRange.location == NSNotFound, change("space") { return }
        super.insertText(text, replacementRange: replacementRange)
    }

    /// A key that does something. False: what it does anywhere.
    fileprivate func does(_ command: Selector) -> Bool {
        if !offers.isEmpty {
            switch command {
            case #selector(moveDown(_:)): offered = min(offered + 1, offers.count - 1)
            case #selector(moveUp(_:)): offered = max(offered - 1, 0)
            case #selector(insertNewline(_:)), #selector(insertTab(_:)): take(offers[offered]); return true
            case #selector(cancelOperation(_:)): offer([]); return true
            default: return false
            }
            moved()
            return true
        }
        switch command {
        case #selector(insertNewline(_:)): return change("enter")
        case #selector(deleteBackward(_:)): return change("backspace")
        case #selector(deleteForward(_:)): return change("delete")
        case #selector(insertTab(_:)), #selector(insertBacktab(_:)):
            let back = command == #selector(insertBacktab(_:))
            // Only in a list, where it nests: elsewhere Tab goes on to the next control.
            if ["bullet", "numbered", "task", "code"].contains(look.line(at: caret)?.kind) { change(back ? "outdent" : "indent") }
            else if back { window?.selectPreviousKeyView(nil) } else { window?.selectNextKeyView(nil) }
            return true
        default: return false
        }
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        guard window?.firstResponder === self, isEditable, !hasMarkedText() else { return super.performKeyEquivalent(with: event) }
        let held = event.modifierFlags.intersection([.command, .shift, .option, .control])
        let key = event.charactersIgnoringModifiers?.lowercased() ?? ""
        switch (held, key) {
        case (.command, "b"): change("bold")
        case (.command, "i"): change("italic")
        case (.command, "u"): change("underline")
        case ([.command, .shift], "x"): change("strike")
        case ([.command, .shift], "h"): change("highlight")
        case ([.command, .shift], "l"): askLink()
        case (.command, "\r"): if !follow(), look.line(at: caret)?.kind == "task" { change(["tick": .int(look.row(at: caret))]) }
        default:
            // By the key's place: with Shift or Option it is another sign, and another one on every keyboard.
            let digits: [UInt16: Int] = [29: 0, 18: 1, 19: 2, 20: 3, 26: 7, 28: 8, 25: 9]
            switch (held, event.keyCode, digits[event.keyCode]) {
            case ([.command, .option], _, let level?) where level < 4: change(["heading": .int(level)])
            case ([.command, .shift], _, 7?): change(["insert": "numbered"])
            case ([.command, .shift], _, 8?): change("bullet")
            case ([.command, .shift], _, 9?): change("task")
            case (let held, 126, _) where held.isSuperset(of: [.command, .control]): change("up")
            case (let held, 125, _) where held.isSuperset(of: [.command, .control]): change("down")
            default: return super.performKeyEquivalent(with: event)
            }
        }
        return true
    }

    /// Asks where a link leads.
    func askLink() {
        guard isEditable else { return }
        let at = selectedRange()
        guard let about = desk.attempt({ try desk.call("note_link", [.string(string), .int(at.location), .int(NSMaxRange(at))]) })?.array, let start = about.first?.string else { return }
        let isLink = about[safe: 1]?.bool == true
        Task {
            guard let address = await Dialogs.type("Link", "Where the words lead, such as example.org", start: start, yes: isLink ? "Save" : "Add", none: isLink ? "Remove Link" : nil) else { return }
            window?.makeFirstResponder(self)
            setSelectedRange(at)
            change(["link": .string(address)])
        }
    }

    /// Follows the link the caret is in.
    @discardableResult
    private func follow(_ position: Int? = nil) -> Bool {
        guard let link = look.spans(at: position ?? caret, edges: true).first(where: { ["link", "wiki"].contains($0.style) }), let leads = link.leads else { return false }
        followed(link.style, leads)
        return true
    }

    private var caret: Int { NSMaxRange(selectedRange()) }
    func within(_ style: String) -> Bool { look.spans(at: caret).contains { $0.style == style } }
    var line: NoteLine? { look.line(at: caret) }

    // MARK: The clipboard

    override func copy(_: Any?) { picked() }
    override func cut(_: Any?) {
        guard isEditable, picked() else { return }
        put("", over: selectedRange(), then: NSRange(location: selectedRange().location, length: 0))
    }

    /// As plain words, without the marks.
    @discardableResult
    private func picked() -> Bool {
        let at = selectedRange()
        guard at.length > 0, let words = desk.attempt({ try desk.call("note_picked", [.string(string), .int(at.location), .int(NSMaxRange(at))]) })?.string else { return false }
        Pasteboard.put(words)
        return true
    }

    override func paste(_: Any?) {
        guard isEditable else { return }
        let board = NSPasteboard.general
        let files = Files.dropped(on: board)
        if !files.isEmpty { filesGiven(files) }
        else if let text = board.string(forType: .string)?.replacing("\r\n", with: "\n") {
            let at = selectedRange()
            put(text, over: at, then: NSRange(location: at.location + text.utf16.count, length: 0))
        } else if let picture = board.data(forType: .png) ?? board.data(forType: .tiff) { pictureGiven(picture) }
        else { shell.say("There is nothing on the clipboard that goes into a note.") }
    }

    override func validateUserInterfaceItem(_ item: NSValidatedUserInterfaceItem) -> Bool {
        // A text view of plain text does not know that it takes pictures and files.
        item.action == #selector(paste(_:)) ? isEditable : super.validateUserInterfaceItem(item)
    }

    // Files dropped are the note's; anything else goes where a text view puts it.
    override var acceptableDragTypes: [NSPasteboard.PasteboardType] { [.fileURL, .string] }
    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        let files = Files.dropped(on: sender.draggingPasteboard)
        if files.isEmpty { return super.performDragOperation(sender) }
        guard isEditable else { return false }
        setSelectedRange(NSRange(location: characterIndexForInsertion(at: convert(sender.draggingLocation, from: nil)), length: 0))
        filesGiven(files)
        return true
    }

    // MARK: What is being typed, offered

    private func complete() {
        let at = selectedRange()
        guard at.length == 0, isEditable else { return offer([]) }
        offer((try? desk.ask([Completion].self, "note_complete", [.string(string), .int(at.location), .string(note)])) ?? [])
    }

    private func offer(_ all: [Completion]) {
        if offers.isEmpty, all.isEmpty { return }
        (offers, offered) = (all, 0)
        moved()
    }

    func take(_ choice: Completion) {
        offer([])
        change(.object([choice.kind: .string(choice.id)]))
        window?.makeFirstResponder(self)
    }

    /// Where the offers go: under the caret, in the scroller's own measure.
    var under: CGPoint {
        guard let scroller = enclosingScrollView else { return .zero }
        let rect = place(of: caret)
        return convert(NSPoint(x: rect.minX, y: rect.maxY + 6), to: scroller.contentView).applying(CGAffineTransform(translationX: -scroller.contentView.bounds.minX, y: -scroller.contentView.bounds.minY))
    }

    override func resignFirstResponder() -> Bool {
        // A click on one of them takes the keyboard for a moment.
        Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(250))
            if let self, self.window?.firstResponder !== self { self.offer([]) }
        }
        return super.resignFirstResponder()
    }

    fileprivate func rest(_ new: NSRange, from old: NSRange) -> NSRange {
        // It never rests on a mark: what is typed next goes where it looks.
        if new.length > 0 || drawing || hasMarkedText() || look.text != string { return new }
        return NSRange(location: look.seen(new.location, from: NSMaxRange(old)), length: 0)
    }

    fileprivate func caretMoved() {
        if drawing || hasMarkedText() || look.text != string { return }
        if !offers.isEmpty { complete() }
        moved()
    }

    /// A click follows a link only with Command: else it is there to be written in.
    override func mouseDown(with event: NSEvent) {
        let at = characterIndexForInsertion(at: convert(event.locationInWindow, from: nil))
        if event.modifierFlags.contains(.command) || !isEditable, follow(at) { return }
        super.mouseDown(with: event)
    }

    // MARK: Drawing

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        place()
    }

    override func setFrameSize(_ size: NSSize) {
        let other = size.width != frame.width
        super.setFrameSize(size)
        if other { fit() }
    }

    /// The text in the middle, no wider than is good to read; beside it is still the text view, so a click there lands in it.
    private func fit() {
        textContainerInset = NSSize(width: max(32, (bounds.width - widest) / 2), height: 12)
        place()
    }

    private var size: CGFloat { letters.small ? 13 : 15 }
    private var usual: NSFont { styled(size, .regular) }

    private func styled(_ size: CGFloat, _ weight: NSFont.Weight, italic: Bool = false, mono: Bool = false) -> NSFont {
        let system = NSFont.systemFont(ofSize: size, weight: weight)
        var font = system
        if mono || letters.kind == "mono" { font = .monospacedSystemFont(ofSize: size, weight: weight) }
        else if letters.kind == "serif", let serif = system.fontDescriptor.withDesign(.serif) { font = NSFont(descriptor: serif, size: size) ?? system }
        return italic ? NSFont(descriptor: font.fontDescriptor.withSymbolicTraits(font.fontDescriptor.symbolicTraits.union(.italic)), size: size) ?? font : font
    }

    private func restyle() {
        let text = string
        let read = desk.attempt { try desk.ask(NoteLook.self, "note_look", .string(text)) }
        (count, outline) = (read?.count ?? "", read?.outline ?? [])
        let next = NoteText(text, read?.lines ?? [])
        // What was drawn before, and without lines everything is plain.
        let rows = next.lines.isEmpty != look.lines.isEmpty ? 0..<next.rows.count : next.changed(since: look)
        look = next
        guard let first = next.rows[safe: rows.lowerBound], !rows.isEmpty else { return place() }
        let whole = NSRange(location: first.start, length: min(next.rows[rows.upperBound - 1].end + 1, words.length) - first.start)
        drawing = true
        words.beginEditing()
        words.setAttributes([.font: usual, .foregroundColor: Look.shared.ink(.text), .paragraphStyle: paragraph()], range: whole)
        for row in rows where next.lines.indices.contains(row) { draw(row) }
        words.endEditing()
        layoutManager?.invalidateGlyphs(forCharacterRange: whole, changeInLength: 0, actualCharacterRange: nil)
        layoutManager?.invalidateLayout(forCharacterRange: whole, actualCharacterRange: nil)
        drawing = false
        typingAttributes = [.font: usual, .foregroundColor: Look.shared.ink(.text), .paragraphStyle: paragraph()]
        place()
    }

    private func paragraph(left: CGFloat = 0, above: CGFloat = 0, height: CGFloat? = nil) -> NSParagraphStyle {
        let style = NSMutableParagraphStyle()
        (style.firstLineHeadIndent, style.headIndent, style.paragraphSpacingBefore, style.paragraphSpacing) = (left, left, above, 3)
        if let height { (style.minimumLineHeight, style.maximumLineHeight) = (height, height) } else { style.lineHeightMultiple = 1.15 }
        return style
    }

    private func draw(_ row: Int) {
        let (at, line) = (look.rows[row], look.lines[row])
        let whole = NSRange(location: at.start, length: min(at.length + 1, words.length - at.start))
        var (font, colour, left, above): (NSFont, Tint, CGFloat, CGFloat) = (usual, .text, 0, 0)
        var struck = false
        // Bold and italic are made from the line's own letters.
        var (points, weight) = (size, NSFont.Weight.regular)
        switch line.kind {
        case "heading":
            points = size * [1: 1.6, 2: 1.32, 3: 1.15][line.detail, default: 1.05]
            (weight, above) = (.semibold, line.detail < 3 ? 10 : 4)
        case "quote": (left, colour) = (18, .dim)
        case "callout": left = 18
        case "summary": weight = .semibold
        case "code", "table": (points, left) = (size * 0.92, line.kind == "code" ? 14 : 0)
        case "edge": (points, left) = (size * 0.5, 14)
        case "bullet", "numbered", "task":
            left = MarkdownText.marker + MarkdownText.step * CGFloat(line.depth)
            if line.kind == "task", line.detail == 1 { (struck, colour) = (true, .hint) }
        default: break
        }
        let mono = line.kind == "code" || line.kind == "table"
        font = styled(points, weight, mono: mono)
        words.addAttributes([
            .font: font, .foregroundColor: Look.shared.ink(colour),
            .paragraphStyle: paragraph(left: left, above: above, height: line.kind == "file" ? NoteFileCard.height(of: file(line)) + 12 : nil),
        ], range: whole)
        if struck { words.addAttribute(.strikethroughStyle, value: NSUnderlineStyle.single.rawValue, range: whole) }
        for span in line.spans {
            guard span.count >= 3, let from = span[0].int, let to = span[1].int, let style = span[2].string, from < to, to <= at.length else { continue }
            let range = NSRange(location: at.start + from, length: to - from)
            // Two styles may lie over each other: each adds to what is there.
            func each(_ change: (NSFont) -> NSFont) {
                words.enumerateAttribute(.font, in: range) { known, part, _ in words.addAttribute(.font, value: change(known as? NSFont ?? font), range: part) }
            }
            switch style {
            case "bold": each { NSFontManager.shared.convert($0, toHaveTrait: .boldFontMask) }
            case "italic": each { NSFontManager.shared.convert($0, toHaveTrait: .italicFontMask) }
            case "strike": words.addAttribute(.strikethroughStyle, value: NSUnderlineStyle.single.rawValue, range: range)
            case "underline": words.addAttribute(.underlineStyle, value: NSUnderlineStyle.single.rawValue, range: range)
            case "code": words.addAttributes([.font: styled(points, weight, mono: true), .backgroundColor: Look.shared.ink(.raised)], range: range)
            case "highlight": words.addAttribute(.backgroundColor, value: Look.shared.ink(.mark), range: range)
            case "tag": words.addAttribute(.foregroundColor, value: Look.shared.ink(.accent), range: range)
            case "link", "wiki": words.addAttributes([.foregroundColor: Look.shared.ink(.accent), .underlineStyle: NSUnderlineStyle.single.rawValue], range: range)
            default: if let ink = Tint.ink(style) { words.addAttribute(.foregroundColor, value: Look.shared.ink(ink), range: range) }
            }
        }
        for hidden in look.hidden(row: row) { words.addAttribute(.unseen, value: true, range: NSRange(location: hidden.lowerBound, length: hidden.count)) }
        // The mark that has to stay so that the line has a height.
        if at.length > 0, look.hidden(row: row).reduce(0, { $0 + $1.count }) == at.length - 1, line.kind == "rule" || line.kind == "file" || line.prefix == at.length {
            words.addAttribute(.foregroundColor, value: NSColor.clear, range: NSRange(location: at.end - 1, length: 1))
        }
    }

    private func file(_ line: NoteLine) -> NoteFile {
        files.first { $0.hash == line.file } ?? NoteFile(hash: line.file ?? "", name: line.name ?? "", image: line.image)
    }

    /// Where the line with this position is drawn, in this view.
    private func place(of position: Int) -> NSRect {
        guard let layoutManager, let textContainer else { return .zero }
        layoutManager.ensureLayout(for: textContainer)
        var rect: NSRect
        if position >= words.length, layoutManager.extraLineFragmentTextContainer != nil || words.length == 0 { rect = layoutManager.extraLineFragmentRect } else {
            let glyph = min(layoutManager.glyphIndexForCharacter(at: min(position, words.length - 1)), max(layoutManager.numberOfGlyphs - 1, 0))
            rect = layoutManager.lineFragmentRect(forGlyphAt: glyph, effectiveRange: nil)
            let x = layoutManager.boundingRect(forGlyphRange: NSRange(location: glyph, length: 0), in: textContainer).minX
            (rect.origin.x, rect.size.width) = (x, 1)
        }
        return rect.offsetBy(dx: textContainerOrigin.x, dy: textContainerOrigin.y)
    }

    /// The boxes and the files over the text; what lies under it is drawn with the background.
    private func place() {
        var (check, card) = (0, 0)
        for (row, line) in look.lines.enumerated() where line.kind == "task" || line.kind == "file" {
            let at = look.rows[row]
            let rect = place(of: at.start + min(line.prefix, at.length))
            if line.kind == "task" {
                if check == checks.count {
                    let box = NSButton(checkboxWithTitle: "", target: self, action: #selector(tick))
                    box.toolTip = "Done or not (⌘Return)"
                    box.refusesFirstResponder = true
                    checks.append(box)
                    addSubview(box)
                }
                let box = checks[check]
                (box.tag, box.state, box.isEnabled) = (row, line.detail == 1 ? .on : .off, isEditable)
                box.setAccessibilityLabel((at.words as NSString).substring(from: min(line.prefix, at.length)))
                box.setFrameOrigin(NSPoint(x: textContainerOrigin.x + MarkdownText.step * CGFloat(line.depth) + 4, y: rect.midY - box.frame.height / 2))
                check += 1
            } else {
                let file = file(line)
                let look = NoteFileCard(file: file, editable: isEditable, rename: { [weak self] in self?.rename(row, file.hash) }, remove: { [weak self] in self?.remove(row, file.hash) })
                if card == cards.count {
                    let host = NSHostingView(rootView: look)
                    cards.append(host)
                    addSubview(host)
                } else { cards[card].rootView = look }
                cards[card].frame = NSRect(x: textContainerOrigin.x, y: rect.minY + 4, width: min(420, max(0, bounds.width - 2 * textContainerInset.width)), height: NoteFileCard.height(of: file))
                card += 1
            }
        }
        while checks.count > check { checks.removeLast().removeFromSuperview() }
        while cards.count > card { cards.removeLast().removeFromSuperview() }
        needsDisplay = true
    }

    @objc private func tick(_ box: NSButton) { if !change(["tick": .int(box.tag)]) { place() } }

    /// Changed on another device meanwhile, the card may be another file's: that one keeps its name.
    private func isStill(_ row: Int, _ hash: String) -> Bool {
        if look.lines[safe: row]?.file == hash { return true }
        shell.say("The note has changed. Try again.")
        return false
    }

    private func rename(_ row: Int, _ hash: String) {
        Task {
            let name = look.lines[safe: row]?.name ?? ""
            if let typed = await Dialogs.type("Rename the file", start: name, yes: "Rename"), isStill(row, hash) { change(["rename_file": [.int(row), .string(String(typed.prefix(200)))]]) }
        }
    }

    private func remove(_ row: Int, _ hash: String) {
        guard isStill(row, hash) else { return }
        setSelectedRange(NSRange(location: look.rows[row].start, length: 0))
        change("delete")
    }

    override func drawBackground(in rect: NSRect) {
        super.drawBackground(in: rect)
        let (left, wide) = (textContainerOrigin.x, bounds.width - 2 * textContainerInset.width)
        var row = 0
        while row < look.lines.count {
            let (line, at) = (look.lines[row], look.rows[row])
            defer { row += 1 }
            switch line.kind {
            case "bullet", "numbered":
                let place = place(of: at.start + min(line.prefix, at.length))
                if place.maxY >= rect.minY, place.minY <= rect.maxY {
                    let mark = NSAttributedString(string: line.kind == "bullet" ? "•" : "\(line.number ?? "1").", attributes: [.font: usual, .foregroundColor: Look.shared.ink(.hint)])
                    let size = mark.size()
                    mark.draw(at: NSPoint(x: left + MarkdownText.step * CGFloat(line.depth) + MarkdownText.marker - 8 - size.width, y: place.maxY - size.height - 1))
                }
            case "rule":
                Look.shared.ink(.cardLine).setFill()
                NSRect(x: left, y: place(of: at.start).midY, width: wide, height: 2).fill()
            case "code", "edge", "quote", "callout":
                // The lines that belong together have one ground.
                func family(_ kind: String) -> String { kind == "edge" ? "code" : kind }
                let first = place(of: at.start)
                while let next = look.lines[safe: row + 1], family(next.kind) == family(line.kind) { row += 1 }
                let last = place(of: look.rows[row].end)
                let ground = NSRect(x: left, y: first.minY - 2, width: wide, height: last.maxY - first.minY + 3)
                Look.shared.ink(line.kind == "callout" ? .accentSoft : .raised).setFill()
                NSBezierPath(roundedRect: ground, xRadius: 8, yRadius: 8).fill()
                if line.kind == "quote" || line.kind == "callout" {
                    Look.shared.ink(.accent).setFill()
                    NSBezierPath(roundedRect: NSRect(x: left, y: ground.minY, width: 3, height: ground.height), xRadius: 1.5, yRadius: 1.5).fill()
                }
            default: break
            }
        }
        if string.isEmpty {
            NSAttributedString(string: "Write, or type / for a list, a heading, a to-do…", attributes: [.font: usual, .foregroundColor: Look.shared.ink(.hint)])
                .draw(at: NSPoint(x: left, y: textContainerOrigin.y))
        }
    }
}

/// What AppKit asks and tells; and it leaves the marks out when glyphs are made.
@MainActor
private final class Helper: NSObject, NSTextViewDelegate, @preconcurrency NSLayoutManagerDelegate {
    weak var text: MarkdownText?

    func undoManager(for _: NSTextView) -> UndoManager? { text?.steps }
    func textDidChange(_: Notification) { text?.typed() }
    func textViewDidChangeSelection(_: Notification) { text?.caretMoved() }
    func textView(_: NSTextView, doCommandBy command: Selector) -> Bool { text?.does(command) ?? false }
    func textView(_: NSTextView, willChangeSelectionFromCharacterRange old: NSRange, toCharacterRange new: NSRange) -> NSRange { text?.rest(new, from: old) ?? new }

    func layoutManager(
        _ layout: NSLayoutManager, shouldGenerateGlyphs glyphs: UnsafePointer<CGGlyph>, properties: UnsafePointer<NSLayoutManager.GlyphProperty>,
        characterIndexes places: UnsafePointer<Int>, font: NSFont, forGlyphRange range: NSRange
    ) -> Int {
        guard let words = layout.textStorage else { return 0 }
        var (all, any) = (Array(UnsafeBufferPointer(start: properties, count: range.length)), false)
        for at in all.indices where places[at] < words.length && words.attribute(.unseen, at: places[at], effectiveRange: nil) != nil { (all[at], any) = (.null, true) }
        if !any { return 0 }
        layout.setGlyphs(glyphs, properties: all, characterIndexes: places, font: font, forGlyphRange: range)
        return range.length
    }
}

/// The text view with its scroller, in SwiftUI.
struct MarkdownPage: NSViewRepresentable {
    let text: MarkdownText
    func makeNSView(context _: Context) -> NSScrollView {
        let scroller = NSScrollView()
        (scroller.hasVerticalScroller, scroller.drawsBackground, scroller.documentView) = (true, false, text)
        return scroller
    }
    func updateNSView(_: NSScrollView, context _: Context) {}
}

/// A photo or a file in a note.
struct NoteFileCard: View {
    let file: NoteFile
    let editable: Bool
    let rename: () -> Void, remove: () -> Void
    @State private var picture: NSImage?

    static func height(of file: NoteFile) -> CGFloat { file.image && file.here ? 236 : 64 }
    private var name: String { file.name.isEmpty ? "File" : file.name }

    var body: some View {
        Button(action: open) {
            ZStack {
                if let picture { Color.dl(.raised).overlay { Image(nsImage: picture).resizable().scaledToFill() } } else {
                    HStack(spacing: 12) {
                        Image(systemName: file.image ? "photo" : "doc").font(.title2).foregroundStyle(Color.dl(.accent))
                        VStack(alignment: .leading) {
                            Text(name).voice(.strong).lineLimit(1).truncationMode(.middle)
                            Text(file.here ? file.size : "Not arrived yet").voice(.small, .dim)
                        }
                        Spacer(minLength: 0)
                    }
                    .padding(.horizontal, 14).frame(maxHeight: .infinity).background(Color.dl(.raised))
                }
            }
            .clipShape(.rect(cornerRadius: 12)).overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(Color.dl(.cardLine))).contentShape(.rect)
        }
        .buttonStyle(.plain).help(name).accessibilityLabel("\(name), \(file.here ? file.size : "not arrived yet")")
        .contextMenu {
            Button("Open", action: open)
            Button("Save a Copy…", action: save)
            if editable {
                Button("Rename…", action: rename)
                Button("Remove from the Note", action: remove)
            }
        }
        .task(id: "\(file.hash) \(file.here)") {
            picture = nil
            if file.image, file.here { picture = await NoteDoing.picture(file.hash) }
        }
    }

    private var missing: Bool {
        if !file.here { shell.say("This file has not arrived yet. It comes when the device it is on is connected.") }
        return !file.here
    }

    private func open() {
        if missing { return }
        Task {
            do { Files.open(try await desk.later(String.self, "note_do", ["open": [.string(file.hash), .string(name)]])) } catch { shell.say(error) }
        }
    }

    private func save() {
        guard !missing, let window = shell.window else { return }
        let panel = NSSavePanel()
        panel.nameFieldStringValue = name.replacing("/", with: "_")
        panel.beginSheetModal(for: window) { answer in
            guard answer == .OK, let to = panel.url else { return }
            // The engine writes only where there is no file. Beside the chosen one first: what is replaced goes when the copy is whole.
            let fresh = to.deletingLastPathComponent().appending(path: ".desklink-\(UUID().uuidString).tmp")
            Task {
                defer { try? FileManager.default.removeItem(at: fresh) }
                do {
                    _ = try await desk.later(JSON.self, "note_do", ["export": [.string(file.hash), .string(fresh.path(percentEncoded: false))]])
                    if FileManager.default.fileExists(atPath: to.path(percentEncoded: false)) { _ = try FileManager.default.replaceItemAt(to, withItemAt: fresh) } else { try FileManager.default.moveItem(at: fresh, to: to) }
                    shell.say("Saved as \(to.lastPathComponent)")
                } catch { shell.say(error) }
            }
        }
    }
}
