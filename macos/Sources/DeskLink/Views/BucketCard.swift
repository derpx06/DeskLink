import DeskLinkModel
import SwiftUI

/// The Bucket: a folder that is the same on both devices.
struct BucketCard: View {
    let device: Device, bucket: Bucket
    @State private var over = false

    private var on: Bool { bucket.is == "on" }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(alignment: .top, spacing: 16) {
                Image(systemName: "archivebox").font(.title2).foregroundStyle(Color.dl(.accent)).frame(width: 44, height: 44).background(Color.dl(.accentSoft), in: .rect(cornerRadius: 12)).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(bucket.title).voice(.card).accessibilityAddTraits(.isHeader)
                    Text(bucket.words).voice(.body, .dim).fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 8)
                buttons
            }
            if on {
                VStack(alignment: .leading, spacing: 5) {
                    ProgressView(value: min(max(bucket.part, 0), 1)).accessibilityLabel("Space used in the Bucket")
                    Text(bucket.items == 0 ? "Nothing in it yet. Drop files here to put them on both." : bucket.size ?? "").voice(.small, .dim)
                }
            }
            if let problem = bucket.problem {
                HStack(spacing: 12) {
                    Image(systemName: "exclamationmark.triangle").foregroundStyle(Color.dl(.warn)).accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(problem.title).voice(.strong)
                        Text(problem.detail).voice(.small, .dim).fixedSize(horizontal: false, vertical: true)
                    }
                    Spacer(minLength: 8)
                    if let fix = problem.fix {
                        Button(fix) {
                            let id = device.id
                            if let sure = problem.sure { Dialogs.ask(sure) { BucketCard.tell(id, "fix") } } else { ask("fix") }
                        }
                    }
                }
                .card(padding: 12, radius: 10, .warnSoft)
            }
            ForEach(bucket.conflicts) { conflict in
                HStack(spacing: 12) {
                    VStack(alignment: .leading, spacing: 1) {
                        Text(conflict.path).voice(.strong).lineLimit(1).truncationMode(.middle)
                        Text("Changed on both devices. Which one should stay?").voice(.body, .dim)
                    }
                    Spacer(minLength: 8)
                    Menu("Choose") {
                        Button("Keep Both") { keep(conflict, "both") }
                        Button("Keep This Mac's") { keep(conflict, "here") }
                        Button("Keep the Other Device's") { keep(conflict, "there") }
                        if conflict.forGood { Button("Replace This Mac's for Good") { keep(conflict, "there_for_good") } }
                    }
                    .fixedSize().accessibilityLabel("Choose which \(conflict.path) stays")
                }
            }
            if !bucket.notSynced.isEmpty { Text("Not synced: \(bucket.notSynced.joined(separator: ", "))").voice(.small, .dim) }
        }
        .card(line: over && takes ? .accent : .cardLine)
        // Here, not on the page around it, which sends.
        .takesFiles(over: $over) { files in if takes { add(files) } else { Files.drop(files, on: device) } }
    }

    private var takes: Bool { ["on", "waiting"].contains(bucket.is) }

    @ViewBuilder private var buttons: some View {
        HStack(spacing: 8) {
            if bucket.is == "asked" { Button("Not Now") { ask("decline") } }
            if bucket.is == "waiting" { Button("Cancel") { ask("turn_off") } }
            if ["off", "asked"].contains(bucket.is) { Button("Turn on") { ask("turn_on") }.buttonStyle(.main).accessibilityLabel("Turn on the Bucket") }
            if on {
                if bucket.failed { Button("Try Again") { ask("retry") } }
                Button("Open", systemImage: "folder") { if let folder = bucket.folder { Files.open(folder) } }.accessibilityLabel("Open the Bucket")
                MoreMenu(said: "More for the Bucket") {
                    Button("Add Files…") { Files.choose("Add", folders: false, then: add) }
                    Button("Add a Folder…") { Files.choose("Add", folders: true, many: false, then: add) }
                    Picker("Storage Limit", selection: Binding(get: { bucket.limit }, set: { ask(["limit": .int($0)]) })) {
                        ForEach(bucket.limits, id: \.self) { Text("\($0) GB").tag($0) }
                    }
                    .pickerStyle(.menu)
                    Divider()
                    Button("Turn Off the Bucket…") {
                        let id = device.id
                        let words = "Things stop syncing with \(device.name). Nothing is deleted: everything stays in \(bucket.folder ?? "its folder") and on the other device."
                        Dialogs.ask(Question("Turn off the Bucket?", words, yes: "Turn Off")) { BucketCard.tell(id, "turn_off") }
                    }
                }
            }
        }
    }

    private func add(_ files: [URL]) { ask(["add": JSON(files.map { $0.path(percentEncoded: false) })]) }
    private func keep(_ conflict: Conflict, _ which: String) { ask(["settle": [.string(conflict.path), .string(which)]]) }
    private func ask(_ what: JSON) { BucketCard.tell(device.id, what) }
    private static func tell(_ device: String, _ what: JSON) {
        desk.attempt { try desk.call("bucket", [.string(device), what]) }
        desk.look()
    }
}

/// The photos and screenshots a device sent by itself.
struct PhotoStrip: View {
    let device: Device
    @State private var photos: Photos?

    var body: some View {
        Group {
            if let photos, !photos.files.isEmpty {
                if photos.on { strip(photos.files) } else {
                    HStack {
                        Text("Pictures kept from \(device.name) (Accept photos is off)").voice(.body, .dim)
                        Spacer()
                        Button("Remove All…") { remove(Question("Remove all kept pictures?", "They are deleted from this Mac.", yes: "Remove"), "forget_photos", device.id) }
                    }
                    .card(padding: 14)
                }
            }
        }
        .task(id: "\(device.id) \(device.photosMark ?? "")") {
            let read = try? await desk.later(Photos.self, "photos", .string(device.id))
            if !Task.isCancelled { photos = read }
        }
    }

    private func strip(_ files: [HistoryFile]) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("From your device").voice(.card).accessibilityAddTraits(.isHeader)
            Text("New photos and screenshots from \(device.name)").voice(.small, .dim)
            ScrollView(.horizontal) {
                LazyHStack(spacing: 10) {
                    ForEach(files) { photo in
                        Button { Files.open(photo.path) } label: {
                            Color.dl(.raised).frame(width: 128, height: 128).overlay { FilePicture(file: photo) }.clipShape(.rect(cornerRadius: 12))
                        }
                        .buttonStyle(.plain).help(photo.name).accessibilityLabel("\(photo.name), \(photo.when)").modifier(DragsOut(path: photo.path))
                        .contextMenu {
                            Button("Open") { Files.open(photo.path) }
                            Button("Copy") { copy(photo.path) }
                            Button("Save to Downloads") { After.run("save_photo", [.string(photo.path), .string(photo.name)]) }
                            Divider()
                            Button("Remove…") { remove(Question("Remove this picture?", "It is deleted from this Mac.", yes: "Remove"), "remove_photo", photo.path) }
                        }
                    }
                }
            }
            .frame(height: 134)
        }
        .card()
    }

    /// As a picture for a program that takes pictures, and as a file for Finder.
    private func copy(_ path: String) {
        guard let picture = NSImage(contentsOfFile: path) else { return shell.say("Could not copy it. Use Open or Save to Downloads instead.") }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.writeObjects([URL(filePath: path) as NSURL, picture])
        shell.say("Copied")
    }

    private func remove(_ sure: Question, _ call: String, _ what: String) {
        Dialogs.ask(sure) {
            After.run(call, .string(what))
            desk.look()
        }
    }
}
