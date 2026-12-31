import DeskLinkModel
import SwiftUI

/// The first thing anybody sees: what this is, in one look and one sentence, and the one thing to do.
struct WelcomePage: View {
    var body: some View {
        GeometryReader { room in
            HStack(spacing: 24) {
                VStack(alignment: .leading, spacing: 18) {
                    (Text("Your phone,\n").font(Voice.serif(64)) + Text("on your desk.").font(Voice.serif(64, italic: true)).foregroundStyle(Color.dl(.accent)))
                        .foregroundStyle(Color.dl(.text)).accessibilityAddTraits(.isHeader)
                    Text("Files, clipboard, screen and terminals, between your devices. Private, on your Wi-Fi.")
                        .font(.title3).foregroundStyle(Color.dl(.dim)).frame(maxWidth: 420, alignment: .leading)
                    HStack(spacing: 10) {
                        Button("Pair a device") { shell.openPairing() }.buttonStyle(.main).keyboardShortcut(.defaultAction)
                        Button("Get the Android app") { Files.open("https://github.com/derpx06/DeskLink/releases") }
                    }
                    .controlSize(.large).padding(.top, 8)
                }
                .padding(.leading, 56).frame(maxWidth: .infinity, alignment: .leading)
                if room.size.width > 900 { LinkScene().frame(maxWidth: 480).padding(.trailing, 24) }
            }
            .frame(maxHeight: .infinity)
        }
        .overlay(alignment: .bottomLeading) { IconButton("Settings", "gearshape") { shell.open(.settings) }.padding(18) }
    }
}

/// A computer and a phone with the same picture on both: what DeskLink is.
private struct LinkScene: View {
    @Environment(\.accessibilityReduceMotion) private var still
    @State private var came = false

    var body: some View {
        GeometryReader { room in
            let one = room.size.width / 600
            ZStack(alignment: .topLeading) {
                laptop
                phone.offset(x: 26, y: 122).offset(x: came ? 0 : -60, y: came ? 0 : 40).opacity(came ? 1 : 0)
                file.offset(x: 150, y: 172).offset(x: came ? 0 : -90, y: came ? 0 : 30).opacity(came ? 1 : 0)
            }
            .frame(width: 600, height: 440, alignment: .topLeading).scaleEffect(one, anchor: .topLeading)
        }
        .aspectRatio(600 / 440, contentMode: .fit).accessibilityHidden(true)
        .onAppear { if still { came = true } else { withAnimation(.easeOut(duration: 0.9)) { came = true } } }
    }

    private func block(_ x: CGFloat, _ y: CGFloat, _ wide: CGFloat, _ high: CGFloat, _ round: CGFloat, _ fill: some ShapeStyle) -> some View {
        RoundedRectangle(cornerRadius: round).fill(fill).frame(width: wide, height: high).offset(x: x, y: y)
    }

    private var laptop: some View {
        ZStack(alignment: .topLeading) {
            let soft = Color(hex: "#1F3B47D1")
            block(96, 44, 464, 296, 18, Color(hex: "#10122E"))
            block(106, 54, 444, 276, 10, LinearGradient(colors: [Color(hex: "#8C97FF"), Color(hex: "#4A55DB"), Color(hex: "#2A33A8")], startPoint: .topLeading, endPoint: .bottomTrailing))
            block(56, 340, 544, 18, 9, Color.dl(.raisedOver))
            block(286, 84, 224, 216, 12, Color(hex: "#F2FFFFFF"))
            block(302, 104, 72, 6, 3, Color(hex: "#3B47D1"))
            block(302, 126, 192, 64, 8, soft)
            block(302, 200, 92, 84, 8, soft)
            block(402, 200, 92, 84, 8, soft)
        }
    }

    private var phone: some View {
        ZStack(alignment: .topLeading) {
            let soft = Color(hex: "#263B47D1")
            block(0, 0, 150, 304, 28, Color(hex: "#10122E"))
            block(6, 6, 138, 292, 22, Color(hex: "#F7F5F2"))
            block(20, 30, 48, 6, 3, Color(hex: "#3B47D1"))
            block(20, 50, 110, 58, 10, soft)
            block(20, 116, 51, 66, 10, soft)
            block(79, 116, 51, 66, 10, soft)
            block(20, 190, 110, 40, 10, soft)
            block(20, 238, 110, 40, 10, soft)
        }
    }

    private var file: some View {
        HStack(spacing: 10) {
            Image(systemName: "photo").font(.system(size: 14)).foregroundStyle(.white).frame(width: 28, height: 28).background(Color(hex: "#3B47D1"), in: .rect(cornerRadius: 8))
            VStack(alignment: .leading, spacing: 5) {
                Capsule().fill(Color(hex: "#8C867D")).frame(width: 44, height: 5)
                Capsule().fill(Color(hex: "#E8E4DD")).frame(width: 30, height: 5)
            }
        }
        .frame(width: 116, height: 52).background(.white, in: .rect(cornerRadius: 14)).shadow(color: .black.opacity(0.25), radius: 10, y: 5)
    }
}
