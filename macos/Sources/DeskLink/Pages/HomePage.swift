import DeskLinkModel
import SwiftUI

/// The device: how it is, what is done most, what goes on.
struct HomePage: View {
    var body: some View { if let device = desk.current { Home(device: device).id(device.id) } }
}

private struct Home: View {
    let device: Device
    @State private var notes: [NoteCard] = []

    var body: some View {
        PageColumn {
            head
            // Whichever device asks: it waits, and its words name it.
            ForEach(desk.state.asks) { AskCard(ask: $0) }
            if device.shown.away { AwayCard(device: device) } else { live }
        }
        .onChange(of: desk.state.notesMark, initial: true) { readNotes() }
    }

    private var head: some View {
        HStack(alignment: .top) {
            VStack(alignment: .leading, spacing: 6) {
                (Text(device.shown.title).font(Voice.serif(48)) + Text(device.shown.titleAccent).font(Voice.serif(48, italic: true)).foregroundStyle(Color.dl(.accent)))
                    .foregroundStyle(Color.dl(.text)).lineLimit(2).accessibilityAddTraits(.isHeader)
                HStack(spacing: 8) {
                    Dot(tone: device.shown.tone)
                    Text(device.shown.word).voice(.strong)
                    if !device.shown.away { Text([device.shown.detail, device.shown.subtitle].filter { !$0.isEmpty }.joined(separator: " · ")).voice(.body, .dim).lineLimit(1) }
                }
                if let skew = device.shown.skew, !device.shown.away { Text(skew).voice(.small, .dim) }
            }
            Spacer(minLength: 12)
            if !device.shown.away, let words = device.shown.battery, let battery = device.batteryStatus { BatteryChip(battery: battery, words: words) }
            MoreMenu {
                Button("Say Hello") { desk.send("SendPing", .string(device.id)) }
                Divider()
                Button("Unpair…") {
                    let id = device.id
                    Dialogs.ask(Question("Unpair \(device.name)?", "The two devices forget each other. You can pair them again at any time.", yes: "Unpair")) { desk.send("Unpair", .string(id)) }
                }
            }
        }
        .padding(.bottom, 4)
    }

    @ViewBuilder private var live: some View {
        if let session = device.shown.session { SessionCard(device: device.id, words: session) }
        // Two at a time are enough to read.
        ForEach(desk.state.needs.prefix(2)) { NeedCard(need: $0) }
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 14) {
                ScreenTile(device: device).frame(width: 320)
                QuickCard(device: device).frame(minWidth: 380)
            }
            VStack(spacing: 14) {
                ScreenTile(device: device)
                QuickCard(device: device)
            }
        }
        .fixedSize(horizontal: false, vertical: true)
        if let media = device.mediaStatus, !media.title.isEmpty { NowPlaying(device: device.id, media: media).card(padding: 12) }
        ViewThatFits(in: .horizontal) {
            HStack(alignment: .top, spacing: 14) {
                notifications.frame(minWidth: 340)
                noteCard.frame(minWidth: 340)
            }
            VStack(spacing: 14) {
                notifications
                noteCard
            }
        }
    }

    private var notifications: some View {
        let latest = device.notices?.here == false ? [] : NotificationRow.newest(device)
        return VStack(alignment: .leading, spacing: 6) {
            listHead("Notifications", all: !device.notifications.isEmpty) { shell.open(.notifications) }
            if latest.isEmpty { Text("\(device.name)'s notifications show up here.").voice(.body, .dim) }
            ForEach(latest) { NotificationRow(item: $0, full: false) }
        }
        .frame(maxWidth: .infinity, minHeight: 130, alignment: .topLeading).card()
    }

    private var noteCard: some View {
        VStack(alignment: .leading, spacing: 6) {
            listHead("Notes", all: !notes.isEmpty) { shell.open(.notes) }
            if notes.isEmpty { Text("No notes yet. Start one and it shows here.").voice(.body, .dim) }
            ForEach(notes) { note in
                Button { shell.open(.notes, note.id) } label: {
                    VStack(alignment: .leading, spacing: 1) {
                        HStack {
                            Text(note.headline).voice(.strong).lineLimit(1)
                            Spacer(minLength: 8)
                            Text(note.when).voice(.small, .dim)
                        }
                        if !note.gist.isEmpty { Text(note.gist).voice(.body, .dim).lineLimit(1) }
                    }
                }
                .buttonStyle(.quiet).padding(.horizontal, -8)
            }
            Button("New Note", systemImage: "plus") { shell.open(.notes, NotesPage.new) }.padding(.top, 4)
        }
        .frame(maxWidth: .infinity, minHeight: 130, alignment: .topLeading).card()
    }

    private func listHead(_ title: String, all: Bool, _ see: @escaping () -> Void) -> some View {
        HStack {
            Text(title).voice(.card).accessibilityAddTraits(.isHeader)
            Spacer()
            if all { Button("See All", action: see).buttonStyle(.link).accessibilityLabel("See all: \(title)") }
        }
    }

    private func readNotes() {
        NoteDoing.follow()
        if let list = try? desk.ask(NoteList.self, "notes", ["view": "all"]) { notes = Array(list.cards.prefix(3)) }
    }
}

struct BatteryChip: View {
    let battery: BatteryStatus, words: String
    var body: some View {
        let step = battery.currentCharge >= 88 ? 100 : battery.currentCharge >= 63 ? 75 : battery.currentCharge >= 38 ? 50 : battery.currentCharge >= 13 ? 25 : 0
        HStack(spacing: 7) {
            Image(systemName: battery.isCharging ? "battery.100.bolt" : "battery.\(step)").foregroundStyle(Color.tone(battery.tone))
            Text("\(battery.currentCharge)%").voice(.strong).monospacedDigit()
        }
        .help(words).accessibilityElement(children: .ignore).accessibilityLabel(words)
    }
}

/// Something a device asks to be allowed here.
struct AskCard: View {
    let ask: Ask
    var body: some View {
        HStack(spacing: 14) {
            Image(systemName: "key").font(.title3).foregroundStyle(Color.dl(.accent)).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(ask.words).voice(.strong).fixedSize(horizontal: false, vertical: true)
                Text("Nothing changes until you allow it.").voice(.small, .dim)
            }
            Spacer(minLength: 8)
            Button("Not Now") { answer(false) }.accessibilityHint(ask.words)
            Button("Allow") { answer(true) }.buttonStyle(.main).accessibilityHint(ask.words)
        }
        .card(padding: 14, .accentSoft, line: .accentLine)
    }
    private func answer(_ allow: Bool) { After.run("answer_ask", [.string(ask.device), .string(ask.key), .bool(allow)]) }
}

/// A device uses this Mac now: said here as in the menu bar, with the way to stop it.
struct SessionCard: View {
    let device: String, words: String
    var body: some View {
        HStack(spacing: 12) {
            Dot(tone: "bad")
            Text(words).voice(.body).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 8)
            Button("End") { desk.send("EndPhoneSessions", .string(device)) }.accessibilityLabel("End this device's session")
        }
        .card(padding: 12)
    }
}

/// It cannot be reached: said once, with what to do.
private struct AwayCard: View {
    let device: Device
    @State private var asking = false
    @State private var address = ""
    @State private var note: String?
    @FocusState private var typing: Bool

    var body: some View {
        HStack(spacing: 28) {
            DeviceArt(kind: device.deviceType, line: 2.4).frame(width: 104, height: 104).opacity(0.6)
            VStack(alignment: .leading, spacing: 8) {
                Text(device.shown.word == "Can't reach" ? "Can't reach \(device.name)" : device.shown.word).voice(.card)
                Text(device.shown.detail).voice(.body, .dim).fixedSize(horizontal: false, vertical: true)
                HStack(spacing: 8) {
                    Button("Try Again") { desk.send("Reconnect", .string(device.id)) }.buttonStyle(.main)
                    Button("Add by Address") {
                        asking.toggle()
                        typing = asking
                    }
                }
                .padding(.top, 6)
                // For a network that keeps devices from finding each other.
                if asking {
                    HStack(spacing: 8) {
                        TextField("The device's address, with a port if it has one", text: $address, prompt: Text("192.168.1.20 or phone.local"))
                            .labelsHidden().textFieldStyle(.roundedBorder).focused($typing).onSubmit(dial)
                        Button("Connect", action: dial)
                    }
                    .frame(maxWidth: 420)
                    if let note { Text(note).voice(.body, .dim).fixedSize(horizontal: false, vertical: true) }
                }
            }
            Spacer(minLength: 0)
        }
        .card(padding: 28)
    }

    private func dial() {
        let typed = address.trimmingCharacters(in: .whitespaces)
        do {
            try desk.call("command", Wire.command("DialAddress", [.string(device.id), .string(typed)]))
            note = "Trying \(typed). This page changes by itself when the device answers."
        } catch {
            note = (error as? EngineError)?.words ?? error.localizedDescription
            typing = true
        }
        if let note { AccessibilityNotification.Announcement(note).post() }
    }
}

/// The way to the device's screen: the one bright thing on Home. The little phone stands up when pointed at.
private struct ScreenTile: View {
    let device: Device
    @State private var over = false
    @Environment(\.accessibilityReduceMotion) private var still

    var body: some View {
        // A phone stands; a tablet and a computer lie.
        let stands = !device.isComputer && device.deviceType != "tablet"
        let why = device.blocker("screen")
        let hero = LinearGradient(colors: [.dl(.hero1), .dl(.hero2)], startPoint: .topLeading, endPoint: .bottomTrailing)
        Button { ScreenWindow.ask(device) } label: {
            ZStack(alignment: .bottomLeading) {
                hero
                little(stands, hero).rotationEffect(.degrees(over && !still ? 2 : 8)).offset(x: stands ? -24 : 50, y: (stands ? 62 : 30) - (over && !still ? 10 : 0))
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomTrailing)
                VStack(alignment: .leading, spacing: 2) {
                    Text("\(device.shown.kind) screen").font(.title3.weight(.semibold))
                    Text(why?.title ?? "See it and control it").opacity(0.9).multilineTextAlignment(.leading)
                    HStack(spacing: 6) { Text("Open").fontWeight(.semibold); Image(systemName: "chevron.right").font(.caption) }
                        .padding(.horizontal, 14).padding(.vertical, 6).background(.white.opacity(0.2), in: .rect(cornerRadius: 8)).padding(.top, 10).opacity(why == nil ? 1 : 0.6)
                }
                .foregroundStyle(.white).frame(maxWidth: 170, alignment: .leading).padding(20)
            }
            .frame(minHeight: 200).clipShape(.rect(cornerRadius: 18)).contentShape(.rect(cornerRadius: 18))
        }
        .buttonStyle(.plain).onHover { inside in withAnimation(.easeOut(duration: 0.3)) { over = inside } }
        .accessibilityElement(children: .ignore).accessibilityAddTraits(.isButton)
        .accessibilityLabel("\(device.shown.kind) screen. \(why?.title ?? "See it and control it")")
    }

    private func little(_ stands: Bool, _ hero: LinearGradient) -> some View {
        VStack(alignment: .leading, spacing: 7) {
            Capsule().fill(.white.opacity(0.9)).frame(width: 34, height: 5)
            RoundedRectangle(cornerRadius: 8).fill(.white.opacity(0.25)).frame(height: 42)
            HStack(spacing: 6) {
                RoundedRectangle(cornerRadius: 6).fill(.white.opacity(0.2)).frame(height: 28)
                RoundedRectangle(cornerRadius: 6).fill(.white.opacity(0.2)).frame(height: 28)
            }
            Spacer(minLength: 0)
        }
        .padding(12).background(LinearGradient(colors: [.white.opacity(0.4), .white.opacity(0.08)], startPoint: .top, endPoint: .bottom)).background(hero)
        .clipShape(.rect(cornerRadius: 15)).padding(5).background(Color(hex: "#10122E"), in: .rect(cornerRadius: 20))
        .frame(width: stands ? 104 : 228, height: stands ? 212 : 158)
    }
}

/// What is done most, and the place to drop files on.
private struct QuickCard: View {
    let device: Device
    @State private var over = false

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Quick").voice(.card).accessibilityAddTraits(.isHeader)
            Button { Files.choose(for: device) } label: {
                HStack(spacing: 12) {
                    Image(systemName: "arrow.up").font(.headline).foregroundStyle(Color.dl(.onFill)).frame(width: 36, height: 36).background(Color.dl(.fill), in: .circle)
                    VStack(alignment: .leading) {
                        Text(over ? "Let go to send" : "Drop files here to send").voice(.strong, .onAccentSoft)
                        Text("or click to choose them").voice(.small, .dim)
                    }
                    Spacer(minLength: 0)
                }
                .frame(maxHeight: .infinity).card(padding: 12, radius: 12, .accentSoft, line: over ? .accent : .accentLine).contentShape(.rect)
            }
            .buttonStyle(.plain).takesFiles(over: $over) { Files.drop($0, on: device) }.accessibilityLabel("Send files")
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 104), spacing: 8)], spacing: 8) {
                ForEach(QuickAction.quick(device)) { QuickButton(action: $0, device: device.id) }
            }
        }
        .frame(maxHeight: .infinity).card()
    }
}

/// Something done with one press, or why it cannot be done now.
struct QuickAction: Identifiable {
    let name: String, symbol: String, hint: String
    let blocker: Need?
    let run: @MainActor () -> Void
    var id: String { name }

    @MainActor static func quick(_ to: Device) -> [QuickAction] {
        let id = JSON.string(to.id)
        var all = [QuickAction(name: "Clipboard", symbol: "doc.on.clipboard", hint: "Send this Mac's clipboard to \(to.name)", blocker: to.blocker("clipboard")) { press(to, ["SendClipboard": id]) }]
        // A computer has no camera to hold up.
        if !to.isComputer {
            all.append(QuickAction(name: "Photo", symbol: "camera", hint: "Take a photo with \(to.name) and paste it here", blocker: to.blocker("photo")) { desk.send("Capture", id, "photo", "clipboard") })
        }
        all += [
            QuickAction(name: "Ring", symbol: "bell", hint: "Make \(to.name) ring", blocker: to.blocker("ring")) { press(to, ["SendFindPhone": id]) },
            QuickAction(name: "Lock", symbol: "lock", hint: "Lock \(to.name)", blocker: to.blocker("lock")) { press(to, ["SendLockRequest": [id, true]]) },
            QuickAction(name: "Hand off", symbol: "terminal", hint: "Lock this Mac and carry on in its terminal on \(to.name)", blocker: to.blocker("hand-off")) { After.run("hand_off", id) },
        ]
        return all
    }

    /// The same with the two that open something, for the menu bar.
    @MainActor static func all(_ to: Device) -> [QuickAction] {
        [
            QuickAction(name: "Send files", symbol: "square.and.arrow.up", hint: "Send files to \(to.name)", blocker: to.blocker("files")) { Files.choose(for: to) },
            QuickAction(name: "Screen", symbol: "iphone", hint: "Show \(to.name)'s screen here", blocker: to.blocker("screen")) { ScreenWindow.open(to.id) },
        ] + quick(to).dropLast()
    }

    @MainActor private static func press(_ to: Device, _ command: JSON) { After.run("quick", [.string(to.id), command]) }
}

struct QuickButton: View {
    let action: QuickAction, device: String
    var pressed: () -> Void = {}
    var body: some View {
        Button {
            pressed()
            if let why = action.blocker { Dialogs.explain(why, device) } else { action.run() }
        } label: {
            Label(action.name, systemImage: action.symbol).fontWeight(.medium).lineLimit(1).frame(maxWidth: .infinity, minHeight: 24)
        }
        .buttonStyle(.bordered).opacity(action.blocker == nil ? 1 : 0.55).help(action.hint)
        .accessibilityHint(action.blocker.map { "\(action.hint). \($0.title)" } ?? action.hint)
    }
}

/// What plays on the device.
struct NowPlaying: View {
    let device: String, media: MediaStatus
    var small = false
    /// Where the song is, by the last report and when it came; a hand on the slider goes before it.
    @State private var from = (place: 0, at: Date.now)
    @State private var held: Double?
    @State private var volume: Double?
    @State private var loud = false
    @State private var sent = Date.distantPast

    var body: some View {
        HStack(spacing: 12) {
            ZStack {
                RoundedRectangle(cornerRadius: 9).fill(Color.dl(.accentSoft))
                if let cover = media.cover.flatMap(Pictures.cover) { Image(nsImage: cover).resizable().scaledToFill() } else { Image(systemName: "music.note").foregroundStyle(Color.dl(.accent)) }
            }
            .frame(width: small ? 38 : 48, height: small ? 38 : 48).clipShape(.rect(cornerRadius: 9)).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 1) {
                Text(media.title).voice(.strong).lineLimit(1)
                Text([media.artist, media.player].filter { !$0.isEmpty }.joined(separator: " · ")).voice(.small, .dim).lineLimit(1)
            }
            .frame(maxWidth: small ? .infinity : 240, alignment: .leading)
            if !small { place }
            HStack(spacing: 2) {
                IconButton("Previous", "backward.fill") { act("Previous") }.disabled(media.controls?.previous == false)
                IconButton(media.isPlaying ? "Pause" : "Play", media.isPlaying ? "pause.fill" : "play.fill") { act("PlayPause") }
                    .disabled((media.isPlaying ? media.controls?.pause : media.controls?.play) == false)
                IconButton("Next", "forward.fill") { act("Next") }.disabled(media.controls?.next == false)
                if !small, let now = media.volume {
                    IconButton("Volume", speaker(now)) { loud = true }.popover(isPresented: $loud) { sound(now) }
                }
            }
        }
        .onChange(of: media, initial: true) { from = (media.position ?? 0, .now) }
    }

    /// Between reports it runs on by itself.
    @ViewBuilder private var place: some View {
        if let length = media.length, length > 0 {
            TimelineView(.periodic(from: .now, by: media.isPlaying ? 1 : 3600)) { clock in
                let ran = media.isPlaying ? max(0, Int(clock.date.timeIntervalSince(from.at) * 1000)) : 0
                let now = held ?? Double(min(length, from.place + ran))
                HStack(spacing: 8) {
                    Text(Clock.words(ms: Int(now))).voice(.small, .dim).monospacedDigit()
                    Slider(value: Binding(get: { now }, set: { held = $0 }), in: 0...Double(length)) { Text("Position") } onEditingChanged: { holds in
                        guard !holds, let to = held else { return }
                        from = (Int(to), .now)
                        held = nil
                        desk.send("SendMprisSetPosition", .string(device), .string(media.player), .int(Int(to)))
                    }
                    .labelsHidden().controlSize(.small).disabled(!media.canSeek)
                    .accessibilityValue("\(Clock.words(ms: Int(now))) of \(Clock.words(ms: length))")
                    Text("-" + Clock.words(ms: length - Int(now))).voice(.small, .dim).monospacedDigit()
                }
            }
        } else { Spacer(minLength: 0) }
    }

    private func sound(_ now: Int) -> some View {
        HStack(spacing: 8) {
            IconButton(now == 0 ? "Sound On" : "Mute", speaker(now)) { set(now == 0 ? 50 : 0, last: true) }
            Slider(value: Binding(get: { volume ?? Double(now) }, set: { volume = $0; set($0, last: false) }), in: 0...100) { Text("Volume") } onEditingChanged: { holds in
                guard !holds, let to = volume else { return }
                set(to, last: true)
                volume = nil
            }
            .labelsHidden().frame(width: 160)
            Text("\(Int(volume ?? Double(now)))").monospacedDigit().frame(width: 30, alignment: .trailing)
        }
        .padding(12)
    }

    /// While the slider moves, five times a second is enough to hear it.
    private func set(_ to: Double, last: Bool) {
        if !last, Date.now.timeIntervalSince(sent) < 0.2 { return }
        sent = .now
        desk.send("SendMprisSetVolume", .string(device), .string(media.player), .int(Int(to)))
    }

    private func speaker(_ now: Int) -> String { now == 0 ? "speaker.slash" : now < 34 ? "speaker.wave.1" : now < 67 ? "speaker.wave.2" : "speaker.wave.3" }
    private func act(_ what: String) { desk.send("SendMprisAction", .string(device), .string(media.player), .string(what)) }
}
