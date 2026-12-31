import AppKit
import DeskLinkModel
import Observation

/// The note that is open: read, typed in, and saved a moment after. Nothing typed is ever thrown away.
@MainActor @Observable
final class NotePad {
    static let shared = NotePad()

    private(set) var note: Note?
    /// "Saved", "Saving…", or why not.
    private(set) var line = ""
    private(set) var steps = 0
    var title = "" { didSet { if title != oldValue, !drawing { typing() } } }
    @ObservationIgnored let text = MarkdownText(named: "Text")
    /// The version of the note that what is typed here is based on.
    @ObservationIgnored private var held = 0
    @ObservationIgnored private var unsaved = false
    @ObservationIgnored private var drawing = false
    @ObservationIgnored private var soon: Task<Void, Never>?

    private init() {
        text.changed = { [unowned self] in typing() }
        text.moved = { [unowned self] in steps += 1 }
        text.followed = { [unowned self] in follow($0, $1) }
        text.filesGiven = { [unowned self] in attach($0) }
        text.pictureGiven = { [unowned self] data in
            guard let file = LighterPhoto.of(data) else { return shell.say("That picture could not be read. Copy it again.") }
            attach([file], ours: true)
        }
        shell.saveNote = { [unowned self] in save() }
        shell.rescueNote = { [unowned self] in rescue() }
    }

    // MARK: Open, save, close

    @discardableResult
    func open(_ id: String) -> Bool {
        guard save() else { return false }
        var found = read(id)
        if found == nil {
            // It may be in another device's notebook: a reminder comes from all of them.
            NoteDoing.run("show", .string(id))
            found = read(id)
        }
        guard let found else {
            shell.say("That note is no longer here.")
            return false
        }
        (note, held, drawing) = (found, found.modified, true)
        title = found.title
        text.isEditable = true
        text.load(found.body, note: id)
        drawing = false
        draw()
        return true
    }

    private func read(_ id: String) -> Note? { desk.attempt { try desk.maybe(Note.self, "note", .string(id)) } ?? nil }

    /// The state of the notes is another one: it may have been changed or deleted on another device.
    func look() {
        guard let open = note else { return }
        guard let now = read(open.id) else {
            let gone = "This note was deleted on another device."
            // Nothing typed here is thrown away because it was deleted there.
            if unsaved { rescue(gone) } else { shell.say(gone) }
            unsaved = false
            return close()
        }
        if now == open || unsaved { return }
        note = now
        if now.modified != held {
            (held, drawing) = (now.modified, true)
            title = now.title
            if text.string != now.body { text.refresh(now.body) }
            drawing = false
        }
        draw()
    }

    private func typing() {
        if drawing || note == nil { return }
        (unsaved, line) = (true, "Saving…")
        steps += 1
        soon?.cancel()
        soon = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(400))
            if !Task.isCancelled { self?.save() }
        }
    }

    /// False: it could not be, and why was said.
    @discardableResult
    func save() -> Bool {
        soon?.cancel()
        guard unsaved, let note else { return true }
        let words: JSON = ["id": .string(note.id), "held": .int(held), "title": .string(title), "body": .string(text.string)]
        guard let saved = NoteDoing.run("save", words).flatMap({ try? $0.read(NoteSaved.self) }) else {
            line = "Not saved"
            return false
        }
        (unsaved, held, line) = (false, saved.modified, saved.saved)
        return true
    }

    /// The last way out: its words are on the clipboard.
    func rescue(_ why: String = "This note could not be saved.") {
        Pasteboard.put("\(title)\n\n\(text.string)")
        shell.say("\(why) Its text was copied: paste it somewhere safe.", .warning, stays: true)
    }

    func close() {
        if !save() { rescue() }
        (unsaved, note) = (false, nil)
    }

    // MARK: What is done with it

    /// After it is saved: the engine works on what it has.
    func run(_ what: String, _ with: JSON...) {
        guard save() else { return }
        switch with.count {
        case 0: NoteDoing.run(what)
        case 1: NoteDoing.run(what, with[0])
        default: NoteDoing.run(what, .array(with))
        }
        look()
        desk.look()
    }

    func duplicate() { if let note, save(), let id = NoteDoing.run("duplicate", .string(note.id))?.string { open(id) } }

    func trash() {
        guard let note, save(), NoteDoing.run("trash", .string(note.id)) != nil else { return }
        close()
        shell.say("Moved to the trash")
    }

    /// The colours of the text and what is with it.
    func draw() {
        guard let note else { return }
        if !unsaved { line = note.saved }
        text.isEditable = note.trash == nil
        text.widest = note.wide ? 1160 : 820
        text.dress(files: note.files, letters: (note.font, note.small))
        steps += 1
    }

    private func follow(_ kind: String, _ leads: String) {
        if kind == "wiki" {
            if let id = desk.attempt({ try desk.call("note_called", .string(leads)) })?.string { open(id) } else { shell.say("There is no note called “\(leads)” here.") }
            return
        }
        // Only a page or an address: a note from another device must not start a program here.
        let link = URL(string: leads.contains(":") ? leads : "https://\(leads)")
        guard let link, ["http", "https", "mailto", "tel"].contains(link.scheme?.lowercased() ?? "") else { return shell.say("DeskLink opens only web and mail links from a note.") }
        Files.open(link.absoluteString)
    }

    // MARK: Files

    func attach(_ files: [URL], ours: Bool = false) {
        guard let id = note?.id, save() else { return }
        if let folder = files.first(where: \.hasDirectoryPath) { shell.say("“\(folder.lastPathComponent)” is a folder. Compress it to a ZIP file and add that.") }
        let files = files.filter { !$0.hasDirectoryPath }
        if files.isEmpty { return }
        line = "Adding…"
        Task {
            var (lines, full): ([JSON], Bool) = ([], false)
            for file in files {
                do {
                    let added = try await Task.detached(priority: .userInitiated) {
                        let lighter = ours ? nil : LighterPhoto.of(file)
                        let ready = lighter ?? file
                        defer { if ours || lighter != nil { try? FileManager.default.removeItem(at: ready.deletingLastPathComponent()) } }
                        return try Desk.asked(NoteAttached.self, "note_do", ["attach": [.string(id), .string(ready.path(percentEncoded: false)), .string(ready.lastPathComponent)]])
                    }.value
                    lines.append(.string(added.line))
                    full = full || added.fillingUp
                } catch { shell.say("\(file.lastPathComponent): \((error as? EngineError)?.words ?? error.localizedDescription)", .error) }
            }
            // Another note may be open by now; the files are with the first one, which shows them at its end.
            guard note?.id == id else { return }
            if !lines.isEmpty { text.change(["files": .array(lines)]) }
            save()
            look()
            draw()
            desk.look()
            if full { shell.say("The space for files in notes is filling up. Remove some you no longer need.") }
        }
    }
}
