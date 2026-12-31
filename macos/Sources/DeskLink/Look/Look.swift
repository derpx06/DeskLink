import AppKit
import DeskLinkModel
import Observation
import SwiftUI

/// The look the person chose. The engine says which colours differ from the ones DeskLink is drawn in.
@MainActor @Observable
final class Look {
    static let shared = Look()
    private(set) var now: Appearance?
    /// Made once for each look: a new colour each time would draw everything again.
    @ObservationIgnored private var inks: [Tint: NSColor] = [:]

    /// Works before the engine runs.
    func start() {
        read()
        // The Mac's own accent is another one now.
        NotificationCenter.default.addObserver(forName: NSColor.systemColorsDidChangeNotification, object: nil, queue: .main) { _ in
            MainActor.assumeIsolated { Look.shared.read() }
        }
    }

    private func read() { put { try desk.ask(Appearance.self, "appearance") } }

    /// Changes one thing ("style", "theme", "accent", "serif", "compact"), here and for the next start.
    func set(_ what: String, _ value: JSON) { put { try desk.ask(Appearance.self, "set_appearance", .object([what: value])) } }

    private func put(_ ask: () throws -> Appearance) {
        do {
            let next = try ask()
            inks = [:]
            now = next
        } catch { return Log.write("The look could not be read: \(error)") }
        NSApp.appearance = switch now?.style {
        case "light": NSAppearance(named: .aqua)
        case "dark": NSAppearance(named: .darkAqua)
        default: nil
        }
    }

    /// The colour as it is in light and in dark; with "Increase contrast" nothing is faint.
    func ink(_ tint: Tint) -> NSColor {
        let own = (light: now?.light[tint.rawValue], dark: now?.dark[tint.rawValue])
        if let made = inks[tint] { return made }
        let colour = NSColor(name: nil) { appearance in
            let kind = appearance.bestMatch(from: [.aqua, .darkAqua, .accessibilityHighContrastAqua, .accessibilityHighContrastDarkAqua])
            if kind == .accessibilityHighContrastAqua || kind == .accessibilityHighContrastDarkAqua {
                if [.dim, .hint].contains(tint) { return .labelColor }
                if [.cardLine, .accentLine].contains(tint) { return .labelColor.withAlphaComponent(0.7) }
            }
            let dark = kind == .darkAqua || kind == .accessibilityHighContrastDarkAqua
            return NSColor(hex: dark ? own.dark ?? tint.dark : own.light ?? tint.light)
        }
        inks[tint] = colour
        return colour
    }
}

extension NSColor {
    convenience init(hex: String) {
        let parts = RGBA(hex) ?? RGBA("#808080")!
        self.init(srgbRed: parts.red, green: parts.green, blue: parts.blue, alpha: parts.alpha)
    }
}

extension Color {
    @MainActor static func dl(_ tint: Tint) -> Color { Color(nsColor: Look.shared.ink(tint)) }
    @MainActor static func tone(_ name: String) -> Color { dl(.tone(name)) }
    init(hex: String) { self.init(nsColor: NSColor(hex: hex)) }
}

/// The voices of the type: the system's font for controls, the serif for names that are the person's.
enum Voice {
    case page, card, strong, body, small

    @MainActor var font: Font {
        switch self {
        case .page: Voice.serif(44)
        case .card: Voice.serif(24)
        case .strong: .body.weight(.semibold)
        case .body: .body
        case .small: .callout
        }
    }

    @MainActor static func serif(_ size: CGFloat, italic: Bool = false) -> Font {
        guard Look.shared.now?.serif != false else { return .system(size: size * 0.82, weight: .semibold) }
        return .custom(italic ? "InstrumentSerif-Italic" : "InstrumentSerif-Regular", size: size, relativeTo: size > 30 ? .largeTitle : .title2)
    }
}

extension View {
    @MainActor func voice(_ voice: Voice, _ tint: Tint = .text) -> some View { font(voice.font).foregroundStyle(Color.dl(tint)) }
    /// The person's look, on a whole window.
    @MainActor func worn() -> some View { modifier(Worn()) }
    @MainActor func card(padding: CGFloat = 18, radius: CGFloat = 14, _ ground: Tint = .card, line: Tint = .cardLine) -> some View {
        self.padding(padding).background(Color.dl(ground), in: .rect(cornerRadius: radius))
            .overlay(RoundedRectangle(cornerRadius: radius).strokeBorder(Color.dl(line)))
    }
}

private struct Worn: ViewModifier {
    func body(content: Content) -> some View {
        content.tint(.dl(.accent)).foregroundStyle(Color.dl(.text)).controlSize(Look.shared.now?.compact == true ? .small : .regular)
    }
}

/// The faint light on a window's pages, as the phone has it: the accent from the top right, its neighbours on the colour
/// wheel softer at the top left and the bottom, and a little grain, without which a slow ramp shows as bands. It stands still.
struct Glow: View {
    @Environment(\.colorScheme) private var scheme
    @Environment(\.colorSchemeContrast) private var contrast

    var body: some View {
        if contrast != .increased {
            GeometryReader { room in
                let (wide, high, dark) = (room.size.width, room.size.height, scheme == .dark)
                let reach = max(wide * 0.62, high)
                let accent = Color.dl(.accent)
                ZStack {
                    light(accent, dark ? 0.13 : 0.11, UnitPoint(x: 0.96, y: 0), reach)
                    light(accent, dark ? 0.05 : 0.045, UnitPoint(x: 0, y: 0.1), reach * 0.8).hueRotation(.degrees(-35))
                    light(accent, dark ? 0.04 : 0.035, UnitPoint(x: 0.7, y: 1.1), reach * 0.8).hueRotation(.degrees(35))
                    if let grain = Glow.grain { Image(decorative: grain, scale: 2).resizable(resizingMode: .tile) }
                }
            }
            .allowsHitTesting(false).accessibilityHidden(true)
        }
    }

    /// The eased way out: a straight one ends in a rim.
    private func light(_ colour: Color, _ strength: Double, _ centre: UnitPoint, _ reach: CGFloat) -> some View {
        let falls: [(at: Double, part: Double)] = [(0, 1), (0.2, 0.78), (0.4, 0.46), (0.6, 0.21), (0.8, 0.06), (1, 0)]
        let stops = falls.map { Gradient.Stop(color: colour.opacity(strength * $0.part), location: $0.at) }
        return RadialGradient(stops: stops, center: centre, startRadius: 0, endRadius: reach)
    }

    /// One small picture of noise, side by side: half its points a touch lighter, half darker.
    private static let grain: CGImage? = {
        let side = 256
        var random = SystemRandomNumberGenerator()
        var points = [UInt8](repeating: 0, count: side * side * 4)
        for at in stride(from: 0, to: points.count, by: 4) {
            if Bool.random(using: &random) { for part in at..<at + 4 { points[part] = 5 } } else { points[at + 3] = 4 }
        }
        guard let data = CGDataProvider(data: Data(points) as CFData) else { return nil }
        return CGImage(
            width: side, height: side, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: side * 4, space: CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue), provider: data, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
    }()
}
