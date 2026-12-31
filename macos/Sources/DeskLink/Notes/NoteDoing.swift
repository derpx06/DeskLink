import AppKit
import DeskLinkModel
import ImageIO
import UniformTypeIdentifiers

/// Changes to notes, the same from every place that offers them. What cannot be done is said.
@MainActor
enum NoteDoing {
    /// What was changed answers, or nil when it could not be.
    @discardableResult
    static func run(_ what: String, _ with: JSON...) -> JSON? {
        let call: JSON = with.isEmpty ? .string(what) : .object([what: with.count == 1 ? with[0] : .array(with)])
        return desk.attempt { try desk.call("note_do", call) }
    }

    private static var followed = ""

    /// The notebook on show is the one of the device the window is about.
    static func follow() {
        guard let device = desk.current, device.id != followed else { return }
        followed = device.id
        run("book", .string(followed))
    }

    static func new() -> String? { run("new", ["title": "", "body": ""])?.string }

    static func copy(_ title: String, _ body: String) {
        if let words = desk.attempt({ try desk.ask(String.self, "note_words", [.string(title), .string(body)]) }) { Pasteboard.copy(words) }
    }

    static func remind(_ note: String) {
        if let form = desk.attempt({ try desk.ask(ReminderForm.self, "note_reminder", .string(note)) }) { shell.sheet = .reminder(note, form) }
    }

    /// Asks first; `then` when it was done.
    static func deleteForGood(_ note: String, then: @escaping () -> Void) {
        Dialogs.ask(Question("Delete this note for good?", "It is deleted on your devices too, and cannot be brought back.", yes: "Delete")) {
            run("delete_forever", .string(note))
            then()
        }
    }

    static func picture(_ hash: String) async -> NSImage? { await Pictures.ask("note_picture", .string(hash), "note \(hash)") }
}

/// Photos on their way into a note: turned upright, and no larger than a screen shows. A phone has to take them too.
enum LighterPhoto {
    private static let longest = 2560
    private static let kinds: [UTType] = [.jpeg, .png, .heic, .heif, .webP, .tiff, .bmp]

    /// A lighter copy in a folder of its own, or nil: the file goes as it is.
    static func of(_ file: URL) -> URL? {
        guard let type = UTType(filenameExtension: file.pathExtension), kinds.contains(where: type.conforms), let source = CGImageSourceCreateWithURL(file as CFURL, nil) else { return nil }
        // Moving pictures stay as they are.
        return CGImageSourceGetCount(source) == 1 ? write(source, named: file.deletingPathExtension().lastPathComponent) : nil
    }

    static func of(_ data: Data) -> URL? { CGImageSourceCreateWithData(data as CFData, nil).flatMap { write($0, named: "Picture") } }

    private static func write(_ source: CGImageSource, named name: String) -> URL? {
        let how: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true, kCGImageSourceThumbnailMaxPixelSize: longest,
        ]
        guard let picture = CGImageSourceCreateThumbnailAtIndex(source, 0, how as CFDictionary) else { return nil }
        let type: UTType = seeThrough(picture) ? .png : .jpeg
        let folder = FileManager.default.temporaryDirectory.appending(path: "DeskLink \(UUID().uuidString)")
        guard (try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)) != nil else { return nil }
        let to = folder.appending(path: name).appendingPathExtension(for: type)
        guard let file = CGImageDestinationCreateWithURL(to as CFURL, type.identifier as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(file, picture, [kCGImageDestinationLossyCompressionQuality: 0.85] as CFDictionary)
        return CGImageDestinationFinalize(file) ? to : nil
    }

    /// Whether any of it is: a screenshot can be see-through and never is.
    private static func seeThrough(_ picture: CGImage) -> Bool {
        if [.none, .noneSkipFirst, .noneSkipLast].contains(picture.alphaInfo) { return false }
        var alpha = [UInt8](repeating: 0, count: picture.width * picture.height)
        return alpha.withUnsafeMutableBytes { bytes in
            guard let context = CGContext(
                data: bytes.baseAddress, width: picture.width, height: picture.height, bitsPerComponent: 8, bytesPerRow: picture.width,
                space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.alphaOnly.rawValue)
            else { return true }
            context.draw(picture, in: CGRect(x: 0, y: 0, width: picture.width, height: picture.height))
            return bytes.contains { $0 < 255 }
        }
    }
}
