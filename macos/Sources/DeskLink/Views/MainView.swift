import AppKit
import DeskLinkModel
import SwiftUI

/// The window: the device and the pages at the side, the page, and what lies over it.
struct MainView: View {
    @Bindable private var shell = DeskLink.shell
    @State private var slow = false

    var body: some View {
        ZStack {
            if !desk.begun { starting }
            else if desk.state.known, desk.current == nil { first }
            else { split }
            if shell.finding { FindPanel() }
            VStack {
                Spacer()
                if let said = shell.said { SaidLine(line: said).transition(.opacity) }
            }
            .padding(24).animation(.easeOut(duration: 0.15), value: shell.said)
        }
        .frame(minWidth: 640, maxWidth: .infinity, minHeight: 440, maxHeight: .infinity)
        .background(Color.dl(.ground).ignoresSafeArea())
        .sheet(item: $shell.sheet) { SheetView(sheet: $0).worn() }
    }

    private var split: some View {
        NavigationSplitView {
            SideBar().navigationSplitViewColumnWidth(min: 200, ideal: 236, max: 300)
        } detail: {
            VStack(spacing: 0) {
                if let call = desk.state.call { CallBar(call: call) }
                if let unsaved = desk.state.unsaved.first { UnsavedCard(unsaved: unsaved) }
                page.frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            .background { Glow().ignoresSafeArea() }
            .background(Color.dl(.ground).ignoresSafeArea())
        }
    }

    @ViewBuilder private var page: some View {
        if shell.pairing { PairPage { shell.pairing = false } }
        else {
            switch shell.page {
            case .home: HomePage()
            case .files: FilesPage()
            case .notes: NotesPage()
            case .notifications: NotificationsPage()
            case .terminals: TerminalsPage()
            case .contacts: ContactsPage()
            case .settings: SettingsPage()
            }
        }
    }

    /// Before there is a device: the whole window.
    @ViewBuilder private var first: some View {
        ZStack {
            Glow().ignoresSafeArea()
            if shell.settingsAlone { SettingsPage(leave: { shell.settingsAlone = false }) }
            else if shell.pairing { PairPage { shell.pairing = false } }
            else { WelcomePage() }
        }
    }

    /// Until the engine has said how things are; the words come only when that takes a while.
    private var starting: some View {
        VStack(spacing: 12) {
            ProgressView()
            Text("Starting…").voice(.page)
            Text("macOS checks each part of DeskLink the first time. That can take a minute.").voice(.body, .dim).multilineTextAlignment(.center)
        }
        .frame(maxWidth: 360).opacity(slow ? 1 : 0)
        .task {
            try? await Task.sleep(for: .milliseconds(700))
            withAnimation { slow = true }
        }
    }
}

/// The device the window is about, and the pages.
private struct SideBar: View {
    private var chosen: Binding<Page?> {
        Binding(get: { shell.pairing ? nil : shell.page }, set: { if let page = $0, page != shell.page || shell.pairing { shell.open(page) } })
    }

    var body: some View {
        List(selection: chosen) {
            ForEach(Page.allCases) { page in
                Label(page.title, systemImage: page.symbol).badge(count(page)).tag(page)
            }
        }
        .listStyle(.sidebar)
        .safeAreaInset(edge: .top) { if let device = desk.current { DeviceCard(device: device).padding(.horizontal, 10).padding(.bottom, 4) } }
        .safeAreaInset(edge: .bottom) {
            VStack(spacing: 8) {
                Button { shell.finding = true } label: {
                    HStack {
                        Label("Find anything", systemImage: "magnifyingglass")
                        Spacer()
                        Text("⌘K").foregroundStyle(Color.dl(.hint))
                    }
                }
                .buttonStyle(.quiet)
                Button { if let device = desk.current { Files.choose(for: device) } } label: {
                    Label("Send files", systemImage: "square.and.arrow.up").frame(maxWidth: .infinity)
                }
                .buttonStyle(.main).opacity(desk.current?.blocker("files") == nil ? 1 : 0.55).help("Send files (⌘O)")
                Button { if let about = desk.attempt({ try desk.ask(AboutWords.self, "about") }) { Files.open(about.repo) } } label: {
                    Label {
                        VStack(alignment: .leading, spacing: 1) {
                            Text("Star on GitHub")
                            Text("Want to contribute?").voice(.small, .dim)
                        }
                    } icon: { Image(systemName: "star") }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .buttonStyle(.quiet).help("See the code, star it or help build it")
            }
            .padding(10)
        }
    }

    private func count(_ page: Page) -> Int {
        guard let device = desk.current else { return 0 }
        return switch page {
        case .notifications: device.notices?.here == false ? 0 : device.notifications.count
        case .files: desk.state.transfers.count { $0.deviceId == device.id }
        default: 0
        }
    }
}

private struct DeviceCard: View {
    let device: Device
    var body: some View {
        Menu { DeviceChoices(pairs: true) } label: {
            HStack(spacing: 10) {
                DeviceArt(kind: device.deviceType).frame(width: 26, height: 26).padding(6).background(Color.dl(.accentSoft), in: .rect(cornerRadius: 9))
                VStack(alignment: .leading, spacing: 1) {
                    Text(device.name).voice(.strong).lineLimit(1)
                    HStack(spacing: 5) {
                        Dot(tone: device.shown.tone, size: 7)
                        Text(device.shown.line).voice(.small, .dim).lineLimit(1)
                    }
                }
                Spacer(minLength: 0)
                Image(systemName: "chevron.up.chevron.down").font(.caption).foregroundStyle(Color.dl(.hint))
            }
            .contentShape(.rect)
        }
        .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).card(padding: 9, radius: 12)
        .accessibilityElement(children: .ignore).accessibilityAddTraits(.isButton).accessibilityLabel("\(device.name), \(device.shown.line)").accessibilityHint("Choose a device")
    }
}

/// The paired devices as a menu, the one the window is about ticked.
struct DeviceChoices: View {
    var pairs = false
    var body: some View {
        Picker("Device", selection: Binding(get: { desk.current?.id ?? "" }, set: { desk.choose($0) })) {
            ForEach(desk.paired) { Text($0.name).tag($0.id) }
        }
        .pickerStyle(.inline).labelsHidden()
        if pairs { Button("Pair Another Device…") { shell.openPairing() } }
    }
}

/// What just happened, said once over whatever is shown.
private struct SaidLine: View {
    let line: Shell.Line
    var body: some View {
        let (symbol, tint): (String, Tint) = switch line.tone {
        case .plain: ("info.circle", .accent)
        case .warning: ("exclamationmark.triangle", .warn)
        case .error: ("exclamationmark.circle", .bad)
        }
        HStack(spacing: 12) {
            Image(systemName: symbol).foregroundStyle(Color.dl(tint)).accessibilityHidden(true)
            Text(line.words).voice(.body).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
            IconButton("Close", "xmark") { shell.unsay() }
        }
        .frame(maxWidth: 600).fixedSize(horizontal: true, vertical: false).card(padding: 12, radius: 12).shadow(color: .black.opacity(0.18), radius: 12, y: 4)
    }
}

/// A sealed file that cannot be read just now, so what is typed is not saved.
private struct UnsavedCard: View {
    let unsaved: Unsaved
    var body: some View {
        HStack(spacing: 14) {
            Image(systemName: "exclamationmark.triangle").font(.title3).foregroundStyle(Color.dl(.warn)).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(unsaved.title).voice(.strong)
                Text(unsaved.words).voice(.small, .dim).fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 8)
            Button("Try Again") { mend(fresh: false) }
            Button("Start Fresh…") {
                Dialogs.ask(Question(unsaved.fresh.title, unsaved.fresh.words, yes: unsaved.fresh.yes)) { mend(fresh: true) }
            }
        }
        .card(padding: 14, .warnSoft).padding(.horizontal, 20).padding(.top, 14)
    }
    private func mend(fresh: Bool) { After.run("mend_unsaved", [.string(unsaved.key), .bool(fresh)]) }
}

/// The call that is up, or ringing, over every page.
private struct CallBar: View {
    let call: Call
    var body: some View {
        HStack(spacing: 14) {
            Image(systemName: call.ringing ? "phone.arrow.down.left" : "phone").font(.title3).foregroundStyle(Color.dl(.good)).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 1) {
                Text(call.who).voice(.strong).lineLimit(1)
                TimelineView(.periodic(from: .now, by: 1)) { Text(Clock.line(of: call, now: $0.date)).voice(.small, .dim).monospacedDigit() }
                if let hint = call.hint { Text(hint).voice(.small, .dim) }
            }
            Spacer(minLength: 8)
            ForEach(call.buttons) { button in
                Button { press(button) } label: { Label(button.label, systemImage: symbol(button.action)) }
                    .buttonStyle(.borderedProminent).tint(button.look == "answer" ? .dl(.good) : button.look == "end" ? .dl(.bad) : .dl(.dim))
                    .opacity(call.blocked == nil ? 1 : 0.55).help(call.blocked ?? button.label)
            }
        }
        .card(padding: 12).padding(.horizontal, 20).padding(.top, 14)
        .accessibilityElement(children: .contain).accessibilityLabel("\(call.who), \(call.lead)")
        .onAppear { CallKeys.shared.press = { key in call(key) } }
        .onChange(of: call) { CallKeys.shared.press = { key in call(key) } }
        .onDisappear { CallKeys.shared.press = nil }
    }

    private func symbol(_ action: String) -> String {
        switch action {
        case "answer": "phone"
        case "decline", "end": "phone.down"
        case "silence": "speaker.slash"
        case "mute": "mic.slash"
        default: "mic"
        }
    }

    private func press(_ button: CallButton) {
        if let why = call.blocked { shell.say(why) } else { After.run("call_press", [.string(call.device), .string(button.action)]) }
    }

    /// The keys of its buttons, such as "A or Enter". True: one of them was meant.
    private func call(_ key: String) -> Bool {
        guard let button = call.buttons.first(where: { $0.takes(key) }) else { return false }
        press(button)
        return true
    }
}

/// The call bar's keys work wherever the keyboard is, but not while something is typed.
@MainActor
final class CallKeys {
    static let shared = CallKeys()
    var press: ((String) -> Bool)? { didSet { listen() } }
    private var monitor: Any?

    private func listen() {
        if press == nil {
            if let monitor { NSEvent.removeMonitor(monitor) }
            return monitor = nil
        }
        if monitor != nil { return }
        monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            let taken = MainActor.assumeIsolated { () -> Bool in
                let first = event.window?.firstResponder
                let typing = first is NSText || first is TerminalView
                guard event.window === shell.window, !typing, event.modifierFlags.intersection([.command, .control, .option]).isEmpty else { return false }
                let name = switch event.keyCode {
                case 36, 76: "Enter"
                case 53: "Esc"
                default: event.charactersIgnoringModifiers?.uppercased() ?? ""
                }
                return CallKeys.shared.press?(name) == true
            }
            return taken ? nil : event
        }
    }
}
