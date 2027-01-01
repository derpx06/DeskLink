import DeskLinkModel
import SwiftUI

/// The settings: sections at the side, one open. The engine says what there is, in what words, and how each is now.
struct SettingsPage: View {
    /// The way back, before there is a device.
    var leave: (() -> Void)?
    @State private var all: [SettingSection] = []
    @State private var open = 0
    @State private var words = ""
    @FocusState private var searches: Bool

    private var searching: Bool { !words.trimmingCharacters(in: .whitespaces).isEmpty }
    private var shown: [SettingSection] { searching ? all : all.indices.contains(open) ? [all[open]] : [] }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            PageHead(title: "Settings") {
                TextField("Search settings", text: $words, prompt: Text("Search settings")).labelsHidden().textFieldStyle(.roundedBorder).frame(width: 220).focused($searches)
                    .onExitCommand { words = "" }
                if let leave { Button("Back", action: leave).keyboardShortcut(.cancelAction) }
            }
            HStack(alignment: .top, spacing: 24) {
                VStack(spacing: 4) {
                    ForEach(all.indices, id: \.self) { at in section(at) }
                    Button { shell.open(dialog: "about") } label: {
                        HStack(spacing: 12) {
                            Image(systemName: "info.circle").frame(width: 22).foregroundStyle(Color.dl(.dim))
                            Text("About DeskLink").voice(.strong)
                            Spacer(minLength: 0)
                        }
                    }
                    .buttonStyle(.quiet(radius: 10, padding: 9)).padding(.top, 8)
                }
                .frame(width: 232)
                ScrollViewReader { place in
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 6) {
                            if shown.allSatisfy({ $0.parts.allSatisfy(\.rows.isEmpty) }) { none }
                            ForEach(shown, id: \.title) { section in
                                ForEach(section.parts, id: \.title) { part in
                                    head(section, part)
                                    ForEach(part.rows, id: \.key) { SettingView(row: $0, read: read).id($0.key) }
                                }
                            }
                        }
                        .padding(.bottom, 36).padding(.trailing, 12)
                    }
                    .id(searching ? -1 : open)
                    .onChange(of: shell.thing, initial: true) { take(place) }
                }
            }
        }
        .padding(.horizontal, 36).padding(.top, 20).frame(maxWidth: 1080)
        .onAppear(perform: read)
        .onChange(of: words) { read() }
        .onChange(of: desk.state) { read() }
        .onChange(of: Look.shared.now) { read() }
    }

    private func read() {
        do { all = try desk.ask([SettingSection].self, "settings", [JSON(desk.current?.id), .string(words)]) } catch { shell.say(error) }
    }

    /// A section, by its number, or one setting, by its key.
    private func take(_ place: ScrollViewProxy) {
        guard let thing = shell.thing else { return }
        shell.thing = nil
        words = ""
        read()
        if let section = Int(thing) { return open = section }
        guard let at = all.firstIndex(where: { $0.parts.contains { $0.rows.contains { $0.key == thing } } }) else { return }
        open = at
        // Once the section's rows are there.
        Task { place.scrollTo(thing, anchor: .top) }
    }

    private func section(_ at: Int) -> some View {
        let (chosen, one) = (!searching && at == open, all[at])
        return Button {
            open = at
            words = ""
        } label: {
            HStack(spacing: 12) {
                Image(systemName: at < SettingsPage.symbols.count ? SettingsPage.symbols[at] : "gearshape").frame(width: 22).foregroundStyle(Color.dl(chosen ? .onAccentSoft : .dim))
                VStack(alignment: .leading, spacing: 1) {
                    Text(one.title).voice(.strong, chosen ? .onAccentSoft : .text)
                    if let line = one.line, !line.isEmpty { Text(line).voice(.small, chosen ? .onAccentSoft : .dim).lineLimit(1) }
                }
                Spacer(minLength: 0)
            }
        }
        .buttonStyle(.quiet(radius: 10, padding: 9)).background(chosen ? Color.dl(.accentSoft) : .clear, in: .rect(cornerRadius: 10)).accessibilityAddTraits(chosen ? .isSelected : [])
    }
    /// General, sharing, screen, privacy, updates and help: in the engine's order.
    private static let symbols = ["desktopcomputer", "square.and.arrow.up", "display", "lock", "arrow.triangle.2.circlepath", "questionmark.circle"]

    @ViewBuilder private func head(_ section: SettingSection, _ part: SettingPart) -> some View {
        let title = !searching ? part.title : part.title.isEmpty ? section.title : "\(section.title) · \(part.title)"
        if !part.rows.isEmpty, !title.isEmpty {
            VStack(alignment: .leading, spacing: 2) {
                Text(title).voice(.card).accessibilityAddTraits(.isHeader)
                if !searching, !part.line.isEmpty { Text(part.line).voice(.small, .dim).fixedSize(horizontal: false, vertical: true) }
            }
            .padding(.top, 14).padding(.bottom, 2)
        }
    }

    @ViewBuilder private var none: some View {
        if searching {
            Nothing(symbol: "magnifyingglass", title: "Nothing matches “\(words.trimmingCharacters(in: .whitespaces))”", words: "Try another word.", button: "Clear search") {
                words = ""
                searches = true
            }
        } else if !all.isEmpty { Nothing(symbol: "laptopcomputer.and.iphone", title: "Pair a device first", words: "These settings are about a paired device.", button: "Pair a device") { shell.openPairing() } }
    }
}

/// One setting: what it is, what it does, and the switch, the button or the way on.
private struct SettingView: View {
    let row: SettingRow
    let read: () -> Void
    /// What was asked for, shown until the engine's own answer had time to come.
    @State private var asked: (on: Bool, until: Date)?

    private var on: Bool { if !row.blocked, let asked, asked.until > .now { asked.on } else { row.on } }

    var body: some View {
        if row.kind == "look" { LookCard(accent: row.key == "accent") } else {
            VStack(spacing: 12) {
                HStack(spacing: 14) {
                    if !row.under { picture.frame(width: 26) }
                    VStack(alignment: .leading, spacing: 1) {
                        Text(row.title).voice(.body, row.bad ? .bad : .text)
                        if !row.line.isEmpty { Text(row.line).voice(.small, .dim).fixedSize(horizontal: false, vertical: true) }
                    }
                    Spacer(minLength: 12)
                    if let chip = row.chip, !chip.isEmpty { Text(chip).voice(.small, .dim).padding(.horizontal, 8).padding(.vertical, 2).background(Color.dl(.raised), in: .capsule) }
                    if let button = row.step?.button ?? row.button { Button(button) { press(button: true) }.accessibilityHint(row.title) }
                    if row.kind == "switch" {
                        Toggle(row.title, isOn: Binding(get: { on }, set: turn)).toggleStyle(.switch).labelsHidden().disabled(row.blocked).accessibilityHint(row.line)
                    }
                    if opens { Image(systemName: "chevron.right").font(.caption).foregroundStyle(Color.dl(.hint)).accessibilityHidden(true) }
                }
                if !row.edges.isEmpty { edges }
            }
            .frame(minHeight: 34).card(padding: 13, radius: 12, row.kind == "step" ? .warnSoft : .card)
            .contentShape(.rect(cornerRadius: 12)).onTapGesture { if opens { press(button: false) } }
            .accessibilityElement(children: opens && row.button == nil ? .ignore : .contain).accessibilityLabel(opens ? "\(row.title). \(row.line)" : row.title)
            .accessibilityAddTraits(opens && row.button == nil ? .isButton : []).accessibilityAction { if opens { press(button: false) } }
            .focusable(opens).onKeyPress(keys: [.return, .space]) { _ in
                guard opens else { return .ignored }
                press(button: false)
                return .handled
            }
            .padding(.leading, row.under ? 24 : 0)
        }
    }

    private var opens: Bool { ["open", "device"].contains(row.kind) }

    @ViewBuilder private var picture: some View {
        if row.kind == "device" { DeviceArt(kind: row.deviceType ?? "phone") }
        else { Image(systemName: symbol).font(.title3).foregroundStyle(Color.dl(row.bad ? .bad : row.kind == "step" ? .warn : .dim)).accessibilityHidden(true) }
    }

    /// Where the device sits beside this Mac's screen.
    private var edges: some View {
        func side(_ id: String) -> some View {
            Group {
                if let edge = row.edges.first(where: { $0.id == id }) {
                    Button { place(edge.id) } label: {
                        VStack(spacing: 4) {
                            DeviceArt(kind: row.deviceType ?? "phone").frame(width: 34, height: 34).opacity(edge.on ? 1 : 0.4)
                            Image(systemName: edge.on ? "largecircle.fill.circle" : "circle").foregroundStyle(Color.dl(edge.on ? .accent : .hint))
                        }
                    }
                    .buttonStyle(.quiet).help(edge.words).accessibilityLabel(edge.words).accessibilityAddTraits(edge.on ? .isSelected : [])
                }
            }
        }
        return VStack(spacing: 6) {
            side("top")
            HStack(spacing: 6) {
                side("left")
                DeviceArt(kind: "desktop", line: 3).frame(width: 96, height: 96)
                side("right")
            }
            side("bottom")
        }
        .padding(.bottom, 6)
    }

    private func turn(_ on: Bool) {
        if ["serif", "compact"].contains(row.key) { return Look.shared.set(row.key, .bool(on)) }
        // There is none yet to turn on: it is asked for first.
        if row.key == "password", on { return shell.sheet = .password }
        asked = (on, .now.addingTimeInterval(2))
        if desk.attempt({ try desk.call("set", [JSON(desk.current?.id), .string(row.key), .bool(on)]) }) == nil { asked = nil }
    }

    private func place(_ edge: String) {
        desk.attempt { try desk.call("place", [JSON(desk.current?.id), .string(edge)]) }
        read()
    }

    private func press(button: Bool) {
        if let step = row.step { return Dialogs.fix(step, desk.current?.id) }
        switch row.key {
        case "updates":
            desk.attempt { try desk.call("check_update") }
            read()
        case "pair", "password", "history", "guide", "about", "permissions": shell.open(dialog: row.key)
        case "system_check": shell.open(dialog: "check")
        default:
            let key = button && row.kind == "device" ? row.key.replacing("device:", with: "remove:") : row.key
            After.run("press_setting", [JSON(desk.current?.id), .string(key)])
            read()
        }
    }

    private var symbol: String {
        if row.kind == "step" { return "exclamationmark.triangle" }
        return switch row.key {
        case "awake", "awake_from", "dnd": "moon"
        case "login": "power"
        case "name": "desktopcomputer"
        case "pair": "plus"
        case "serif": "textformat"
        case "compact": "rectangle.compress.vertical"
        case "tray": "menubar.rectangle"
        case "show_notifications", "forward", "forward_to", "no_apps": "bell"
        case "command_alerts", "terminal": "terminal"
        case "clipboard", "clipboard_with": "doc.on.clipboard"
        case "talk_here", "mic", "mic_to": "mic"
        case "pause_music": "pause"
        case "calls_here": "phone"
        case "ring_here": "speaker.wave.2"
        case "names": "person.crop.circle"
        case "bucket": "archivebox"
        case "downloads": "square.and.arrow.down"
        case "file_manager": "square.and.arrow.up"
        case "gallery": "photo.on.rectangle"
        case "glide", "remote_control", "keep_approval", "full_control": "computermouse"
        case "edge": "display"
        case "password": "key"
        case "unlock": "lock.open"
        case "walk_away", "caller_locked": "lock"
        case "permissions": "hand.raised"
        case "unpair": "link.badge.plus"
        case "updates": "arrow.triangle.2.circlepath"
        case "versions": "square.stack.3d.up"
        case "update_check", "history": "clock.arrow.circlepath"
        case "update_channel": "star"
        case "update_skipped": "xmark"
        case "update_note", "about": "info.circle"
        case "system_check": "stethoscope"
        case "logs": "doc.text"
        case "guide": "questionmark.circle"
        default: "gearshape"
        }
    }
}

/// The look: light or dark, the theme and the accent.
private struct LookCard: View {
    let accent: Bool
    @Environment(\.colorScheme) private var scheme
    @State private var own = Color.accentColor
    @State private var picks = false

    var body: some View {
        if let now = Look.shared.now { if accent { accents(now) } else { styles(now) } }
    }

    private func styles(_ now: Appearance) -> some View {
        let chosen = now.themes.first(where: \.on) ?? now.themes.first
        return VStack(alignment: .leading, spacing: 18) {
            VStack(alignment: .leading, spacing: 8) {
                title("Style", "Follow macOS, or choose light or dark")
                HStack(spacing: 12) {
                    if let chosen {
                        tile("As macOS", chosen.light, chosen.dark, on: !["light", "dark"].contains(now.style)) { Look.shared.set("style", "system") }
                        tile("Light", chosen.light, nil, on: now.style == "light") { Look.shared.set("style", "light") }
                        tile("Dark", chosen.dark, nil, on: now.style == "dark") { Look.shared.set("style", "dark") }
                    }
                }
            }
            VStack(alignment: .leading, spacing: 8) {
                title("Theme", "Paper and graphite, Midnight, Tinted by your accent, or macOS' own look and colour")
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 116), spacing: 12)], alignment: .leading, spacing: 12) {
                    ForEach(now.themes) { theme in
                        tile(theme.name, scheme == .dark ? theme.dark : theme.light, nil, on: theme.on) { Look.shared.set("theme", .string(theme.id)) }
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading).card(padding: 16, radius: 12)
    }

    private func accents(_ now: Appearance) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            title("Accent colour", now.ownAccent ? "Used for buttons, selection and links" : "The System look has the accent macOS is set to")
            HStack(spacing: 10) {
                ForEach(now.swatches) { swatch in
                    let colour = scheme == .dark ? swatch.dark : swatch.light
                    Button {
                        if swatch.id != "custom" { return Look.shared.set("accent", .string(swatch.id)) }
                        own = Color(hex: now.custom ?? "#3B47D1")
                        picks = true
                    } label: {
                        Circle().fill(colour.map { Color(hex: $0) } ?? .dl(.raised)).frame(width: 28, height: 28)
                            .overlay { if swatch.id == "custom" { Image(systemName: "eyedropper").font(.caption).foregroundStyle(colour == nil ? Color.dl(.dim) : .white) } }
                            .padding(3).overlay { if swatch.on { Circle().strokeBorder(Color.dl(.text), lineWidth: 2) } }
                    }
                    .buttonStyle(.plain).help(swatch.name).accessibilityLabel(swatch.name).accessibilityAddTraits(swatch.on ? .isSelected : [])
                    .popover(isPresented: Binding(get: { picks && swatch.id == "custom" }, set: { picks = $0 })) {
                        VStack(spacing: 12) {
                            ColorPicker("Your own accent", selection: $own, supportsOpacity: false)
                            Button("Use This Colour") {
                                picks = false
                                guard let parts = NSColor(own).usingColorSpace(.sRGB) else { return }
                                Look.shared.set("accent", .string(RGBA.hex(parts.redComponent, parts.greenComponent, parts.blueComponent)))
                            }
                            .buttonStyle(.main)
                        }
                        .padding(16)
                    }
                }
            }
            .disabled(!now.ownAccent).opacity(now.ownAccent ? 1 : 0.4)
        }
        .frame(maxWidth: .infinity, alignment: .leading).card(padding: 16, radius: 12)
    }

    private func title(_ title: String, _ line: String) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(title).voice(.strong)
            Text(line).voice(.small, .dim)
        }
    }

    /// The window, small, in the colours it would have; with `half`, the other half in those.
    private func tile(_ name: String, _ colours: LookColours, _ half: LookColours?, on: Bool, _ press: @escaping () -> Void) -> some View {
        Button(action: press) {
            VStack(spacing: 5) {
                small(colours).overlay { if let half { small(half).mask(alignment: .trailing) { Rectangle().frame(width: 58) } } }
                    .clipShape(.rect(cornerRadius: 8)).overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(on ? Color.dl(.accent) : .dl(.cardLine), lineWidth: on ? 2 : 1))
                Text(name).voice(.small, on ? .text : .dim).lineLimit(1)
            }
        }
        .buttonStyle(.plain).accessibilityLabel(name).accessibilityAddTraits(on ? .isSelected : [])
    }

    private func small(_ colours: LookColours) -> some View {
        HStack(spacing: 0) {
            Color(hex: colours.side).frame(width: 30)
            VStack(alignment: .leading, spacing: 6) {
                Capsule().fill(Color(hex: colours.text)).frame(width: 34, height: 5)
                Capsule().fill(Color(hex: colours.dim)).frame(width: 52, height: 3)
                RoundedRectangle(cornerRadius: 4).fill(Color(hex: colours.accent)).frame(width: 26, height: 10)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity).background(Color(hex: colours.page), in: .rect(topLeadingRadius: 6))
        }
        .frame(width: 116, height: 72).background(Color(hex: colours.ground))
    }
}
