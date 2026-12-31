import DeskLinkModel
import SwiftUI

/// "Find anything": pages, settings, notes, files, people and what can be done, by their words.
struct FindPanel: View {
    @State private var words = ""
    @State private var found: Found?
    @State private var chosen = 0
    @FocusState private var types: Bool

    var body: some View {
        ZStack(alignment: .top) {
            Color.black.opacity(0.28).ignoresSafeArea().onTapGesture(perform: shut).accessibilityHidden(true)
            VStack(spacing: 0) {
                HStack(spacing: 10) {
                    Image(systemName: "magnifyingglass").foregroundStyle(Color.dl(.hint)).accessibilityHidden(true)
                    TextField("Find anything", text: $words, prompt: Text("Find anything")).labelsHidden().textFieldStyle(.plain).font(.title3).focused($types)
                        .onSubmit(choose).onExitCommand(perform: shut)
                        .onKeyPress(keys: [.upArrow, .downArrow, .pageUp, .pageDown]) { press in
                            switch press.key {
                            case .upArrow: move(by: -1)
                            case .downArrow: move(by: 1)
                            case .pageUp: move(by: -6)
                            default: move(by: 6)
                            }
                            return .handled
                        }
                    Text(found?.scope ?? "").voice(.small, .dim)
                }
                .padding(14)
                Divider()
                if let nothing = found?.nothing, nothing.count == 2 { Nothing(symbol: "magnifyingglass", title: nothing[0], words: nothing[1]).padding(.horizontal, 20) } else { results }
                Divider()
                HStack {
                    Text("↑ ↓ to move  ·  Return to open  ·  Esc to close")
                    Spacer()
                    Text(found?.count ?? "")
                }
                .voice(.small, .dim).padding(.horizontal, 14).padding(.vertical, 8).accessibilityHidden(true)
            }
            .background(Color.dl(.card), in: .rect(cornerRadius: 16)).overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(Color.dl(.cardLine)))
            .clipShape(.rect(cornerRadius: 16)).shadow(color: .black.opacity(0.3), radius: 24, y: 10).frame(maxWidth: 640).padding(.horizontal, 24).padding(.top, 48)
        }
        .accessibilityAddTraits(.isModal)
        .onAppear {
            guard desk.attempt({ try desk.call("find_open", JSON(desk.current?.id)) }) != nil else { return shell.finding = false }
            types = true
            fill()
        }
        .onChange(of: words) { fill() }
        .onDisappear { desk.attempt { try desk.call("find_close") } }
    }

    private var results: some View {
        ScrollViewReader { place in
            ScrollView {
                VStack(alignment: .leading, spacing: 1) {
                    ForEach(found?.groups ?? [], id: \.title) { group in
                        Text(group.title).font(.callout.weight(.semibold)).foregroundStyle(Color.dl(.dim)).padding(.horizontal, 9).padding(.top, 10).padding(.bottom, 3)
                        ForEach(group.rows) { row($0) }
                    }
                }
                .padding(8)
            }
            .frame(maxHeight: 440).onChange(of: chosen) { if let row = found?.rows[safe: chosen] { place.scrollTo(row.id) } }
        }
    }

    private func row(_ row: FoundRow) -> some View {
        let on = found?.rows[safe: chosen]?.at == row.at
        return Button { choose(row) } label: {
            HStack(spacing: 12) {
                Image(systemName: drawing(row.icon)).foregroundStyle(Color.dl(row.blocked ? .hint : row.action ? .accent : .dim)).frame(width: 32, height: 32)
                    .background(Color.dl(row.action && !row.blocked ? .accentSoft : .ground), in: .rect(cornerRadius: 9)).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 0) {
                    said(row.title).lineLimit(1).opacity(row.blocked ? 0.7 : 1)
                    if !row.line.isEmpty { said(row.line).font(.callout).foregroundStyle(Color.dl(.dim)).lineLimit(1) }
                }
                Spacer(minLength: 8)
                if let keys = row.keys { Text(keys).voice(.small, .dim) }
                if on { Image(systemName: "return").foregroundStyle(Color.dl(.accent)).accessibilityHidden(true) }
            }
        }
        .buttonStyle(.quiet(radius: 9, padding: 7)).background(on ? Color.dl(.accentSoft) : .clear, in: .rect(cornerRadius: 9)).accessibilityAddTraits(on ? .isSelected : [])
    }

    private func said(_ parts: [FoundPart]) -> Text {
        parts.reduce(Text("")) { $0 + ($1.hit ? Text($1.text).fontWeight(.semibold).foregroundStyle(Color.dl(.accent)) : Text($1.text)) }
    }

    private func fill() {
        found = desk.attempt { try desk.ask(Found.self, "find", .string(words)) }
        chosen = 0
        // The keyboard stays in the field, so VoiceOver would not hear of the list.
        speak([found?.count, spoken(found?.rows.first)])
    }

    private func move(by: Int) {
        guard let count = found?.rows.count, count > 0 else { return }
        chosen = min(max(chosen + by, 0), count - 1)
        speak([spoken(found?.rows[safe: chosen])])
    }

    private func spoken(_ row: FoundRow?) -> String? {
        row.map { [$0.title.map(\.text).joined(), $0.line.map(\.text).joined(), $0.keys ?? ""].filter { !$0.isEmpty }.joined(separator: ", ") }
    }
    private func speak(_ words: [String?]) { AccessibilityNotification.Announcement(words.compactMap { $0 }.joined(separator: ". ")).post() }

    private func shut() { shell.finding = false }
    private func choose() { if let row = found?.rows[safe: chosen] { choose(row) } }
    private func choose(_ row: FoundRow) {
        guard let opening = found?.opening else { return }
        // Before the panel goes: closing it ends the opening the row belongs to.
        After.run("find_choose", [.int(opening), .int(row.at)])
        shut()
    }
}
