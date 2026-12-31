import AppKit
import DeskLinkModel

/// A view that types somewhere else: into a terminal, or on a device. Every way macOS has of typing works in it, input
/// methods and dead keys too; what is still being composed is drawn by the view itself.
@MainActor
class KeyCatcher: NSView, @preconcurrency NSTextInputClient {
    /// What an input method is in the middle of.
    private(set) var composing = "" { didSet { if composing != oldValue { composed() } } }
    var composes: Bool { !composing.isEmpty }

    /// Words that were typed.
    func typed(_: String) {}
    /// What is being composed is another word now.
    func composed() { needsDisplay = true }
    /// Where typing goes, in this view: the list of an input method opens there.
    var typingPlace: NSRect { bounds }

    override var acceptsFirstResponder: Bool { true }
    override var isFlipped: Bool { true }

    /// Lets macOS make words of a key. A key held down repeats, and does not offer accents: they would go to no text here.
    final func type(_ event: NSEvent) {
        if event.isARepeat, !composes, let words = event.characters, !words.isEmpty, words.unicodeScalars.allSatisfy({ $0.value >= 32 && !(0xF700...0xF8FF).contains($0.value) && $0.value != 127 }) { return typed(words) }
        interpretKeyEvents([event])
    }

    func insertText(_ string: Any, replacementRange _: NSRange) {
        let words = (string as? NSAttributedString)?.string ?? string as? String ?? ""
        composing = ""
        if !words.isEmpty { typed(words) }
    }

    func setMarkedText(_ string: Any, selectedRange _: NSRange, replacementRange _: NSRange) { composing = (string as? NSAttributedString)?.string ?? string as? String ?? "" }

    /// The input method was left in the middle: what it had is typed.
    func unmarkText() { insertText(composing, replacementRange: NSRange(location: NSNotFound, length: 0)) }
    func hasMarkedText() -> Bool { composes }
    func markedRange() -> NSRange { composes ? NSRange(location: 0, length: composing.utf16.count) : NSRange(location: NSNotFound, length: 0) }
    func selectedRange() -> NSRange { NSRange(location: 0, length: 0) }
    func attributedSubstring(forProposedRange _: NSRange, actualRange _: NSRangePointer?) -> NSAttributedString? { nil }
    func validAttributesForMarkedText() -> [NSAttributedString.Key] { [] }
    func characterIndex(for _: NSPoint) -> Int { NSNotFound }
    func firstRect(forCharacterRange _: NSRange, actualRange _: NSRangePointer?) -> NSRect { window?.convertToScreen(convert(typingPlace, to: nil)) ?? .zero }

    // Keys that type nothing were taken before; macOS would beep at the rest.
    override func doCommand(by _: Selector) {}

    override func resignFirstResponder() -> Bool {
        if composes { inputContext?.discardMarkedText() }
        composing = ""
        return super.resignFirstResponder()
    }
}
