import AppKit
import DeskLinkModel
import UserNotifications

/// macOS' notifications: what DeskLink says outside its window, and what is pressed on them.
@MainActor
enum Messages {
    private static let listener = MessageListener()
    /// The sets of buttons macOS knows by now.
    private static var categories: [String: UNNotificationCategory] = [:]
    /// The message a call rings for, and its sound.
    private static var ringing: (id: String, sound: NSSound)?
    /// nil: this is no app bundle (a build run from a terminal), where macOS has no notifications to give.
    private static let center: UNUserNotificationCenter? = Bundle.main.bundleIdentifier == nil ? nil : .current()

    static func start() { center?.delegate = listener }

    static func stop() {
        hush()
        // Their buttons mean nothing once DeskLink has ended.
        center?.removeAllDeliveredNotifications()
    }

    /// The first time macOS asks the person; later it answers by itself.
    static func ask() async {
        guard let center else { return }
        do { _ = try await center.requestAuthorization(options: [.alert, .sound]) } catch { Log.write("Notifications were not allowed: \(error)") }
        await look()
    }

    /// Tells the engine whether they are allowed: the permissions page and the needs on Home say it.
    static func look() async {
        guard desk.running, let center else { return }
        let status = await center.notificationSettings().authorizationStatus
        if status == .notDetermined { return }
        let allowed = status != .denied
        if allowed == told { return }
        told = allowed
        desk.attempt { try desk.call("messages_allowed", JSON(allowed)) }
    }
    private static var told: Bool?

    /// What the engine has to say, or takes back.
    static func take(_ tell: JSON, ring: Bool = false) {
        if let over = tell["unsay"]?.string { return hide(over) }
        guard let said = tell["say"] else { return }
        do { show(try said.read(Message.self), ring: ring) } catch { Log.write("A message could not be read: \(error)") }
    }

    static func show(_ message: Message, ring: Bool = false) {
        guard let center else { return Log.write(message.body) }
        let content = UNMutableNotificationContent()
        (content.title, content.body) = (message.title, message.body)
        content.interruptionLevel = message.isQuiet ? .passive : .active
        if !message.isQuiet, !message.isCall { content.sound = .default }
        content.categoryIdentifier = category(for: message)
        var deeds = ["click": message.click?.text, "answer": message.answer?.text]
        for (at, button) in message.buttons.enumerated() { deeds["button \(at)"] = button.deed.text }
        content.userInfo = deeds.compactMapValues { $0 }
        if let icon = message.appIcon, let picture = picture(icon) { content.attachments = [picture] }
        // Nothing to wait for: it is shown at once, in place of an earlier one with the same id.
        center.add(UNNotificationRequest(identifier: message.id, content: content, trigger: nil)) { error in
            if let error { Log.write("A notification could not be shown: \(error)") }
        }
        if message.isCall, ring, ringing?.id != message.id, let sound = NSSound(named: "Submarine") {
            hush()
            sound.loops = true
            sound.play()
            ringing = (message.id, sound)
        } else if message.isCall, !ring, ringing?.id == message.id { hush() }
    }

    static func hide(_ id: String) {
        if ringing?.id == id { hush() }
        center?.removeDeliveredNotifications(withIdentifiers: [id])
    }

    private static func hush() {
        ringing?.sound.stop()
        ringing = nil
    }

    fileprivate static func pressed(_ id: String, _ deed: String?, _ typed: String?) {
        if ringing?.id == id { hush() }
        if let deed = deed.flatMap(Deed.init(text:)) { After.press(deed, typed: typed) } else { shell.raise() }
    }

    /// macOS wants the buttons of a notification named before it comes.
    private static func category(for message: Message) -> String {
        let name = message.category
        if name.isEmpty || categories[name] != nil { return name }
        var actions: [UNNotificationAction] = []
        if message.answer != nil {
            actions.append(UNTextInputNotificationAction(identifier: "answer", title: "Reply", options: [], textInputButtonTitle: "Send", textInputPlaceholder: "Write a reply"))
        }
        for (at, button) in message.buttons.enumerated() { actions.append(UNNotificationAction(identifier: "button \(at)", title: button.label, options: [])) }
        categories[name] = UNNotificationCategory(identifier: name, actions: actions, intentIdentifiers: [], options: [])
        center?.setNotificationCategories(Set(categories.values))
        return name
    }

    /// The icon of the app it is from. macOS moves the file it is given into its own store, so each gets a new one.
    private static func picture(_ icon: String) -> UNNotificationAttachment? {
        guard let png = Pictures.appIconData(icon) else { return nil }
        let file = FileManager.default.temporaryDirectory.appending(path: "desklink-\(UUID().uuidString).png")
        do {
            try png.write(to: file)
            return try UNNotificationAttachment(identifier: "icon", url: file, options: nil)
        } catch {
            Log.write("An app's icon could not be shown: \(error)")
            return nil
        }
    }
}

private final class MessageListener: NSObject, UNUserNotificationCenterDelegate {
    /// Also while DeskLink is in front: the engine has already left out what the window shows.
    func userNotificationCenter(_: UNUserNotificationCenter, willPresent notification: UNNotification, withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void) {
        done(notification.request.content.interruptionLevel == .passive ? [.list] : [.banner, .list, .sound])
    }

    func userNotificationCenter(_: UNUserNotificationCenter, didReceive response: UNNotificationResponse, withCompletionHandler done: @escaping () -> Void) {
        let which = response.actionIdentifier == UNNotificationDefaultActionIdentifier ? "click" : response.actionIdentifier
        let deed = response.notification.request.content.userInfo[which] as? String
        let typed = (response as? UNTextInputNotificationResponse)?.userText
        let id = response.notification.request.identifier
        DispatchQueue.main.async {
            MainActor.assumeIsolated { Messages.pressed(id, deed, typed) }
            done()
        }
    }
}
