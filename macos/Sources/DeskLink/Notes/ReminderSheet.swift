import DeskLinkModel
import SwiftUI

/// When a note is to be remembered, or the meeting it is about.
struct ReminderSheet: View {
    let note: String, form: ReminderForm
    @State private var meeting: Bool
    @State private var at: Date
    @State private var about: String
    @State private var often: String
    @State private var place: String
    @State private var length: Int
    @State private var leads: [Int]
    @State private var problem: String?
    @Environment(\.dismiss) private var dismiss

    init(note: String, form: ReminderForm) {
        (self.note, self.form) = (note, form)
        let now = form.reminder
        _meeting = State(initialValue: now.kind == "meeting")
        _at = State(initialValue: Date(timeIntervalSince1970: TimeInterval(now.at)))
        _about = State(initialValue: now.text)
        _often = State(initialValue: now.repeat)
        _place = State(initialValue: now.place)
        _length = State(initialValue: form.lengths.contains(now.minutes ?? 0) ? now.minutes ?? 0 : form.lengths.first ?? 0)
        _leads = State(initialValue: now.lead)
    }

    var body: some View {
        SheetFrame(title: form.isSet ? "Reminder" : "Remind me", width: 460) {
            Picker("Kind", selection: $meeting) { Text("Reminder").tag(false); Text("Meeting").tag(true) }.pickerStyle(.segmented).labelsHidden().fixedSize()
            HStack {
                Button("In an Hour") { at = .now.addingTimeInterval(3600) }
                if Calendar.current.component(.hour, from: .now) < 17, let evening = Calendar.current.date(bySettingHour: 18, minute: 0, second: 0, of: .now) { Button("This Evening") { at = evening } }
                if let tomorrow = form.tomorrow { Button("Tomorrow") { at = Date(timeIntervalSince1970: TimeInterval(tomorrow)) } }
            }
            Form {
                DatePicker("When", selection: $at, in: Calendar.current.startOfDay(for: .now)..., displayedComponents: [.date, .hourAndMinute])
                TextField("About", text: $about, prompt: Text("The note's title"))
                Picker("Repeat", selection: $often) { ForEach(form.repeats, id: \.key) { Text($0.words).tag($0.key) } }
                if meeting {
                    TextField("Place or link", text: $place)
                    Picker("Length", selection: $length) { ForEach(form.lengths, id: \.self) { Text($0 == 0 ? "No end" : "\($0) minutes").tag($0) } }
                    Section("Tell me (up to two)") {
                        ForEach(form.leads, id: \.self) { lead in Toggle(lead.words, isOn: Binding(get: { leads.contains(lead.minutes) }, set: { pick(lead.minutes, $0) })) }
                    }
                }
            }
            if let problem { Text(problem).voice(.small, .bad).fixedSize(horizontal: false, vertical: true) }
        } buttons: {
            if form.isSet {
                Button("Remove") {
                    if NoteDoing.run("forget", .string(note)) != nil { done() }
                }
            }
            Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
            Button(form.isSet ? "Save" : "Set reminder", action: set).buttonStyle(.main).keyboardShortcut(.defaultAction)
        }
    }

    /// The oldest choice makes room for a third.
    private func pick(_ minutes: Int, _ on: Bool) {
        leads.removeAll { $0 == minutes }
        if on { leads = (leads + [minutes]).suffix(2) }
    }

    private func set() {
        let reminder: JSON = [
            "kind": meeting ? "meeting" : "reminder", "text": .string(String(about.trimmingCharacters(in: .whitespaces).prefix(200))), "at": .int(Int(at.timeIntervalSince1970)), "repeat": .string(often),
            "lead": .array(meeting ? leads.map(JSON.int) : []), "minutes": meeting && length > 0 ? .int(length) : .null, "place": .string(meeting ? String(place.trimmingCharacters(in: .whitespaces).prefix(300)) : ""),
            "notified": 0, "snooze": .null,
        ]
        // It stays open, with the reason, when the engine refuses it.
        do { try desk.call("note_do", ["remind": [.string(note), reminder]]) } catch { return problem = (error as? EngineError)?.words ?? error.localizedDescription }
        done()
    }

    private func done() {
        desk.look()
        NotePad.shared.look()
        dismiss()
    }
}
