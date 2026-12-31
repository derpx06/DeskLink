import AVFoundation
import AppKit
import DeskLinkModel
import Observation
import SwiftUI

/// A window on a device's screen, one for each device: its picture, and the mouse and the keyboard for it.
@MainActor
final class ScreenWindow: NSObject, NSWindowDelegate {
    private static var all: [String: ScreenWindow] = [:]
    static var anyOpen: Bool { !all.isEmpty }

    /// What it shows, for the views in it.
    @Observable final class Model {
        fileprivate(set) var look: ViewerLook?
        fileprivate(set) var full = false
        /// What an input method is in the middle of.
        fileprivate(set) var composing = ""
        let device: String
        fileprivate init(_ device: String) { self.device = device }
        /// Its Back, Home and Recents, which a computer has not.
        var keys: Bool { look?.picture == true && look?.phoneKeys == true && !full }
    }

    private let model: Model
    private let stage: ScreenStage
    private let window: NSWindow
    private var looking: Task<Void, Never>?
    private var wide: Bool?

    /// Shows it, or why it cannot be shown.
    static func ask(_ device: Device) { if let why = device.blocker("screen") { Dialogs.explain(why, device.id) } else { open(device.id) } }

    /// The window it already has, or a new one.
    static func open(_ device: String) {
        guard desk.known(device) != nil else { return }
        let one = all[device] ?? ScreenWindow(device)
        all[device] = one
        NSApp.setActivationPolicy(.regular)
        one.window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        one.window.makeFirstResponder(one.stage)
    }

    /// Its picture came or went.
    static func changed(_ device: String) { all[device]?.look() }

    /// After every new state: one that is no longer paired will never show anything again.
    static func known() { for (device, one) in all { if let now = desk.known(device) { one.window.title = now.name } else { one.window.close() } } }

    private init(_ device: String) {
        model = Model(device)
        stage = ScreenStage(model)
        window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 400, height: 860), styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView], backing: .buffered, defer: false)
        super.init()
        window.title = desk.known(device)?.name ?? "DeskLink"
        (window.titlebarAppearsTransparent, window.titleVisibility, window.isReleasedWhenClosed) = (true, .hidden, false)
        window.appearance = NSAppearance(named: .darkAqua)
        window.backgroundColor = NSColor(hex: "#0E0D0C")
        window.contentMinSize = NSSize(width: 280, height: 300)
        window.collectionBehavior = [.fullScreenPrimary]
        window.contentView = NSHostingView(rootView: ScreenPage(model: model, stage: stage))
        window.delegate = self
        fit(9, 20)
        window.center()
        desk.attempt { try desk.call("viewer_open", .string(device)) }
        looking = Task { [weak self] in
            // The words, the notice and the sound change without a word from the engine.
            while !Task.isCancelled {
                self?.look()
                try? await Task.sleep(for: .milliseconds(200))
            }
        }
    }

    private func look() {
        let device = model.device
        guard let now = try? desk.ask(ViewerLook.self, "viewer_look", .string(device)) else { return }
        if now != model.look { model.look = now }
        stage.look = now
        // The layer comes with a count of its own, which is given back here: the stage holds it by itself.
        let place = now.picture ? (try? desk.call("picture", .string(device)))?.int : nil
        stage.show(place.flatMap { UnsafeMutableRawPointer(bitPattern: $0) }.map { Unmanaged<AVSampleBufferDisplayLayer>.fromOpaque($0).takeRetainedValue() })
        // The device was turned.
        if now.picture, let size = now.screen, size.count == 2, size[0] > 0, size[1] > 0, wide != (size[0] > size[1]), !model.full, !window.isZoomed {
            wide = size[0] > size[1]
            fit(CGFloat(size[0]), CGFloat(size[1]))
        }
    }

    /// Gives the window the screen's shape, so there are no bars beside the picture. It keeps its middle.
    private func fit(_ wide: CGFloat, _ high: CGFloat) {
        guard let area = (window.screen ?? .main)?.visibleFrame else { return }
        // Around the picture: the head, the edges, and the phone's keys where there are any.
        let (frame, edge) = (ScreenPage.head + 8 + (model.keys ? ScreenPage.keys : 0), CGFloat(16))
        let most: CGFloat = wide > high ? 1060 : 820
        let scale = min(most / max(wide, high), (area.width * 0.94 - edge) / wide, (area.height * 0.94 - frame) / high)
        let size = NSSize(width: max(280, wide * scale + edge), height: max(300, high * scale + frame))
        let before = window.frame
        let x = min(max(before.midX - size.width / 2, area.minX), max(area.minX, area.maxX - size.width))
        let y = min(max(before.midY - size.height / 2, area.minY), max(area.minY, area.maxY - size.height))
        window.setFrame(NSRect(origin: NSPoint(x: x, y: y), size: size), display: true)
    }

    func windowDidBecomeKey(_: Notification) { window.makeFirstResponder(stage) }
    func windowDidResignKey(_: Notification) { stage.letGo() }
    func windowDidEnterFullScreen(_: Notification) { model.full = true }
    func windowDidExitFullScreen(_: Notification) { model.full = false }

    func windowWillClose(_: Notification) {
        looking?.cancel()
        stage.letGo()
        stage.show(nil)
        desk.attempt { try desk.call("viewer_close", .string(model.device)) }
        ScreenWindow.all[model.device] = nil
        if !ScreenWindow.anyOpen, !shell.isVisible, shell.window?.isMiniaturized != true { NSApp.setActivationPolicy(.accessory) }
    }
}

/// The picture, and everything that is pressed, turned and typed on it.
@MainActor
final class ScreenStage: KeyCatcher, NSMenuItemValidation {
    /// A press that moves less is a tap; one held longer, still, is a long press.
    private static let slop: CGFloat = 8, hold: TimeInterval = 0.5
    /// The phone's units for a point of a trackpad; a notch of a wheel is three of them, a line or so.
    private static let units: CGFloat = 0.1

    private let model: ScreenWindow.Model
    var look: ViewerLook?
    private var picture: AVSampleBufferDisplayLayer?
    private var press: (at: NSPoint, time: TimeInterval)?
    private var swiping = false

    init(_ model: ScreenWindow.Model) {
        self.model = model
        super.init(frame: .zero)
        wantsLayer = true
        layer?.cornerRadius = 12
        layer?.masksToBounds = true
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("The screen of \(desk.known(model.device)?.name ?? "the device"). What you type goes to it. Control Tab leaves it")
    }

    @available(*, unavailable) required init?(coder _: NSCoder) { fatalError() }

    func show(_ next: AVSampleBufferDisplayLayer?) {
        if next === picture { return }
        picture?.removeFromSuperlayer()
        picture = next
        guard let next else { return }
        next.videoGravity = .resizeAspect
        layer?.addSublayer(next)
        needsLayout = true
    }

    override func layout() {
        super.layout()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        picture?.frame = bounds
        CATransaction.commit()
    }

    override func composed() { model.composing = composing }
    override var typingPlace: NSRect { NSRect(x: bounds.midX, y: bounds.maxY - 40, width: 1, height: 24) }
    /// A click that brings the window to the front is only that.
    override func acceptsFirstMouse(for _: NSEvent?) -> Bool { false }

    // MARK: The mouse

    /// Where a point is on the device; nil beside the picture.
    private func place(_ at: NSPoint) -> [String: JSON]? {
        guard let size = look?.screen, size.count == 2, let on = onPicture(x: at.x, y: at.y, view: (bounds.width, bounds.height), picture: (size[0], size[1])) else { return nil }
        return ["x": .int(on.x), "y": .int(on.y)]
    }

    private func point(_ on: [String: JSON]?, _ what: String? = nil) {
        guard var body = on else { return }
        if let what { body[what] = true }
        do { try desk.call("viewer_point", [.string(model.device), .object(body)]) } catch { Log.write("The mouse was not passed on: \(error)") }
    }

    private func at(_ event: NSEvent) -> NSPoint { convert(event.locationInWindow, from: nil) }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        if event.modifierFlags.contains(.control) { return rightMouseDown(with: event) }
        (press, swiping) = ((at(event), event.timestamp), false)
    }

    override func mouseDragged(with event: NSEvent) {
        guard let press else { return }
        let now = at(event)
        if !swiping {
            guard hypot(now.x - press.at.x, now.y - press.at.y) >= ScreenStage.slop, let began = place(press.at) else { return }
            swiping = true
            point(began, "singlehold")
        }
        point(place(now))
    }

    override func mouseUp(with event: NSEvent) {
        guard let press else { return }
        // A long press is told once it has ended; the phone holds it for its own time.
        if swiping { point(place(at(event))) } else { point(place(press.at), event.timestamp - press.time >= ScreenStage.hold ? "rightclick" : "singleclick") }
        letGo()
    }

    // A phone has Back and Home there; a computer has the buttons themselves, where they were pressed.
    private var phone: Bool { look?.phoneKeys != false }
    override func rightMouseDown(with event: NSEvent) { if phone { point([:], "backclick") } else { point(place(at(event)), "rightclick") } }
    override func otherMouseDown(with event: NSEvent) { if event.buttonNumber == 2 { point(phone ? [:] : place(at(event)), "middleclick") } }

    /// Whatever ends a swipe, the finger comes up on the device.
    func letGo() {
        if swiping { point([:], "singlerelease") }
        (press, swiping) = (nil, false)
    }

    override func scrollWheel(with event: NSEvent) {
        guard var body = place(at(event)) else { return }
        func units(_ by: CGFloat) -> Double { Double(event.hasPreciseScrollingDeltas ? by * ScreenStage.units : by * 3) }
        let (x, y) = (units(event.scrollingDeltaX), units(event.scrollingDeltaY))
        if x == 0, y == 0 { return }
        (body["dx"], body["dy"]) = (.number(x), .number(y))
        point(body, "scroll")
    }

    // MARK: The keyboard

    private var shows: Bool { look?.picture == true }

    private func pass(_ body: JSON) {
        if !shows { return }
        do { try desk.call("viewer_type", [.string(model.device), body]) } catch { shell.say(error) }
    }

    override func typed(_ words: String) { pass(["key": .string(words)]) }

    override func keyDown(with event: NSEvent) {
        if composes { return type(event) }
        let held = event.modifierFlags.intersection([.shift, .control, .option, .command])
        let name = Keyboard.name(event.keyCode)
        // Without a picture there is nothing to type to: Tab goes on to the buttons. With one, Control takes it there.
        if name == "Tab", !shows || held.contains(.control) {
            if held.contains(.shift) { window?.selectPreviousKeyView(nil) } else { window?.selectNextKeyView(nil) }
            return
        }
        if name == "Escape", model.full { window?.toggleFullScreen(nil); return }
        if held.contains(.command) { return super.keyDown(with: event) }
        let with: [String: JSON] = ["shift": .bool(held.contains(.shift)), "ctrl": .bool(held.contains(.control)), "alt": .bool(held.contains(.option)), "super": false]
        if let special = Keyboard.special(event.keyCode) { return pass(.object(with.merging(["specialKey": .int(special)]) { one, _ in one })) }
        if held.contains(.control) {
            let letter = Keyboard.letter(event.keyCode, typed: event.charactersIgnoringModifiers ?? "").lowercased()
            if letter.count == 1, ("a"..."z").contains(letter) { pass(.object(with.merging(["key": .string(letter)]) { one, _ in one })) }
            return
        }
        type(event)
    }

    // The Mac's own keys for these do on the device what Control does there.
    private func shortcut(_ letter: String) { pass(["key": .string(letter), "ctrl": true, "shift": false, "alt": false, "super": false]) }
    @objc func copy(_: Any?) { shortcut("c") }
    @objc func cut(_: Any?) { shortcut("x") }
    @objc func undo(_: Any?) { shortcut("z") }
    override func selectAll(_: Any?) { shortcut("a") }
    /// What this Mac has copied is typed there.
    @objc func paste(_: Any?) { if let words = Pasteboard.words { typed(words.replacing("\r\n", with: "\n")) } }
    func validateMenuItem(_: NSMenuItem) -> Bool { shows }
}

private struct Stage: NSViewRepresentable {
    let stage: ScreenStage
    func makeNSView(context _: Context) -> ScreenStage { stage }
    func updateNSView(_: ScreenStage, context _: Context) {}
}

/// What is around the picture. Always dark, as a screen in a frame.
private struct ScreenPage: View {
    static let head: CGFloat = 44, keys: CGFloat = 56
    let model: ScreenWindow.Model, stage: ScreenStage

    private var device: Device? { desk.known(model.device) }

    var body: some View {
        VStack(spacing: 0) {
            if !model.full { head }
            if let notice = model.look?.notice, model.look?.picture == true { strip(notice) }
            Stage(stage: stage).overlay { if let look = model.look, !look.picture { waiting(look) } }
                .overlay(alignment: .bottom) {
                    if !model.composing.isEmpty { Text(model.composing).font(.title3).underline().padding(8).background(Color(hex: "#2A2826"), in: .rect(cornerRadius: 8)).padding(16).allowsHitTesting(false) }
                }
                .padding(.horizontal, model.full ? 0 : 8).padding(.bottom, model.full ? 0 : 8)
            if model.keys { phoneKeys }
        }
        .foregroundStyle(.white).background(Color(hex: "#0E0D0C")).environment(\.colorScheme, .dark).ignoresSafeArea()
    }

    private var head: some View {
        HStack(spacing: 8) {
            VStack(alignment: .leading, spacing: 0) {
                Text(device?.name ?? "").font(Voice.serif(17)).lineLimit(1)
                HStack(spacing: 5) {
                    Dot(tone: device?.shown.tone ?? "", size: 6)
                    Text(about).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
            }
            Spacer(minLength: 4)
            let hearing = model.look?.hearing == true
            IconButton(hearing ? "Its sound plays here" : "Its sound is off here", hearing ? "speaker.wave.2" : "speaker.slash", said: "Its sound here") {
                desk.send("Sound", .string(model.device), "phone-sound", .bool(!hearing))
            }
            .accessibilityValue(hearing ? "On" : "Off")
            IconButton("Full Screen (⌃⌘F)", "arrow.up.left.and.arrow.down.right", said: "Full screen") { stage.window?.toggleFullScreen(nil) }
        }
        // Beside the window's three buttons.
        .padding(.leading, 78).padding(.trailing, 10).frame(height: ScreenPage.head)
    }

    /// Some phones leave the status bar out of any shared picture, so its battery is here.
    private var about: String { [device?.shown.short, device?.batteryStatus.map { "\($0.currentCharge)%" }].compactMap { $0 }.joined(separator: " · ") }

    private func strip(_ notice: ViewerLook.Notice) -> some View {
        HStack {
            Text(notice.words).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 8)
            if let button = notice.button { Button(button.label) { desk.attempt { try desk.call("viewer_press", [.string(model.device), button.action]) } } }
        }
        .padding(.horizontal, 14).padding(.vertical, 7).background(Color(hex: "#262A52"))
        .onChange(of: notice.words, initial: true) { AccessibilityNotification.Announcement(notice.words).post() }
    }

    private func waiting(_ look: ViewerLook) -> some View {
        VStack(spacing: 12) {
            if look.over { DeviceArt(kind: device?.deviceType ?? "phone", line: 2.6).frame(width: 88, height: 88).opacity(0.7) } else { ProgressView().controlSize(.large) }
            Text(look.heading).font(Voice.serif(24)).padding(.top, 8)
            Text(look.words).foregroundStyle(.secondary)
            if look.askAgain { Button(look.over ? "Ask Again" : "Show It Again There") { desk.attempt { try desk.call("viewer_ask_again", .string(model.device)) } }.buttonStyle(.main).padding(.top, 8) }
        }
        .multilineTextAlignment(.center).padding(28).frame(maxWidth: 420)
        .onChange(of: "\(look.heading). \(look.words)", initial: true) { _, words in AccessibilityNotification.Announcement(words).post() }
    }

    private var phoneKeys: some View {
        HStack(spacing: 4) {
            key("Back", "chevron.left", "Back (or right-click)", "backclick")
            key("Home", "house", "Home (or middle-click)", "middleclick")
            key("Recent apps", "square.on.square", "Recent apps", "forwardclick")
        }
        .padding(4).background(Color(hex: "#1F1E1C"), in: .rect(cornerRadius: 12)).frame(height: ScreenPage.keys - 10).padding(.bottom, 10).disabled(model.look?.control != true)
    }

    private func key(_ name: String, _ symbol: String, _ hint: String, _ what: String) -> some View {
        Button {
            desk.attempt { try desk.call("viewer_point", [.string(model.device), [what: true]]) }
            stage.window?.makeFirstResponder(stage)
        } label: { Image(systemName: symbol).frame(width: 44, height: 22) }
            .buttonStyle(.quiet).help(hint).accessibilityLabel(name)
    }
}
