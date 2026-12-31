import DeskLinkModel
import SwiftUI

/// One note, open: its title and text, how the page looks, and what can be done with it.
struct NoteEditor: View {
    @Bindable private var pad = NotePad.shared
    let note: Note
    @State private var finding = false
    @State private var sought = ""
    @State private var found = ""
    @State private var looks = false
    @State private var inks = false
    @State private var blocks: [NoteBlock] = []
    @FocusState private var focus: Field?
    private enum Field { case title, find }

    private var text: MarkdownText { pad.text }

    var body: some View {
        VStack(spacing: 0) {
            top.padding(.horizontal, 20).padding(.vertical, 8)
            if let words = note.trash { strip(words, "Restore") { pad.run("restore", .string(note.id)) } }
            if let words = note.filesLine { strip(words, note.filesFailed ? "Try Again" : nil) { pad.run("retry_files") } }
            if finding { findBar }
            head
            MarkdownPage(text: text).overlay(alignment: .topLeading) { offers }
            if note.trash == nil { tools }
        }
        .takesFiles { pad.attach($0) }
        .onAppear {
            blocks = desk.attempt { try desk.ask([NoteBlock].self, "note_blocks") } ?? []
            begin()
        }
        .onChange(of: note.id) {
            finding = false
            begin()
        }
        .onChange(of: Look.shared.now) { text.redraw() }
    }

    private func begin() { if pad.title.isEmpty, text.string.isEmpty { focus = .title } else { Task { text.window?.makeFirstResponder(text) } } }

    private func strip(_ words: String, _ button: String?, _ press: @escaping () -> Void) -> some View {
        HStack {
            Text(words).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 8)
            if let button { Button(button, action: press) }
        }
        .card(padding: 10, radius: 10, .warnSoft).padding(.horizontal, 24).padding(.bottom, 6)
    }

    // MARK: The top

    private var top: some View {
        HStack(spacing: 4) {
            Button { pad.close() } label: { Label("All notes", systemImage: "chevron.left") }.buttonStyle(.quiet).keyboardShortcut("[", modifiers: .command).help("All notes (⌘[)")
            Spacer(minLength: 8)
            Text(pad.line).voice(.small, pad.line == "Not saved" ? .bad : .dim).lineLimit(1).padding(.trailing, 8)
            if note.trash == nil {
                Button { NoteDoing.remind(note.id) } label: {
                    HStack(spacing: 6) {
                        Image(systemName: "bell")
                        if let reminder = note.reminder { Text(reminder.words).lineLimit(1).foregroundStyle(Color.dl(reminder.late ? .bad : .text)) }
                    }
                }
                .buttonStyle(.quiet).help(note.reminder?.words ?? "Remind me").accessibilityLabel(note.reminder.map { "Reminder: \($0.words)" } ?? "Remind me")
                IconButton(note.pinned ? "Unpin (⇧⌘P)" : "Pin (⇧⌘P)", note.pinned ? "pin.fill" : "pin", said: note.pinned ? "Unpin" : "Pin") { pad.run("pin", .string(note.id), .bool(!note.pinned)) }
                    .keyboardShortcut("p", modifiers: [.command, .shift])
                IconButton("How This Page Looks", "paintpalette") { looks = true }.popover(isPresented: $looks) { PageLook(note: note) }
            }
            MoreMenu { more }
            // The menu's own key works only while the menu is open.
            Button("Find in This Note", action: openFind).keyboardShortcut("f", modifiers: .command).opacity(0).frame(width: 0, height: 0).accessibilityHidden(true)
        }
    }

    @ViewBuilder private var more: some View {
        let _ = pad.steps
        if !text.outline.isEmpty {
            Menu("Go To") {
                ForEach(text.outline, id: \.line) { heading in
                    Button(String(repeating: "    ", count: max(heading.level - 1, 0)) + heading.words) { text.go(to: heading.line) }
                }
            }
        }
        Button("Find in This Note", action: openFind)
        Button("Copy Text") { NoteDoing.copy(pad.title, text.string) }
        if note.trash == nil {
            Button("Duplicate") { pad.duplicate() }
            Divider()
            Button(note.archived ? "Take Out of the Archive" : "Archive") { pad.run("archive", .string(note.id), .bool(!note.archived)) }
            Button("Delete") { pad.trash() }
        }
    }

    private var head: some View {
        VStack(alignment: .leading, spacing: 4) {
            if let cover = Tint.ink(note.cover) { RoundedRectangle(cornerRadius: 12).fill(Color.dl(cover).opacity(0.32)).frame(height: 36).accessibilityHidden(true) }
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                if !note.icon.isEmpty { Text(note.icon).font(.system(size: 34)) }
                TextField("Title", text: $pad.title, prompt: Text("Untitled"), axis: .vertical).labelsHidden().textFieldStyle(.plain).font(Voice.serif(40)).lineLimit(1...3).disabled(note.trash != nil)
                    .focused($focus, equals: .title)
                    .onKeyPress(keys: [.return, .tab]) { _ in
                        text.window?.makeFirstResponder(text)
                        text.setSelectedRange(NSRange(location: 0, length: 0))
                        return .handled
                    }
            }
        }
        .frame(maxWidth: (note.wide ? 1160 : 820)).padding(.horizontal, 32).padding(.top, 4)
    }

    // MARK: Find

    private var findBar: some View {
        HStack(spacing: 4) {
            Spacer()
            TextField("Find in this note", text: $sought, prompt: Text("Find in this note")).labelsHidden().textFieldStyle(.roundedBorder).frame(width: 220).focused($focus, equals: .find)
                .onSubmit { seek(forward: true) }.onExitCommand(perform: closeFind).onChange(of: sought) { seek(forward: true, from: 0) }
            Text(found).voice(.small, .dim).frame(minWidth: 52)
            IconButton("Previous (⇧⌘G)", "chevron.up", said: "Previous") { seek(forward: false) }.keyboardShortcut("g", modifiers: [.command, .shift])
            IconButton("Next (⌘G)", "chevron.down", said: "Next") { seek(forward: true) }.keyboardShortcut("g", modifiers: .command)
            IconButton("Close", "xmark", press: closeFind)
        }
        .padding(.horizontal, 24).padding(.bottom, 6)
    }

    private func openFind() {
        finding = true
        Task { focus = .find }
    }

    private func closeFind() {
        finding = false
        text.window?.makeFirstResponder(text)
    }

    private func seek(forward: Bool, from: Int? = nil) {
        let places = NoteText.places(of: sought, in: text.string)
        guard !places.isEmpty else { return found = sought.isEmpty ? "" : "None" }
        let at = text.selectedRange()
        let pick = forward ? places.firstIndex { $0.location >= from ?? NSMaxRange(at) } ?? 0 : places.lastIndex { $0.location < at.location } ?? places.count - 1
        found = "\(pick + 1) of \(places.count)"
        text.select(places[pick])
        text.showFindIndicator(for: places[pick])
        AccessibilityNotification.Announcement(found).post()
    }

    // MARK: Under the text

    /// What could complete what is typed.
    @ViewBuilder private var offers: some View {
        let _ = pad.steps
        if !text.offers.isEmpty {
            let at = text.under
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(Array(text.offers.enumerated()), id: \.offset) { index, offer in
                        Button { text.take(offer) } label: { Text(offer.words).frame(maxWidth: .infinity, alignment: .leading) }.buttonStyle(.quiet(radius: 6, padding: 5))
                            .background(index == text.offered ? Color.dl(.accentSoft) : .clear, in: .rect(cornerRadius: 6)).accessibilityAddTraits(index == text.offered ? .isSelected : [])
                    }
                }
            }
            .frame(width: 220).frame(maxHeight: min(CGFloat(text.offers.count) * 28, 240)).fixedSize(horizontal: false, vertical: true)
            .card(padding: 4, radius: 10, .raised).shadow(color: .black.opacity(0.2), radius: 10, y: 4).offset(x: max(0, at.x), y: max(0, at.y))
        }
    }

    private var tools: some View {
        let _ = pad.steps
        let line = text.line
        return HStack(spacing: 2) {
            ScrollView(.horizontal) {
                HStack(spacing: 2) {
                    Menu(line?.kind == "heading" ? "Heading \(line?.detail ?? 1)" : "Text") {
                        ForEach(0..<4) { level in Button(level == 0 ? "Text (⌥⌘0)" : "Heading \(level) (⌥⌘\(level))") { change(["heading": .int(level)]) } }
                    }
                    .fixedSize().accessibilityLabel("Kind of line")
                    tool("Bold (⌘B)", "bold", "bold", on: text.within("bold"))
                    tool("Italic (⌘I)", "italic", "italic", on: text.within("italic"))
                    tool("Underline (⌘U)", "underline", "underline", on: text.within("underline"))
                    tool("Strikethrough (⇧⌘X)", "strikethrough", "strike", on: text.within("strike"))
                    tool("Highlight (⇧⌘H)", "highlighter", "highlight", on: text.within("highlight"))
                    IconButton("Text Colour", "paintbrush.pointed") { inks = true }.popover(isPresented: $inks) {
                        Swatches(names: Swatches.all.dropLast(), chosen: nil) { colour in
                            inks = false
                            change(["colour": .string(colour)])
                        }
                        .padding(12)
                    }
                    Divider().frame(height: 18).padding(.horizontal, 5)
                    tool("List (⇧⌘8)", "list.bullet", "bullet", on: line?.kind == "bullet")
                    tool("To-do (⇧⌘9)", "checklist", "task", on: line?.kind == "task")
                    tool("Quote", "text.quote", "quote", on: line?.kind == "quote")
                    Divider().frame(height: 18).padding(.horizontal, 5)
                    IconButton("Link (⇧⌘L)", "link", said: "Link") { text.askLink() }
                    IconButton("Add a Photo or a File", "paperclip") { Files.choose("Add", folders: false) { pad.attach($0) } }
                    Menu { ForEach(blocks) { block in Button(block.words) { change(["insert": .string(block.id)]) } } } label: { Image(systemName: "plus") }
                        .menuStyle(.button).buttonStyle(.quiet(radius: 7, padding: 7)).menuIndicator(.hidden).fixedSize().help("Insert (or type /)").accessibilityLabel("Insert")
                }
            }
            .scrollIndicators(.hidden)
            Text(text.count).voice(.small, .dim).lineLimit(1)
        }
        .padding(.horizontal, 16).padding(.vertical, 5).overlay(alignment: .top) { Divider() }
    }

    private func tool(_ name: String, _ symbol: String, _ what: String, on: Bool) -> some View {
        IconButton(name, symbol, said: name.components(separatedBy: " (")[0]) { change(.string(what)) }
            .background(on ? Color.dl(.accentSoft) : .clear, in: .rect(cornerRadius: 7)).accessibilityAddTraits(on ? .isSelected : [])
    }

    private func change(_ what: JSON) {
        text.change(what)
        text.window?.makeFirstResponder(text)
    }
}

/// The colours one can mark with; the first is none.
struct Swatches: View {
    static let all = ["", "red", "orange", "yellow", "green", "blue", "purple", "grey"]
    let names: [String]
    let chosen: String?
    let pick: (String) -> Void

    init(names: some Collection<String> = Swatches.all, chosen: String?, pick: @escaping (String) -> Void) { (self.names, self.chosen, self.pick) = (Array(names), chosen, pick) }

    var body: some View {
        HStack(spacing: 6) {
            ForEach(names, id: \.self) { name in
                Button { pick(name) } label: {
                    ZStack {
                        if let ink = Tint.ink(name) { Circle().fill(Color.dl(ink)).frame(width: 18, height: 18) } else { Image(systemName: "xmark").font(.caption) }
                    }
                    .frame(width: 26, height: 26).overlay { if name == chosen { Circle().strokeBorder(Color.dl(.text), lineWidth: 2) } }.contentShape(.circle)
                }
                .buttonStyle(.plain).help(name.isEmpty ? "None" : name.capitalized).accessibilityLabel(name.isEmpty ? "None" : name.capitalized).accessibilityAddTraits(name == chosen ? .isSelected : [])
            }
        }
    }
}

private struct PageLook: View {
    let note: Note
    @State private var icon = ""
    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Colour").voice(.strong)
            Swatches(chosen: note.cover) { set("cover", .string($0)) }
            LabeledContent("Icon") {
                TextField("Icon", text: $icon, prompt: Text("An emoji (⌃⌘Space)")).labelsHidden().textFieldStyle(.roundedBorder)
                    .onChange(of: icon) { if icon != note.icon { set("icon", .string(String(icon.prefix(16)))) } }
            }
            Picker("Letters", selection: choice(note.font) { set("font", .string($0)) }) {
                Text("Normal").tag("")
                Text("Serif").tag("serif")
                Text("Mono").tag("mono")
            }
            .pickerStyle(.segmented)
            Toggle("Wide page", isOn: choice(note.wide) { set("width", $0 ? "wide" : "") })
            Toggle("Small text", isOn: choice(note.small) { set("small", .bool($0)) })
        }
        .padding(16).frame(width: 300).worn().onAppear { icon = note.icon }
    }

    private func choice<T>(_ now: T, _ set: @escaping (T) -> Void) -> Binding<T> { Binding(get: { now }, set: set) }
    private func set(_ field: String, _ value: JSON) { NotePad.shared.run("field", .string(note.id), .string(field), value) }
}
