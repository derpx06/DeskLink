import Foundation

// What the engine says there is (docs/ENGINE-API.md). The names are the engine's.

public struct DeskState: Decodable, Equatable, Sendable {
    /// "loading" until the paired devices are read, then "known".
    public var phones = "loading"
    public var devices: [Device] = []
    public var transfers: [Transfer] = []
    public var failures: [Failure] = []
    public var filesMark = ""
    public var asks: [Ask] = []
    public var pairingCode: String?
    public var settings: [String: JSON] = [:]
    public var needs: [Need] = []
    public var notesMark = 0
    public var clipsMark: String?
    public var tray = TrayWords()
    public var call: Call?
    public var unsaved: [Unsaved] = []
    public var update: UpdateState?

    public init() {}
    public var known: Bool { phones == "known" }
}

public struct Device: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let name: String
    public let deviceType: String
    public let status: String
    public let trusted: Bool
    public let featureTransportReady: Bool
    public let quiet: Bool
    public let dozing: Bool
    public let address: String
    public let verificationKey: String?
    public let lastError: String?
    public let shown: Shown
    public let batteryStatus: BatteryStatus?
    public let mediaStatus: MediaStatus?
    public let notifications: [DeviceNotification]
    public let blocked: [String: Need]
    public let needs: [Need]
    public let bucket: Bucket?
    public let notices: Notices?
    public let contactsMark: String?
    public let photosMark: String?
    public let pairConfirmed: Bool

    /// Why "files", "screen", "clipboard", "photo", "ring" or "lock" cannot be done with it now; nil when it can.
    public func blocker(_ action: String) -> Need? { blocked[action] }
    public var reached: Bool { status == "Paired" }
    public var isComputer: Bool { ["desktop", "laptop"].contains(deviceType) }
}

/// The words and tones for a device, made by the engine so every DeskLink says the same.
public struct Shown: Decodable, Equatable, Sendable {
    public let title: String
    public let titleAccent: String
    public let tone: String
    public let word: String
    public let detail: String
    public let short: String
    public let subtitle: String
    public let away: Bool
    public let battery: String?
    public let session: String?
    public let kind: String
    public let code: String?
    public let error: String?
    public let skew: String?

    /// The line under the device's name in the side bar and the menu bar's panel.
    public var line: String {
        guard !short.isEmpty, tone == "good" else { return word }
        return short.contains("·") ? short : "\(word) · \(short)"
    }
}

/// The icon in the menu bar: "connected", "connecting", "offline" or "live" (somebody uses this Mac, or asks).
public struct TrayWords: Decodable, Equatable, Sendable {
    public var mark = "offline"
    public var words = "DeskLink"
    public init() {}
}

public struct UpdateState: Decodable, Equatable, Sendable {
    public let mark: String
    public let offer: String?
}

public struct BatteryStatus: Decodable, Equatable, Sendable {
    public let currentCharge: Int
    public let isCharging: Bool
    public var tone: String { currentCharge < 15 ? "bad" : currentCharge < 40 ? "warn" : "good" }
}

public struct MediaStatus: Decodable, Equatable, Sendable {
    public let player: String
    public let title: String
    public let artist: String
    public let album: String
    public let isPlaying: Bool
    public let volume: Int?
    public let position: Int?
    public let length: Int?
    public let canSeek: Bool
    public let controls: MediaControls?
    public let cover: String?
}

/// What the player lets itself be told; what it did not say is allowed.
public struct MediaControls: Decodable, Equatable, Sendable {
    public let play: Bool?
    public let pause: Bool?
    public let next: Bool?
    public let previous: Bool?
}

/// Something that is missing, and the button that mends it (none: the words say what to do).
public struct Need: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let title: String
    public let detail: String
    public let onPhone: Bool
    public let button: String?
}

public struct Transfer: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let deviceId: String
    public let name: String
    public let incoming: Bool
    public let done: Int
    public let total: Int
    public let preparing: Bool
    public let paused: Bool
    public let shown: TransferWords
}

public struct TransferWords: Decodable, Equatable, Sendable {
    public let line: String
    /// From 0 to 1; nil: not known.
    public let part: Double?
    public let pace: String
    /// The word for a state in which it waits.
    public let state: String?
}

/// A transfer that ended badly, until it is dismissed or tried again.
public struct Failure: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let deviceId: String
    public let title: String
    public let detail: String
    public let again: Bool
}

/// Something a device asks to be allowed here.
public struct Ask: Decodable, Equatable, Identifiable, Sendable {
    public let device: String
    public let key: String
    public let words: String
    public var id: String { "\(device) \(key)" }
}

/// The call that is up, or ringing. Between `lead` and `rest` goes its timer, from `since`.
public struct Call: Decodable, Equatable, Sendable {
    public let device: String
    public let id: String
    public let who: String
    public let lead: String
    public let since: Int?
    public let rest: String
    public let ringing: Bool
    public let hint: String?
    public let blocked: String?
    public let buttons: [CallButton]
}

/// `look`: "answer", "end" or "plain".
public struct CallButton: Decodable, Equatable, Identifiable, Sendable {
    public let action: String
    public let label: String
    public let look: String
    public let keys: String?
    public var id: String { action }
    /// Whether `key` ("A", "Enter", "Esc") is one of its keys, which are written as "A or Enter".
    public func takes(_ key: String) -> Bool { keys?.components(separatedBy: " or ").contains(key) == true }
}

/// A sealed file that cannot be read just now, so what is typed is not saved.
public struct Unsaved: Decodable, Equatable, Sendable {
    public let key: String
    public let title: String
    public let words: String
    public let fresh: Fresh
}

public struct Fresh: Decodable, Equatable, Sendable {
    public let title: String
    public let words: String
    public let yes: String
}

/// The folder that is the same on both devices. `is`: "off", "asked", "waiting" or "on".
public struct Bucket: Decodable, Equatable, Sendable {
    public let `is`: String
    public let title: String
    public let words: String
    public let folder: String?
    public let items: Int
    public let part: Double
    public let size: String?
    public let failed: Bool
    public let limit: Int
    public let limits: [Int]
    public let notSynced: [String]
    public let problem: BucketProblem?
    public let conflicts: [Conflict]
}

public struct BucketProblem: Decodable, Equatable, Sendable {
    public let title: String
    public let detail: String
    public let fix: String?
    public let sure: Question?
}

/// A file changed on both sides: a choice is needed.
public struct Conflict: Decodable, Equatable, Identifiable, Sendable {
    public let path: String
    public let copy: String
    public let forGood: Bool
    public var id: String { copy }
}

/// What is said around a device's notifications. `empty`: for all, for the ones that take a reply, for the others.
public struct Notices: Decodable, Equatable, Sendable {
    public let here: Bool
    public let line: String
    public let empty: [EmptyWords]
    public let step: Need?
}

public struct DeviceNotification: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let isClearable: Bool
    public let requestReplyId: String?
    public let actions: [String]
    public let appIcon: String?
    public let shown: NotificationWords
}

public struct NotificationWords: Decodable, Equatable, Sendable {
    public let app: String
    public let title: String
    public let words: String
    public let when: String
}

public struct EmptyWords: Decodable, Equatable, Sendable {
    public let title: String
    public let words: String
}
