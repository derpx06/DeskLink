import DeskLinkModel
import SwiftUI

/// The terminals shared between this Mac and its devices: all of them, or the one that is open.
struct TerminalsPage: View {
    /// What the page is asked to do, besides opening one by its id.
    static let new = "new"
    /// The one that was open is open again when the page is.
    private static var last: String?

    @State private var list: TerminalList?
    @State private var opened = TerminalsPage.last
    @State private var beginning = false
    @State private var words = ""
    @State private var details = true
    private let terminal = TerminalView.shared

    private var open: TerminalSession? { list?.sessions.first { $0.id == opened } }

    var body: some View {
        Group {
            if let list, opened != nil { one(list) } else {
                PageColumn {
                    PageHead(title: "Terminals") { if let list { startButton(list) } }
                    if let list { all(list) }
                }
            }
        }
        .onChange(of: shell.thing, initial: true) {
            guard let thing = shell.thing else { return }
            shell.thing = nil
            if thing == TerminalsPage.new { begin(nil) } else { opened = thing }
        }
        .onChange(of: opened) { TerminalsPage.last = opened }
        // Its lines and who has it open change without a word from the engine.
        .task(id: desk.current?.id) {
            while !Task.isCancelled {
                if shell.isVisible || list == nil { await read() }
                try? await Task.sleep(for: .seconds(1))
            }
        }
    }

    private func read() async {
        guard let device = desk.current?.id else { return }
        do {
            let now = try await desk.later(TerminalList.self, "terminals", .string(device))
            if Task.isCancelled || desk.current?.id != device { return }
            if now != list { list = now }
            // Ended somewhere else, and no longer in the list: nothing is left to show.
            if opened != nil, open == nil, terminal.end.words == nil, !beginning { opened = nil }
        } catch { Log.write("The terminals could not be read: \(error)") }
    }

    private func begin(_ folder: String?) {
        if beginning { return }
        beginning = true
        Task {
            defer { beginning = false }
            do {
                let id = try await desk.later(String.self, "terminal_new", JSON(folder))
                await read()
                opened = id
            } catch { shell.say("Could not start a terminal. \((error as? EngineError)?.words ?? error.localizedDescription)", .error) }
        }
    }

    // MARK: All of them

    private func startButton(_ list: TerminalList) -> some View {
        Menu {
            Section("Start in") {
                ForEach(list.folders, id: \.self) { folder in Button(folder == "~" ? "Home folder" : folder, systemImage: folder == "~" ? "house" : "folder") { begin(folder) } }
            }
        } label: { Label("New terminal", systemImage: "plus") } primaryAction: { begin(nil) }
            .menuStyle(.button).buttonStyle(.borderedProminent).fixedSize()
    }

    @ViewBuilder private func all(_ list: TerminalList) -> some View {
        let sought = words.trimmingCharacters(in: .whitespaces)
        let shown = list.sessions.filter { sought.isEmpty || $0.title.localizedCaseInsensitiveContains(sought) }
        let never = list.noAccess.map { $0.canAllow ? "" : $0.words } ?? ""
        if let why = list.noAccess, why.canAllow, !list.sessions.isEmpty {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text(why.title).voice(.strong)
                    Text(why.words).voice(.small, .dim).fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 8)
                Button("Allow", action: allow).buttonStyle(.main)
            }
            .card(padding: 14, .warnSoft)
        }
        if list.sessions.count > 3 || !words.isEmpty { TextField("Find a terminal", text: $words, prompt: Text("Find a terminal")).labelsHidden().textFieldStyle(.roundedBorder).frame(maxWidth: 300) }
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 280), spacing: 14)], spacing: 14) { ForEach(shown) { session in TerminalCard(session: session) { opened = session.id } } }
        if !shown.isEmpty { Text("\(list.note) \(never)".trimmingCharacters(in: .whitespaces)).voice(.small, .dim) }
        else if !list.sessions.isEmpty { Nothing(symbol: "magnifyingglass", title: "Nothing matches “\(sought)”", words: "Try another word, or clear the search.", button: "Clear search") { words = "" } }
        else if let why = list.noAccess, why.canAllow { Nothing(symbol: "terminal", title: why.title, words: "Terminals still work here. Turn on access to open them from the device too.", button: "Allow terminals", press: allow) }
        else { Nothing(symbol: "terminal", title: "No terminals open", words: never.isEmpty ? "Start one here, or open one from the device. Both can type." : "Start one here. \(never)", button: "New terminal") { begin(nil) } }
    }

    private func allow() {
        guard let device = desk.current else { return }
        desk.send("SetTerminalAccess", .string(device.id), true)
        desk.look()
        Task { await read() }
    }

    // MARK: The open one

    private func one(_ list: TerminalList) -> some View {
        GeometryReader { room in
            let narrow = room.size.width < 780
            let layout = narrow ? AnyLayout(VStackLayout(spacing: 12)) : AnyLayout(HStackLayout(alignment: .top, spacing: 14))
            VStack(spacing: 12) {
                tabs(list)
                layout {
                    screen
                    if details, let open {
                        ScrollView { side(open) }.frame(width: narrow ? nil : 264).frame(maxHeight: narrow ? 200 : .infinity)
                    }
                }
            }
            .padding(.horizontal, narrow ? 12 : 20).padding(.bottom, 16).padding(.top, 8)
        }
        .onChange(of: open?.id, initial: true) { if let open { terminal.show(open.id, open.title) } }
    }

    private func tabs(_ list: TerminalList) -> some View {
        HStack(spacing: 8) {
            Button { opened = nil } label: { Label("All terminals", systemImage: "chevron.left") }.buttonStyle(.quiet).keyboardShortcut("[", modifiers: .command).help("All terminals (⌘[)")
            ScrollView(.horizontal) {
                HStack(spacing: 6) {
                    ForEach(list.sessions) { session in
                        Button { if session.id == opened { terminal.show(session.id, session.title) } else { opened = session.id } } label: {
                            HStack(spacing: 7) {
                                Dot(tone: session.tone)
                                Text(session.tab).lineLimit(1).frame(maxWidth: 170).fixedSize()
                            }
                            .padding(.horizontal, 12).padding(.vertical, 6).background(session.id == opened ? Color.dl(.accentSoft) : Color.dl(.raised), in: .capsule)
                        }
                        .buttonStyle(.plain).accessibilityLabel(session.label).accessibilityAddTraits(session.id == opened ? .isSelected : [])
                    }
                }
            }
            .scrollIndicators(.hidden)
            IconButton("New Terminal", "plus") { begin(nil) }.disabled(beginning)
            IconButton(details ? "Hide Details" : "Show Details", "info.circle") { details.toggle() }
        }
    }

    private var screen: some View {
        VStack(spacing: 0) {
            if let open {
                HStack(spacing: 10) {
                    Text(open.title).font(.body.weight(.semibold)).lineLimit(1)
                    Text(open.size).font(.callout).foregroundStyle(.secondary).lineLimit(1)
                    Spacer(minLength: 8)
                    if open.running {
                        IconButton("Open in a Terminal Window", "macwindow.badge.plus") { desk.attempt { try desk.call("terminal_window", .string(open.id)) } }
                        Button("End", systemImage: "stop.fill") { end(open) }.buttonStyle(.quiet).foregroundStyle(Color.dl(.bad)).help("End this session")
                    }
                }
                .padding(.leading, 16).padding(.trailing, 8).frame(height: 42)
            }
            TerminalPane().overlay { if let over = terminal.end.words { ended(over) } }
            if let open {
                HStack(spacing: 8) {
                    Dot(tone: open.shared ? "good" : "idle")
                    Text(open.foot).font(.callout).foregroundStyle(.secondary).lineLimit(1)
                    Spacer(minLength: 8)
                    if open.phoneSize { Button("Use This Window’s Size") { desk.attempt { try desk.call("terminal_take_size", .string(open.id)) } }.buttonStyle(.quiet).help("Take the size back from the device") }
                }
                .padding(.leading, 16).padding(.trailing, 8).frame(minHeight: 34).overlay(alignment: .top) { Color.white.opacity(0.12).frame(height: 1) }
            }
        }
        .foregroundStyle(.white).background(Color(hex: "#0E0F11")).environment(\.colorScheme, .dark).clipShape(.rect(cornerRadius: 14))
        .overlay(RoundedRectangle(cornerRadius: 14).strokeBorder(Color.dl(.cardLine))).frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private func ended(_ over: EmptyWords) -> some View {
        VStack(spacing: 8) {
            Text(over.title).font(Voice.serif(24))
            Text(over.words).foregroundStyle(.secondary)
            HStack {
                Button("Close") { opened = nil }
                Button("Restart", action: restart).buttonStyle(.main)
            }
            .padding(.top, 8)
        }
        .multilineTextAlignment(.center).padding(24).frame(maxWidth: .infinity, maxHeight: .infinity).background(Color(hex: "#0E0F11").opacity(0.9))
    }

    /// Only the view let go of it, or its program ended: then a new one starts where that was.
    private func restart() {
        if open?.running == true { terminal.again() } else { begin(open?.facts.first { $0.first == "Folder" }?[safe: 1]) }
    }

    private func end(_ session: TerminalSession) {
        Dialogs.ask(Question("End \(session.title)?", "Whatever runs in it stops, here and on every device.", yes: "End Session")) {
            guard desk.attempt({ try desk.call("terminal_end", .string(session.id)) }) != nil else { return }
            if opened == session.id { opened = nil }
            shell.say("Session ended")
        }
    }

    /// Who has it open, and its facts.
    private func side(_ session: TerminalSession) -> some View {
        VStack(spacing: 14) {
            VStack(alignment: .leading, spacing: 12) {
                Text("Open on").voice(.card).accessibilityAddTraits(.isHeader)
                place("laptopcomputer", "This Mac", "Open here") { EmptyView() }
                ForEach(session.on) { user in
                    place("iphone", user.name, "Viewing") {
                        Button("Detach") { detach(user) }.accessibilityLabel("Detach \(user.name) from its terminals")
                    }
                }
                Divider()
                Toggle(isOn: Binding(get: { session.public }, set: { on in
                    desk.attempt { try desk.call("terminal_public", [.string(session.id), .bool(on)]) }
                    Task { await read() }
                })) {
                    VStack(alignment: .leading, spacing: 1) {
                        Text("Public").voice(.strong)
                        Text("Every paired device can see it and type in it").voice(.small, .dim)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .toggleStyle(.switch)
                if let hint = session.hint { Text(hint).voice(.small, .dim) }
            }
            .card(padding: 16)
            VStack(spacing: 9) {
                ForEach(session.facts, id: \.self) { fact in
                    HStack {
                        Text(fact.first ?? "").voice(.small, .dim)
                        Spacer(minLength: 12)
                        Text(fact[safe: 1] ?? "").voice(.small).lineLimit(1).truncationMode(.middle).help(fact[safe: 1] ?? "")
                    }
                    .accessibilityElement(children: .combine)
                }
            }
            .card(padding: 14)
        }
    }

    private func place(_ symbol: String, _ name: String, _ line: String, @ViewBuilder beside: () -> some View) -> some View {
        HStack(spacing: 10) {
            Image(systemName: symbol).foregroundStyle(Color.dl(.accent)).frame(width: 20).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 0) {
                Text(name).voice(.strong).lineLimit(1)
                Text(line).voice(.small, .dim)
            }
            Spacer(minLength: 4)
            beside()
        }
    }

    private func detach(_ user: TerminalUser) {
        guard desk.attempt({ try desk.call("terminal_detach", .string(user.id)) }) != nil else { return }
        shell.say("Detached \(user.name). The terminals keep running, and it can open them again")
        Task { await read() }
    }
}

/// One terminal, with its last lines as they look in it.
private struct TerminalCard: View {
    let session: TerminalSession
    let open: () -> Void

    private var tints: (ground: Tint, ink: Tint) {
        switch session.tint {
        case "pink": (.badSoft, .bad)
        case "amber": (.warnSoft, .warn)
        case "blue": (.accentSoft, .accent)
        case "green": (.goodSoft, .good)
        default: (.raised, .hint)
        }
    }

    var body: some View {
        Button(action: open) {
            VStack(alignment: .leading, spacing: 12) {
                HStack(spacing: 10) {
                    Image(systemName: "terminal").foregroundStyle(Color.dl(tints.ink)).frame(width: 34, height: 34).background(Color.dl(tints.ground), in: .rect(cornerRadius: 9))
                    VStack(alignment: .leading, spacing: 0) {
                        Text(session.title).voice(.strong).lineLimit(1)
                        Text(session.origin).voice(.small, .dim).lineLimit(1)
                    }
                    Spacer(minLength: 4)
                    Dot(tone: session.tone)
                    Text(session.state).voice(.small, .dim)
                }
                Text(lines).font(.system(size: 11, design: .monospaced)).lineLimit(6).multilineTextAlignment(.leading).opacity(session.running ? 1 : 0.6).padding(12)
                    .frame(maxWidth: .infinity, minHeight: 104, maxHeight: 104, alignment: .bottomLeading).background(Color(hex: "#0E0F11"), in: .rect(cornerRadius: 10))
            }
            .card(padding: 14)
        }
        .buttonStyle(.quiet(radius: 14, padding: 0)).accessibilityLabel(session.label)
    }

    private var lines: AttributedString {
        func words(_ text: String, _ hex: String) -> AttributedString {
            var part = AttributedString(text)
            part.foregroundColor = Color(hex: hex)
            return part
        }
        if session.lines.isEmpty { return words("No output yet", "#8B9099") }
        var all = AttributedString()
        for (at, line) in session.lines.enumerated() {
            if at > 0 { all += AttributedString("\n") }
            for span in line {
                var part = words(span.text, span.color ?? "#D9DBE0")
                if span.dim { part.foregroundColor = Color(hex: span.color ?? "#D9DBE0").opacity(0.65) }
                if span.underline { part.underlineStyle = Text.LineStyle.single }
                var how: InlinePresentationIntent = []
                if span.bold { how.insert(.stronglyEmphasized) }
                if span.italic { how.insert(.emphasized) }
                part.inlinePresentationIntent = how
                all += part
            }
        }
        if session.running { all += words(" █", "#86D3A8") }
        return all
    }
}
