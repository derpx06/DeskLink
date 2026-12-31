import DeskLinkModel
import SwiftUI

/// What came in on the device, by app.
struct NotificationsPage: View {
    @State private var filter = 0
    private static let clearsWithoutAsking = 5

    var body: some View {
        if let device = desk.current { page(device, device.notices) }
    }

    private func shown(_ device: Device) -> [DeviceNotification] {
        device.notifications.filter { filter == 0 || ($0.requestReplyId != nil) == (filter == 1) }
    }

    private func page(_ device: Device, _ notices: Notices?) -> some View {
        let here = notices?.here != false
        let items = here ? shown(device) : []
        return PageColumn(spacing: 10) {
            PageHead(title: "Notifications") {
                if items.contains(where: \.isClearable) {
                    Button(filter == 0 ? "Clear All" : "Clear These") { clear(items, on: device) }.opacity(device.featureTransportReady ? 1 : 0.55)
                }
                MoreMenu {
                    Toggle("Show \(device.name)'s Notifications Here", isOn: Binding(get: { here }, set: { show($0, device) }))
                    Button("Refresh") { desk.send("RequestNotifications", .string(device.id)) }
                }
            }
            HStack {
                Text(notices?.line ?? "").voice(.body, .dim)
                Spacer(minLength: 8)
                if here, !device.notifications.isEmpty {
                    Picker("Which", selection: $filter) { Text("All").tag(0); Text("Can reply").tag(1); Text("Other").tag(2) }.pickerStyle(.segmented).labelsHidden().fixedSize()
                }
            }
            ForEach(Grouped.by(items) { $0.shown.app }, id: \.title) { app in
                // One alone needs no heading: its row names the app.
                if app.rows.count > 1 {
                    HStack(spacing: 8) {
                        Text(app.title).voice(.strong).accessibilityAddTraits(.isHeader)
                        Text("\(app.rows.count)").voice(.small, .dim)
                        Spacer()
                        Button("Clear") { clear(app.rows, on: device) }.buttonStyle(.link).accessibilityLabel(named("Clear", app.title))
                    }
                    .padding(.top, 8).padding(.horizontal, 4)
                }
                ForEach(app.rows) { NotificationRow(item: $0, full: true).card(padding: 10) }
            }
            if items.isEmpty { nothing(device, notices, here) }
        }
    }

    @ViewBuilder private func nothing(_ device: Device, _ notices: Notices?, _ here: Bool) -> some View {
        if !here {
            Nothing(symbol: "bell", title: "Notifications from \(device.name) are off", words: "They stay on the device and are not shown on this Mac.", button: "Show Them Here") { show(true, device) }
        } else if filter == 0, let step = notices?.step {
            Nothing(symbol: "bell", title: step.title, words: step.detail, button: step.button) { Dialogs.fix(step, device.id) }
        } else if let words = notices?.empty.dropFirst(filter).first { Nothing(symbol: "bell", title: words.title, words: words.words) }
    }

    private func show(_ here: Bool, _ device: Device) { desk.send("SetShowNotifications", .string(device.id), .bool(here)) }

    private func clear(_ items: [DeviceNotification], on device: Device) {
        let ids = items.filter(\.isClearable).map(\.id)
        guard device.featureTransportReady else { return shell.say("This works again once \(device.name) is back.") }
        let act = {
            for id in ids { desk.send("DismissNotification", .string(device.id), .string(id)) }
            shell.say("Cleared \(ids.count) on \(device.name)")
        }
        if ids.count <= NotificationsPage.clearsWithoutAsking { return act() }
        Dialogs.ask(Question("Clear \(ids.count) notifications?", "They are cleared on \(device.name) too.", yes: "Clear"), then: act)
    }
}

/// One of them: read, answered or dismissed on the device.
struct NotificationRow: View {
    let item: DeviceNotification
    /// With its actions, as on the page.
    let full: Bool
    @State private var whole = false
    @State private var answering = false
    @State private var reply = ""
    @FocusState private var focus: Field?
    private enum Field { case row, reply }

    static func newest(_ device: Device) -> [DeviceNotification] { Array(device.notifications.prefix(3)) }

    var body: some View {
        HStack(alignment: .top, spacing: 12) {
            AppPicture(app: item.shown.app, icon: item.appIcon)
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 8) {
                    Text(item.shown.title).voice(.strong).lineLimit(1).layoutPriority(1)
                    Text([item.shown.app == item.shown.title ? "" : item.shown.app, item.shown.when].filter { !$0.isEmpty }.joined(separator: " · ")).voice(.small, .dim).lineLimit(1)
                }
                if !item.shown.words.isEmpty { Text(item.shown.words).voice(.body, .dim).lineLimit(whole ? nil : 2).fixedSize(horizontal: false, vertical: whole) }
                if full, !item.actions.isEmpty {
                    HStack(spacing: 8) {
                        ForEach(item.actions, id: \.self) { name in
                            Button(name) { reach { desk.send("TriggerNotificationAction", .string($0.id), .string(item.id), .string(name)) } }.lineLimit(1)
                        }
                    }
                    .padding(.top, 5)
                }
                if answering {
                    HStack(spacing: 8) {
                        TextField("Reply", text: $reply, prompt: Text("Reply to \(item.shown.title)")).labelsHidden().textFieldStyle(.roundedBorder).focused($focus, equals: .reply)
                            .onSubmit(send).onExitCommand { close() }
                        Button("Send", action: send).buttonStyle(.main)
                    }
                    .padding(.top, 5)
                }
            }
            Spacer(minLength: 0)
            if item.requestReplyId != nil { IconButton("Reply", "arrowshape.turn.up.left", said: named("Reply", item.shown.title), press: open) }
            if item.isClearable { IconButton("Dismiss", "xmark", said: named("Dismiss", item.shown.title), press: dismiss) }
        }
        .padding(.vertical, 6).contentShape(.rect).onTapGesture { whole.toggle() }
        .focusable().focused($focus, equals: .row)
        .onKeyPress(keys: [.delete, .deleteForward, .return, .space, "r", "e"]) { press in
            // The keys of its text field are the field's.
            guard focus == .row else { return .ignored }
            switch press.key {
            case .space: whole.toggle()
            case .return, "r": if item.requestReplyId == nil { return .ignored } else { open() }
            default: if item.isClearable { dismiss() } else { return .ignored }
            }
            return .handled
        }
        .accessibilityElement(children: .contain).accessibilityLabel("\(item.shown.app): \(item.shown.title). \(item.shown.words). \(item.shown.when)")
    }

    private func open() {
        answering = true
        focus = .reply
    }

    private func close() {
        (answering, reply, focus) = (false, "", .row)
    }

    private func send() {
        let words = reply.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !words.isEmpty, let id = item.requestReplyId else { return }
        reach { device in
            desk.send("ReplyNotification", .string(device.id), .string(id), .string(words))
            close()
        }
    }

    private func dismiss() { reach { desk.send("DismissNotification", .string($0.id), .string(item.id)) } }

    private func reach(_ act: (Device) -> Void) {
        guard let device = desk.current else { return }
        if device.featureTransportReady { act(device) } else { shell.say("This works again once \(device.name) is back.") }
    }
}
