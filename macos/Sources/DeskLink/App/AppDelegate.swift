import AppKit
import DeskLinkModel
import SwiftUI

/// DeskLink's life: it starts once, stays in the menu bar when its window is closed, and ends when it is quit.
@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, NSWindowDelegate, NSMenuItemValidation {
    private var menuBar: MenuBar?
    private let question = PairQuestion()
    /// What was asked for before the engine answered: files from Finder, a pressed link.
    private var waiting: [() -> Void] = []
    /// Opened at login, or with `--background`: only the icon in the menu bar.
    private var hidden = CommandLine.arguments.contains("--background")

    func applicationWillFinishLaunching(_: Notification) {
        // macOS says it in the event that opened the app, and only now.
        if let event = NSAppleEventManager.shared().currentAppleEvent, event.eventID == fourCC("oapp"),
            event.paramDescriptor(forKeyword: fourCC("prdt"))?.enumCodeValue == fourCC("lgit") { hidden = true }
        NSApp.setActivationPolicy(hidden ? .accessory : .regular)
        NSApp.mainMenu = MainMenu.make(self)
        NSApp.servicesProvider = self
    }

    func applicationDidFinishLaunching(_: Notification) {
        Messages.start()
        Look.shared.start()
        let window = makeWindow()
        shell.window = window
        menuBar = MenuBar()
        desk.happened = shell.take
        desk.followers = [question.look, menuBar!.draw, MediaKeys.shared.draw, Dock.draw, ScreenWindow.known]
        Files.clearHanded()
        if !hidden { shell.raise() }
        Task {
            // After the window is up: the first look at the paired devices then finds somebody to tell.
            await desk.start()
            shell.seen(shell.isVisible)
            waiting.forEach { $0() }
            waiting = []
            // macOS asks once, and answers at once after that.
            if desk.running { await Messages.ask() }
        }
        // A permission given or taken in System Settings is seen when the person comes back.
        NotificationCenter.default.addObserver(forName: NSApplication.didBecomeActiveNotification, object: nil, queue: .main) { _ in
            Task { await Messages.look() }
        }
        // macOS ends or the person signs out: what DeskLink changed is put back in `applicationWillTerminate`.
        NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.didWakeNotification, object: nil, queue: .main) { _ in
            Task { @MainActor in if desk.running { desk.look() } }
        }
    }

    private func makeWindow() -> NSWindow {
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 1120, height: 760),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView], backing: .buffered, defer: false)
        window.title = "DeskLink"
        window.titlebarAppearsTransparent = true
        window.titleVisibility = .hidden
        window.isReleasedWhenClosed = false
        window.contentMinSize = NSSize(width: 640, height: 440)
        window.contentView = NSHostingView(rootView: MainView().worn())
        window.center()
        // Where it was last time, and never off every screen: AppKit sees to that.
        window.setFrameAutosaveName("DeskLink")
        window.delegate = self
        return window
    }

    // Closing the window does not end DeskLink.
    func windowShouldClose(_ window: NSWindow) -> Bool {
        window.orderOut(nil)
        shell.seen(false)
        // Out of the Dock too, unless a device's screen is still open.
        if !ScreenWindow.anyOpen { NSApp.setActivationPolicy(.accessory) }
        // Said the first time only: closing did not end it.
        if desk.running { desk.attempt { try desk.call("closed") } }
        return false
    }

    func windowDidMiniaturize(_: Notification) { shell.seen(false) }
    func windowDidDeminiaturize(_: Notification) { shell.seen(true) }
    func applicationShouldTerminateAfterLastWindowClosed(_: NSApplication) -> Bool { false }
    func applicationSupportsSecureRestorableState(_: NSApplication) -> Bool { true }

    /// Opened once more, or its Dock icon was pressed.
    func applicationShouldHandleReopen(_: NSApplication, hasVisibleWindows _: Bool) -> Bool {
        shell.raise()
        return false
    }

    /// An open note that cannot be saved keeps DeskLink running, unless the Mac itself is going.
    func applicationShouldTerminate(_: NSApplication) -> NSApplication.TerminateReply {
        if shell.saveNote() { return .terminateNow }
        let reason = NSAppleEventManager.shared().currentAppleEvent?.attributeDescriptor(forKeyword: fourCC("why?"))
        if reason != nil {
            shell.rescueNote()
            return .terminateNow
        }
        shell.raise()
        shell.say("DeskLink did not quit, so the open note is not lost. Go to another page and its text is copied.", .warning, stays: true)
        return .terminateCancel
    }

    func applicationWillTerminate(_: Notification) {
        MediaKeys.shared.stop()
        Messages.stop()
        desk.stop()
    }

    // MARK: What other programs hand over

    /// A pressed `tel:` link.
    func application(_: NSApplication, open urls: [URL]) {
        whenReady {
            for url in urls {
                if url.isFileURL { self.send([url]) } else if url.scheme?.lowercased() == "tel" {
                    shell.raise()
                    After.run("dial_link", .string(url.absoluteString))
                }
            }
        }
    }

    /// "Send with DeskLink" in Finder's right-click menu: they go, and no window opens.
    @objc func sendFiles(_ pasteboard: NSPasteboard, userData _: String, error: AutoreleasingUnsafeMutablePointer<NSString>) {
        let files = Files.dropped(on: pasteboard)
        if files.isEmpty { return error.pointee = "There was no file to send." }
        whenReady { self.send(files) }
    }

    private func send(_ files: [URL]) {
        do { try desk.call("send_files", JSON(files.map { $0.path(percentEncoded: false) })) } catch {
            // No window is open: a message says why.
            Messages.show(Message(id: "desklink-error", (error as? EngineError)?.words ?? error.localizedDescription))
        }
    }

    private func whenReady(_ act: @escaping () -> Void) {
        if desk.begun { if desk.running { act() } else { shell.raise() } } else { waiting.append(act) }
    }

    // MARK: The menus

    func applicationDockMenu(_: NSApplication) -> NSMenu? {
        guard let device = desk.current else { return nil }
        let menu = NSMenu()
        menu.addItem(MainMenu.item("New Note", #selector(newNote), "", self))
        menu.addItem(MainMenu.item("Send Files to \(device.name)…", #selector(sendFilesMenu), "", self))
        menu.addItem(MainMenu.item("Show \(device.name)'s Screen", #selector(showScreen), "", self))
        return menu
    }

    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        switch item.action {
        case #selector(openPage(_:)), #selector(newNote), #selector(sendFilesMenu), #selector(showScreen), #selector(dial), #selector(find), #selector(sendLink):
            desk.current != nil && !shell.pairing
        default: true
        }
    }

    @objc func openPage(_ item: NSMenuItem) {
        shell.raise()
        shell.open(Page.allCases[item.tag])
    }
    @objc func newNote() {
        shell.raise()
        shell.open(.notes, NotesPage.new)
    }
    @objc func dial() {
        shell.raise()
        shell.open(.contacts, ContactsPage.dialPad)
    }
    @objc func find() {
        shell.raise()
        shell.finding.toggle()
    }
    @objc func sendFilesMenu() { shell.open(dialog: "files") }
    @objc func sendLink() { shell.open(dialog: "link") }
    @objc func showScreen() { if let device = desk.current { ScreenWindow.ask(device) } }
    @objc func openSettings() {
        shell.raise()
        shell.open(.settings)
    }
    @objc func about() { shell.open(dialog: "about") }
    @objc func history() { shell.open(dialog: "history") }
    @objc func shortcuts() { shell.open(dialog: "shortcuts") }
    @objc func guide() { shell.open(dialog: "guide") }
    @objc func pair() {
        shell.raise()
        shell.openPairing()
    }
    @objc func checkForUpdates() {
        shell.raise()
        desk.attempt { try desk.call("show_update") }
    }
}

/// The menu bar's menus, with every key that does something.
@MainActor
enum MainMenu {
    static func item(_ title: String, _ action: Selector?, _ key: String, _ target: AnyObject? = nil, shift: Bool = false, option: Bool = false) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: action, keyEquivalent: key)
        item.target = target
        item.keyEquivalentModifierMask = [.command, shift ? .shift : [], option ? .option : []]
        return item
    }

    static func make(_ app: AppDelegate) -> NSMenu {
        let bar = NSMenu()
        @discardableResult
        func menu(_ title: String, _ items: [NSMenuItem]) -> NSMenu {
            let menu = NSMenu(title: title)
            items.forEach(menu.addItem)
            let holder = NSMenuItem()
            holder.submenu = menu
            bar.addItem(holder)
            return menu
        }
        let line = NSMenuItem.separator
        let services = NSMenuItem(title: "Services", action: nil, keyEquivalent: "")
        services.submenu = NSMenu()
        NSApp.servicesMenu = services.submenu
        menu("DeskLink", [
            item("About DeskLink", #selector(AppDelegate.about), "", app), item("Check for Updates…", #selector(AppDelegate.checkForUpdates), "", app), line(),
            item("Settings…", #selector(AppDelegate.openSettings), ",", app), line(), services, line(),
            item("Hide DeskLink", #selector(NSApplication.hide(_:)), "h"), item("Hide Others", #selector(NSApplication.hideOtherApplications(_:)), "h", option: true),
            item("Show All", #selector(NSApplication.unhideAllApplications(_:)), ""), line(),
            item("Quit DeskLink", #selector(NSApplication.terminate(_:)), "q"),
        ])
        menu("File", [
            item("New Note", #selector(AppDelegate.newNote), "n", app), line(),
            item("Send Files…", #selector(AppDelegate.sendFilesMenu), "o", app), item("Send a Link…", #selector(AppDelegate.sendLink), "l", app),
            item("Dial a Number…", #selector(AppDelegate.dial), "d", app, shift: true), line(),
            item("Pair a Device…", #selector(AppDelegate.pair), "", app), line(),
            item("Close Window", #selector(NSWindow.performClose(_:)), "w"),
        ])
        menu("Edit", [
            item("Undo", Selector(("undo:")), "z"), item("Redo", Selector(("redo:")), "z", shift: true), line(),
            item("Cut", #selector(NSText.cut(_:)), "x"), item("Copy", #selector(NSText.copy(_:)), "c"), item("Paste", #selector(NSText.paste(_:)), "v"),
            item("Select All", #selector(NSText.selectAll(_:)), "a"),
        ])
        let full = item("Enter Full Screen", #selector(NSWindow.toggleFullScreen(_:)), "f")
        full.keyEquivalentModifierMask = [.command, .control]
        let pages = Page.allCases.dropLast().enumerated().map { at, page -> NSMenuItem in
            let one = item(page.title, #selector(AppDelegate.openPage(_:)), "\(at + 1)", app)
            one.tag = at
            return one
        }
        menu("View", pages + [
            line(), item("Find Anything…", #selector(AppDelegate.find), "k", app), item("Device's Screen", #selector(AppDelegate.showScreen), "s", app, shift: true),
            item("Connection History", #selector(AppDelegate.history), "y", app), line(),
            full,
        ])
        NSApp.windowsMenu = menu("Window", [item("Minimize", #selector(NSWindow.performMiniaturize(_:)), "m"), item("Zoom", #selector(NSWindow.performZoom(_:)), "")])
        NSApp.helpMenu = menu("Help", [
            item("Keyboard Shortcuts", #selector(AppDelegate.shortcuts), "/", app), item("Get Started", #selector(AppDelegate.guide), "", app),
        ])
        return bar
    }
}

/// How far the files that move now are, on the Dock icon.
@MainActor
enum Dock {
    static func draw() {
        let badge = Progress.words(desk.state.transfers)
        if NSApp.dockTile.badgeLabel != badge { NSApp.dockTile.badgeLabel = badge }
    }
}
