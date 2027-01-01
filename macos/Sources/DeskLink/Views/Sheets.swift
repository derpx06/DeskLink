import DeskLinkModel
import SwiftUI

/// The dialogs with more in them than a question.
struct SheetView: View {
    let sheet: Sheet
    var body: some View {
        switch sheet {
        case .guide(let guide): GuideSheet(guide: guide)
        case .about(let about): AboutSheet(about: about)
        case .shortcuts: ShortcutsSheet()
        case .check: CheckSheet()
        case .password: PasswordSheet()
        case .permissions: PermissionsSheet()
        case .history(let device): HistorySheet(whose: device?.id ?? "")
        case .link(let device): LinkSheet(device: device)
        case .update(let offer): UpdateSheet(offer: offer)
        case .reminder(let note, let form): ReminderSheet(note: note, form: form)
        }
    }
}

/// How every one of them is made: a title, what is in it, and its buttons at the bottom.
struct SheetFrame<Inside: View, Buttons: View>: View {
    let title: String
    var width: CGFloat = 480
    var height: CGFloat?
    @ViewBuilder let inside: Inside
    @ViewBuilder let buttons: Buttons
    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text(title).voice(.card).accessibilityAddTraits(.isHeader)
            if height == nil { inside } else { ScrollView { VStack(alignment: .leading, spacing: 14) { inside }.frame(maxWidth: .infinity, alignment: .leading).padding(.trailing, 12) } }
            HStack(spacing: 8) {
                Spacer()
                buttons
            }
        }
        .padding(24).frame(width: width).frame(height: height).background(Color.dl(.ground))
    }
}

private struct CloseButton: View {
    var name = "Close"
    @Environment(\.dismiss) private var dismiss
    var body: some View { Button(name) { dismiss() }.keyboardShortcut(.cancelAction) }
}

/// A button that says for a moment that it copied.
private struct CopyButton: View {
    let words: String
    var name = "Copy", done = "Copied"
    @State private var copied = false
    var body: some View {
        Button(copied ? done : name) {
            Pasteboard.put(words)
            copied = true
            AccessibilityNotification.Announcement(done).post()
        }
    }
}

/// "Get started": what DeskLink does, a card for each.
private struct GuideSheet: View {
    let guide: Guide
    @Environment(\.dismiss) private var dismiss
    var body: some View {
        SheetFrame(title: guide.title, width: 560, height: 600) {
            Text(guide.line).voice(.body, .dim)
            ForEach(guide.cards) { card in
                HStack(alignment: .top, spacing: 14) {
                    Image(systemName: drawing(card.icon)).foregroundStyle(Color.dl(.accent)).frame(width: 36, height: 36).background(Color.dl(.accentSoft), in: .rect(cornerRadius: 10)).accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(card.title).voice(.strong).accessibilityAddTraits(.isHeader)
                        Text(card.how).voice(.small, .dim).fixedSize(horizontal: false, vertical: true)
                        if let why = card.notNow { Text(why).font(.callout.weight(.semibold)).fixedSize(horizontal: false, vertical: true).padding(.top, 3) }
                        if !card.buttons.isEmpty {
                            HStack { ForEach(card.buttons, id: \.self) { name in Button(name) { press(card, name) }.accessibilityHint(card.title) } }.padding(.top, 5)
                        }
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading).card(padding: 14)
            }
        } buttons: { CloseButton() }
    }

    /// What it leads to may be another dialog: this one goes first.
    private func press(_ card: GuideCard, _ name: String) {
        dismiss()
        Task { After.run("guide_press", [JSON(desk.current?.id), .string(card.id), .string(name)]) }
    }
}

private struct AboutSheet: View {
    let about: AboutWords
    var body: some View {
        SheetFrame(title: "About DeskLink", height: 600) {
            HStack(spacing: 16) {
                Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 64, height: 64).accessibilityHidden(true)
                VStack(alignment: .leading) {
                    Text("DeskLink").font(Voice.serif(34))
                    Text("Version \(about.version)").voice(.body, .dim).textSelection(.enabled)
                    Button("Made by \(about.by)") { Files.open(about.profile) }.buttonStyle(.link)
                }
            }
            HStack(spacing: 14) {
                Button("Star on GitHub") { Files.open(about.repo) }
                Button("Want to contribute?") { Files.open(about.contribute) }
            }
            .buttonStyle(.link)
            HStack(spacing: 14) {
                Button("Website") { Files.open(about.website) }
                Button("Report a Problem") { Files.open(about.issues) }
                Button("Privacy") { Files.open(about.privacy) }
            }
            .buttonStyle(.link)
            part("What's new")
            Text(about.news.lead)
            ForEach(about.news.lines, id: \.self) { line in
                HStack(alignment: .firstTextBaseline) { Text("•"); Text(line).fixedSize(horizontal: false, vertical: true) }.voice(.body, .dim)
            }
            HStack {
                part("For a report of a problem")
                Spacer()
                CopyButton(words: about.details.trimmingCharacters(in: .whitespacesAndNewlines))
            }
            Text(about.details.trimmingCharacters(in: .whitespacesAndNewlines)).voice(.small, .dim).textSelection(.enabled)
            part("Credits")
            Text(about.copyright).voice(.small, .dim)
            ForEach(about.notices, id: \.name) { one in
                VStack(alignment: .leading) {
                    Text(one.name)
                    if let whose = one.whose, !whose.isEmpty { Text(whose).voice(.small, .dim) }
                    Text(one.licence).voice(.small, .dim).textSelection(.enabled)
                }
            }
        } buttons: { CloseButton() }
    }
    private func part(_ title: String) -> some View { Text(title).voice(.strong).accessibilityAddTraits(.isHeader) }
}

/// Every key that does something.
private struct ShortcutsSheet: View {
    private static let all: [(title: String, keys: [(does: String, keys: String)])] = [
        ("Everywhere", [
            ("Find anything", "⌘K"), ("Send files", "⌘O"), ("Send a link", "⌘L"), ("Home, Files, Notes, Notifications, Terminals, Contacts", "⌘1 to 6"), ("The device's screen", "⇧⌘S"),
            ("Settings", "⌘,"), ("Dial a number", "⇧⌘D"), ("Connection history", "⌘Y"), ("This list", "⌘/"),
        ]),
        ("Notes", [("New note", "⌘N"), ("Bold, italic", "⌘B ⌘I"), ("Insert a link", "⇧⌘L"), ("Find in the open note", "⌘F"), ("Pin the open note", "⇧⌘P")]),
        ("Terminals", [("Copy, paste, select everything", "⌘C ⌘V ⌘A"), ("Look back", "⇧Page Up"), ("Bigger, smaller, usual size", "⌘+ ⌘− ⌘0"), ("Out of the terminal", "⌃Tab")]),
        ("A device's screen", [("Full screen", "⌃⌘F"), ("Back, on the device", "Right-click"), ("Out of the picture", "⌃Tab")]),
    ]
    var body: some View {
        SheetFrame(title: "Keyboard shortcuts", height: 560) {
            ForEach(ShortcutsSheet.all, id: \.title) { group in
                Text(group.title).voice(.strong).accessibilityAddTraits(.isHeader)
                ForEach(group.keys, id: \.does) { row in
                    HStack {
                        Text(row.does)
                        Spacer()
                        Text(row.keys).voice(.small, .dim).padding(.horizontal, 8).padding(.vertical, 2).background(Color.dl(.raised), in: .rect(cornerRadius: 6))
                    }
                    .accessibilityElement(children: .combine)
                }
            }
        } buttons: { CloseButton() }
    }
}

/// What works here and what does not, and why.
private struct CheckSheet: View {
    @State private var checks: Checks?
    @State private var failed: String?
    var body: some View {
        SheetFrame(title: "System check", width: 540, height: 560) {
            if let failed { Text(failed).voice(.body, .bad) }
            else if let checks {
                ForEach(checks.rows, id: \.title) { row in
                    HStack(alignment: .top, spacing: 12) {
                        Image(systemName: row.tone == "good" ? "checkmark" : row.tone == "warn" ? "exclamationmark.triangle" : "xmark").foregroundStyle(Color.tone(row.tone)).frame(width: 20)
                            .accessibilityLabel(row.tone == "good" ? "Works" : "Needs attention")
                        VStack(alignment: .leading, spacing: 1) {
                            Text(row.title).voice(.strong)
                            Text(row.line).voice(.small, .dim).fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    .help(row.tech).accessibilityElement(children: .combine)
                }
            } else {
                HStack { ProgressView().controlSize(.small); Text("Looking…").voice(.body, .dim) }
            }
        } buttons: {
            if let checks { CopyButton(words: checks.report, name: "Copy Report") }
            CloseButton()
        }
        .task { do { checks = try await desk.later(Checks.self, "check") } catch { failed = (error as? EngineError)?.words ?? error.localizedDescription } }
    }
}

/// What macOS lets DeskLink do. Looked at again and again while it is open: a switch in System Settings shows at once.
private struct PermissionsSheet: View {
    @State private var all: [Permission] = []
    var body: some View {
        SheetFrame(title: "Permissions", width: 560) {
            Text("macOS asks you before DeskLink may do these. Each is only needed for what it says, and can be taken back in System Settings.").voice(.body, .dim).fixedSize(horizontal: false, vertical: true)
            ForEach(all) { one in
                HStack(spacing: 14) {
                    Image(systemName: one.allowed == true ? "checkmark.circle.fill" : one.allowed == false ? "circle" : "questionmark.circle").font(.title2)
                        .foregroundStyle(Color.dl(one.allowed == true ? .good : .hint)).accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(one.title).voice(.strong)
                        Text(one.line).voice(.small, .dim).fixedSize(horizontal: false, vertical: true)
                    }
                    Spacer(minLength: 8)
                    if one.allowed == true { Text("Allowed").voice(.small, .good) } else {
                        Button(one.allowed == nil ? "Open Settings" : "Allow…") {
                            After.run("fix", [JSON(desk.current?.id), .string(one.id)])
                        }
                        .accessibilityHint(one.title)
                    }
                }
                .card(padding: 14)
            }
        } buttons: { CloseButton(name: "Done") }
        .task {
            while !Task.isCancelled {
                await Messages.look()
                if let now = desk.attempt({ try desk.ask([Permission].self, "permissions") }) { if now != all { all = now } } else { return }
                try? await Task.sleep(for: .seconds(1))
            }
        }
        .onDisappear { desk.look() }
    }
}

/// The password a device has to give before it may use this Mac.
private struct PasswordSheet: View {
    @State private var one = ""
    @State private var two = ""
    @State private var words: PasswordWords?
    @State private var failed: String?
    @Environment(\.dismiss) private var dismiss

    private var both: JSON { [.string(one), .string(two)] }

    var body: some View {
        SheetFrame(title: words?.title ?? "Password", width: 440) {
            Text(words?.words ?? "").voice(.body, .dim).fixedSize(horizontal: false, vertical: true)
            SecureField("New password", text: $one, prompt: Text("New password")).textFieldStyle(.roundedBorder)
            SecureField("The same again", text: $two, prompt: Text("The same again")).textFieldStyle(.roundedBorder).onSubmit(set)
            Text(failed ?? words?.problem ?? " ").voice(.small, .bad).fixedSize(horizontal: false, vertical: true)
        } buttons: {
            CloseButton(name: "Cancel")
            Button("Set password", action: set).buttonStyle(.main).keyboardShortcut(.defaultAction).disabled(words?.ready != true)
        }
        .onChange(of: "\(one)\n\(two)", initial: true) {
            failed = nil
            words = desk.attempt { try desk.ask(PasswordWords.self, "password_words", both) }
        }
    }

    private func set() {
        guard words?.ready == true else { return }
        do {
            try desk.call("set_password", both)
            desk.look()
            dismiss()
        } catch { failed = (error as? EngineError)?.words ?? error.localizedDescription }
    }
}

/// What connected and when.
private struct HistorySheet: View {
    @State var whose: String
    @State private var limit = HistorySheet.page
    @State private var past: Past?
    private static let page = 200

    var body: some View {
        SheetFrame(title: "Connection history", width: 580, height: 600) {
            if desk.paired.count > 0 {
                Picker("Device", selection: $whose) {
                    Text("All devices").tag("")
                    ForEach(desk.paired) { Text($0.name).tag($0.id) }
                }
                .fixedSize()
            }
            if let past {
                if past.days.isEmpty { Nothing(symbol: "clock.arrow.circlepath", title: past.empty.title, words: past.empty.words) }
                ForEach(past.days, id: \.title) { day in
                    Text(day.title).voice(.strong).accessibilityAddTraits(.isHeader).padding(.top, 4)
                    ForEach(Array(day.rows.enumerated()), id: \.offset) { _, row in
                        HStack(alignment: .top, spacing: 12) {
                            Image(systemName: symbol(row.event)).foregroundStyle(Color.dl(row.bad ? .bad : .dim)).frame(width: 20).accessibilityHidden(true)
                            VStack(alignment: .leading, spacing: 1) {
                                Text(row.title)
                                if !row.line.isEmpty { Text(row.line).voice(.small, .dim).fixedSize(horizontal: false, vertical: true) }
                            }
                            Spacer(minLength: 8)
                            Text(row.time).voice(.small, .dim).monospacedDigit()
                        }
                        .help(row.full).accessibilityElement(children: .combine)
                    }
                }
                if past.older > 0 { Button("Show Older (\(past.older))") { limit += HistorySheet.page } }
            } else { ProgressView().controlSize(.small) }
        } buttons: { CloseButton() }
        .onChange(of: whose) { limit = HistorySheet.page }
        .task(id: "\(whose) \(limit)") {
            do {
                let read = try await desk.later(Past.self, "connections", ["device": whose.isEmpty ? .null : .string(whose), "limit": .int(limit)])
                if !Task.isCancelled { past = read }
            } catch { if !Task.isCancelled { shell.say(error) } }
        }
    }

    private func symbol(_ event: String) -> String {
        switch event {
        case "connected": "link"
        case "disconnected": "wifi.slash"
        case "screen-view-started", "screen-control-started", "screen-session-ended": "display"
        case "terminal-attached", "terminal-detached": "terminal"
        case "sessions-ended": "stop.circle"
        case "route": "globe"
        case "settings-changed": "gearshape"
        case "unlocked-by-phone": "lock.open"
        case "paired", "unpaired": "laptopcomputer.and.iphone"
        default: "exclamationmark.triangle"
        }
    }
}

/// A web address for the device to open.
private struct LinkSheet: View {
    let device: Device
    @State private var link = ""
    @State private var words: LinkWords?
    @Environment(\.dismiss) private var dismiss
    var body: some View {
        SheetFrame(title: words?.title ?? "Send a link", width: 440) {
            Text(words?.words ?? "").voice(.body, .dim).fixedSize(horizontal: false, vertical: true)
            TextField(words?.hint ?? "", text: $link, prompt: Text(words?.hint ?? "")).labelsHidden().textFieldStyle(.roundedBorder).autocorrectionDisabled().onSubmit(send)
        } buttons: {
            CloseButton(name: "Cancel")
            Button("Send", action: send).buttonStyle(.main).keyboardShortcut(.defaultAction).disabled(words?.ready != true)
        }
        .onChange(of: link, initial: true) { words = desk.attempt { try desk.ask(LinkWords.self, "link_words", [.string(device.name), .string(link)]) } }
    }
    private func send() {
        guard words?.ready == true else { return }
        dismiss()
        After.run("send_link", [.string(device.id), .string(link)])
    }
}

/// A newer DeskLink: what is in it, and then how to get it.
private struct UpdateSheet: View {
    let offer: Offer
    @State private var guiding = false
    @State private var skipped = false
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        SheetFrame(title: offer.title, width: 500, height: 560) {
            if guiding { steps } else {
                Text(offer.version).font(Voice.serif(52)).foregroundStyle(.white).padding(22).frame(maxWidth: .infinity, minHeight: 130, alignment: .bottomLeading)
                    .background(LinearGradient(colors: [.dl(.hero1), .dl(.hero2)], startPoint: .topLeading, endPoint: .bottomTrailing), in: .rect(cornerRadius: 18)).accessibilityHidden(true)
                if let body = offer.body { Text(body).fixedSize(horizontal: false, vertical: true) }
                if !offer.required {
                    HStack(spacing: 10) {
                        Text(offer.from).voice(.body, .dim).padding(.horizontal, 12).padding(.vertical, 5).background(Color.dl(.raised), in: .rect(cornerRadius: 8))
                        Image(systemName: "arrow.right").font(.caption)
                        Text(offer.to).voice(.strong, .onAccentSoft).padding(.horizontal, 12).padding(.vertical, 5).background(Color.dl(.accentSoft), in: .rect(cornerRadius: 8))
                    }
                    .accessibilityElement(children: .ignore).accessibilityLabel(offer.spoken)
                    ForEach(offer.notes, id: \.title) { note in
                        HStack(spacing: 12) {
                            Image(systemName: drawing(note.icon)).foregroundStyle(Color.dl(.dim)).frame(width: 36, height: 36).background(Color.dl(.raised), in: .rect(cornerRadius: 10)).accessibilityHidden(true)
                            VStack(alignment: .leading) {
                                Text(note.title).voice(.strong)
                                if let detail = note.detail { Text(detail).voice(.small, .dim).fixedSize(horizontal: false, vertical: true) }
                            }
                        }
                    }
                }
            }
            Text(offer.installedWith).voice(.small, .dim)
        } buttons: {
            if guiding {
                Button(offer.pageButton) { Files.open(offer.page) }
                Button(offer.done) { dismiss() }.buttonStyle(.main).keyboardShortcut(.defaultAction)
            } else {
                if !offer.required {
                    Button(offer.skip) {
                        skipped = true
                        dismiss()
                    }
                    CloseButton(name: offer.later)
                }
                Button(offer.how) { guiding = true }.buttonStyle(.main).keyboardShortcut(.defaultAction)
            }
        }
        .onDisappear { if !offer.required { desk.attempt { try desk.call("update", [.string(skipped ? "skip" : "later"), .string(offer.version)]) } } }
    }

    @ViewBuilder private var steps: some View {
        if let run = offer.run { Text(run).voice(.strong) }
        if let command = offer.command {
            HStack {
                Text(command).font(.body.monospaced()).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 8)
                CopyButton(words: command, name: offer.copy, done: offer.copied)
            }
            .card(padding: 12, radius: 10, .raised)
        }
        ForEach([offer.commandNote, offer.text].compactMap { $0 }, id: \.self) { Text($0).fixedSize(horizontal: false, vertical: true) }
        ForEach([offer.lag, offer.promise].compactMap { $0 }, id: \.self) { Text($0).voice(.small, .dim).fixedSize(horizontal: false, vertical: true) }
        // Should no browser open, the address is here to be read.
        Text(offer.page).voice(.small, .dim).textSelection(.enabled)
    }
}
