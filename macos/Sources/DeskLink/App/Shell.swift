import AppKit
import DeskLinkModel
import Observation
import SwiftUI

enum Page: String, CaseIterable, Identifiable {
    case home, files, notes, notifications, terminals, contacts, settings
    var id: String { rawValue }
    var title: String { rawValue.capitalized }
    var symbol: String {
        switch self {
        case .home: "house"
        case .files: "folder"
        case .notes: "note.text"
        case .notifications: "bell"
        case .terminals: "terminal"
        case .contacts: "person.crop.circle"
        case .settings: "gearshape"
        }
    }
}

/// The dialogs with more in them than a question.
enum Sheet: Identifiable {
    case guide(Guide), about(AboutWords), shortcuts, check, password, permissions
    case history(Device?), link(Device), update(Offer), reminder(String, ReminderForm)
    var id: String {
        switch self {
        case .guide: "guide"
        case .about: "about"
        case .shortcuts: "shortcuts"
        case .check: "check"
        case .password: "password"
        case .permissions: "permissions"
        case .history: "history"
        case .link: "link"
        case .update: "update"
        case .reminder: "reminder"
        }
    }
}

/// What the main window shows, and the ways to change it. What the engine asks for and what a person presses both end here.
@MainActor @Observable
final class Shell {
    enum Tone { case plain, warning, error }
    struct Line: Equatable { let words: String, tone: Tone }

    private(set) var page = Page.home
    /// The code to pair with is over the page.
    var pairing = false
    /// Before there is a device: only this Mac's own settings can be opened.
    var settingsAlone = false
    var finding = false
    var sheet: Sheet?
    /// What just happened, said once over whatever is shown; it goes by itself.
    private(set) var said: Line?
    /// What a page is asked to show: a note, a settings section, the dial pad. The page takes it.
    var thing: String?
    /// One that is to be read again after what took its place.
    @ObservationIgnored private var kept: Line?
    @ObservationIgnored private var quiet: Task<Void, Never>?
    @ObservationIgnored weak var window: NSWindow?
    /// The open note's way to be saved before its page goes; false: it could not be.
    @ObservationIgnored var saveNote: @MainActor () -> Bool = { true }
    /// Puts the open note's words on the clipboard when nothing else can be done.
    @ObservationIgnored var rescueNote: @MainActor () -> Void = {}

    var isVisible: Bool { window?.isVisible == true }
    var inFront: Bool { NSApp.isActive && window?.isKeyWindow == true }

    /// Shows the window and brings it to the front.
    func raise() {
        guard let window else { return }
        NSApp.setActivationPolicy(.regular)
        if window.isMiniaturized { window.deminiaturize(nil) }
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        seen(true)
    }

    func seen(_ visible: Bool) {
        if desk.running { desk.attempt { try desk.call("visible", JSON(visible)) } }
        TerminalView.shared.seen(visible)
    }

    func open(_ to: Page, _ thing: String? = nil) {
        guard desk.current != nil || !desk.state.known else {
            if to == .settings { settingsAlone = true } else { say("Pair a device first. This opens once there is one.") }
            return
        }
        self.thing = thing
        (pairing, page) = (false, to)
    }

    func openPairing() { (settingsAlone, pairing) = (false, true) }

    /// One of the dialogs by the engine's name for it, about the device the window is about.
    func open(dialog: String) {
        let about = desk.current
        raise()
        switch dialog {
        case "pair": openPairing()
        case "history": sheet = .history(about)
        case "guide": if let guide = desk.attempt({ try desk.ask(Guide.self, "guide", JSON(about?.id)) }) { sheet = .guide(guide) }
        case "about": if let words = desk.attempt({ try desk.ask(AboutWords.self, "about") }) { sheet = .about(words) }
        case "shortcuts": sheet = .shortcuts
        case "check": sheet = .check
        case "password": sheet = .password
        case "permissions": sheet = .permissions
        case "screen": if let about { ScreenWindow.open(about.id) }
        case "files": if let about { Files.choose(for: about) }
        case "link": if let about { sheet = .link(about) }
        default: Log.write("No dialog is called \(dialog)")
        }
    }

    func say(_ words: String, _ tone: Tone = .plain, stays: Bool = false) {
        // Nobody sees a line in a window that is closed.
        if !isVisible, tone != .error { return Messages.show(Message(id: "desklink-said", words)) }
        let line = Line(words: words, tone: tone)
        said = line
        AccessibilityNotification.Announcement(words).post()
        quiet?.cancel()
        if stays { return kept = line }
        quiet = Task { [weak self] in
            // What went wrong takes longer to read, and matters more.
            try? await Task.sleep(for: .seconds(tone == .error ? 12 : 5))
            if !Task.isCancelled { self?.unsay() }
        }
    }

    func say(_ error: Error) { say((error as? EngineError)?.words ?? error.localizedDescription, .error) }

    func unsay() {
        if said == kept { kept = nil }
        said = kept
    }

    /// Something the engine says once.
    func take(_ what: String, _ value: JSON) {
        switch what {
        case "say": if let words = value.string { say(words) }
        case "error":
            let (words, lasting) = (value["words"]?.string ?? "", value["lasting"]?.bool == true)
            say(words, .error, stays: lasting)
            if !inFront, !lasting { Messages.show(Message(id: "desklink-error", words)) }
        case "tell": Messages.take(value)
        case "ring": Messages.take(value, ring: true)
        // Also of use to a person who is not looking; in the window it is on the page, or a line at the bottom.
        case "aside" where !inFront: Messages.take(value)
        case "aside" where page != .notifications:
            if let said = value["say"] { say([said["title"]?.string, said["body"]?.string].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " — ")) }
        case "question": if let question = try? value.read(Question.self) { Dialogs.bring(question) }
        case "screen": if let device = value.string { ScreenWindow.open(device) }
        case "picture": if let device = value.string { ScreenWindow.changed(device) }
        case "update": if let offer = try? value.read(Offer.self) { bring(offer) }
        // The scan is done: on to the device it paired.
        case "paired": if let device = value.string { desk.choose(device); open(.home) }
        case "terminal": TerminalView.shared.heard(value.string)
        default: break
        }
    }

    /// One nobody asked for waits for a calmer moment: the engine says it again.
    private func bring(_ offer: Offer) {
        if !offer.asked, sheet != nil || pairing || window?.attachedSheet != nil { return }
        if offer.asked { raise() }
        if isVisible { sheet = .update(offer) }
    }
}

@MainActor let shell = Shell()

/// What the engine leaves for the window after something was pressed: a page to show, a file to open, words to say.
@MainActor
enum After {
    /// Presses a message's button, or the message itself, and does what is left.
    static func press(_ deed: Deed, typed: String? = nil) { run("press", deed.json(typed: typed)) }

    /// Asks the engine for something and does what is left. A reason it cannot be done is said.
    static func run(_ call: String, _ with: JSON = .null) {
        if let left = desk.attempt({ try desk.call(call, with) }) { finish(left) }
    }

    private static func finish(_ done: JSON) {
        // First: a page, the settings too, opens about the device the window is about. An empty one is none.
        if let device = done["device"]?.string, !device.isEmpty { desk.choose(device) }
        if let words = done["copy"]?.string { Pasteboard.put(words) }
        if let question = done["ask"].flatMap({ try? $0.read(Question.self) }) { Dialogs.bring(question) }
        // A section of the settings, by its number, or the files.
        let section = done["show"]?["Settings"]?.int.map(String.init)
        let page = done["page"]?.string ?? (section != nil ? "settings" : done["show"] != nil ? "files" : nil)
        if let page = page.flatMap(Page.init) { shell.open(page, section ?? done["thing"]?.string) }
        if page != nil || done["window"] != nil { shell.raise() }
        if let file = done["open"]?.string { Files.open(file) }
        if let file = done["reveal"]?.string { Files.reveal(file) }
        if let tell = done["tell"] { Messages.take(tell) }
        if let words = done["say"]?.string { shell.say(words) }
        if let need = done["need"].flatMap({ try? $0.read(Need.self) }) { Dialogs.explain(need, desk.current?.id) }
        if let screen = done["screen"]?.string { ScreenWindow.open(screen) }
        if let dialog = done["dialog"]?.string { shell.open(dialog: dialog) }
    }
}

@MainActor
enum Pasteboard {
    static func put(_ words: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(words, forType: .string)
    }

    static func copy(_ words: String) {
        put(words)
        shell.say("Copied")
    }

    static func put(file path: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.writeObjects([URL(filePath: path) as NSURL])
    }

    static var words: String? { NSPasteboard.general.string(forType: .string) }
}
