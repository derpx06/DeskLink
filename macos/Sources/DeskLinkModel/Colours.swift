import Foundation

/// DeskLink's colours: the Linux app's tokens (docs/DESIGN-TOKENS.md). What the engine sends for another theme or accent
/// goes over these, by the same names.
public enum Tint: String, CaseIterable, Sendable {
    case ground = "DlGroundBrush"
    case card = "DlCardBrush"
    case cardLine = "DlCardLineBrush"
    case raised = "DlRaisedBrush"
    case raisedOver = "DlRaisedOverBrush"
    case text = "DlTextBrush"
    case dim = "DlDimBrush"
    case hint = "DlHintBrush"
    case accent = "DlAccentBrush"
    case accentSoft = "DlAccentSoftBrush"
    case accentLine = "DlAccentLineBrush"
    case onAccentSoft = "DlOnAccentSoftBrush"
    /// The ground of a button that is the accent, and what is written on it.
    case fill = "Accent"
    case onFill = "OnAccent"
    case good = "DlGoodBrush"
    case goodSoft = "DlGoodSoftBrush"
    case warn = "DlWarnBrush"
    case warnSoft = "DlWarnSoftBrush"
    case bad = "DlBadBrush"
    case badSoft = "DlBadSoftBrush"
    case mark = "DlMarkBrush"
    case found = "DlFoundBrush"
    case inkRed = "DlInkRedBrush"
    case inkOrange = "DlInkOrangeBrush"
    case inkYellow = "DlInkYellowBrush"
    case inkGreen = "DlInkGreenBrush"
    case inkBlue = "DlInkBlueBrush"
    case inkPurple = "DlInkPurpleBrush"
    case inkGrey = "DlInkGreyBrush"
    case hero1 = "Hero1"
    case hero2 = "Hero2"

    public var light: String {
        switch self {
        case .ground: "#F9F8F5"
        case .card: "#FFFFFF"
        case .cardLine: "#14000000"
        case .raised: "#F0EDE7"
        case .raisedOver: "#E8E4DD"
        case .text: "#1B1916"
        case .dim: "#55504A"
        case .hint, .inkGrey: "#6B655C"
        case .accent, .fill, .found: "#3B47D1"
        case .accentSoft: "#E6E8FB"
        case .accentLine: "#403B47D1"
        case .onAccentSoft: "#1B2270"
        case .onFill: "#FFFFFF"
        case .good, .inkGreen: "#157246"
        case .goodSoft: "#E3F1E9"
        case .warn: "#8A5700"
        case .warnSoft: "#F6ECDB"
        case .bad, .inkRed: "#B3261E"
        case .badSoft: "#F5E6E7"
        case .mark: "#FBE7A8"
        case .inkOrange: "#9A4B00"
        case .inkYellow: "#7A5A00"
        case .inkBlue: "#1F5FBF"
        case .inkPurple: "#7A3DB8"
        case .hero1: "#5560E8"
        case .hero2: "#2E37B4"
        }
    }

    public var dark: String {
        switch self {
        case .ground: "#161513"
        case .card: "#1F1E1C"
        case .cardLine: "#12FFFFFF"
        case .raised: "#2A2826"
        case .raisedOver: "#343230"
        case .text: "#EDEAE5"
        case .dim: "#BDB8B0"
        case .hint, .inkGrey: "#9B958D"
        case .accent, .fill: "#A9B4FF"
        case .accentSoft: "#262A52"
        case .accentLine: "#4DA9B4FF"
        case .onAccentSoft: "#DDE1FF"
        case .onFill: "#0F1659"
        case .good, .inkGreen: "#6FD3A0"
        case .goodSoft: "#1B2F25"
        case .warn: "#EDB64A"
        case .warnSoft: "#2E2513"
        case .bad, .inkRed: "#FF8A80"
        case .badSoft: "#34211F"
        case .mark: "#5A4710"
        case .found: "#4A56C8"
        case .inkOrange: "#FFB27A"
        case .inkYellow: "#E8CC5C"
        case .inkBlue: "#8DB8FF"
        case .inkPurple: "#D0A6FF"
        case .hero1: "#5560E8"
        case .hero2: "#2A33A8"
        }
    }

    /// The colour of a state: "good", "warn", "bad", "live", else quiet. Always beside a word that says the same.
    public static func tone(_ name: String) -> Tint {
        switch name {
        case "good": .good
        case "warn": .warn
        case "bad": .bad
        case "live": .accent
        default: .hint
        }
    }

    /// What a person marks their notes with: "red" and so on.
    public static func ink(_ name: String) -> Tint? { Tint(rawValue: "DlInk\(name.capitalized)Brush") }
}

/// A colour as parts from 0 to 1.
public struct RGBA: Equatable, Sendable {
    public let red: Double, green: Double, blue: Double, alpha: Double

    /// `#RRGGBB` or `#AARRGGBB`.
    public init?(_ text: String) {
        let digits = text.hasPrefix("#") ? text.dropFirst() : text[...]
        guard digits.count == 6 || digits.count == 8, let all = UInt32(digits, radix: 16) else { return nil }
        func part(_ shift: UInt32) -> Double { Double(all >> shift & 255) / 255 }
        (red, green, blue, alpha) = (part(16), part(8), part(0), digits.count == 8 ? part(24) : 1)
    }

    /// `#RRGGBB` as the engine takes an accent.
    public static func hex(_ red: Double, _ green: Double, _ blue: Double) -> String {
        "#" + [red, green, blue].map { String(format: "%02X", Int((min(max($0, 0), 1) * 255).rounded())) }.joined()
    }
}
