import AppKit
import DeskLinkModel
import UniformTypeIdentifiers

/// What is done with files, the same from every place that offers it.
@MainActor
enum Files {
    /// Lets the person choose files and sends them, or says why it cannot.
    static func choose(for device: Device) {
        if refused(device) { return }
        choose("Send", folders: false) { send(device, $0) }
    }

    /// macOS' own panel, on the window.
    static func choose(_ button: String, folders: Bool, many: Bool = true, then use: @escaping ([URL]) -> Void) {
        shell.raise()
        let panel = NSOpenPanel()
        (panel.prompt, panel.allowsMultipleSelection) = (button, many)
        (panel.canChooseFiles, panel.canChooseDirectories) = (!folders, folders)
        guard let window = shell.window else { return }
        panel.beginSheetModal(for: window) { if $0 == .OK { use(panel.urls) } }
    }

    private static func refused(_ device: Device) -> Bool {
        guard let why = device.blocker("files") else { return false }
        Dialogs.explain(why, device.id)
        return true
    }

    static func send(_ device: Device, _ files: [URL]) {
        for file in files { desk.send("SendFile", .string(device.id), .string(file.path(percentEncoded: false))) }
    }

    /// Files dropped for a device. Folders are not sent: the Bucket takes them.
    static func drop(_ files: [URL], on device: Device) {
        if files.isEmpty || refused(device) { return }
        let folders = files.filter(\.hasDirectoryPath)
        send(device, files.filter { !$0.hasDirectoryPath })
        if let folder = folders.first {
            shell.say("“\(folder.lastPathComponent)” is a folder. Put it in the Bucket, or compress it to a ZIP file and send that.")
        }
    }

    /// Finder's files on a pasteboard, folders as well.
    static func dropped(on pasteboard: NSPasteboard) -> [URL] {
        let found = pasteboard.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
        // Finder's are "file reference" addresses, good for a moment only.
        return found.map { ($0 as NSURL).filePathURL ?? $0 }
    }

    /// What was dropped on a view: files where they are, and what another app only promises (a picture out of a web page or a
    /// mail) written to a folder of ours first. What could not be read is said.
    static func read(_ items: [NSItemProvider], then use: @escaping ([URL]) -> Void) {
        Task {
            var files: [URL] = []
            for item in items {
                if let file = await address(item) { files.append(file) }
                else if let file = await handed(item) { files.append(file) }
                else { shell.say("“\(item.suggestedName ?? "That")” could not be read. Save it to a folder first, and take it from there.", .error) }
            }
            if !files.isEmpty { use(files) }
        }
    }

    private static func address(_ item: NSItemProvider) async -> URL? {
        guard item.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier) else { return nil }
        return await withCheckedContinuation { done in
            item.loadDataRepresentation(forTypeIdentifier: UTType.fileURL.identifier) { data, _ in
                let url = data.flatMap { URL(dataRepresentation: $0, relativeTo: nil) }
                done.resume(returning: url.map { ($0 as NSURL).filePathURL ?? $0 })
            }
        }
    }

    private static func handed(_ item: NSItemProvider) async -> URL? {
        guard let type = item.registeredTypeIdentifiers.first(where: { UTType($0)?.conforms(to: .data) == true }) else { return nil }
        let keep = handedFolder.appending(path: UUID().uuidString)
        return await withCheckedContinuation { done in
            item.loadFileRepresentation(forTypeIdentifier: type) { from, _ in
                // `from` is gone when this returns.
                guard let from else { return done.resume(returning: nil) }
                let to = keep.appending(path: from.lastPathComponent)
                do {
                    try FileManager.default.createDirectory(at: keep, withIntermediateDirectories: true)
                    try FileManager.default.copyItem(at: from, to: to)
                    done.resume(returning: to)
                } catch {
                    Log.write("A file handed over could not be kept: \(error)")
                    done.resume(returning: nil)
                }
            }
        }
    }

    private nonisolated static var handedFolder: URL { FileManager.default.temporaryDirectory.appending(path: "DeskLink handed over") }

    /// What was handed over long ago is sent by now.
    static func clearHanded() {
        Task.detached(priority: .background) {
            let old = try? FileManager.default.contentsOfDirectory(at: handedFolder, includingPropertiesForKeys: [.creationDateKey])
            for one in old ?? [] {
                let made = (try? one.resourceValues(forKeys: [.creationDateKey]))?.creationDate ?? .now
                if made < .now.addingTimeInterval(-7 * 86400) { try? FileManager.default.removeItem(at: one) }
            }
        }
    }

    /// Opens a file, a folder or an address with whatever macOS opens it with.
    static func open(_ what: String) {
        let url = what.contains("://") || what.hasPrefix("tel:") || what.hasPrefix("mailto:") || what.hasPrefix("x-apple.") ? URL(string: what) : URL(filePath: what)
        guard let url, NSWorkspace.shared.open(url) else {
            return shell.say("macOS could not open \(url?.lastPathComponent ?? what).", .error)
        }
    }

    static func reveal(_ path: String) { NSWorkspace.shared.activateFileViewerSelecting([URL(filePath: path)]) }

    /// The folder received files are saved in.
    static func openReceived() {
        guard let folder = desk.attempt({ try desk.ask(String.self, "downloads") }) else { return }
        desk.attempt { try FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true) }
        open(folder)
    }

    static func symbol(_ kind: String) -> String {
        switch kind {
        case "image": "photo"
        case "video": "film"
        case "audio": "music.note"
        case "pdf": "doc.richtext"
        case "archive": "archivebox"
        default: "doc"
        }
    }
}
