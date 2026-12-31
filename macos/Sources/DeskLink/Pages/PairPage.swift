import AppKit
import DeskLinkModel
import SwiftUI

/// Pairing: scan the code, or pick a device that is near.
struct PairPage: View {
    let back: () -> Void
    @State private var code: Path?
    @State private var side = 1

    private var near: [Device] { desk.state.devices.filter { !$0.trusted } }

    var body: some View {
        ScrollView {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 64) { square; words.frame(width: 420) }.padding(48)
                VStack(spacing: 28) { square; words.frame(maxWidth: 460) }.padding(24)
            }
            .frame(maxWidth: .infinity)
        }
        .defaultScrollAnchor(.center)
        .onAppear {
            desk.send("StartQrPairing")
            desk.send("Discover")
        }
        .onDisappear { desk.send("CancelQrPairing") }
        .onChange(of: desk.state.pairingCode, initial: true) { _, now in
            // A code lasts a few minutes; the page always shows one that works.
            if let now { draw(now) } else if code != nil, shell.isVisible { desk.send("StartQrPairing") }
        }
        // A window that is hidden shows nobody a code: there is none meanwhile.
        .onReceive(NotificationCenter.default.publisher(for: NSWindow.didChangeOcclusionStateNotification)) { news in
            guard let window = news.object as? NSWindow, window === shell.window else { return }
            if !window.isVisible { desk.send("CancelQrPairing") } else if desk.state.pairingCode == nil { desk.send("StartQrPairing") }
        }
    }

    /// Dark on white in every look: that is what cameras read best.
    private var square: some View {
        VStack(spacing: 12) {
            ZStack {
                RoundedRectangle(cornerRadius: 22).fill(.white).overlay(RoundedRectangle(cornerRadius: 22).strokeBorder(Color.dl(.cardLine)))
                if let code, desk.state.pairingCode != nil {
                    code.applying(CGAffineTransform(scaleX: 256 / CGFloat(side), y: 256 / CGFloat(side))).fill(Color(hex: "#10122E"), style: FillStyle(antialiased: false)).frame(width: 256, height: 256)
                } else { ProgressView() }
            }
            .frame(width: 300, height: 300).accessibilityElement().accessibilityLabel("A pairing code to scan with your phone or tablet")
            Text("Same Wi-Fi. Nothing leaves your network.").voice(.small, .dim)
        }
    }

    private var words: some View {
        VStack(alignment: .leading, spacing: 16) {
            (Text("Scan this with ").font(Voice.serif(44)) + Text("your phone.").font(Voice.serif(44, italic: true)).foregroundStyle(Color.dl(.accent)))
                .foregroundStyle(Color.dl(.text)).fixedSize(horizontal: false, vertical: true).accessibilityAddTraits(.isHeader)
            Text("Open DeskLink on your phone or tablet, tap Pair, then Scan the code. Pairing finishes by itself.").voice(.body, .dim).fixedSize(horizontal: false, vertical: true)
            // Without the local network nothing here can work.
            ForEach(desk.state.needs.filter { ["mac-network", "firewall"].contains($0.id) }) { NeedCard(need: $0) }
            HStack(spacing: 10) {
                Text("Or pick one that is near").voice(.strong)
                ProgressView().controlSize(.small)
            }
            .padding(.top, 8)
            if near.isEmpty { Text("Looking for devices on this network with DeskLink open.").voice(.body, .dim) }
            ForEach(near) { device in
                HStack(spacing: 12) {
                    DeviceArt(kind: device.deviceType).frame(width: 30, height: 30)
                    VStack(alignment: .leading) {
                        Text(device.name).voice(.strong).lineLimit(1)
                        Text(device.shown.detail).voice(.small, .dim)
                    }
                    Spacer(minLength: 8)
                    Button("Pair") { desk.send("RequestPair", .string(device.id)) }.accessibilityLabel(named("Pair", device.name))
                }
                .card(padding: 12, radius: 12)
            }
            Button("Back", action: back).keyboardShortcut(.cancelAction)
        }
    }

    private func draw(_ text: String) {
        guard let qr = desk.attempt({ try desk.ask(QRCode.self, "qr", .string(text)) }), qr.side > 0 else { return }
        side = qr.side
        code = Path { path in
            for (at, dark) in qr.dark.utf8.enumerated() where dark == UInt8(ascii: "1") {
                path.addRect(CGRect(x: at % qr.side, y: at / qr.side, width: 1, height: 1))
            }
        }
    }
}
