//! RTP and socket tuning on a `webrtcbin`: the jitter buffer, immediate RTCP
//! feedback, retransmission per media section, stats, the ICE socket's
//! receive buffer, and which media an SSRC belongs to.
//!
//! Sibling edges: none.

use super::*;

pub(super) const JITTER_BUFFER_PROPERTY: &str = "latency";

/// Milliseconds of jitter buffering, against a 200ms default.
///
/// Both peers are on the same LAN and the session is interactive — a mirror you
/// are clicking on — so smoothing for hundreds of milliseconds of reordering
/// buys nothing and costs everything. 40ms still absorbs ordinary WiFi jitter.
///
/// The sink renders without clock sync (`attach_incoming_video`): measured on
/// a phone mirror, clock sync let the display fall 3–5 s behind as the phone's
/// timestamps drifted, so this buffer is the only smoothing left.
pub(super) const JITTER_BUFFER_LATENCY_MS: u32 = 40;

/// Floor for the regular RTCP interval of each RTP session.
///
/// GStreamer follows RFC 4585 strictly: one *early* RTCP packet per regular
/// interval, everything else waits for the next regular report — and with the
/// default bandwidth-derived interval that wait was seconds. Measured on a
/// phone mirror: retransmission requests "not sent early, sending with next
/// regular RTCP", 95 of them expiring unanswered, and 3–5 s freezes because
/// the keyframe request queued behind them too. libwebrtc sends NACK/PLI
/// immediately; a 20 ms floor gets within one frame of that.
const RTCP_MIN_INTERVAL_NS: u64 = 20_000_000;
/// RTCP budget in bytes per second, so the bandwidth rule does not stretch the
/// interval back out. It is a ceiling, not traffic: at 8 kB/s compound reports
/// carrying feedback still came out at a 280 ms interval, with early NACKs
/// refused inside it. Real use stays a few percent of the video stream.
const RTCP_BYTES_PER_SECOND: f64 = 64_000.0;

/// Makes every RTP session `webrtcbin` creates send feedback promptly.
/// Sessions only exist after negotiation, so this hooks their first SSRC.
pub(super) fn enable_immediate_rtcp_feedback(webrtcbin: &gst::Element) {
    let Some(rtpbin) = webrtcbin
        .downcast_ref::<gst::Bin>()
        .and_then(|bin| bin.by_name("rtpbin"))
    else {
        debug_log!("[DeskLink] webrtcbin has no rtpbin; RTCP feedback keeps its default timing");
        return;
    };
    rtpbin.connect("on-new-ssrc", false, |values| {
        let rtpbin = values[0].get::<gst::Element>().ok()?;
        let session_id = values[1].get::<u32>().ok()?;
        let session = rtpbin.emit_by_name::<Option<gst::Element>>("get-session", &[&session_id])?;
        if session.has_property("rtcp-min-interval", None) {
            session.set_property("rtcp-min-interval", RTCP_MIN_INTERVAL_NS);
        }
        if session.has_property("rtcp-fraction", None) {
            session.set_property("rtcp-fraction", RTCP_BYTES_PER_SECOND);
        }
        None
    });
}

/// NACKs the phone's video, which `webrtcbin` left un-NACKed.
///
/// `webrtcbin` (1.28 and main, `jitter_buffer_set_retransmission`) sets a new
/// jitterbuffer's `do-retransmission` by walking *every* SSRC the remote
/// description listed in the bundle, applying each one's transceiver `do-nack`
/// without comparing SSRCs: the last listed wins. The phone lists video, then
/// audio, so its video took audio's `false`. Measured live: lost 489, nack 0,
/// every loss a PLI and a keyframe (a ~2 s freeze per burst). This handler runs
/// after `webrtcbin`'s and decides from the SSRC's own m-section instead.
///
/// It also turns off `rtx-next-seqnum`, for every jitterbuffer. With it on, the
/// jitterbuffer guesses when the *next* packet is due (one frame interval after
/// the last) and, when it is not there 40 ms later, NACKs it and declares it
/// lost. The phone sends frames only when the picture changes (a still screen is
/// five refinement frames 100 ms apart, then silence), so every pause was
/// reported as a lost packet the phone had never sent: the depayloader turned it
/// into a missing-data gap, the decoder asked for a keyframe and dropped every
/// frame until one came, and the late "lost" packet was thrown away when it did
/// arrive. Measured (F24): pli 0 -> 117 with lost 0, ~1.4 keyframes a second on
/// a still screen, and each scroll starting behind a keyframe that held the
/// phone's pacer for 0.5-1.9 s. A packet really missing is still seen as a gap
/// by the next one to arrive, NACKed, and if it does not come back in time the
/// decoder asks for a keyframe as before.
pub(super) fn retransmit_by_media_section(webrtcbin: &gst::Element) {
    let Some(rtpbin) = webrtcbin
        .downcast_ref::<gst::Bin>()
        .and_then(|bin| bin.by_name("rtpbin"))
    else {
        return;
    };
    let webrtcbin = webrtcbin.downgrade();
    rtpbin.connect("new-jitterbuffer", false, move |values| {
        let jitterbuffer = values[1].get::<gst::Element>().ok()?;
        if jitterbuffer.has_property("rtx-next-seqnum", None) {
            jitterbuffer.set_property("rtx-next-seqnum", false);
        }
        let ssrc = values[3].get::<u32>().ok()?;
        let sdp = webrtcbin
            .upgrade()?
            .property::<Option<gst_webrtc::WebRTCSessionDescription>>("remote-description")?
            .sdp()
            .as_text()
            .ok()?;
        if let Some(kind) = media_kind_of_ssrc(&sdp, ssrc) {
            wait_for_repairs(&jitterbuffer, kind == "video");
            return None;
        }
        // A computer lists the SSRC of neither its picture ([`without_video_ssrcs`]) nor its sound: the first packet says
        // which it is. Sound made to wait like a picture stopped for 300 ms at every lost packet.
        let sdp = sdp.to_string();
        let is_picture = move |packet: &gst::BufferRef| {
            let mut head = [0u8; 2];
            packet.copy_to_slice(0, &mut head).ok()?;
            Some(media_kind_of_payload(&sdp, head[1] & 0x7f)? == "video")
        };
        let buffer = jitterbuffer.downgrade();
        let kinds = gst::PadProbeType::BUFFER | gst::PadProbeType::BUFFER_LIST;
        jitterbuffer
            .static_pad("sink")?
            .add_probe(kinds, move |_, info| {
                let picture = match &info.data {
                    Some(gst::PadProbeData::Buffer(packet)) => is_picture(packet),
                    Some(gst::PadProbeData::BufferList(list)) => list.get(0).and_then(&is_picture),
                    _ => None,
                };
                if let (Some(picture), Some(buffer)) = (picture, buffer.upgrade()) {
                    wait_for_repairs(&buffer, picture);
                }
                gst::PadProbeReturn::Remove
            });
        None
    });
}

fn wait_for_repairs(jitterbuffer: &gst::Element, picture: bool) {
    if jitterbuffer.has_property("do-retransmission", None) {
        jitterbuffer.set_property("do-retransmission", picture);
    }
    if picture {
        jitterbuffer.set_property(JITTER_BUFFER_PROPERTY, REPAIR_WAIT_MS);
        // Else the very first packet waits that long too, and with it the first picture.
        jitterbuffer.set_property("faststart-min-packets", 3u32);
    }
}

/// How long a picture waits for a lost packet to be sent again. Packets in order never wait: only one that is missing
/// holds those behind it, and a picture without it is broken anyway. The alternative, a new full picture, costs a
/// round trip and many times the packets; at 40 ms every loss on a line 30 ms or more away became one.
const REPAIR_WAIT_MS: u32 = 300;

/// webrtcbin's stats, waiting at most [`STATS_WAIT`].
pub(super) fn webrtcbin_stats(webrtcbin: &gst::Element) -> Option<Vec<gst::Structure>> {
    let (sender, receiver) = mpsc::channel();
    let promise = gst::Promise::with_change_func(move |reply| {
        let _ = sender.send(reply.ok().flatten().map(|stats| stats.to_owned()));
    });
    webrtcbin.emit_by_name::<()>("get-stats", &[&None::<gst::Pad>, &promise]);
    let reply = receiver.recv_timeout(STATS_WAIT).ok().flatten()?;
    Some(
        reply
            .iter()
            .filter_map(|(_, value)| value.get::<gst::Structure>().ok())
            .collect(),
    )
}

/// The local port of the selected ICE pair, from the stats. (Not from the ICE
/// agent: GStreamer 1.28's `GstWebRTCNice` has no `get_selected_pair`, and
/// asking for it aborts the process.)
pub(super) fn selected_local_port(webrtcbin: &gst::Element) -> Option<u16> {
    let stats = webrtcbin_stats(webrtcbin)?;
    let field = |stats: &gst::Structure, name: &str| stats.get::<String>(name).ok();
    let by_id = |id: &str| {
        stats
            .iter()
            .find(|entry| field(entry, "id").as_deref() == Some(id))
    };
    let pair_id = stats
        .iter()
        .find_map(|entry| field(entry, "selected-candidate-pair-id"))?;
    let local = by_id(&field(by_id(&pair_id)?, "local-candidate-id")?)?;
    u16::try_from(local.get::<u32>("port").ok()?).ok()
}

/// Asked of the kernel for the ICE socket's receive buffer. It grants at most
/// twice `net.core.rmem_max` (212992 by default, so 416 KiB) without
/// privileges; asking for more lets a raised sysctl take effect.
const ICE_RECEIVE_BUFFER_BYTES: usize = 4 << 20;

/// What the kernel granted the ICE socket last time (0: not read yet). One value for the process: the
/// grant depends on the system's `net.core.rmem_max`, the same for every socket.
static GRANTED_RECEIVE_BYTES: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// The grant at the stock `rmem_max` (212992 x2): what 24 Mbps was measured against.
pub(crate) const BASELINE_RECEIVE_BYTES: usize = 425_984;
/// The phone's LAN ceiling at the baseline grant, and the most it is ever told (mirrored in `maxScreenBitrate`).
pub(crate) const BASELINE_LAN_KBPS: i64 = 24_000;
pub(crate) const MAX_LAN_KBPS: i64 = 40_000;

/// The LAN bitrate ceiling a receive buffer of `granted` bytes can take: 24 Mbps at the stock grant,
/// proportionally more above it, never less than 24 and never more than 40.
pub(crate) fn lan_ceiling_kbps(granted: usize) -> i64 {
    // Windows says it granted whatever was asked for, so the number says nothing there.
    if cfg!(windows) {
        return BASELINE_LAN_KBPS;
    }
    let scaled =
        (granted as u128 * BASELINE_LAN_KBPS as u128 / BASELINE_RECEIVE_BYTES as u128) as i64;
    scaled.clamp(BASELINE_LAN_KBPS, MAX_LAN_KBPS)
}

/// The ceiling to tell the phone, or `None` while the grant is unknown (the phone keeps its own 24).
pub(crate) fn granted_lan_ceiling_kbps() -> Option<i64> {
    match GRANTED_RECEIVE_BYTES.load(std::sync::atomic::Ordering::Relaxed) {
        0 => None,
        bytes => Some(lan_ceiling_kbps(bytes)),
    }
}

/// The receive buffer the kernel granted, when it holds the phone below the top ceiling (the System check's row).
pub(crate) fn receive_buffer_is_small() -> bool {
    let bytes = GRANTED_RECEIVE_BYTES.load(std::sync::atomic::Ordering::Relaxed);
    bytes != 0 && lan_ceiling_kbps(bytes) < MAX_LAN_KBPS
}

/// Widens the receive buffer of the UDP socket(s) on `port`: libnice leaves
/// its sockets at `rmem_default`, about 100 KB of payload once the kernel's
/// per-packet overhead is counted. Measured on the phone mirror: a 10-15
/// Mbps keyframe burst overflowed it (`Udp RcvbufErrors` rose by 197 while
/// the stream lost 185 packets), and every drop became a PLI and another
/// keyframe. webrtcbin exposes no socket, so this finds it by port among this
/// process's descriptors. Returns the size the kernel reports afterwards.
pub(super) fn widen_receive_buffer(webrtcbin: &gst::Element, port: u16) -> Option<usize> {
    super::super::ice::sockets_on(webrtcbin, port)
        .iter()
        .filter_map(|fd| {
            let socket = socket2::SockRef::from(fd);
            // A picture leaves in a burst (`screen::pace`): Windows gives a socket 64 KB to send from.
            let _ = socket.set_send_buffer_size(1 << 20);
            socket.set_recv_buffer_size(ICE_RECEIVE_BUFFER_BYTES).ok()?;
            socket.recv_buffer_size().ok()
        })
        .max()
        .inspect(|size| GRANTED_RECEIVE_BYTES.store(*size, std::sync::atomic::Ordering::Relaxed))
}

/// The kind (`video`, `audio`) of the m-section that lists `ssrc`.
fn media_kind_of_ssrc(sdp: &str, ssrc: u32) -> Option<&str> {
    let tag = format!("a=ssrc:{ssrc} ");
    let mut kind = None;
    for line in sdp.lines() {
        if let Some(media) = line.strip_prefix("m=") {
            kind = media.split(' ').next();
        } else if line.starts_with(&tag) {
            return kind;
        }
    }
    None
}

/// The kind of the m-section whose payload types include `payload`: `m=<kind> <port> <proto> <pt> <pt>…`.
pub(super) fn media_kind_of_payload(sdp: &str, payload: u8) -> Option<&str> {
    sdp.lines().find_map(|line| {
        let mut words = line.strip_prefix("m=")?.split_ascii_whitespace();
        let kind = words.next()?;
        words
            .skip(2)
            .any(|known| known.parse() == Ok(payload))
            .then_some(kind)
    })
}

/// How long a stats request may take before the reading is given up.
pub(super) const STATS_WAIT: Duration = Duration::from_secs(2);
