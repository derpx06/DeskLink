import AppKit
import DeskLinkModel
import SwiftUI

/// The small parts every page is made of.

/// A page's name, and what is beside it.
struct PageHead<Beside: View>: View {
    let title: String
    @ViewBuilder let beside: Beside
    var body: some View {
        HStack(alignment: .center) {
            Text(title).voice(.page).lineLimit(1).accessibilityAddTraits(.isHeader)
            Spacer(minLength: 12)
            beside
        }
    }
}

/// The scrolling column a page is.
struct PageColumn<Inside: View>: View {
    var spacing: CGFloat = 14
    @ViewBuilder let inside: Inside
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: spacing) { inside }
                .frame(maxWidth: 1080, alignment: .leading)
                .padding(.horizontal, 36).padding(.top, 20).padding(.bottom, 36)
                .frame(maxWidth: .infinity)
        }
    }
}

/// Nothing is here: why, and what to do.
struct Nothing: View {
    let symbol: String, title: String, words: String
    var button: String?
    var press: () -> Void = {}
    var body: some View {
        VStack(spacing: 8) {
            Image(systemName: symbol).font(.system(size: 34)).foregroundStyle(Color.dl(.accent))
                .frame(width: 84, height: 84).background(Color.dl(.accentSoft), in: .rect(cornerRadius: 24)).padding(.bottom, 8).accessibilityHidden(true)
            Text(title).voice(.card).multilineTextAlignment(.center)
            Text(words).voice(.body, .dim).multilineTextAlignment(.center).frame(maxWidth: 440)
            if let button { Button(button, action: press).buttonStyle(.main).padding(.top, 8) }
        }
        .frame(maxWidth: .infinity).padding(.vertical, 40)
    }
}

/// The one button that is the accent.
struct MainButton: ButtonStyle {
    @Environment(\.isEnabled) private var enabled
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.font(.body.weight(.semibold)).foregroundStyle(Color.dl(.onFill))
            .padding(.horizontal, 14).padding(.vertical, 6)
            .background(Color.dl(.fill).opacity(configuration.isPressed ? 0.8 : 1), in: .rect(cornerRadius: 8))
            .opacity(enabled ? 1 : 0.5).contentShape(.rect)
    }
}

/// A row or a tile that is a button without looking like one until it is pointed at.
struct QuietButton: ButtonStyle {
    var radius: CGFloat = 8
    var padding: CGFloat = 8
    func makeBody(configuration: Configuration) -> some View { Face(configuration: configuration, radius: radius, padding: padding) }

    private struct Face: View {
        let configuration: Configuration
        let radius: CGFloat, padding: CGFloat
        @State private var over = false
        var body: some View {
            configuration.label.padding(padding)
                .background(Color.primary.opacity(configuration.isPressed ? 0.1 : over ? 0.05 : 0), in: .rect(cornerRadius: radius))
                .contentShape(.rect(cornerRadius: radius)).onHover { over = $0 }
        }
    }
}

extension ButtonStyle where Self == MainButton { static var main: MainButton { MainButton() } }
extension ButtonStyle where Self == QuietButton {
    static var quiet: QuietButton { QuietButton() }
    static func quiet(radius: CGFloat, padding: CGFloat) -> QuietButton { QuietButton(radius: radius, padding: padding) }
}

/// A button that is only a drawing: its name is its tooltip and what VoiceOver says.
struct IconButton: View {
    let name: String, symbol: String
    var said: String?
    let press: () -> Void
    init(_ name: String, _ symbol: String, said: String? = nil, press: @escaping () -> Void) {
        (self.name, self.symbol, self.said, self.press) = (name, symbol, said, press)
    }
    var body: some View {
        Button(action: press) { Image(systemName: symbol).frame(width: 20, height: 20) }
            .buttonStyle(.quiet(radius: 7, padding: 5)).help(name).accessibilityLabel(said ?? name)
    }
}

/// The three dots, with what else can be done.
struct MoreMenu<Inside: View>: View {
    var said = "More"
    @ViewBuilder let inside: Inside
    var body: some View {
        Menu { inside } label: { Image(systemName: "ellipsis") }
            .menuStyle(.button).buttonStyle(.quiet(radius: 7, padding: 7)).menuIndicator(.hidden).fixedSize().help("More").accessibilityLabel(said)
    }
}

/// A dot in the colour of a state; the word beside it says the same.
struct Dot: View {
    let tone: String
    var size: CGFloat = 8
    var body: some View { Circle().fill(Color.tone(tone)).frame(width: size, height: size).accessibilityHidden(true) }
}

/// What is missing, with the button that mends it.
struct NeedCard: View {
    let need: Need
    var device: String?
    var ground = Tint.card
    var body: some View {
        HStack(spacing: 14) {
            Image(systemName: "info.circle").font(.title3).foregroundStyle(Color.dl(.dim)).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(need.title).voice(.strong)
                Text(need.detail).voice(.small, .dim).fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 8)
            if let button = need.button { Button(button) { Dialogs.fix(need, device) }.accessibilityHint(need.title) }
        }
        .card(padding: 14, ground)
    }
}

/// A device drawn in lines, in the look's colours: a phone, a tablet or a computer. The Linux app's own drawings.
struct DeviceArt: View {
    let kind: String
    var line: CGFloat = 6
    var body: some View {
        GeometryReader { room in
            // The line's width is in the drawing's own units, 120 across.
            Outline(kind: kind).fill(Color.dl(.accentSoft)).overlay(
                Outline(kind: kind).stroke(Color.dl(.accent), style: StrokeStyle(lineWidth: line * room.size.width / 120, lineCap: .round, lineJoin: .round)))
        }
        .aspectRatio(1, contentMode: .fit).accessibilityHidden(true)
    }

    private struct Outline: Shape {
        let kind: String
        func path(in room: CGRect) -> Path {
            func box(_ x: CGFloat, _ y: CGFloat, _ wide: CGFloat, _ high: CGFloat, _ round: CGFloat) -> Path {
                Path(roundedRect: CGRect(x: x, y: y, width: wide, height: high), cornerRadius: round)
            }
            func line(_ from: CGPoint, _ to: CGPoint) -> Path { Path { $0.move(to: from); $0.addLine(to: to) } }
            var all = Path()
            switch kind.lowercased() {
            case "tablet":
                all.addPath(box(14, 22, 92, 76, 6))
                all.addPath(line(CGPoint(x: 52, y: 88), CGPoint(x: 68, y: 88)))
            case "laptop":
                all.addPath(box(20, 28, 80, 50, 4))
                all.addLines([CGPoint(x: 10, y: 90), CGPoint(x: 110, y: 90), CGPoint(x: 104, y: 96), CGPoint(x: 16, y: 96)])
                all.closeSubpath()
            case "desktop", "computer", "tv", "television":
                all.addPath(box(14, 20, 92, 60, 4))
                all.addPath(line(CGPoint(x: 60, y: 80), CGPoint(x: 60, y: 94)))
                all.addPath(line(CGPoint(x: 42, y: 100), CGPoint(x: 78, y: 100)))
            default:
                all.addPath(box(32, 12, 56, 96, 6))
                all.addPath(line(CGPoint(x: 52, y: 98), CGPoint(x: 68, y: 98)))
            }
            return all.applying(CGAffineTransform(scaleX: room.width / 120, y: room.height / 120))
        }
    }
}

/// The pictures the engine keeps, and the ones macOS makes of files. Each is read once.
@MainActor
enum Pictures {
    private static let kept = NSCache<NSString, NSImage>()

    /// The icon of an app on a device, by its hash.
    static func appIcon(_ hash: String) -> NSImage? {
        if let known = kept.object(forKey: hash as NSString) { return known }
        guard let picture = appIconData(hash).flatMap(NSImage.init(data:)) else { return nil }
        kept.setObject(picture, forKey: hash as NSString)
        return picture
    }

    static func appIconData(_ hash: String) -> Data? {
        // `null`: it has not come from the device yet.
        guard let text = (try? desk.call("app_icon", .string(hash)))?.string else { return nil }
        return Data(base64Encoded: text)
    }

    /// The cover of what plays: a file the engine wrote, or an address of it.
    static func cover(_ place: String) -> NSImage? {
        if let known = kept.object(forKey: place as NSString) { return known }
        let url = place.hasPrefix("file:") ? URL(string: place) : URL(filePath: place)
        guard let url, url.isFileURL, let picture = NSImage(contentsOf: url) else { return nil }
        kept.setObject(picture, forKey: place as NSString)
        return picture
    }

    /// A picture the engine answers as base64: a contact's photo, a photo in a note.
    static func ask(_ call: String, _ with: JSON, _ name: String) async -> NSImage? {
        if let known = kept.object(forKey: name as NSString) { return known }
        guard let text = (try? await desk.later(JSON.self, call, with))?.string, let data = Data(base64Encoded: text), let picture = NSImage(data: data) else { return nil }
        kept.setObject(picture, forKey: name as NSString)
        return picture
    }
}

/// The app a notification is from: its icon, or the first letter of its name.
struct AppPicture: View {
    let app: String, icon: String?
    var body: some View {
        ZStack {
            RoundedRectangle(cornerRadius: 10).fill(Color.dl(.accentSoft))
            if let picture = icon.flatMap(Pictures.appIcon) { Image(nsImage: picture).resizable().scaledToFill() }
            else { Text(app.prefix(1).uppercased()).font(.headline).foregroundStyle(Color.dl(.onAccentSoft)) }
        }
        .frame(width: 38, height: 38).clipShape(.rect(cornerRadius: 10)).accessibilityHidden(true)
    }
}

/// The engine's names for its drawings, as SF Symbols.
func drawing(_ icon: String) -> String {
    switch icon.replacing("desklink-", with: "").replacing("-symbolic", with: "") {
    case "upload-file", "upload": "square.and.arrow.up"
    case "download": "square.and.arrow.down"
    case "content-paste": "doc.on.clipboard"
    case "link": "link"
    case "mobile-screen-share", "device-phone": "iphone"
    case "document-scanner": "doc.viewfinder"
    case "description": "doc.text"
    case "qr-code-scanner": "qrcode"
    case "photo-camera": "camera"
    case "volume-up": "speaker.wave.2"
    case "ring-volume", "notifications": "bell"
    case "vibration": "iphone.radiowaves.left.and.right"
    case "lock": "lock"
    case "edit-note": "note.text"
    case "terminal": "terminal"
    case "call": "phone"
    case "add": "plus"
    case "history": "clock.arrow.circlepath"
    case "keyboard": "keyboard"
    case "home": "house"
    case "folder": "folder"
    case "person": "person.crop.circle"
    case "settings": "gearshape"
    case "keep", "keep-filled": "pin"
    case "device-tablet": "ipad.landscape"
    case "devices": "laptopcomputer.and.iphone"
    case "desktop-windows", "device-desktop", "device-tv": "desktopcomputer"
    case "wifi": "wifi"
    case "device-laptop": "laptopcomputer"
    case "share": "square.and.arrow.up.on.square"
    case "mouse": "computermouse"
    case "refresh": "arrow.clockwise"
    case "tune": "slider.horizontal.3"
    case "directory-sync": "arrow.triangle.2.circlepath"
    case "check": "checkmark"
    case "encrypted": "lock.shield"
    case "badge": "star"
    default: "info.circle"
    }
}

extension View {
    /// Files let go over this go to `take`; `over` says while they are held above it.
    func takesFiles(over: Binding<Bool>? = nil, _ take: @escaping ([URL]) -> Void) -> some View {
        onDrop(of: [.fileURL, .image, .pdf, .movie, .data], isTargeted: over) { items in
            Files.read(items, then: take)
            return true
        }
    }
}
