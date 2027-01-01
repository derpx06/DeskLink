//! The desk's music on the phone: a client for the local MPRIS players
//! (`org.mpris.MediaPlayer2.*` on the session bus).
//!
//! The players are read once a second; a change in what the phone shows
//! (player list, track, state) is pushed to every connected phone at once,
//! and the position every five seconds while something plays. With no
//! players, `playerList: []` is sent once. The phone's requests
//! (`desklink.mpris.request`) play, pause, skip, seek or set the volume.
//!
//! ponytail: polled rather than watching NameOwnerChanged and
//! PropertiesChanged — at most one push a second either way, and no main
//! loop on this thread; switch to signals if a second of lag is noticed.
//!
//! [`state_packet`] and [`metadata`] decide what the phone is told and are
//! unit-tested with made-up players.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
use super::desk_players::Players;
use super::packet::{NetworkPacket, PACKET_TYPE_MPRIS};
#[cfg(not(target_os = "linux"))]
use crate::os::desk_players::Players;

/// How often a playing track's position is resent.
const POSITION_EVERY: Duration = Duration::from_secs(5);

/// One local player as the phone sees it.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Player {
    /// Its bus name, for calls.
    pub(crate) bus_name: String,
    /// Its name for people ("Spotify"), what the phone calls it.
    pub(crate) name: String,
    pub(crate) title: String,
    pub(crate) artist: String,
    pub(crate) album: String,
    pub(crate) length_ms: i64,
    pub(crate) position_ms: i64,
    pub(crate) playing: bool,
    pub(crate) can_play: bool,
    pub(crate) can_pause: bool,
    pub(crate) can_go_next: bool,
    pub(crate) can_go_previous: bool,
    pub(crate) can_seek: bool,
    /// 0..100.
    pub(crate) volume: i64,
    pub(crate) art_url: Option<String>,
    /// MPRIS track id, for SetPosition.
    pub(crate) track_id: Option<String>,
}

/// What a player can be asked to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Act<'a> {
    /// `Play`, `Pause`, `PlayPause`, `Next`, `Previous` or `Stop`.
    Button(&'a str),
    /// Moves by this much.
    Seek { micros: i64 },
    /// Moves to this place of the track named so.
    SetPosition { track: &'a str, micros: i64 },
    /// 0.0..=1.0
    Volume(f64),
}

/// `desklink.mpris` for the phone: the list, and the active player's state.
pub(crate) fn state_packet(players: &[Player], active: Option<&Player>) -> NetworkPacket {
    let mut packet = NetworkPacket::new(PACKET_TYPE_MPRIS);
    packet.set(
        "playerList",
        players
            .iter()
            .map(|player| player.name.clone())
            .collect::<Vec<_>>(),
    );
    // MEDIA-1: every player playing now, so the phone does not keep one that
    // stopped as another started marked as playing (older phones ignore it).
    packet.set(
        "playingList",
        players
            .iter()
            .filter(|player| player.playing)
            .map(|player| player.name.clone())
            .collect::<Vec<_>>(),
    );
    if let Some(player) = active {
        packet.set("player", player.name.as_str());
        packet.set("title", player.title.as_str());
        packet.set("artist", player.artist.as_str());
        packet.set("album", player.album.as_str());
        packet.set("length", player.length_ms);
        packet.set("pos", player.position_ms);
        packet.set("isPlaying", player.playing);
        packet.set("canPlay", player.can_play);
        packet.set("canPause", player.can_pause);
        packet.set("canGoNext", player.can_go_next);
        packet.set("canGoPrevious", player.can_go_previous);
        packet.set("canSeek", player.can_seek);
        packet.set("volume", player.volume);
        if let Some(art) = &player.art_url {
            packet.set("albumArtUrl", art.as_str());
        }
    }
    packet
}

/// The active player: the one playing, else the one that played last.
fn active<'a>(
    players: &'a [Player],
    last_playing: &HashMap<String, Instant>,
) -> Option<&'a Player> {
    players.iter().find(|player| player.playing).or_else(|| {
        players
            .iter()
            .max_by_key(|player| last_playing.get(&player.bus_name).copied())
    })
}

fn players(from: &Players) -> Vec<Player> {
    let Some(mut players) = from.read() else {
        // MEDIA-10: a slow bus is not "no players": the last good list stands.
        return LAST_PLAYERS
            .lock()
            .map(|last| last.clone())
            .unwrap_or_default();
    };
    players.sort_by(|a, b| (&a.name, &a.bus_name).cmp(&(&b.name, &b.bus_name)));
    disambiguate(&mut players);
    if let Ok(mut last) = LAST_PLAYERS.lock() {
        last.clone_from(&players);
    }
    players
}

static LAST_PLAYERS: Mutex<Vec<Player>> = Mutex::new(Vec::new());

/// MEDIA-6: two players with one Identity (two browsers) get "Name (2)" by
/// bus-name order, so a request names exactly one and the phone lists both.
fn disambiguate(players: &mut [Player]) {
    let mut seen: HashMap<String, usize> = HashMap::new();
    for player in players.iter_mut() {
        let count = seen.entry(player.name.clone()).or_insert(0);
        *count += 1;
        if *count > 1 {
            player.name = format!("{} ({count})", player.name);
        }
    }
}

/// Pauses every player that is playing, for a phone call; returns their
/// bus names, the only ones played again after it.
pub(crate) fn pause_playing() -> Vec<String> {
    let Ok(from) = Players::open() else {
        return Vec::new();
    };
    players(&from)
        .into_iter()
        .filter(|player| player.playing && player.can_pause)
        .filter(|player| from.act(&player.bus_name, Act::Button("Pause")).is_ok())
        .map(|player| player.bus_name)
        .collect()
}

/// Plays `bus_names` again after a call (a player that quit is skipped).
pub(crate) fn play(bus_names: &[String]) {
    if bus_names.is_empty() {
        return;
    }
    let Ok(from) = Players::open() else {
        return;
    };
    for name in bus_names {
        let _ = from.act(name, Act::Button("Play"));
    }
}

/// What was last sent, and when a playing track's position was.
#[derive(Default)]
struct Shown {
    key: Option<String>,
    position_sent: Option<Instant>,
    last_playing: HashMap<String, Instant>,
    players: Vec<Player>,
}

static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);

/// MEDIA-5a: wakes the player reader (art arrived, so look now).
static WAKE: std::sync::OnceLock<std::sync::mpsc::Sender<()>> = std::sync::OnceLock::new();

/// How long the player reader waits for a player's own signal before it
/// looks anyway (players that do not announce their changes): short while
/// something plays, long while players only sit there, longest with none.
fn look_again_after(any_playing: bool, any_player: bool) -> Duration {
    if any_playing {
        Duration::from_secs(2)
    } else if any_player {
        Duration::from_secs(10)
    } else {
        Duration::from_secs(30)
    }
}

/// Starts reading the local players, once: when a player says something
/// changed (or appears or quits), and otherwise at the pace
/// [`look_again_after`] gives.
pub(crate) fn start() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("desklink-mpris".into())
            .spawn(|| {
                let Ok(from) = Players::open() else {
                    return;
                };
                let (changed, signals) = std::sync::mpsc::channel::<()>();
                let _ = WAKE.set(changed.clone());
                from.watch(changed);
                loop {
                    poll(&from);
                    let (playing, any) = SHOWN
                        .lock()
                        .ok()
                        .and_then(|shown| {
                            shown.as_ref().map(|shown| {
                                (
                                    shown.players.iter().any(|player| player.playing),
                                    !shown.players.is_empty(),
                                )
                            })
                        })
                        .unwrap_or_default();
                    match signals.recv_timeout(look_again_after(playing, any)) {
                        // A burst of signals is one look, a moment later.
                        Ok(()) => {
                            std::thread::sleep(Duration::from_millis(150));
                            while signals.try_recv().is_ok() {}
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            });
    });
}

/// Everything the phone shows, to tell a change. The position only while
/// paused: playing, it moves by itself and has its own pace.
fn shown_key(players: &[Player], current: Option<&Player>, art: Option<&str>) -> String {
    let current = current.map(|player| Player {
        position_ms: if player.playing {
            0
        } else {
            player.position_ms
        },
        ..player.clone()
    });
    format!(
        "{:?}|{current:?}|{art:?}",
        players.iter().map(|p| &p.name).collect::<Vec<_>>()
    )
}

fn poll(from: &Players) {
    let players = players(from);
    let packet = {
        let Ok(mut shown) = SHOWN.lock() else {
            return;
        };
        let shown = shown.get_or_insert_with(Shown::default);
        let now = Instant::now();
        for player in players.iter().filter(|player| player.playing) {
            shown.last_playing.insert(player.bus_name.clone(), now);
        }
        // Players that quit are forgotten.
        shown
            .last_playing
            .retain(|bus_name, _| players.iter().any(|player| &player.bus_name == bus_name));
        let current = active(&players, &shown.last_playing).cloned();
        let art = current.as_ref().and_then(current_art);
        // What the phone shows: a change sends now.
        let key = shown_key(
            &players,
            current.as_ref(),
            art.as_ref().map(|art| art.id.as_str()),
        );
        let position_due = current.as_ref().is_some_and(|player| player.playing)
            && shown
                .position_sent
                .is_none_or(|at| now.duration_since(at) >= POSITION_EVERY);
        shown.players = players.clone();
        if shown.key.as_ref() == Some(&key) && !position_due {
            None
        } else {
            shown.key = Some(key);
            shown.position_sent = Some(now);
            Some((state_packet(&players, current.as_ref()), art))
        }
    };
    if let Some((packet, art)) = packet {
        for device in super::desk_features::ready_devices() {
            send_with_art(&device, packet.clone(), art.as_deref());
        }
    }
}

/// The current state with its artwork, if there is one: the packet carries
/// its `rev` (the position, which moves every second, does not count).
pub(crate) fn state_snapshot(
) -> Option<(NetworkPacket, Option<std::sync::Arc<super::media_art::Art>>)> {
    let shown = SHOWN.lock().ok()?;
    let shown = shown.as_ref()?;
    let current = active(&shown.players, &shown.last_playing);
    let mut packet = state_packet(&shown.players, current);
    let rev = super::sync::rev_of(std::slice::from_ref(&packet), &["pos"]);
    packet.set("rev", rev);
    Some((packet, current.and_then(current_art)))
}

/// Sends a [`state_snapshot`] to `device_id`.
pub(crate) fn send_snapshot_to(
    device_id: &str,
    snapshot: (NetworkPacket, Option<std::sync::Arc<super::media_art::Art>>),
) {
    send_with_art(device_id, snapshot.0, snapshot.1.as_deref());
}

/// Sends `device_id` the current state (when it asks).
pub(crate) fn send_state_to(device_id: &str) {
    if let Some(snapshot) = state_snapshot() {
        send_snapshot_to(device_id, snapshot);
    }
}

/// The art id each phone was last sent the picture for.
static ART_SENT: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

/// `player`'s artwork, when ready (reading it starts here; once done, the
/// next poll pushes it).
fn current_art(player: &Player) -> Option<std::sync::Arc<super::media_art::Art>> {
    super::media_art::art_for(player.art_url.as_deref()?, || {
        if let Ok(mut shown) = SHOWN.lock() {
            if let Some(shown) = shown.as_mut() {
                shown.key = None;
            }
        }
        if let Some(wake) = WAKE.get() {
            let _ = wake.send(());
        }
    })
}

/// Adds the artwork to `packet`: the picture itself only when `include_data`
/// (the phone does not have this id yet), else just its id.
pub(crate) fn add_art(
    packet: &mut NetworkPacket,
    art: Option<&super::media_art::Art>,
    include_data: bool,
) {
    if let Some(art) = art {
        packet.set("albumArtId", art.id.as_str());
        if include_data {
            packet.set("albumArtData", art.data.as_str());
        }
    }
}

/// Sends `packet` with the artwork, the picture only if this phone has not
/// been sent it.
fn send_with_art(device_id: &str, mut packet: NetworkPacket, art: Option<&super::media_art::Art>) {
    let include_data = art.is_some_and(|art| {
        ART_SENT.lock().is_ok_and(|mut sent| {
            let sent = sent.get_or_insert_with(HashMap::new);
            let new = sent.get(device_id) != Some(&art.id);
            sent.insert(device_id.to_string(), art.id.clone());
            new
        })
    });
    add_art(&mut packet, art, include_data);
    super::desk_features::send(device_id, &packet);
}

/// `device_id`'s waiting seek / volume requests: gone with the phone.
pub(crate) fn forget_latest(device_id: &str) {
    if let Ok(mut latest) = LATEST.lock() {
        if let Some(latest) = latest.as_mut() {
            latest.retain(|(device, _, _), _| device != device_id);
        }
    }
}

/// A phone (re)connected: it gets the picture again with the next state.
pub(crate) fn forget_art_sent(device_id: &str) {
    if let Ok(mut sent) = ART_SENT.lock() {
        if let Some(sent) = sent.as_mut() {
            sent.remove(device_id);
        }
    }
}

/// The player a request acts on: the one it names, or none when that one has
/// gone (its buttons must not work another); naming none, the one playing,
/// else the one that played last, else the first.
fn target<'a>(
    players: &'a [Player],
    requested: Option<&str>,
    last_playing: &HashMap<String, Instant>,
) -> Option<&'a Player> {
    if let Some(name) = requested.filter(|name| !name.is_empty()) {
        return players.iter().find(|player| player.name == name);
    }
    active(players, last_playing).or(players.first())
}

/// What a phone's request only sets to an absolute value (a seek bar dragged
/// sends `SetPosition` up to 5 times a second): only the newest of each kind
/// is worth applying. A relative `Seek` or an action is never folded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Latest {
    Position,
    Volume,
}

impl Latest {
    pub(crate) fn of(packet: &NetworkPacket) -> Option<Self> {
        if packet.get_str("action").is_some() || packet.get_i64("Seek").is_some() {
            return None;
        }
        match (
            packet.get_i64("SetPosition").is_some(),
            packet.get_i64("setVolume").is_some(),
        ) {
            (true, false) => Some(Self::Position),
            (false, true) => Some(Self::Volume),
            _ => None,
        }
    }
}

/// The newest absolute request per phone, player and kind, waiting for the desk
/// thread. A drag queued one job per step: the one desk thread (unlock
/// answers and notifications wait behind it) replayed stale seeks for
/// seconds, and its full queue dropped the final one.
// Spelled out (not an alias): peers.rs's store-list test finds device-keyed stores by their type.
#[allow(clippy::type_complexity)]
static LATEST: Mutex<Option<HashMap<(String, String, Latest), NetworkPacket>>> = Mutex::new(None);

/// The player a request names ("" for the active one): each has its own
/// slot, so a drag on one player never swallows a request for another.
pub(crate) fn request_player(packet: &NetworkPacket) -> String {
    packet.get_str("player").unwrap_or_default().to_string()
}

/// Keeps `packet` as `device_id`'s newest of `kind` for its player; true
/// when no job is waiting for that slot yet (the caller queues one, which
/// takes it).
pub(crate) fn hold_latest(device_id: &str, kind: Latest, packet: NetworkPacket) -> bool {
    let key = (device_id.to_string(), request_player(&packet), kind);
    LATEST.lock().is_ok_and(|mut latest| {
        latest
            .get_or_insert_with(HashMap::new)
            .insert(key, packet)
            .is_none()
    })
}

/// The newest request of `kind` for `player` held for `device_id`, now taken.
pub(crate) fn take_latest(device_id: &str, player: &str, kind: Latest) -> Option<NetworkPacket> {
    LATEST
        .lock()
        .ok()?
        .as_mut()?
        .remove(&(device_id.to_string(), player.to_string(), kind))
}

/// Phones with a delayed refresh waiting, and whether another change came
/// in meanwhile: one settle thread per phone, however many requests.
static SETTLING: Mutex<Option<HashMap<String, bool>>> = Mutex::new(None);

/// A change for `device_id` needs a refresh a moment later; true when the
/// caller must start the thread (none is waiting for this phone).
fn settle_wanted(device_id: &str) -> bool {
    let Ok(mut settling) = SETTLING.lock() else {
        return false;
    };
    let settling = settling.get_or_insert_with(HashMap::new);
    match settling.get_mut(device_id) {
        Some(again) => {
            *again = true;
            false
        }
        None => {
            settling.insert(device_id.to_string(), false);
            true
        }
    }
}

/// The settle thread refreshed `device_id`: true when another change came
/// in since and it must wait and refresh once more.
fn settle_again(device_id: &str) -> bool {
    let Ok(mut settling) = SETTLING.lock() else {
        return false;
    };
    let settling = settling.get_or_insert_with(HashMap::new);
    match settling.get_mut(device_id) {
        Some(again) if *again => {
            *again = false;
            true
        }
        _ => {
            settling.remove(device_id);
            false
        }
    }
}

/// A phone's `desklink.mpris.request` for the desk's players. After a
/// change the phone gets the new state at once, and again a moment later:
/// players apply some changes asynchronously.
pub(crate) fn handle_request(device_id: &str, packet: &NetworkPacket) -> Result<(), String> {
    let from = Players::open()?;
    let players = players(&from);
    let last_playing = SHOWN
        .lock()
        .ok()
        .and_then(|shown| shown.as_ref().map(|shown| shown.last_playing.clone()))
        .unwrap_or_default();
    let target = target(&players, packet.get_str("player"), &last_playing);
    let mut changed = false;
    if let (Some(player), Some(action)) = (target, packet.get_str("action")) {
        if !matches!(
            action,
            "Play" | "Pause" | "PlayPause" | "Next" | "Previous" | "Stop"
        ) {
            return Err(format!("Unknown media action {action}"));
        }
        from.act(&player.bus_name, Act::Button(action))?;
        changed = true;
    }
    if let (Some(player), Some(offset_us)) = (target, packet.get_i64("Seek")) {
        from.act(&player.bus_name, Act::Seek { micros: offset_us })?;
        changed = true;
    }
    if let (Some(player), Some(position_ms)) = (target, packet.get_i64("SetPosition")) {
        if !player.can_seek {
            return Err(format!("{} does not allow seeking", player.name));
        }
        match super::media_seek::plan(
            player.track_id.as_deref(),
            position_ms,
            player.position_ms,
            player.length_ms,
        ) {
            super::media_seek::Plan::Absolute { track, micros } => {
                let track = track.as_str();
                from.act(&player.bus_name, Act::SetPosition { track, micros })?;
            }
            super::media_seek::Plan::Relative { micros } => {
                from.act(&player.bus_name, Act::Seek { micros })?;
            }
        }
        changed = true;
    }
    if let (Some(player), Some(volume)) = (target, packet.get_i64("setVolume")) {
        let level = (volume.clamp(0, 100) as f64) / 100.0;
        from.act(&player.bus_name, Act::Volume(level))?;
        changed = true;
    }
    // The state now (asked for, or just changed), not at the next poll. A
    // phone that asked a closed player for something sees it go.
    refresh_and_send(&from, device_id);
    if changed && settle_wanted(device_id) {
        // Not on the desk thread: it serves every phone and feature. One
        // thread per phone: a drag no longer starts one per step.
        let device_id = device_id.to_string();
        let spawned = std::thread::Builder::new()
            .name("desklink-media-settle".into())
            .spawn({
                let device_id = device_id.clone();
                move || loop {
                    std::thread::sleep(SETTLE);
                    if let Ok(from) = Players::open() {
                        refresh_and_send(&from, &device_id);
                    }
                    if !settle_again(&device_id) {
                        break;
                    }
                }
            });
        if spawned.is_err() {
            while settle_again(&device_id) {}
        }
    }
    Ok(())
}

/// How long after a change the state is read again.
const SETTLE: Duration = Duration::from_millis(300);

/// Reads the players now and sends `device_id` their state; the next poll
/// tells the other phones.
fn refresh_and_send(from: &Players, device_id: &str) {
    let players = players(from);
    if let Ok(mut shown) = SHOWN.lock() {
        let shown = shown.get_or_insert_with(Shown::default);
        let now = Instant::now();
        for player in players.iter().filter(|player| player.playing) {
            shown.last_playing.insert(player.bus_name.clone(), now);
        }
        shown.players = players;
        shown.key = None;
    }
    send_state_to(device_id);
}

#[cfg(test)]
mod latest_tests {
    use super::*;

    fn request(key: &str, value: i64) -> NetworkPacket {
        let mut packet = NetworkPacket::new("desklink.mpris.request");
        packet.set(key, value);
        packet
    }

    #[test]
    fn a_burst_of_seeks_runs_only_the_newest() {
        let device = format!("latest-{}", std::process::id());
        assert_eq!(
            Latest::of(&request("SetPosition", 1)),
            Some(Latest::Position)
        );
        assert_eq!(
            Latest::of(&request("Seek", 1)),
            None,
            "relative: never folded"
        );
        assert!(hold_latest(
            &device,
            Latest::Position,
            request("SetPosition", 10)
        ));
        assert!(!hold_latest(
            &device,
            Latest::Position,
            request("SetPosition", 20)
        ));
        assert!(!hold_latest(
            &device,
            Latest::Position,
            request("SetPosition", 30)
        ));
        // The volume has its own slot.
        assert!(hold_latest(
            &device,
            Latest::Volume,
            request("setVolume", 40)
        ));
        let newest = take_latest(&device, "", Latest::Position).unwrap();
        assert_eq!(newest.get_i64("SetPosition"), Some(30));
        assert_eq!(take_latest(&device, "", Latest::Position), None);
        assert_eq!(
            take_latest(&device, "", Latest::Volume)
                .unwrap()
                .get_i64("setVolume"),
            Some(40)
        );
        // Another player has its own slot.
        let mut other = request("SetPosition", 50);
        other.set("player", "vlc");
        assert!(hold_latest(&device, Latest::Position, other));
        assert!(hold_latest(
            &device,
            Latest::Position,
            request("SetPosition", 60)
        ));
        assert_eq!(
            take_latest(&device, "vlc", Latest::Position)
                .unwrap()
                .get_i64("SetPosition"),
            Some(50)
        );
        assert!(take_latest(&device, "", Latest::Position).is_some());
    }

    #[test]
    fn a_burst_of_changes_waits_on_one_settle_thread_per_phone() {
        let device = format!("settle-{}", std::process::id());
        assert!(settle_wanted(&device), "the first change starts the thread");
        assert!(!settle_wanted(&device), "the next ones ride on it");
        assert!(!settle_wanted(&device));
        assert!(settle_again(&device), "it refreshes once more for them");
        assert!(!settle_again(&device), "then it ends");
        assert!(
            settle_wanted(&device),
            "and a later change starts one again"
        );
        assert!(!settle_again(&device));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn two_players_with_one_name_get_stable_distinct_names() {
        let player = |bus: &str| super::Player {
            bus_name: bus.into(),
            name: "Firefox".into(),
            ..Default::default()
        };
        let mut players = vec![
            player("org.mpris.MediaPlayer2.a"),
            player("org.mpris.MediaPlayer2.b"),
        ];
        super::disambiguate(&mut players);
        assert_eq!(players[0].name, "Firefox");
        assert_eq!(players[1].name, "Firefox (2)");
    }

    #[test]
    fn the_player_reader_slows_down_when_nothing_plays() {
        use super::look_again_after;
        use std::time::Duration;
        assert_eq!(look_again_after(true, true), Duration::from_secs(2));
        assert!(look_again_after(false, true) > look_again_after(true, true));
        assert!(look_again_after(false, false) > look_again_after(false, true));
    }

    use super::*;

    fn player(name: &str, playing: bool) -> Player {
        Player {
            bus_name: format!("org.mpris.MediaPlayer2.{name}"),
            name: name.into(),
            title: format!("{name} track"),
            playing,
            can_seek: true,
            volume: 60,
            length_ms: 240_000,
            position_ms: 1000,
            ..Player::default()
        }
    }

    #[test]
    fn a_request_for_a_player_that_is_gone_reaches_no_other() {
        let players = [player("Spotify", false), player("Firefox", true)];
        let none = HashMap::new();
        let name = |found: Option<&Player>| found.map(|player| player.name.clone());
        assert_eq!(
            name(target(&players, Some("Spotify"), &none)),
            Some("Spotify".into())
        );
        assert_eq!(name(target(&players, Some("VLC"), &none)), None);
        assert_eq!(
            name(target(&players, None, &none)),
            Some("Firefox".into()),
            "playing"
        );
        assert_eq!(
            name(target(&players, Some(""), &none)),
            Some("Firefox".into())
        );
        let paused = [player("Spotify", false), player("Firefox", false)];
        let mut last = HashMap::new();
        last.insert("org.mpris.MediaPlayer2.Spotify".to_string(), Instant::now());
        assert_eq!(
            name(target(&paused, None, &last)),
            Some("Spotify".into()),
            "last active"
        );
        assert_eq!(
            name(target(&paused, None, &HashMap::new())),
            Some("Firefox".into())
        );
        assert!(target(&[], None, &none).is_none());
    }

    /// A seek while paused, and buttons that come and go, reach the phone.
    #[test]
    fn what_the_phone_shows_of_a_paused_player_is_a_change() {
        let key = |player: &Player| shown_key(std::slice::from_ref(player), Some(player), None);
        let paused = player("Spotify", false);
        let playing = player("Spotify", true);
        let moved = |player: &Player| Player {
            position_ms: 90_000,
            ..player.clone()
        };
        assert_eq!(key(&paused), key(&paused.clone()));
        assert_ne!(key(&paused), key(&moved(&paused)));
        assert_eq!(key(&playing), key(&moved(&playing)), "it moves by itself");
        for changed in [
            Player {
                can_go_next: true,
                ..paused.clone()
            },
            Player {
                album: "Another".into(),
                ..paused.clone()
            },
            Player {
                length_ms: 1,
                ..paused.clone()
            },
        ] {
            assert_ne!(key(&paused), key(&changed));
        }
    }

    #[test]
    fn no_players_is_an_empty_list() {
        let packet = state_packet(&[], None);
        assert_eq!(packet.body.get("playerList"), Some(&serde_json::json!([])));
        assert!(!packet.body.contains_key("player"));
    }

    #[test]
    fn the_playing_player_is_the_one_shown_else_the_last_that_played() {
        let players = [player("Spotify", false), player("Firefox", true)];
        let packet = state_packet(&players, active(&players, &HashMap::new()));
        assert_eq!(packet.get_str("player"), Some("Firefox"));
        assert_eq!(packet.get_bool("isPlaying"), Some(true));
        assert_eq!(packet.get_i64("length"), Some(240_000));
        assert_eq!(packet.get_i64("pos"), Some(1000));
        assert_eq!(packet.get_i64("volume"), Some(60));
        assert_eq!(
            packet.body.get("playerList"),
            Some(&serde_json::json!(["Spotify", "Firefox"]))
        );
        assert_eq!(
            packet.body.get("playingList"),
            Some(&serde_json::json!(["Firefox"])),
            "MEDIA-1: the playing players are named"
        );

        let paused = [player("Spotify", false), player("Firefox", false)];
        let mut last = HashMap::new();
        last.insert("org.mpris.MediaPlayer2.Spotify".to_string(), Instant::now());
        assert_eq!(
            active(&paused, &last).map(|p| p.name.as_str()),
            Some("Spotify")
        );
    }
}
