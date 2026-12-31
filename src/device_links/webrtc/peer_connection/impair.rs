//! A weak link on demand, for testing only (debug builds).
//!
//! `DESKLINK_NET_IMPAIR_DEVICE=<device id>` and `DESKLINK_NET_IMPAIR=<file>`
//! impair that peer's RTP in both directions inside the desk, as a 3G/4G or a
//! crowded Wi-Fi link would, with no root and no `tc`. The file is re-read
//! every second, so a run can change the link mid-way. Words, space separated:
//! `kbps=<n>` a rate limit with a 100 ms queue (what does not fit is lost),
//! `drop=<fraction>` random loss of video-sized packets, `jitter=<ms>` a stall
//! of up to that long on 2 % of packets (all behind it wait), `dir=in|out`
//! (default both: `in` is the phone's picture, `out` the desk's).

use super::*;

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(super) struct Settings {
    pub(super) kbps: u64,
    pub(super) drop: f64,
    pub(super) jitter_ms: u64,
    pub(super) inbound: bool,
    pub(super) outbound: bool,
}

pub(super) fn parse(text: &str) -> Settings {
    let get = |key: &str| {
        text.split_whitespace()
            .find_map(|kv| kv.strip_prefix(key)?.strip_prefix('='))
    };
    let number = |key: &str| get(key).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let (inbound, outbound) = match get("dir") {
        Some("in") => (true, false),
        Some("out") => (false, true),
        _ => (true, true),
    };
    Settings {
        kbps: number("kbps").max(0.0) as u64,
        drop: number("drop").clamp(0.0, 1.0),
        jitter_ms: number("jitter").max(0.0) as u64,
        inbound,
        outbound,
    }
}

/// One direction's token bucket, 100 ms deep.
pub(super) struct Limiter {
    bytes: f64,
    at: std::time::Instant,
    rng: u64,
}

pub(super) enum Verdict {
    Pass,
    Drop,
    Stall(u64),
}

impl Limiter {
    pub(super) fn new(seed: u64) -> Self {
        Self {
            bytes: 0.0,
            at: std::time::Instant::now(),
            rng: seed | 1,
        }
    }

    pub(super) fn judge(
        &mut self,
        size: usize,
        settings: &Settings,
        now: std::time::Instant,
    ) -> Verdict {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        let roll = (self.rng % 1_000_000) as f64 / 1e6;
        if settings.kbps > 0 {
            let rate = settings.kbps as f64 * 125.0;
            self.bytes =
                (self.bytes + now.duration_since(self.at).as_secs_f64() * rate).min(rate * 0.1);
            self.at = now;
            if self.bytes < size as f64 {
                return Verdict::Drop;
            }
            self.bytes -= size as f64;
        }
        if size > 300 && roll < settings.drop {
            return Verdict::Drop;
        }
        if settings.jitter_ms > 0 && roll > 0.98 {
            return Verdict::Stall((self.rng >> 20) % settings.jitter_ms);
        }
        Verdict::Pass
    }
}

impl DesktopWebRtcPeer {
    pub(crate) fn impair_for(&self, device_id: &str) {
        if !cfg!(debug_assertions)
            || std::env::var("DESKLINK_NET_IMPAIR_DEVICE").as_deref() != Ok(device_id)
        {
            return;
        }
        let Ok(path) = std::env::var("DESKLINK_NET_IMPAIR") else {
            return;
        };
        let Some(rtpbin) = self
            .webrtcbin
            .downcast_ref::<gst::Bin>()
            .and_then(|bin| bin.by_name("rtpbin"))
        else {
            return;
        };
        let shared = Arc::new(Mutex::new((
            None::<std::time::Instant>,
            Settings::default(),
        )));
        rtpbin.connect_pad_added(move |_, pad| {
            let name = pad.name();
            let inbound = name.starts_with("recv_rtp_sink");
            if !inbound && !name.starts_with("send_rtp_src") {
                return;
            }
            let (shared, path) = (Arc::clone(&shared), path.clone());
            let limiter = Mutex::new(Limiter::new(0x9E37_79B9_7F4A_7C15 ^ u64::from(inbound)));
            pad.add_probe(gst::PadProbeType::BUFFER, move |_, info| {
                let Some(gst::PadProbeData::Buffer(buffer)) = &info.data else {
                    return gst::PadProbeReturn::Ok;
                };
                let size = buffer.size();
                let settings = {
                    let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
                    if state
                        .0
                        .is_none_or(|at| at.elapsed() >= Duration::from_secs(1))
                    {
                        state.0 = Some(std::time::Instant::now());
                        state.1 = parse(&std::fs::read_to_string(&path).unwrap_or_default());
                    }
                    state.1
                };
                if (inbound && !settings.inbound) || (!inbound && !settings.outbound) {
                    return gst::PadProbeReturn::Ok;
                }
                let verdict = limiter.lock().unwrap_or_else(|e| e.into_inner()).judge(
                    size,
                    &settings,
                    std::time::Instant::now(),
                );
                match verdict {
                    Verdict::Pass => gst::PadProbeReturn::Ok,
                    Verdict::Drop => gst::PadProbeReturn::Drop,
                    Verdict::Stall(ms) => {
                        std::thread::sleep(Duration::from_millis(ms));
                        gst::PadProbeReturn::Ok
                    }
                }
            });
        });
        eprintln!("[DeskLink] impairment armed for {device_id}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_says_how_weak_the_link_is() {
        let all = parse("kbps=1500 drop=0.02 jitter=40");
        assert_eq!(
            (all.kbps, all.jitter_ms, all.inbound, all.outbound),
            (1500, 40, true, true)
        );
        assert!((all.drop - 0.02).abs() < 1e-9);
        let out = parse("dir=out kbps=800");
        assert!(out.outbound && !out.inbound);
        assert_eq!(
            parse(""),
            Settings {
                inbound: true,
                outbound: true,
                ..Settings::default()
            }
        );
        assert_eq!(parse("kbps=abc drop=9").drop, 1.0);
    }

    #[test]
    fn the_rate_limit_lets_through_about_its_rate() {
        let settings = parse("kbps=1000");
        let mut limiter = Limiter::new(7);
        let start = std::time::Instant::now();
        let mut passed = 0usize;
        // 20 Mbps offered for 2 s in 1200-byte packets, every 0.48 ms.
        for i in 0..4166u32 {
            let now = start + Duration::from_micros(480) * i;
            if matches!(limiter.judge(1200, &settings, now), Verdict::Pass) {
                passed += 1200;
            }
        }
        let kbps = passed as f64 * 8.0 / 2.0 / 1000.0;
        assert!(
            (900.0..1250.0).contains(&kbps),
            "{kbps} kbps passed a 1000 kbps limit"
        );
    }
}
