import AppKit
import DeskLinkModel
import SwiftUI

/// The people in the device's phone book, and calls through the phone.
struct ContactsPage: View {
    /// What the page is asked to show, besides a contact's uid.
    static let dialPad = "dial pad"
    var body: some View { if let device = desk.current { People(device: device).id(device.id) } }
}

private struct People: View {
    let device: Device
    @State private var list: ContactList?
    @State private var words = ""
    @State private var opened: String?
    @State private var contact: Contact?
    /// How often it had answered when it was asked; nil: nothing is being asked.
    @State private var asking: Int?
    @State private var pad = false
    @FocusState private var searches: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            PageHead(title: "Contacts") {
                if asking != nil { ProgressView().controlSize(.small) }
                Text(asking != nil ? "Asking the device…" : list?.line ?? "").voice(.small, .dim)
                IconButton(list?.noRefresh ?? "Refresh from the Device", "arrow.clockwise", said: "Refresh from the device", press: ask).opacity(list?.noRefresh == nil ? 1 : 0.55)
                Button("Dial Pad", systemImage: "circle.grid.3x3") { pad = true }.popover(isPresented: $pad) { DialPad(device: device.id) { pad = false }.worn() }
            }
            if let list { if list.total == 0 { none(list) } else { panes(list) } } else { ProgressView().controlSize(.small).frame(maxWidth: .infinity, maxHeight: .infinity) }
        }
        .padding(.horizontal, 36).padding(.top, 20).padding(.bottom, 24).frame(maxWidth: 1080, maxHeight: .infinity, alignment: .top)
        .onChange(of: shell.thing, initial: true) { take() }
        // What the list depends on: another answer of the device, whether it is there, and what is searched.
        .task(id: "\(device.name)|\(device.contactsMark ?? "")|\(device.featureTransportReady)|\(device.needs.count)|\(words)") {
            do {
                let read = try await desk.later(ContactList.self, "contacts", [.string(device.id), .string(words)])
                if Task.isCancelled { return }
                list = read
                if let before = asking, read.answers != before { asking = nil }
                show(opened)
            } catch { if !Task.isCancelled { shell.say(error) } }
        }
    }

    private func take() {
        guard let thing = shell.thing else { return }
        shell.thing = nil
        if thing == ContactsPage.dialPad { pad = true } else { show(thing) }
    }

    private func show(_ uid: String?) {
        // `null`: the contact is no longer in the phone's book.
        contact = uid.flatMap { try? desk.maybe(Contact.self, "contact", [.string(device.id), .string($0)]) }
        opened = contact == nil ? nil : uid
    }

    @ViewBuilder private func none(_ list: ContactList) -> some View {
        if asking != nil { Nothing(symbol: "person.crop.circle", title: "Asking for contacts…", words: "\(device.name) sends them when it allows it.") }
        else if let step = list.step { Nothing(symbol: "person.crop.circle", title: step.title, words: step.detail, button: step.button) { Dialogs.fix(step, device.id) } }
        else { Nothing(symbol: "person.crop.circle", title: "No contacts yet", words: list.empty, button: list.noRefresh == nil ? "Ask the device" : nil, press: ask) }
    }

    private func panes(_ list: ContactList) -> some View {
        HStack(alignment: .top, spacing: 24) {
            VStack(spacing: 10) {
                TextField("Search contacts", text: $words, prompt: Text(list.total == 1 ? "Search 1 contact" : "Search \(list.total) contacts")).labelsHidden().textFieldStyle(.roundedBorder).focused($searches)
                    .onSubmit { show(list.rows.first?.id) }.onExitCommand { words = "" }
                if list.rows.isEmpty {
                    Nothing(symbol: "magnifyingglass", title: "Nothing matches “\(words.trimmingCharacters(in: .whitespaces))”", words: "Try another name or number.", button: "Clear search") {
                        words = ""
                        searches = true
                    }
                    Spacer()
                } else {
                    List(selection: Binding(get: { opened }, set: { show($0) })) {
                        ForEach(list.rows) { row in
                            PersonRow(row: row, device: device.id).tag(row.id).listRowSeparator(.hidden)
                                .contextMenu {
                                    if let number = row.number {
                                        Button("Call on Phone") { act("dial", number) }
                                        Button("Message") { act("write_to", number) }
                                        Button("Copy Number") { Pasteboard.copy(number) }
                                    }
                                }
                        }
                    }
                    .scrollContentBackground(.hidden)
                }
            }
            .frame(width: 320)
            if let contact { ScrollView { person(contact) } } else {
                Nothing(symbol: "person.crop.circle", title: "No contact chosen", words: "Choose one in the list to see its numbers and call or message from here.")
            }
        }
    }

    private func person(_ contact: Contact) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 18) {
                Face(face: contact.picture, device: device.id, side: 84)
                VStack(alignment: .leading, spacing: 2) {
                    (Text(contact.title).font(Voice.serif(38)) + Text(contact.titleAccent).font(Voice.serif(38, italic: true)).foregroundStyle(Color.dl(.accent))).foregroundStyle(Color.dl(.text)).textSelection(.enabled)
                        .accessibilityAddTraits(.isHeader)
                    if let org = contact.org { Text(org).voice(.body, .dim) }
                }
            }
            if let first = contact.phones.first?.number {
                HStack(spacing: 8) {
                    Button { act("dial", first) } label: { Label("Call on phone", systemImage: "phone") }.buttonStyle(.main)
                    Button("Message", systemImage: "message") { act("write_to", first) }
                    Button("Copy Number", systemImage: "doc.on.doc") { Pasteboard.copy(first) }
                }
                .opacity(list?.noCall == nil ? 1 : 0.7)
                if let why = list?.noCall { Text(why).voice(.small, .dim) }
            }
            if !contact.phones.isEmpty || !contact.emails.isEmpty {
                VStack(spacing: 0) {
                    ForEach(contact.phones, id: \.self) { field($0.kind, $0.number, several: contact.phones.count > 1) }
                    ForEach(contact.emails, id: \.self) { field("Email", $0, several: false) }
                }
                .card(padding: 8)
            }
            if let note = contact.note {
                VStack(alignment: .leading, spacing: 4) {
                    Text("Note").voice(.strong).accessibilityAddTraits(.isHeader)
                    Text(note).textSelection(.enabled)
                }
                .frame(maxWidth: .infinity, alignment: .leading).card()
            }
        }
        .padding(.trailing, 12)
    }

    private func field(_ kind: String, _ value: String, several: Bool) -> some View {
        HStack(spacing: 4) {
            Text(kind).voice(.small, .dim).frame(width: 88, alignment: .leading)
            // A number reads from the left in every language.
            Text(value).textSelection(.enabled).lineLimit(1).truncationMode(.middle).environment(\.layoutDirection, .leftToRight)
            Spacer(minLength: 4)
            if several {
                IconButton("Call \(value)", "phone") { act("dial", value) }
                IconButton("Message \(value)", "message") { act("write_to", value) }
            }
            IconButton(kind == "Email" ? "Copy Address" : "Copy Number", "doc.on.doc") { Pasteboard.copy(value) }
        }
        .padding(.horizontal, 8).frame(minHeight: 40)
    }

    private func act(_ call: String, _ number: String) {
        if let why = list?.noCall { shell.say(why) } else { After.run(call, [.string(device.id), .string(number)]) }
    }

    private func ask() {
        guard asking == nil, let list else { return }
        if let why = list.noRefresh { return shell.say(why) }
        let before = list.answers
        asking = before
        desk.send("RequestContacts", .string(device.id))
        Task {
            try? await Task.sleep(for: .seconds(10))
            guard asking == before else { return }
            asking = nil
            shell.say("\(device.name) did not answer. Contacts may be off on it.")
        }
    }
}

private struct PersonRow: View {
    let row: ContactRow, device: String
    var body: some View {
        HStack(spacing: 10) {
            Text(row.letter ?? "").font(Voice.serif(22, italic: true)).foregroundStyle(Color.dl(.accent)).frame(width: 18).accessibilityHidden(true)
            Face(face: row.picture, device: device, side: 34)
            VStack(alignment: .leading, spacing: 0) {
                Text(row.name).fontWeight(.medium).lineLimit(1)
                if let under = row.under { Text(under).font(.callout).opacity(0.75).lineLimit(1) }
            }
        }
        .padding(.vertical, 2).accessibilityElement(children: .ignore).accessibilityLabel(row.spoken)
    }
}

/// A person: the photo from the phone, or the initials.
private struct Face: View {
    let face: ContactFace, device: String, side: CGFloat
    @State private var photo: NSImage?
    private static let colours = ["#266741", "#39588A", "#7D415F", "#644A80", "#784E14", "#525864"]

    var body: some View {
        ZStack {
            Circle().fill(face.initials == nil ? Color.dl(.raisedOver) : Color(hex: Face.colours[abs(face.slot) % Face.colours.count]))
            if let photo { Image(nsImage: photo).resizable().scaledToFill() }
            else if let letters = face.initials { Text(letters).font(.system(size: side * 0.38, weight: .medium)).foregroundStyle(.white) }
            else { Image(systemName: "person").font(.system(size: side * 0.4)).foregroundStyle(Color.dl(.dim)) }
        }
        .frame(width: side, height: side).clipShape(.circle).accessibilityHidden(true)
        .task(id: face) {
            photo = nil
            guard face.photo else { return }
            let read = await Pictures.ask("contact_photo", [.string(device), .string(face.uid)], "contact \(device) \(face.uid)")
            if !Task.isCancelled { photo = read }
        }
    }
}

/// A number to call through the phone, typed or pressed.
private struct DialPad: View {
    let device: String
    let done: () -> Void
    @State private var typed = ""
    @State private var offer: DialPadOffer?
    @FocusState private var types: Bool
    private static let longest = 32

    private var number: String { typed.trimmingCharacters(in: .whitespaces) }
    private var found: [DialMatch] { offer?.found.filter { $0.number != number } ?? [] }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            TextField("Number or contact name", text: $typed, prompt: Text("Number or name")).labelsHidden().textFieldStyle(.roundedBorder).font(.title3).focused($types).onSubmit { go(typed) }
            ForEach(found, id: \.self) { match in
                Button { typed = match.number } label: {
                    HStack {
                        Text(match.name).fontWeight(.medium).lineLimit(1)
                        Spacer()
                        Text(match.number).voice(.small, .dim)
                    }
                }
                .buttonStyle(.quiet)
            }
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8), count: 3), spacing: 8) {
                ForEach("123456789*0#".map(String.init), id: \.self) { key in
                    let code = key == "*" || key == "#"
                    Button { if code { shell.say("Codes cannot be dialled from the Mac") } else if typed.count < DialPad.longest { typed += key } } label: {
                        Text(key).font(.title2).frame(maxWidth: .infinity, minHeight: 36)
                    }
                    .buttonStyle(.bordered).opacity(code ? 0.45 : 1)
                }
            }
            Button { go(typed) } label: { Label("Call", systemImage: "phone").frame(maxWidth: .infinity) }.buttonStyle(.main).disabled(number.isEmpty)
            if number.isEmpty, let recent = offer?.recent, !recent.isEmpty {
                HStack {
                    Text("Recent").voice(.strong)
                    Spacer()
                    Button("Clear") {
                        desk.attempt { try desk.call("dial_forget", .string(device)) }
                        look()
                    }
                    .buttonStyle(.link).accessibilityLabel("Clear recent numbers")
                }
                ForEach(recent, id: \.self) { number in
                    Button { go(number) } label: { Label(number, systemImage: "clock.arrow.circlepath").frame(maxWidth: .infinity, alignment: .leading) }.buttonStyle(.quiet)
                }
            }
        }
        .padding(16).frame(width: 280)
        .onAppear { types = true }
        .onChange(of: typed, initial: true) {
            if typed.count > DialPad.longest { typed = String(typed.prefix(DialPad.longest)) }
            look()
        }
    }

    private func look() { offer = desk.attempt { try desk.ask(DialPadOffer.self, "dial_pad", [.string(device), .string(number)]) } }

    private func go(_ what: String) {
        let number = what.trimmingCharacters(in: .whitespaces)
        // A name: the first who has it is filled in, to be looked at before it rings.
        if !number.contains(where: { $0.isASCII && $0.isNumber }), let match = found.first { return typed = match.number }
        if number.isEmpty { return }
        done()
        After.run("dial_typed", [.string(device), .string(number)])
    }
}
