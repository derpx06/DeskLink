import AppKit
import DeskLinkModel
import SwiftUI

/// Questions, as macOS asks them: a sheet on the main window. One that comes while another is open waits for it.
@MainActor
enum Dialogs {
    private static var asked: Set<String> = []

    /// Shows `alert` on the window, or on the dialog that is open in it. `made` gets the sheet's parent, to end it from outside.
    static func show(_ alert: NSAlert, made: (NSWindow) -> Void = { _ in }) async -> NSApplication.ModalResponse {
        shell.raise()
        guard var place = shell.window else { return .cancel }
        if let sheet = place.attachedSheet, shell.sheet != nil { place = sheet }
        made(place)
        return await withCheckedContinuation { done in alert.beginSheetModal(for: place) { done.resume(returning: $0) } }
    }

    static func ask(_ question: Question) async -> Bool {
        let alert = NSAlert()
        (alert.messageText, alert.informativeText) = (question.title, question.words)
        // The first button is the one Return presses: the one that changes nothing.
        alert.addButton(withTitle: question.no ?? "Cancel").keyEquivalent = "\u{1b}"
        let yes = alert.addButton(withTitle: question.yes)
        yes.hasDestructiveAction = question.deed == nil
        return await show(alert) == .alertSecondButtonReturn
    }

    static func ask(_ question: Question, then act: @escaping () -> Void) { Task { if await ask(question) { act() } } }

    /// The engine's own question; the same one is on show once.
    static func bring(_ question: Question) {
        guard asked.insert(question.id ?? question.title).inserted else { return }
        Task {
            let yes = await ask(question)
            asked.remove(question.id ?? question.title)
            if let deed = yes ? question.deed : question.refusal { After.press(deed) }
        }
    }

    /// Why something cannot be done, with the way to mend it.
    static func explain(_ need: Need, _ device: String?) {
        let alert = NSAlert()
        (alert.messageText, alert.informativeText) = (need.title, need.detail)
        alert.addButton(withTitle: need.button ?? "OK")
        if need.button != nil { alert.addButton(withTitle: "Not Now").keyEquivalent = "\u{1b}" }
        Task { if await show(alert) == .alertFirstButtonReturn, need.button != nil { fix(need, device) } }
    }

    static func fix(_ need: Need, _ device: String?) {
        After.run("fix", [JSON(device), .string(need.id)])
        desk.look()
    }

    /// One line to type; nil when it was cancelled or left empty. With `none`, a button of that name answers with "".
    static func type(_ title: String, _ words: String = "", start: String, yes: String, none: String? = nil) async -> String? {
        let alert = NSAlert()
        (alert.messageText, alert.informativeText) = (title, words)
        alert.addButton(withTitle: yes)
        alert.addButton(withTitle: "Cancel")
        if let none { alert.addButton(withTitle: none) }
        let field = NSTextField(string: start)
        field.frame = NSRect(x: 0, y: 0, width: 260, height: 24)
        field.setAccessibilityLabel(title)
        alert.accessoryView = field
        alert.window.initialFirstResponder = field
        let answer = await show(alert)
        if answer == .alertThirdButtonReturn { return "" }
        guard answer == .alertFirstButtonReturn else { return nil }
        let typed = field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        return typed.isEmpty ? nil : typed
    }
}

/// "Is this the code on the other device?", whenever a pairing needs the person's yes.
@MainActor
final class PairQuestion {
    private var open: (alert: NSAlert, place: NSWindow)?
    private var asked: String?

    /// After every new state: it opens, changes and closes by what the engine says.
    func look() {
        let request = desk.state.devices.first { !$0.trusted && $0.pairing && $0.shown.code != nil }
        guard let request else {
            asked = nil
            return close()
        }
        // One question for a request; answered with Cancel it does not come back by itself.
        let step = "\(request.id) \(request.status) \(request.pairConfirmed)"
        if asked == step { return }
        // About another request, which is over: it goes, and `ask` looks again.
        if open != nil {
            asked = nil
            return close()
        }
        asked = step
        Task { await ask(request, step) }
    }

    private func close() { if let open { open.place.endSheet(open.alert.window, returnCode: .abort) } }

    private func ask(_ device: Device, _ step: String) async {
        let theirs = device.status == "PairRequestedByPeer"
        // Both sides say the codes match; then this one waits for the other.
        let waiting = device.pairConfirmed
        let code = device.shown.code ?? ""
        let alert = NSAlert()
        alert.messageText = "Pair with \(device.name)?"
        alert.informativeText = waiting ? "Waiting for \(device.name). Accept the request there." : "Check that this code is also on the device. Only pair devices you own."
        let label = NSTextField(labelWithString: code)
        label.font = .monospacedDigitSystemFont(ofSize: 40, weight: .semibold)
        label.alignment = .center
        label.baseWritingDirection = .leftToRight
        // Digit by digit, not as one large number.
        label.setAccessibilityLabel("The code is \(code.filter { $0.isLetter || $0.isNumber }.map(String.init).joined(separator: " "))")
        label.frame = NSRect(x: 0, y: 0, width: 260, height: 52)
        alert.accessoryView = label
        if !waiting { alert.addButton(withTitle: "Pair") }
        alert.addButton(withTitle: "Cancel").keyEquivalent = "\u{1b}"
        let answer = await Dialogs.show(alert) { open = (alert, $0) }
        open = nil
        // Closed because it is over, not by the person.
        if answer == .abort || asked != step {
            tell(device, theirs)
            return look()
        }
        if !waiting, answer == .alertFirstButtonReturn { desk.send("AcceptPair", .string(device.id), JSON(device.verificationKey)) }
        else { desk.send("RejectPair", .string(device.id)) }
    }

    /// It ended without a pairing: the other device said no, or nobody answered in time.
    private func tell(_ before: Device, _ theirs: Bool) {
        let now = desk.state.devices.first { $0.id == before.id }
        if now?.trusted == true || now?.pairing == true { return }
        shell.say(now?.shown.error ?? (theirs ? "\(before.name) withdrew its request to pair" : "Not accepted on \(before.name)"))
    }
}

extension Device {
    /// A request to pair is open, from either side.
    var pairing: Bool { ["PairRequestedByPeer", "PairRequested"].contains(status) }
}
