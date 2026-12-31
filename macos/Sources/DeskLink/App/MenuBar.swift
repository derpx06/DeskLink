import AppKit
import DeskLinkModel
import SwiftUI

/// DeskLink in the menu bar: how the device is, and a panel with what is done most.
@MainActor
final class MenuBar: NSObject {
    private let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
    private let panel = NSPopover()
    private var drawn: TrayWords?

    override init() {
        super.init()
        item.autosaveName = "DeskLink"
        item.button?.target = self
        item.button?.action = #selector(press)
        item.button?.sendAction(on: [.leftMouseUp, .rightMouseUp])
        panel.behavior = .transient
        panel.animates = !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        draw()
    }

    func draw() {
        let now = desk.state.tray
        if now == drawn { return }
        drawn = now
        item.button?.image = MenuBar.icon(now.mark)
        item.button?.toolTip = now.words
        item.button?.setAccessibilityLabel(now.words)
    }

    @objc private func press() {
        if panel.isShown { return panel.performClose(nil) }
        guard let button = item.button else { return }
        // Made anew each time: a closed panel then follows nothing.
        let body = NSHostingController(rootView: Panel(leave: { [panel] in panel.performClose(nil) }).worn())
        body.sizingOptions = .preferredContentSize
        panel.contentViewController = body
        panel.show(relativeTo: button.bounds, of: button, preferredEdge: .minY)
        // Else a DeskLink without a window gives its panel no keyboard.
        NSApp.activate(ignoringOtherApps: true)
        panel.contentViewController?.view.window?.makeKey()
    }

    /// DeskLink's symbol, the Linux tray's: faint when no device is there, with a red dot while somebody uses this Mac.
    static func icon(_ mark: String) -> NSImage {
        let live = mark == "live"
        let image = NSImage(size: NSSize(width: 18, height: 18), flipped: true) { _ in
            let move = NSAffineTransform()
            move.scale(by: 18.0 / 15)
            move.concat()
            func box(_ x: CGFloat, _ y: CGFloat, _ wide: CGFloat, _ high: CGFloat, _ round: CGFloat) -> NSBezierPath {
                NSBezierPath(roundedRect: NSRect(x: x, y: y, width: wide, height: high), xRadius: round, yRadius: round)
            }
            let shape = box(1, 1, 10, 7, 1.5)
            shape.append(box(9, 4, 5, 10, 1.5))
            shape.append(box(4, 9, 4, 1, 0.5))
            shape.windingRule = .evenOdd
            // On its own a template is drawn in the bar's colour; one with a red dot is not a template.
            (live ? NSColor.labelColor : .black).withAlphaComponent(mark == "connecting" ? 0.7 : mark == "offline" ? 0.45 : 1).setFill()
            shape.fill()
            if live {
                NSGraphicsContext.current?.compositingOperation = .clear
                box(8.5, -0.5, 7, 7, 3.5).fill()
                NSGraphicsContext.current?.compositingOperation = .sourceOver
                NSColor.systemRed.setFill()
                box(9.5, 0.5, 5, 5, 2.5).fill()
            }
            return true
        }
        image.isTemplate = !live
        return image
    }
}

private struct Panel: View {
    let leave: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let device = desk.current { about(device) } else if desk.state.known {
                VStack(alignment: .leading, spacing: 8) {
                    Text("No device yet").voice(.card)
                    Text("Pair your phone or tablet to use it from here.").voice(.body, .dim)
                    Button("Pair a device") { away { shell.raise(); shell.openPairing() } }.buttonStyle(.main)
                }
            } else { ProgressView().controlSize(.small) }
            if let offer = desk.state.update?.offer {
                Button { away { shell.raise(); desk.attempt { try desk.call("show_update") } } } label: {
                    Label(offer, systemImage: "arrow.down.circle").frame(maxWidth: .infinity, alignment: .leading)
                }
                .buttonStyle(.quiet)
            }
            Divider()
            HStack(spacing: 4) {
                Button("Open DeskLink") { away { shell.raise() } }.buttonStyle(.quiet)
                Spacer()
                IconButton("Settings", "gearshape") { away { shell.raise(); shell.open(.settings) } }
                IconButton("Quit DeskLink", "power") { away { NSApp.terminate(nil) } }
            }
        }
        .padding(16).frame(width: 360).onExitCommand(perform: leave)
    }

    private func away(_ act: () -> Void) {
        leave()
        act()
    }

    @ViewBuilder private func about(_ device: Device) -> some View {
        HStack(spacing: 10) {
            DeviceArt(kind: device.deviceType).frame(width: 32, height: 32)
            VStack(alignment: .leading, spacing: 1) {
                if desk.paired.count > 1 {
                    Menu(device.name) { DeviceChoices() }.menuStyle(.button).buttonStyle(.plain).fontWeight(.semibold).fixedSize().accessibilityLabel("\(device.name). Choose a device")
                } else { Text(device.name).voice(.strong).lineLimit(1) }
                HStack(spacing: 5) {
                    Dot(tone: device.shown.tone, size: 7)
                    Text(device.shown.line).voice(.small, .dim)
                }
            }
            Spacer(minLength: 0)
            if !device.shown.away, let words = device.shown.battery, let battery = device.batteryStatus { BatteryChip(battery: battery, words: words) }
        }
        ForEach(desk.state.asks) { AskCard(ask: $0) }
        if let session = device.shown.session { SessionCard(device: device.id, words: session) }
        if device.shown.away {
            HStack {
                Text(device.shown.detail).voice(.body, .dim).fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 8)
                Button("Try Again") { desk.send("Reconnect", .string(device.id)) }
            }
        } else {
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8), count: 3), spacing: 8) {
                // What was done is done; why something cannot be is asked on the window.
                ForEach(QuickAction.all(device)) { QuickButton(action: $0, device: device.id, pressed: leave) }
            }
            ForEach(desk.state.transfers.filter { $0.deviceId == device.id }.prefix(2)) { TransferCard(transfer: $0) }
            if let media = device.mediaStatus, !media.title.isEmpty { NowPlaying(device: device.id, media: media, small: true) }
            if device.notices?.here != false, !device.notifications.isEmpty {
                Divider()
                ForEach(NotificationRow.newest(device)) { NotificationRow(item: $0, full: false) }
            }
        }
    }
}
