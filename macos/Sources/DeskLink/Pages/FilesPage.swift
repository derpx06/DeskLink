import AppKit
import DeskLinkModel
import QuickLookThumbnailing
import SwiftUI

/// What moves, what came and went, the Bucket, and the photos a device sent by itself.
struct FilesPage: View {
    var body: some View { if let device = desk.current { FilesList(device: device).id(device.id) } }
}

private struct FilesList: View {
    let device: Device
    @AppStorage("filesAsList") private var asList = false
    @State private var filter = "all"
    @State private var history: History?
    @State private var moving: [Transfer] = []
    @State private var over = false
    /// Read again: something was taken off the list, or a minute went by and "2 min ago" is not true any more.
    @State private var again = 0

    private var failed: [Failure] { desk.state.failures.filter { $0.deviceId == device.id } }

    var body: some View {
        PageColumn {
            PageHead(title: "Files") {
                Button("Received Files", systemImage: "folder") { Files.openReceived() }
                Button { Files.choose(for: device) } label: { Label("Send files", systemImage: "square.and.arrow.up") }.buttonStyle(.main)
            }
            ForEach(moving) { TransferCard(transfer: $0).card(padding: 14) }
            ForEach(failed) { failure in
                HStack(spacing: 14) {
                    Image(systemName: "exclamationmark.circle").font(.title3).foregroundStyle(Color.dl(.bad)).accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(failure.title).voice(.strong)
                        Text(failure.detail).voice(.small, .dim).fixedSize(horizontal: false, vertical: true)
                    }
                    Spacer(minLength: 8)
                    if failure.again { Button("Try Again") { settle(failure, again: true) }.accessibilityHint(failure.title) }
                    Button("Dismiss") { settle(failure, again: false) }.accessibilityHint(failure.title)
                }
                .card(padding: 14, .badSoft)
            }
            if let bucket = device.bucket { BucketCard(device: device, bucket: bucket) }
            PhotoStrip(device: device)
            if let history { list(history) } else { ProgressView().controlSize(.small).frame(maxWidth: .infinity).padding(40) }
        }
        .overlay { if over { DropWords(words: "Let go to send to \(device.name)") } }
        .takesFiles(over: $over) { Files.drop($0, on: device) }
        .task(id: "\(filter) \(desk.state.filesMark) \(again)") {
            do {
                let read = try await desk.later(History.self, "files", [.string(device.id), .string(device.name), .string(filter)])
                if !Task.isCancelled, read != history { history = read }
            } catch { if !Task.isCancelled { shell.say(error) } }
        }
        .task {
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(60))
                again += 1
            }
        }
        // The engine says once a second how things are; a bar moves better than that.
        .task(id: desk.state.transfers.contains(where: ours)) {
            moving = desk.state.transfers.filter(ours)
            while !Task.isCancelled, !moving.isEmpty {
                try? await Task.sleep(for: .milliseconds(250))
                if let now = try? desk.ask([Transfer].self, "transfers"), !Task.isCancelled { moving = now.filter(ours) }
            }
        }
    }

    private func ours(_ row: Transfer) -> Bool { row.deviceId == device.id || row.deviceId.isEmpty }

    @ViewBuilder private func list(_ history: History) -> some View {
        if history.any {
            HStack {
                Picker("Which", selection: $filter) { ForEach(history.filters) { Text($0.label).tag($0.id) } }.pickerStyle(.segmented).labelsHidden().fixedSize()
                Spacer()
                Picker("View", selection: $asList) {
                    Label("Cards", systemImage: "square.grid.2x2").tag(false)
                    Label("List", systemImage: "list.bullet").tag(true)
                }
                .pickerStyle(.segmented).labelStyle(.iconOnly).labelsHidden().fixedSize()
            }
            .padding(.top, 8)
        }
        if history.files.isEmpty { Nothing(symbol: "folder", title: history.empty.title, words: history.empty.words) }
        else if asList {
            LazyVStack(spacing: 0) { ForEach(history.files) { row in tile(row) { FileRow(file: row) } } }.card(padding: 6)
        } else {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 190), spacing: 12)], spacing: 12) {
                ForEach(history.files) { row in tile(row) { FileCard(file: row) } }
            }
        }
    }

    /// Opened with a press, dragged out, and the rest in its menu.
    private func tile(_ file: HistoryFile, @ViewBuilder _ look: () -> some View) -> some View {
        Button { if file.here { Files.open(file.path) } else { shell.say("\(file.name) was moved or deleted.") } } label: { look() }
            .buttonStyle(.quiet(radius: asList ? 9 : 14, padding: asList ? 7 : 0))
            .contextMenu { actions(file) }
            .modifier(DragsOut(path: file.here ? file.path : nil))
            .accessibilityLabel(file.spoken)
    }

    @ViewBuilder private func actions(_ file: HistoryFile) -> some View {
        if file.here {
            Button("Open") { Files.open(file.path) }
            Button("Show in Finder") { Files.reveal(file.path) }
            Button("Copy") { Pasteboard.put(file: file.path) }
            Button(file.incoming ? "Send to \(device.name)" : "Send Again") { Files.drop([URL(filePath: file.path)], on: device) }
            Divider()
        }
        Button("Remove from This List") {
            desk.attempt { try desk.call("unlist_file", [.string(device.id), .int(file.ts), .string(file.path)]) }
            again += 1
        }
    }

    private func settle(_ failure: Failure, again: Bool) {
        desk.attempt { try desk.call("settle_failure", [.string(failure.id), .bool(again)]) }
        desk.look()
    }
}

/// Said over a page while files are held above it.
struct DropWords: View {
    let words: String
    var body: some View {
        RoundedRectangle(cornerRadius: 18).strokeBorder(Color.dl(.accent), style: StrokeStyle(lineWidth: 2, dash: [8, 6])).background(Color.dl(.accentSoft).opacity(0.85), in: .rect(cornerRadius: 18))
            .overlay { Text(words).voice(.card, .onAccentSoft) }.padding(12).allowsHitTesting(false)
    }
}

/// A file that can be dragged into Finder or another app.
struct DragsOut: ViewModifier {
    let path: String?
    func body(content: Content) -> some View {
        if let path { content.onDrag { NSItemProvider(contentsOf: URL(filePath: path)) ?? NSItemProvider() } } else { content }
    }
}

/// What is in a file, as Finder shows it; else a drawing of its kind.
struct FilePicture: View {
    let file: HistoryFile
    var symbol: CGFloat = 30
    @State private var picture: NSImage?
    @Environment(\.displayScale) private var scale

    var body: some View {
        ZStack {
            if let picture { Image(nsImage: picture).resizable().scaledToFill() } else { Image(systemName: Files.symbol(file.kind)).font(.system(size: symbol)).foregroundStyle(Color.dl(.hint)) }
        }
        .accessibilityHidden(true)
        .task(id: "\(file.path) \(file.here)") {
            picture = nil
            guard file.here, ["image", "video", "pdf", "document"].contains(file.kind) else { return }
            let ask = QLThumbnailGenerator.Request(fileAt: URL(filePath: file.path), size: CGSize(width: 240, height: 240), scale: scale, representationTypes: .thumbnail)
            // Without a picture macOS throws: the drawing stays.
            let made = try? await QLThumbnailGenerator.shared.generateBestRepresentation(for: ask).nsImage
            if !Task.isCancelled { picture = made }
        }
    }
}

private struct FileCard: View {
    let file: HistoryFile
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Color.dl(.raised).frame(height: 116).overlay { FilePicture(file: file) }.clipped()
                .overlay(alignment: .topTrailing) {
                    Text(file.badge).font(.caption2.weight(.semibold)).foregroundStyle(.white).padding(.horizontal, 6).padding(.vertical, 2).background(.black.opacity(0.55), in: .capsule).padding(8)
                }
            VStack(alignment: .leading, spacing: 1) {
                Text(file.name).voice(.strong).lineLimit(1).truncationMode(.middle)
                HStack(spacing: 5) {
                    Image(systemName: file.incoming ? "arrow.down" : "arrow.up").font(.caption).accessibilityHidden(true)
                    Text(file.line).lineLimit(1)
                }
                .voice(.small, .dim)
            }
            .padding(12)
        }
        .opacity(file.here ? 1 : 0.6).card(padding: 0).clipShape(.rect(cornerRadius: 14)).help(file.name)
    }
}

private struct FileRow: View {
    let file: HistoryFile
    var body: some View {
        HStack(spacing: 12) {
            Color.dl(.raised).frame(width: 34, height: 34).overlay { FilePicture(file: file, symbol: 16) }.clipShape(.rect(cornerRadius: 8))
            Text(file.name).voice(.strong).lineLimit(1).truncationMode(.middle)
            Spacer(minLength: 12)
            Text("\(file.way) · \(file.line)").voice(.small, .dim).lineLimit(1)
        }
        .opacity(file.here ? 1 : 0.6)
    }
}

/// A file on its way.
struct TransferCard: View {
    let transfer: Transfer
    var body: some View {
        let words = transfer.shown
        HStack(spacing: 14) {
            Image(systemName: transfer.incoming ? "arrow.down" : "arrow.up").foregroundStyle(Color.dl(.accent)).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 5) {
                HStack {
                    Text(transfer.name).voice(.strong).lineLimit(1).truncationMode(.middle)
                    Spacer(minLength: 8)
                    Text(words.state ?? words.part.map { "\(Int($0 * 100))%" } ?? "").voice(.small, .dim).monospacedDigit()
                }
                ProgressView(value: words.part).tint(words.state != nil && !transfer.preparing ? .dl(.warn) : .dl(.accent)).accessibilityLabel(transfer.name)
                Text(words.pace.isEmpty ? words.line : "\(words.line) · \(words.pace)").voice(.small, .dim).lineLimit(1).monospacedDigit()
            }
            IconButton("Cancel", "xmark", said: named("Cancel", transfer.name)) { desk.send("CancelTransfer", .string(transfer.deviceId), .string(transfer.id)) }
        }
    }
}
