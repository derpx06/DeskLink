use openssl::hash::{hash, MessageDigest};

use super::packet::{NetworkPacket, PACKET_TYPE_PAIR};
use super::webrtc::file_protocol::{hex, unhex32};

/// The same five minutes the signed WebRTC signaling allows
/// (`webrtc/signaling.rs` `MAX_AGE_MILLIS`): a pairing that passed a looser
/// check would only fail a moment later at the handover, with a different
/// message. Mirrored on Android.
const ALLOWED_TIMESTAMP_DIFFERENCE_SECONDS: i64 = 5 * 60;

/// How long a pairing negotiation waits, in either direction.
///
/// **One value for both roles**, matching the 30s upstream KDE Connect and the
/// protocol documentation both specify. Until recently the desktop had no
/// pairing timeout at all, and the first fix used two constants — 30s for the
/// asking side, 25s for the asked — with a compile-time assert that the asker
/// must outlive the askee. That asymmetry existed only because expiry was
/// silent: if both sides gave up in the same second, each would report that the
/// other had failed.
///
/// `expire_pairings` now sends `pair:false` when it abandons a negotiation, so
/// the side that gives up first tells the other rather than both guessing. The
/// ordering trick is no longer load-bearing, and one constant is one fewer
/// thing to keep in step with Android.
///
/// A minute: two people compare six digits and each confirms on their own device.
pub const PAIR_TIMEOUT_SECS: i64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairState {
    NotPaired,
    Requested,
    RequestedByPeer,
    Paired,
}

#[derive(Debug, Clone)]
pub struct PairingHandler {
    pub state: PairState,
    timestamp: i64,
    /// When the current negotiation stops waiting, in unix seconds.
    ///
    /// `None` in every settled state. Data rather than a timer thread: the
    /// reconciler already ticks once a second, and a deadline that is only ever
    /// compared against a caller-supplied `now` is trivially testable.
    deadline: Option<i64>,
    exchange: Exchange,
}

/// The two random numbers behind the six digits, swapped so that neither side
/// (nor anyone between them) can choose its own after seeing the other's:
///
/// 1. request `{pair, timestamp, commit}`: only the hash of the asker's number;
/// 2. answer `{pair, nonce}`: the asked side's number;
/// 3. `{pair, reveal}`: the asker's number, which must match its hash.
///
/// Without the commitment the code could be searched: it hung on the keys and
/// the asker's timestamp alone, so a man in the middle tried keys until both
/// screens agreed. Mirrored on Android (`PairingHandler.kt`).
#[derive(Debug, Clone, Default)]
struct Exchange {
    mine: [u8; NONCE_LEN],
    /// The asker's commitment, on the asked side.
    commit: String,
    /// The peer's number: with it there is a code to compare.
    theirs: Option<[u8; NONCE_LEN]>,
    /// On the asking side: this person said the codes match.
    confirmed: bool,
    /// On the asking side: the peer accepted.
    accepted: bool,
}

const NONCE_LEN: usize = 32;

impl Exchange {
    fn new() -> Self {
        let mut mine = [0; NONCE_LEN];
        openssl::rand::rand_bytes(&mut mine).expect("the system has random numbers");
        Self {
            mine,
            ..Self::default()
        }
    }
}

fn commitment(nonce: &[u8]) -> String {
    let mut bytes = b"desklink-pair-commit-v1".to_vec();
    bytes.extend(nonce);
    hex(&hash(MessageDigest::sha256(), &bytes).expect("sha256 is available"))
}

/// What an inbound pair packet leads to beyond the new state.
#[derive(Debug, Default)]
pub struct Received {
    /// To send back, outside the session lock.
    pub reply: Option<NetworkPacket>,
    /// Why the pairing cannot go on, for the card.
    pub problem: Option<&'static str>,
}

impl Received {
    fn reply(packet: NetworkPacket) -> Self {
        Self {
            reply: Some(packet),
            problem: None,
        }
    }
}

fn pair_packet(pair: bool) -> NetworkPacket {
    let mut packet = NetworkPacket::new(PACKET_TYPE_PAIR);
    packet.set("pair", pair);
    packet
}

/// How many pair requests this process answers in a minute. Whoever asks
/// learns the code the asked side *would* show before revealing its own
/// number, so unlimited silent retries would be guesses at a chosen code.
const ANSWERS_PER_MINUTE: usize = 10;

fn may_answer(answered: &mut Vec<i64>, now: i64) -> bool {
    answered.retain(|at| now.abs_diff(*at) < 60);
    if answered.len() >= ANSWERS_PER_MINUTE {
        return false;
    }
    answered.push(now);
    true
}

fn answering_allowed() -> bool {
    static ANSWERED: std::sync::Mutex<Vec<i64>> = std::sync::Mutex::new(Vec::new());
    // Tests share the process and pair far more often than people do.
    cfg!(test)
        || may_answer(
            &mut ANSWERED.lock().unwrap_or_else(|e| e.into_inner()),
            unix_secs(),
        )
}

impl PairingHandler {
    pub fn new(is_paired: bool) -> Self {
        Self {
            state: if is_paired {
                PairState::Paired
            } else {
                PairState::NotPaired
            },
            timestamp: 0,
            deadline: None,
            exchange: Exchange::default(),
        }
    }

    /// Builds the outgoing pair request.
    ///
    /// Requesting a pair from an already-paired session is refused. The Android
    /// application treats an incoming request from a trusted device as a hard
    /// unpair, so sending one made the phone drop its trusted-device record and
    /// certificate while this side still trusted the phone — leaving the two
    /// ends permanently disagreeing about whether they were paired.
    pub fn request_packet(&mut self) -> Result<NetworkPacket, String> {
        if self.state == PairState::Paired {
            return Err("Device is already paired".to_string());
        }
        // Asking back is not an answer: nobody here has said the codes match.
        if self.state == PairState::RequestedByPeer {
            return Err("It is already asking: check its code, then accept".to_string());
        }
        // Re-sending a request must not restamp the negotiation. A peer already
        // sitting in `RequestedByPeer` ignores the duplicate and keeps the
        // original timestamp, so a fresh one here leaves the two users
        // comparing **different** 8-character keys for the same pairing — the
        // security model quietly failing for two honest people.
        //
        // The deadline *does* refresh: the user actively asked again.
        if self.state != PairState::Requested {
            self.timestamp = unix_secs();
            self.exchange = Exchange::new();
        }
        self.state = PairState::Requested;
        self.deadline = Some(unix_secs() + PAIR_TIMEOUT_SECS);
        let mut packet = NetworkPacket::new(PACKET_TYPE_PAIR);
        packet.set("pair", true);
        packet.set("timestamp", self.timestamp);
        packet.set("commit", commitment(&self.exchange.mine));
        Ok(packet)
    }

    /// Accepts a pair request that is actually outstanding.
    ///
    /// Refusing every other state is a security property, not tidiness. The
    /// verification key belongs to the link the prompt arrived on, and
    /// `register_link` abandons a negotiation when that link is replaced — so
    /// without this guard an acceptance the user granted to one peer could be
    /// applied to whichever connection happens to be current, writing *its*
    /// certificate into the trust store.
    pub fn accept_packet(&mut self) -> Result<NetworkPacket, String> {
        if self.state != PairState::RequestedByPeer || !self.has_code() {
            return Err("There is no pairing request to accept".to_string());
        }
        self.state = PairState::Paired;
        self.deadline = None;
        Ok(pair_packet(true))
    }

    /// The asking side's person says the codes match. Paired once the peer has
    /// accepted too: an acceptance alone proves nothing, since anyone between
    /// the two devices can send one.
    pub fn confirm(&mut self) -> Result<PairState, String> {
        if self.state != PairState::Requested || !self.has_code() {
            return Err("There is no pairing code to confirm".to_string());
        }
        self.exchange.confirmed = true;
        self.finish_request();
        Ok(self.state)
    }

    fn finish_request(&mut self) {
        if self.exchange.confirmed && self.exchange.accepted {
            self.state = PairState::Paired;
            self.deadline = None;
        }
    }

    /// Whether both numbers are here, so a code can be compared.
    pub fn has_code(&self) -> bool {
        self.exchange.theirs.is_some()
    }

    /// Whether this side asked and its person already confirmed the code.
    pub fn confirmed(&self) -> bool {
        self.exchange.confirmed
    }

    /// The six digits both screens show, once there is something to show.
    pub fn code(&self, local_public_der: &[u8], remote_public_der: &[u8]) -> Option<String> {
        let theirs = self.exchange.theirs.as_ref()?.as_slice();
        let mine = self.exchange.mine.as_slice();
        let (asker, asked) = match self.state {
            PairState::Requested => (mine, theirs),
            PairState::RequestedByPeer => (theirs, mine),
            PairState::NotPaired | PairState::Paired => return None,
        };
        Some(verification_code(
            local_public_der,
            remote_public_der,
            asker,
            asked,
            self.timestamp,
        ))
    }

    fn refuse(&mut self, problem: &'static str) -> Received {
        self.state = PairState::NotPaired;
        self.deadline = None;
        Received {
            reply: Some(pair_packet(false)),
            problem: Some(problem),
        }
    }

    /// The peer's request becomes the negotiation; the answer is our number.
    fn answer_request(&mut self, packet: &NetworkPacket, timestamp: i64) -> Received {
        let commit = packet.get_str("commit").unwrap_or_default();
        if commit.len() != NONCE_LEN * 2 {
            return self.refuse(NO_SAFE_CODE);
        }
        if !answering_allowed() {
            return self.refuse(TOO_MANY_REQUESTS);
        }
        self.timestamp = timestamp;
        self.state = PairState::RequestedByPeer;
        self.deadline = Some(unix_secs() + PAIR_TIMEOUT_SECS);
        self.exchange = Exchange {
            commit: commit.to_string(),
            ..Exchange::new()
        };
        let mut answer = pair_packet(true);
        answer.set("nonce", hex(&self.exchange.mine));
        Received::reply(answer)
    }

    /// Steps 2 and 3 of the [`Exchange`]. Each is taken once, and only by the
    /// side and in the state it belongs to.
    fn receive_nonce(&mut self, nonce: &str) -> Received {
        let (Some(nonce), PairState::Requested, None) =
            (unhex32(nonce), self.state, self.exchange.theirs)
        else {
            return Received::default();
        };
        self.exchange.theirs = Some(nonce);
        let mut reveal = pair_packet(true);
        reveal.set("reveal", hex(&self.exchange.mine));
        Received::reply(reveal)
    }

    fn receive_reveal(&mut self, reveal: &str) -> Received {
        if self.state != PairState::RequestedByPeer || self.has_code() {
            return Received::default();
        }
        match unhex32(reveal) {
            Some(nonce) if commitment(&nonce) == self.exchange.commit => {
                self.exchange.theirs = Some(nonce);
                Received::default()
            }
            _ => self.refuse(NO_SAFE_CODE),
        }
    }

    pub fn reject_packet(&mut self) -> NetworkPacket {
        self.state = PairState::NotPaired;
        self.deadline = None;
        pair_packet(false)
    }

    /// Applies an inbound `desklink.pair` packet.
    ///
    /// `local_goes_first` is the deterministic role tie-break from
    /// [`crate::device_links::local_goes_first`]. It is only consulted when both
    /// sides asked at once, and it is what stops a crossing request pairing two
    /// devices with no one having compared a key.
    pub fn receive(&mut self, packet: &NetworkPacket, local_goes_first: bool) -> Received {
        if packet.packet_type != PACKET_TYPE_PAIR {
            return Received::default();
        }
        if packet.get_bool("pair") == Some(true) {
            if let Some(nonce) = packet.get_str("nonce") {
                return self.receive_nonce(nonce);
            }
            if let Some(reveal) = packet.get_str("reveal") {
                return self.receive_reveal(reveal);
            }
            match self.state {
                // The discriminator is the timestamp, exactly as it is
                // everywhere else: a *request* carries one, an *acceptance*
                // does not.
                PairState::Requested => match packet.get_i64("timestamp") {
                    // The peer answered us. This is the ordinary happy path.
                    // It counts together with this person's own yes to the
                    // code ([`Self::confirm`]), and never before there is one.
                    None => {
                        if !self.has_code() {
                            return self.refuse(NO_SAFE_CODE);
                        }
                        self.exchange.accepted = true;
                        self.deadline = Some(unix_secs() + PAIR_TIMEOUT_SECS);
                        self.finish_request();
                    }
                    // Both sides asked at once. Treating this as an acceptance
                    // — which is what the code did — completed the pairing with
                    // **neither user ever shown a verification key**, discarding
                    // the only defence against a man in the middle during the
                    // window where TLS still trusts anything. It also left each
                    // side keyed off its own timestamp, so the two screens would
                    // have disagreed had anyone looked.
                    //
                    // Resolve it by role instead. The leader's request stands;
                    // the follower abandons its own and adopts the leader's
                    // negotiation, timestamp included. Exactly one prompt
                    // exists, and both sides derive the same key from it.
                    Some(timestamp) => {
                        if !local_goes_first && self.timestamp_is_plausible(timestamp) {
                            return self.answer_request(packet, timestamp);
                        }
                    }
                },
                // A pair request from a device this side already trusts is a
                // re-confirmation, not a new negotiation. Dropping to
                // `RequestedByPeer` silently disabled every paired feature —
                // the dispatcher and the WebRTC handover both require `Paired` —
                // until the user happened to notice a second pair prompt.
                //
                // Staying paired is also what keeps the two applications in
                // agreement: the request is answered with a plain acceptance
                // below, which the peer's `Requested` state resolves to
                // `Paired`.
                PairState::Paired => {}
                PairState::NotPaired => {
                    let Some(timestamp) = packet.get_i64("timestamp") else {
                        return Received::default();
                    };
                    // Said, not swallowed: the peer would otherwise wait out
                    // its timeout and nothing would name the clocks.
                    if !self.timestamp_is_plausible(timestamp) {
                        return self.refuse(CLOCKS_DIFFER);
                    }
                    return self.answer_request(packet, timestamp);
                }
                PairState::RequestedByPeer => {}
            }
        } else {
            self.state = PairState::NotPaired;
            self.deadline = None;
        }
        Received::default()
    }

    /// Whether a peer's request timestamp is close enough to this clock to be
    /// part of a live negotiation rather than a replay.
    fn timestamp_is_plausible(&self, timestamp: i64) -> bool {
        // abs_diff: `timestamp - now` overflows for a peer-chosen i64.
        timestamp.abs_diff(unix_secs()) <= ALLOWED_TIMESTAMP_DIFFERENCE_SECONDS.unsigned_abs()
    }

    /// Abandons a negotiation the peer never answered.
    ///
    /// Returns whether the state changed, so the caller can update the device
    /// view and clear the prompt. `now_secs` is a parameter rather than a read
    /// of the clock: that is the entire testing seam.
    pub fn expire_if_due(&mut self, now_secs: i64) -> bool {
        let Some(deadline) = self.deadline else {
            return false;
        };
        if now_secs < deadline {
            return false;
        }
        if !matches!(
            self.state,
            PairState::Requested | PairState::RequestedByPeer
        ) {
            // Settled while the deadline was still set; nothing to abandon.
            self.deadline = None;
            return false;
        }
        self.state = PairState::NotPaired;
        self.deadline = None;
        true
    }

    #[cfg(test)]
    pub fn deadline(&self) -> Option<i64> {
        self.deadline
    }

    #[cfg(test)]
    pub fn timestamp(&self) -> i64 {
        self.timestamp
    }
}

/// The code: SHA-256 over a label, the two public keys (larger first), the
/// asker's and the asked side's numbers, and the timestamp in decimal ASCII.
/// The same vector is pinned on Android.
fn verification_code(
    a: &[u8],
    b: &[u8],
    asker_nonce: &[u8],
    asked_nonce: &[u8],
    timestamp: i64,
) -> String {
    let mut bytes = b"desklink-pair-code-v1".to_vec();
    bytes.extend(a.max(b));
    bytes.extend(a.min(b));
    bytes.extend(asker_nonce);
    bytes.extend(asked_nonce);
    bytes.extend(timestamp.to_string().as_bytes());
    six_digits(&hash(MessageDigest::sha256(), &bytes).expect("sha256 is available"))
}

/// A six-digit code both screens show during pairing: the first four digest
/// bytes, big-endian, mod 10^6, zero-padded. Digits read aloud and compare more
/// reliably than hex, and the code is never truncated on either side.
fn six_digits(digest: &[u8]) -> String {
    let value = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]);
    format!("{:06}", value % 1_000_000)
}

/// Whether an incoming pair packet needs an acknowledgement sent back.
///
/// A trusted peer that re-sends its request stays paired on this side, so it
/// never reaches the normal accept path and would otherwise wait out its own
/// timeout and report a failure against a perfectly healthy session.
///
/// Only a *request* is answered. A request carries a `timestamp`; a plain
/// acceptance does not. Testing for it is what makes this terminate — answering
/// every `pair: true` would answer the peer's own acknowledgement and ping-pong
/// forever, which is precisely the loop that made the pre-v8 protocol unpair
/// here instead of replying.
pub fn needs_pair_reconfirmation(
    previous_state: PairState,
    current_state: PairState,
    packet: &NetworkPacket,
) -> bool {
    previous_state == PairState::Paired
        && current_state == PairState::Paired
        && packet.get_bool("pair") == Some(true)
        && packet.get_i64("timestamp").is_some()
}

/// What the card says when a request's timestamp is too far from this clock.
/// The wording is matched by `friendly_error`.
pub const CLOCKS_DIFFER: &str = "Pairing refused: the clocks of this computer and the device differ by more than 5 minutes. Set the clock of the device or computer to automatic";

/// The peer sent no commitment, a wrong one, or accepted before there was a
/// code: an older DeskLink, or a side that still thinks it is paired (the
/// `pair:false` sent with this makes it forget, so asking again works).
pub const NO_SAFE_CODE: &str = "Pairing refused: the other device could not show a safe code. Press Pair again. If it happens again, update DeskLink there, or pair with the QR code";

pub const TOO_MANY_REQUESTS: &str =
    "Pairing refused: too many pairing requests. Wait a minute, then try again";

fn unix_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requested_pair_becomes_paired_when_peer_accepts() {
        let (mut asker, mut asked) = compared();
        let accepted = asked.accept_packet().unwrap();
        asker.receive(&accepted, false);
        assert_eq!(asker.state, PairState::Requested, "its person has not said");
        assert_eq!(asker.confirm(), Ok(PairState::Paired));
        assert_eq!(asked.state, PairState::Paired);

        // The other order: this person first, then the peer.
        let (mut asker, mut asked) = compared();
        assert_eq!(asker.confirm(), Ok(PairState::Requested));
        asker.receive(&asked.accept_packet().unwrap(), false);
        assert_eq!(asker.state, PairState::Paired);
    }

    /// Two handlers after the whole exchange: both have a code to show.
    fn compared() -> (PairingHandler, PairingHandler) {
        let (mut asker, mut asked) = (PairingHandler::new(false), PairingHandler::new(false));
        let request = asker.request_packet().unwrap();
        let answer = asked.receive(&request, false).reply.unwrap();
        assert!(!asker.has_code() && !asked.has_code());
        let reveal = asker.receive(&answer, false).reply.unwrap();
        assert!(asked.receive(&reveal, false).reply.is_none());
        (asker, asked)
    }

    /// The defence against a man in the middle (see [`Exchange`]): nobody is
    /// paired without a code, a number that is not the committed one is
    /// refused, and a second number does not replace the first.
    #[test]
    fn nobody_is_paired_without_a_code_that_neither_side_could_choose() {
        // Accepted before there is a code: an impostor, or an older DeskLink.
        let mut asker = PairingHandler::new(false);
        asker.request_packet().unwrap();
        assert!(asker.confirm().is_err());
        let out = asker.receive(&pair_packet(true), false);
        assert_eq!(asker.state, PairState::NotPaired);
        assert_eq!(out.problem, Some(NO_SAFE_CODE));
        assert_eq!(out.reply.unwrap().get_bool("pair"), Some(false));

        // Not the number that was committed to.
        let mut asker = PairingHandler::new(false);
        let mut asked = PairingHandler::new(false);
        let request = asker.request_packet().unwrap();
        asked.receive(&request, false);
        assert!(asked.accept_packet().is_err(), "no code yet");
        let mut other = pair_packet(true);
        other.set("reveal", hex(&[7; 32]));
        assert_eq!(asked.receive(&other, false).problem, Some(NO_SAFE_CODE));
        assert_eq!(asked.state, PairState::NotPaired);

        // A second answer changes nothing.
        let (mut asker, asked) = compared();
        let code = asker.code(b"a", b"b");
        let mut again = pair_packet(true);
        again.set("nonce", hex(&[7; 32]));
        assert!(asker.receive(&again, false).reply.is_none());
        assert_eq!(asker.code(b"a", b"b"), code);
        assert_eq!(asked.code(b"b", b"a"), code, "and both show the same");

        // An older DeskLink's request has no commitment.
        let mut old = pair_packet(true);
        old.set("timestamp", unix_secs());
        let mut asked = PairingHandler::new(false);
        assert_eq!(asked.receive(&old, false).problem, Some(NO_SAFE_CODE));
        assert_eq!(asked.state, PairState::NotPaired);
    }

    #[test]
    fn only_so_many_requests_are_answered_in_a_minute() {
        let mut answered = Vec::new();
        assert!((0..10).all(|_| may_answer(&mut answered, 100)));
        assert!(!may_answer(&mut answered, 159));
        assert!(may_answer(&mut answered, 160));
    }

    #[test]
    fn peer_pair_request_waits_for_local_acceptance() {
        let (_, handler) = compared();
        assert_eq!(handler.state, PairState::RequestedByPeer);
        assert!(handler.timestamp() > 0);
    }

    #[test]
    fn asking_back_does_not_accept_the_peers_request() {
        let (_, mut handler) = compared();
        assert!(handler.request_packet().is_err());
        assert_eq!(handler.state, PairState::RequestedByPeer);
        assert!(handler.accept_packet().is_ok(), "only the answer does");
    }

    /// Android treats an incoming pair request from a trusted device as a hard
    /// unpair, so this side must never send one while it still trusts the peer.
    #[test]
    fn requesting_a_pair_on_an_already_paired_session_is_refused() {
        let mut handler = PairingHandler::new(true);

        assert_eq!(
            handler.request_packet().unwrap_err(),
            "Device is already paired"
        );
        assert_eq!(handler.state, PairState::Paired);
    }

    /// A trusted peer re-sending its request must not knock this side out of
    /// `Paired`: every feature gate and the WebRTC handover depend on it.
    #[test]
    fn a_repeated_pair_request_from_a_trusted_peer_keeps_the_pairing() {
        let mut handler = PairingHandler::new(true);
        let mut request = NetworkPacket::new(PACKET_TYPE_PAIR);
        request.set("pair", true);
        request.set("timestamp", unix_secs());

        handler.receive(&request, false);

        assert_eq!(handler.state, PairState::Paired);
    }

    /// The acknowledgement exchange must terminate. A request carries a
    /// timestamp and is answered; the answer carries none and is not.
    #[test]
    fn only_a_pair_request_is_acknowledged_so_the_exchange_terminates() {
        let mut request = NetworkPacket::new(PACKET_TYPE_PAIR);
        request.set("pair", true);
        request.set("timestamp", unix_secs());
        assert!(needs_pair_reconfirmation(
            PairState::Paired,
            PairState::Paired,
            &request
        ));

        // The reply this produces must not itself provoke another reply.
        let mut acknowledgement = NetworkPacket::new(PACKET_TYPE_PAIR);
        acknowledgement.set("pair", true);
        assert!(!needs_pair_reconfirmation(
            PairState::Paired,
            PairState::Paired,
            &acknowledgement
        ));
    }

    #[test]
    fn a_normal_pairing_handshake_is_never_acknowledged_twice() {
        let mut request = NetworkPacket::new(PACKET_TYPE_PAIR);
        request.set("pair", true);
        request.set("timestamp", unix_secs());

        // Fresh pairing: the accept path already answers, so this must not.
        assert!(!needs_pair_reconfirmation(
            PairState::NotPaired,
            PairState::RequestedByPeer,
            &request
        ));
        assert!(!needs_pair_reconfirmation(
            PairState::Requested,
            PairState::Paired,
            &request
        ));

        // An unpair is never acknowledged with a pair.
        let mut unpair = NetworkPacket::new(PACKET_TYPE_PAIR);
        unpair.set("pair", false);
        unpair.set("timestamp", unix_secs());
        assert!(!needs_pair_reconfirmation(
            PairState::Paired,
            PairState::NotPaired,
            &unpair
        ));
    }

    #[test]
    fn an_explicit_unpair_from_a_trusted_peer_is_still_honoured() {
        let mut handler = PairingHandler::new(true);
        let mut unpair = NetworkPacket::new(PACKET_TYPE_PAIR);
        unpair.set("pair", false);

        handler.receive(&unpair, false);

        assert_eq!(handler.state, PairState::NotPaired);
    }

    #[test]
    fn peer_pair_request_without_timestamp_is_rejected() {
        let mut handler = PairingHandler::new(false);
        let mut request = NetworkPacket::new(PACKET_TYPE_PAIR);
        request.set("pair", true);

        handler.receive(&request, false);

        assert_eq!(handler.state, PairState::NotPaired);
    }

    #[test]
    fn an_unanswered_request_expires_instead_of_waiting_forever() {
        let mut handler = PairingHandler::new(false);
        let packet = handler.request_packet().unwrap();
        let sent_at = packet.get_i64("timestamp").unwrap();
        assert_eq!(handler.state, PairState::Requested);

        assert!(!handler.expire_if_due(sent_at + super::PAIR_TIMEOUT_SECS - 1));
        assert_eq!(handler.state, PairState::Requested);

        assert!(handler.expire_if_due(sent_at + super::PAIR_TIMEOUT_SECS));
        assert_eq!(handler.state, PairState::NotPaired);
        // Idempotent: a second tick has nothing left to abandon.
        assert!(!handler.expire_if_due(sent_at + 10_000));
    }

    #[test]
    /// Both roles now wait the same 30s, and the prompt's clock starts when the
    /// request *arrives*, so the asked side always outlives the asking side
    /// without needing two constants ordered against each other.
    ///
    /// The asymmetry this replaces existed only because expiry was silent.
    /// `expire_pairings` now sends `pair:false`, so whoever gives up first
    /// tells the other; see the two-peer coverage in `test_peer`.
    fn a_prompt_and_the_request_that_caused_it_wait_the_same_time() {
        let mut asker = PairingHandler::new(false);
        let request = asker.request_packet().unwrap();
        let mut asked = PairingHandler::new(false);
        asked.receive(&request, false);
        assert_eq!(asked.state, PairState::RequestedByPeer);

        let asker_deadline = asker.deadline().expect("a request has a deadline");
        let asked_deadline = asked.deadline().expect("a prompt has a deadline");
        assert!(
            asked_deadline >= asker_deadline,
            "the side that was asked cannot give up before the side that asked"
        );

        assert!(asked.expire_if_due(asked_deadline));
        assert_eq!(asked.state, PairState::NotPaired);
    }

    #[test]
    fn a_completed_pairing_has_no_deadline_left_to_fire() {
        let (mut asker, mut asked) = compared();
        let acceptance = asked.accept_packet().expect("a prompt is outstanding");
        asker.receive(&acceptance, false);
        asker.confirm().unwrap();

        assert_eq!(asker.state, PairState::Paired);
        assert_eq!(asked.state, PairState::Paired);
        assert_eq!(asker.deadline(), None);
        assert_eq!(asked.deadline(), None);
        // A tick long after the fact must not unpair a healthy pairing.
        assert!(!asker.expire_if_due(i64::MAX / 2));
        assert!(!asked.expire_if_due(i64::MAX / 2));
        assert_eq!(asker.state, PairState::Paired);
    }

    #[test]
    fn the_code_is_the_same_from_either_side() {
        let first = verification_code(b"aaa", b"bbb", &[1; 32], &[2; 32], 42);
        let second = verification_code(b"bbb", b"aaa", &[1; 32], &[2; 32], 42);
        assert_eq!(first, second);
        // Pinned on Android too (PairingHandlerTest): the first four digest
        // bytes, big-endian, mod 10^6.
        assert_eq!(first, "112148");
        assert_eq!(
            commitment(&[1; 32]),
            "9df17fc4c43757d6ccbe6790f4611e8b5c855aff9f72e36a7911c909192bf39c"
        );
    }

    #[test]
    fn paired_state_does_not_revert_on_packet_without_timestamp() {
        let mut handler = PairingHandler::new(true);
        assert_eq!(handler.state, PairState::Paired);

        let mut packet = NetworkPacket::new(PACKET_TYPE_PAIR);
        packet.set("pair", true);
        handler.receive(&packet, false);

        assert_eq!(handler.state, PairState::Paired);
    }

    #[test]
    fn a_hostile_timestamp_is_implausible_instead_of_overflowing() {
        let handler = PairingHandler::new(false);
        for timestamp in [i64::MIN, i64::MIN + unix_secs(), i64::MAX, 0, -1] {
            assert!(!handler.timestamp_is_plausible(timestamp), "{timestamp}");
        }
        assert!(handler.timestamp_is_plausible(unix_secs()));
    }
}
