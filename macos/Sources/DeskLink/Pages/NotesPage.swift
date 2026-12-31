import DeskLinkModel
import SwiftUI

/// Notes, what was copied, and the text that is pasted often. An open note takes the whole page.
struct NotesPage: View {
    /// What the page is asked to show, besides a note's id: a new one, "clipboard" or "snippets".
    static let new = "new"
    private enum Shelf: String, CaseIterable { case notes = "Notes", clipboard = "Clipboard", snippets = "Snippets" }
    @State private var shelf = Shelf.notes
    private let pad = NotePad.shared

    var body: some View {
        Group {
            if let note = pad.note { NoteEditor(note: note) } else {
                PageColumn {
                    PageHead(title: "Notes") { if shelf == .notes { Button("New note", systemImage: "plus", action: start).buttonStyle(.main) } }
                    Picker("Shelf", selection: $shelf) { ForEach(Shelf.allCases, id: \.self) { Text($0.rawValue).tag($0) } }.pickerStyle(.segmented).labelsHidden().fixedSize()
                    switch shelf {
                    case .notes: NotesBoard()
                    case .clipboard: ClipsList()
                    case .snippets: SnippetsList()
                    }
                }
            }
        }
        .onChange(of: desk.state.notesMark) { pad.look() }
        .onChange(of: shell.thing, initial: true) { take() }
        .onDisappear { pad.close() }
    }

    private func take() {
        guard let thing = shell.thing else { return }
        shell.thing = nil
        shelf = .notes
        guard pad.save() else { return }
        switch thing {
        case "clipboard", "snippets":
            pad.close()
            shelf = thing == "clipboard" ? .clipboard : .snippets
        case NotesPage.new: start()
        default: pad.open(thing)
        }
    }

    private func start() {
        // Closed first: the new one goes to the notebook of the device the window is about now.
        pad.close()
        NoteDoing.follow()
        if let id = NoteDoing.new() { pad.open(id) }
    }
}

/// The notes of one notebook, as cards, to-dos or reminders.
private struct NotesBoard: View {
    @State private var list: NoteList?
    @State private var view = "all"
    @State private var words = ""
    @State private var tag: String?
    @State private var tasks = "open"

    private var asked: JSON { ["view": .string(view), "query": .string(words), "tag": JSON(tag), "tasks": .string(tasks)] }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) { if let list { board(list) } }
            .onAppear {
                NoteDoing.follow()
                read()
            }
            .onChange(of: desk.current?.id) {
                NoteDoing.follow()
                read()
            }
            .onChange(of: desk.state.notesMark) { read() }
            .onChange(of: asked) { read() }
            // A reminder's sheet changed something.
            .onChange(of: shell.sheet == nil) { read() }
    }

    private func read() {
        guard let now = desk.attempt({ try desk.ask(NoteList.self, "notes", asked) }) else { return }
        if now != list { list = now }
        // It may be another view: a notebook without reminders has none to show.
        (view, tag) = (now.view, now.tag)
    }

    @ViewBuilder private func board(_ list: NoteList) -> some View {
        let fresh = !list.any && words.isEmpty
        if !fresh || list.elsewhere { head(list, fresh) }
        if !list.tags.isEmpty {
            ScrollView(.horizontal) {
                HStack(spacing: 6) {
                    ForEach(list.tags, id: \.self) { name in
                        Toggle("#\(name)", isOn: Binding(get: { tag == name }, set: { tag = $0 ? name : nil })).toggleStyle(.button).buttonBorderShape(.capsule)
                    }
                }
            }
            .scrollIndicators(.hidden)
        }
        if list.view == "trash", !list.cards.isEmpty {
            strip("Notes in the trash are deleted for good after 30 days.", "Empty Trash…") {
                sure(Question("Empty the trash?", "These notes are deleted for good, on your devices too.", yes: "Empty Trash"), "empty_trash")
            }
        } else if list.view != "trash", list.copies.same > 0 {
            let (same, different) = (list.copies.same, list.copies.different)
            strip("\(same) \(same == 1 ? "note is a copy that says" : "notes are copies that say") exactly what another note says.", "Remove Copies…") {
                let kept = different == 0 ? "" : " \(different) with different text will be kept."
                sure(Question("Remove the copies?", "\(same) with the same text as another note will be deleted, here and on your device.\(kept)", yes: "Remove"), "remove_copies")
            }
        }
        if list.view == "tasks" {
            Picker("Which to-dos", selection: $tasks) { Text("Open").tag("open"); Text("Done").tag("done"); Text("All").tag("all") }.pickerStyle(.segmented).labelsHidden().fixedSize()
        }
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 220), spacing: 14)], spacing: 14) { ForEach(list.cards) { NoteTile(card: $0, elsewhere: list.books.filter { $0.id != list.book && $0.paired }, read: read) } }
        if !list.tasks.isEmpty || !list.reminders.isEmpty {
            VStack(alignment: .leading, spacing: 0) {
                ForEach(list.tasks) { TaskRow(task: $0, read: read) }
                ForEach(Array(list.reminders.enumerated()), id: \.offset) { _, one in reminder(one) }
            }
            .frame(maxWidth: .infinity, alignment: .leading).card(padding: 8)
        }
        if fresh {
            Nothing(symbol: "note.text", title: "A blank page", words: "Notes you write here appear on your other devices, and the other way round.", button: "New note") { if let id = NoteDoing.new() { NotePad.shared.open(id) } }
        } else if list.isEmpty { Nothing(symbol: "note.text", title: list.none.title, words: list.none.words) }
    }

    private func head(_ list: NoteList, _ fresh: Bool) -> some View {
        HStack(spacing: 8) {
            if !fresh {
                Picker("Which notes", selection: Binding(get: { view }, set: { (view, tag) = ($0, nil) })) { ForEach(list.views, id: \.key) { Text($0.title).tag($0.key) } }.labelsHidden().fixedSize()
            }
            let book = list.books.first { $0.id == list.book }
            Menu {
                Picker("Notebook", selection: Binding(get: { list.book }, set: { choose($0) })) { ForEach(list.books) { Text("\($0.name) · \($0.notes)").tag($0.id) } }.pickerStyle(.inline).labelsHidden()
                if let book, !book.paired {
                    Divider()
                    Button("Delete This Notebook…") {
                        Dialogs.ask(Question("Delete the notes of \(book.name)?", "\(book.notes) notes are deleted from this Mac for good.", yes: "Delete")) {
                            NoteDoing.run("delete_book", .string(book.id))
                            read()
                        }
                    }
                }
            } label: { Label(book?.name ?? "This Mac", systemImage: "book.closed") }
                .fixedSize().help("Each device syncs only its own notebook. A note made here goes to the one shown.").accessibilityLabel("Notebook: \(book?.name ?? "This Mac")")
            Spacer(minLength: 8)
            if !fresh { TextField("Search notes", text: $words, prompt: Text("Search notes")).labelsHidden().textFieldStyle(.roundedBorder).frame(maxWidth: 240).onExitCommand { words = "" } }
        }
    }

    private func strip(_ words: String, _ button: String, _ press: @escaping () -> Void) -> some View {
        HStack {
            Text(words).voice(.body, .dim)
            Spacer(minLength: 8)
            Button(button, action: press)
        }
    }

    private func reminder(_ one: NoteReminder) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            if let group = one.group { Text(group).voice(.strong).padding(.horizontal, 8).padding(.top, 12).padding(.bottom, 4).accessibilityAddTraits(.isHeader) }
            HStack {
                Button { NotePad.shared.open(one.note) } label: {
                    VStack(alignment: .leading, spacing: 1) {
                        Text(one.words)
                        Text(one.chip.words).voice(.small, one.chip.late ? .bad : .dim)
                        if !one.from.isEmpty { Text(one.from).voice(.small, .dim) }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .buttonStyle(.quiet)
                IconButton("Change the Reminder", "pencil", said: "Change the reminder: \(one.words)") { NoteDoing.remind(one.note) }
            }
        }
    }

    private func choose(_ book: String) {
        NoteDoing.run("book", .string(book))
        read()
    }

    /// Asked about the notebook that was on show; if that is another one by now, nothing is deleted.
    private func sure(_ question: Question, _ what: String) {
        let book = list?.book
        Dialogs.ask(question) {
            read()
            if list?.book == book { NoteDoing.run(what) } else { shell.say("Another notebook is on show now. Nothing was deleted.") }
            read()
        }
    }
}

private struct TaskRow: View {
    let task: NoteTask
    let read: () -> Void
    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Toggle(task.words, isOn: Binding(get: { task.done }, set: { _ in
                NoteDoing.run("tick", .string(task.note), .int(task.line))
                read()
            }))
            .toggleStyle(.checkbox).labelsHidden().padding(.leading, 8)
            Button { NotePad.shared.open(task.note) } label: {
                VStack(alignment: .leading, spacing: 1) {
                    Text(task.words).strikethrough(task.done)
                    Text(task.from).voice(.small, .dim).lineLimit(1)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .buttonStyle(.quiet)
        }
    }
}

/// One note on the board.
private struct NoteTile: View {
    let card: NoteCard, elsewhere: [Notebook]
    let read: () -> Void
    @State private var picture: NSImage?

    var body: some View {
        Button { NotePad.shared.open(card.id) } label: {
            VStack(alignment: .leading, spacing: 0) {
                if let picture { Color.clear.frame(height: 72).overlay { Image(nsImage: picture).resizable().scaledToFill() }.clipped() }
                else if let cover = Tint.ink(card.cover) { Color.dl(cover).opacity(0.45).frame(height: 10) }
                HStack(alignment: .top, spacing: 8) {
                    Text(card.headline).voice(.strong).lineLimit(2).multilineTextAlignment(.leading)
                    Spacer(minLength: 0)
                    if card.pinned { Image(systemName: "pin.fill").font(.caption).foregroundStyle(Color.dl(.accent)) }
                }
                .padding(.horizontal, 14).padding(.top, 12)
                Text(card.preview).voice(.body, .dim).multilineTextAlignment(.leading).padding(.horizontal, 14).padding(.top, 5).frame(maxHeight: .infinity, alignment: .topLeading)
                HStack {
                    if let chip = card.reminder {
                        Text(chip.words).font(.caption).foregroundStyle(Color.dl(chip.late ? .bad : .onAccentSoft)).lineLimit(1).padding(.horizontal, 8).padding(.vertical, 2)
                            .background(Color.dl(chip.late ? .badSoft : .accentSoft), in: .capsule)
                    }
                    Spacer(minLength: 0)
                    Text(card.when).voice(.small, .dim)
                }
                .padding(.horizontal, 14).padding(.vertical, 10)
            }
            .frame(height: 190).frame(maxWidth: .infinity, alignment: .leading).card(padding: 0).clipShape(.rect(cornerRadius: 14))
        }
        .buttonStyle(.quiet(radius: 14, padding: 0)).accessibilityLabel(card.spoken)
        .contextMenu { if card.trashed { trashed } else { actions } }
        .onDeleteCommand { if !card.trashed { act("trash", .string(card.id)) } }
        .task(id: card.picture) { picture = if let hash = card.picture { await NoteDoing.picture(hash) } else { nil } }
    }

    @ViewBuilder private var trashed: some View {
        Button("Restore") { act("restore", .string(card.id)) }
        Button("Delete for Good…") { NoteDoing.deleteForGood(card.id, then: read) }
    }

    @ViewBuilder private var actions: some View {
        Button("Open") { NotePad.shared.open(card.id) }
        Button(card.pinned ? "Unpin" : "Pin") { act("pin", [.string(card.id), .bool(!card.pinned)]) }
        Button(card.reminder == nil ? "Remind Me…" : "Change the Reminder…") { NoteDoing.remind(card.id) }
        Button("Copy Text") { if let note = desk.attempt({ try desk.maybe(Note.self, "note", .string(card.id)) }) ?? nil { NoteDoing.copy(note.title, note.body) } }
        Button("Duplicate") { act("duplicate", .string(card.id)) }
        if !elsewhere.isEmpty { Menu("Move To") { ForEach(elsewhere) { book in Button(book.name) { act("move", [.string(card.id), .string(book.id)]) } } } }
        Divider()
        Button(card.archived ? "Take Out of the Archive" : "Archive") { act("archive", [.string(card.id), .bool(!card.archived)]) }
        Button("Delete") { if act("trash", .string(card.id)) { shell.say("Moved to the trash") } }
    }

    @discardableResult
    private func act(_ what: String, _ with: JSON) -> Bool {
        let done = NoteDoing.run(what, with) != nil
        read()
        return done
    }
}

/// What was copied, here and on the device.
private struct ClipsList: View {
    @State private var clips: Clips?
    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            if let clips {
                VStack(alignment: .leading, spacing: 12) {
                    Toggle(isOn: Binding(get: { clips.on }, set: { share($0) })) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Share the clipboard").voice(.strong)
                            Text(clips.about).voice(.body, .dim).fixedSize(horizontal: false, vertical: true)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .toggleStyle(.switch)
                    if let step = clips.step { NeedCard(need: step, device: desk.current?.id, ground: .warnSoft) }
                    else if let words = clips.unchecked { Text(words).voice(.small, .warn).fixedSize(horizontal: false, vertical: true) }
                }
                .card(padding: 16)
                if clips.items.isEmpty { Nothing(symbol: "doc.on.clipboard", title: clips.none.title, words: clips.none.words) } else {
                    LazyVStack(spacing: 0) {
                        ForEach(clips.items, id: \.text) { clip in
                            CopyRow(text: clip.text, line: clip.line) { IconButton("Keep as a Snippet", "pin") { SnippetsList.add(clip.text) } }
                        }
                    }
                    .card(padding: 8)
                }
            }
        }
        .onChange(of: "\(desk.state.clipsMark ?? "") \(desk.current?.id ?? "") \(desk.current?.blocker("clipboard") == nil)", initial: true) { read() }
    }

    private func read() { if let now = desk.attempt({ try desk.ask(Clips.self, "clips", .string(desk.current?.id ?? "")) }) { clips = now } }

    private func share(_ on: Bool) {
        guard let device = desk.current else { return }
        desk.send("SetPeerPref", .string(device.id), "Clipboard", .bool(on))
        read()
        // It is written down on the engine's own thread, a moment later.
        Task {
            try? await Task.sleep(for: .milliseconds(300))
            read()
        }
    }
}

private struct CopyRow<Beside: View>: View {
    let text: String
    var line: String?
    @ViewBuilder let beside: Beside
    var body: some View {
        HStack(spacing: 4) {
            Button { Pasteboard.copy(text) } label: {
                VStack(alignment: .leading, spacing: 2) {
                    Text(text).lineLimit(3).multilineTextAlignment(.leading)
                    if let line { Text(line).voice(.small, .dim) }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .buttonStyle(.quiet).help("Copy").accessibilityHint("Copies it")
            IconButton("Copy", "doc.on.doc") { Pasteboard.copy(text) }
            beside
        }
    }
}

/// Text that is pasted often, here and on the devices.
private struct SnippetsList: View {
    @State private var all: [Snippet] = []
    @State private var new = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                TextField("New snippet", text: $new, prompt: Text("Text you paste often")).labelsHidden().textFieldStyle(.roundedBorder).onSubmit(keep)
                Button("Add", action: keep).buttonStyle(.main).disabled(new.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
            if all.isEmpty {
                Nothing(symbol: "text.quote", title: "Keep the text you paste often", words: "An address, a sign-off, a meeting link. Add it above, or pin it from the clipboard history, and it is here and on your other devices.")
            } else {
                LazyVStack(spacing: 0) {
                    ForEach(all) { one in
                        CopyRow(text: one.text) {
                            IconButton("Remove", "trash", said: "Remove this snippet") {
                                desk.attempt { try desk.call("remove_snippet", .string(one.id)) }
                                desk.look()
                                read()
                            }
                        }
                    }
                }
                .card(padding: 8)
            }
        }
        .onChange(of: desk.state.notesMark, initial: true) { read() }
    }

    private func read() { if let now = desk.attempt({ try desk.ask([Snippet].self, "snippets") }) { all = now } }

    private func keep() {
        if new.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { return }
        if SnippetsList.add(new) { new = "" }
        read()
    }

    @discardableResult
    static func add(_ text: String) -> Bool {
        guard desk.attempt({ try desk.call("add_snippet", .string(text)) }) != nil else { return false }
        desk.look()
        shell.say("Kept in Snippets")
        return true
    }
}
