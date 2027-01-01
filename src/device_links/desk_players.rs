//! The Linux media players: MPRIS on the session bus. What a phone is told and may ask for is `mpris.rs`;
//! another system's file (`engine/src/os/<system>/desk_players.rs`) answers to the same names.
//!
//! Sibling edges: `mpris` (the [`Player`] it fills, the [`Act`]s it carries out).

use std::sync::mpsc::Sender;

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use super::mpris::{Act, Player};

const ROOT: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PATH: &str = "/org/mpris/MediaPlayer2";

/// The way to this computer's players.
pub(crate) struct Players(gio::DBusConnection);

impl Players {
    pub(crate) fn open() -> Result<Self, String> {
        gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
            .map(Self)
            .map_err(|error| error.to_string())
    }

    /// The players now, in no order; `None` when they could not be asked.
    pub(crate) fn read(&self) -> Option<Vec<Player>> {
        let bus = &self.0;
        let reply = bus
            .call_sync(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "ListNames",
                None,
                None,
                gio::DBusCallFlags::NONE,
                1000,
                gio::Cancellable::NONE,
            )
            .ok()?;
        let names = reply
            .child_value(0)
            .get::<Vec<String>>()
            .unwrap_or_default();
        // MEDIA-10: each player is read on its own thread, so one slow player
        // costs its own timeout, not everyone's.
        Some(std::thread::scope(|scope| {
            let reads: Vec<_> = player_names(&names)
                .into_iter()
                .map(|name| scope.spawn(move || read_player(bus, name)))
                .collect();
            reads
                .into_iter()
                .filter_map(|read| read.join().ok().flatten())
                .collect()
        }))
    }

    /// Tells `changed` when a player starts, quits or says something changed, for as long as the process lives.
    pub(crate) fn watch(&self, changed: Sender<()>) {
        // A player starts or quits.
        let _ = self.0.signal_subscribe(
            Some("org.freedesktop.DBus"),
            Some("org.freedesktop.DBus"),
            Some("NameOwnerChanged"),
            Some("/org/freedesktop/DBus"),
            Some(ROOT),
            gio::DBusSignalFlags::MATCH_ARG0_NAMESPACE,
            {
                let changed = changed.clone();
                move |_, _, _, _, _, _| {
                    let _ = changed.send(());
                }
            },
        );
        // A player's state, track or volume changes.
        let _ = self.0.signal_subscribe(
            None,
            Some("org.freedesktop.DBus.Properties"),
            Some("PropertiesChanged"),
            Some(PATH),
            None,
            gio::DBusSignalFlags::NONE,
            move |_, _, _, _, _, _| {
                let _ = changed.send(());
            },
        );
    }

    /// Does `act` with the player whose [`Player::bus_name`] is `id`.
    pub(crate) fn act(&self, id: &str, act: Act) -> Result<(), String> {
        let bus = &self.0;
        match act {
            Act::Button(name) => call(bus, id, name, None),
            Act::Seek { micros } => call(bus, id, "Seek", Some(micros.to_variant())),
            Act::SetPosition { track, micros } => {
                let path = glib::variant::ObjectPath::try_from(track)
                    .map_err(|error| error.to_string())?;
                let args = glib::Variant::tuple_from_iter([path.to_variant(), micros.to_variant()]);
                call_with(bus, id, "SetPosition", Some(&args))
            }
            Act::Volume(level) => bus
                .call_sync(
                    Some(id),
                    PATH,
                    "org.freedesktop.DBus.Properties",
                    "Set",
                    Some(&(PLAYER, "Volume", level.to_variant()).to_variant()),
                    None,
                    gio::DBusCallFlags::NONE,
                    1000,
                    gio::Cancellable::NONE,
                )
                .map(|_| ())
                .map_err(|error| error.to_string()),
        }
    }
}

/// Title, artist, album, length (ms), art URL and track id from MPRIS
/// `Metadata` (`a{sv}`).
pub(crate) fn metadata(
    value: &glib::Variant,
) -> (String, String, String, i64, Option<String>, Option<String>) {
    let dict =
        glib::VariantDict::new(Some(value).filter(|v| v.type_() == glib::VariantTy::VARDICT));
    let text = |key: &str| {
        dict.lookup::<String>(key)
            .ok()
            .flatten()
            .unwrap_or_default()
    };
    let artist = dict
        .lookup::<Vec<String>>("xesam:artist")
        .ok()
        .flatten()
        .map(|artists| artists.join(", "))
        .unwrap_or_default();
    let length_us = dict
        .lookup_value("mpris:length", None)
        .and_then(|length| {
            length
                .get::<i64>()
                .or_else(|| length.get::<u64>().map(|v| v as i64))
        })
        .unwrap_or(0);
    let track = dict
        .lookup_value("mpris:trackid", None)
        .and_then(|id| id.str().map(str::to_string));
    let art = dict
        .lookup::<String>("mpris:artUrl")
        .ok()
        .flatten()
        .filter(|url| !url.is_empty());
    let page = dict.lookup::<String>("xesam:url").ok().flatten();
    let art = usable_art(art, page.as_deref(), local_art);
    (
        text("xesam:title"),
        artist,
        text("xesam:album"),
        length_us / 1000,
        art,
        track,
    )
}

/// The art URL to read: the player's own; a local file this process cannot
/// see at its path is looked up with `find` (a Flatpak app's private /tmp);
/// failing that, a YouTube video's thumbnail from the page URL, else none.
fn usable_art(
    art: Option<String>,
    page: Option<&str>,
    find: impl Fn(&std::path::Path) -> Option<std::path::PathBuf>,
) -> Option<String> {
    art.and_then(|url| {
        if !url.to_ascii_lowercase().starts_with("file://") {
            return Some(url);
        }
        let path = gio::File::for_uri(&url).path()?;
        find(&path).map(|found| gio::File::for_path(found).uri().to_string())
    })
    .or_else(|| page.and_then(youtube_thumbnail))
}

/// Where a player's local art file really is. A Flatpak app (Chrome, for
/// one) writes `/tmp/<name>` in its own /tmp, which the host sees as
/// `$XDG_RUNTIME_DIR/.flatpak/<app>/tmp/<name>`; only a file directly in
/// /tmp is looked for there.
fn local_art(path: &std::path::Path) -> Option<std::path::PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    let name = path.file_name()?;
    if path.parent() != Some(std::path::Path::new("/tmp")) {
        return None;
    }
    std::fs::read_dir(glib::user_runtime_dir().join(".flatpak"))
        .ok()?
        .flatten()
        .map(|app| app.path().join("tmp").join(name))
        .find(|candidate| candidate.is_file())
}

/// `https://i.ytimg.com/vi/<id>/hqdefault.jpg` for a YouTube video page:
/// youtube.com (www., m., music.) `/watch?v=<id>`, `/shorts/<id>`,
/// `/embed/<id>`, `/live/<id>`, or `youtu.be/<id>`.
fn youtube_thumbnail(page: &str) -> Option<String> {
    let rest = page
        .strip_prefix("https://")
        .or_else(|| page.strip_prefix("http://"))?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.to_ascii_lowercase();
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let path = path.split('#').next().unwrap_or_default();
    let id = match host.as_str() {
        "youtu.be" => path.split('/').next()?,
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com" => {
            match path.split_once('/') {
                Some(("shorts" | "embed" | "live", id)) => id.split('/').next()?,
                _ if path == "watch" => query
                    .split(['&', '#'])
                    .find_map(|pair| pair.strip_prefix("v="))?,
                _ => return None,
            }
        }
        _ => return None,
    };
    let valid = id.len() == 11
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    valid.then(|| format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"))
}

/// Every property of `interface` on player `name`, in one call; `None` when it does not answer.
fn all_properties(
    bus: &gio::DBusConnection,
    name: &str,
    interface: &str,
) -> Option<glib::VariantDict> {
    let reply = bus
        .call_sync(
            Some(name),
            PATH,
            "org.freedesktop.DBus.Properties",
            "GetAll",
            Some(&(interface,).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            500,
            gio::Cancellable::NONE,
        )
        .ok()?;
    let all = reply.child_value(0);
    (all.type_() == glib::VariantTy::VARDICT).then(|| glib::VariantDict::new(Some(&all)))
}

fn read_player(bus: &gio::DBusConnection, bus_name: &str) -> Option<Player> {
    // One that hangs cannot be played or paused either: it is not offered.
    let player = all_properties(bus, bus_name, PLAYER)?;
    let root = all_properties(bus, bus_name, ROOT).unwrap_or_default();
    let flag = |key: &str| player.lookup::<bool>(key).ok().flatten().unwrap_or(false);
    let name = root
        .lookup::<String>("Identity")
        .ok()
        .flatten()
        .unwrap_or_else(|| {
            bus_name
                .trim_start_matches("org.mpris.MediaPlayer2.")
                .to_string()
        });
    let (title, artist, album, length_ms, art_url, track_id) = player
        .lookup_value("Metadata", None)
        .map(|value| metadata(&value))
        .unwrap_or_default();
    Some(Player {
        bus_name: bus_name.to_string(),
        name,
        title,
        artist,
        album,
        length_ms,
        position_ms: player
            .lookup::<i64>("Position")
            .ok()
            .flatten()
            .map_or(0, |us| us / 1000),
        playing: player
            .lookup::<String>("PlaybackStatus")
            .ok()
            .flatten()
            .is_some_and(|status| status == "Playing"),
        can_play: flag("CanPlay"),
        can_pause: flag("CanPause"),
        can_go_next: flag("CanGoNext"),
        can_go_previous: flag("CanGoPrevious"),
        can_seek: flag("CanSeek"),
        volume: player
            .lookup::<f64>("Volume")
            .ok()
            .flatten()
            .map_or(100, |volume| {
                (volume * 100.0).round().clamp(0.0, 100.0) as i64
            }),
        art_url,
        track_id,
    })
}

/// `playerctld` re-exports whichever player is active: listing it as well
/// showed every player twice, and acting through it raced the real one.
const PROXIES: [&str; 1] = ["org.mpris.MediaPlayer2.playerctld"];

/// The MPRIS players among the session bus's names, proxies left out.
fn player_names(names: &[String]) -> Vec<&str> {
    names
        .iter()
        .map(String::as_str)
        .filter(|name| name.starts_with("org.mpris.MediaPlayer2."))
        .filter(|name| !PROXIES.contains(name))
        // DeskLink's own exports of phone players: never echoed to a phone.
        .filter(|name| !name.starts_with(crate::phone_mpris::BUS_PREFIX))
        .collect()
}

fn call(
    bus: &gio::DBusConnection,
    name: &str,
    method: &str,
    argument: Option<glib::Variant>,
) -> Result<(), String> {
    let parameters = argument.map(|argument| glib::Variant::tuple_from_iter([argument]));
    call_with(bus, name, method, parameters.as_ref())
}

fn call_with(
    bus: &gio::DBusConnection,
    name: &str,
    method: &str,
    parameters: Option<&glib::Variant>,
) -> Result<(), String> {
    bus.call_sync(
        Some(name),
        PATH,
        PLAYER,
        method,
        parameters,
        None,
        gio::DBusCallFlags::NONE,
        1000,
        gio::Cancellable::NONE,
    )
    .map(|_| ())
    .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_playerctld_proxy_is_not_a_player() {
        let names: Vec<String> = [
            "org.freedesktop.DBus",
            "org.mpris.MediaPlayer2.spotify",
            "org.mpris.MediaPlayer2.playerctld",
            "org.mpris.MediaPlayer2.DeskLink.phone_4f2a",
            "org.mpris.MediaPlayer2.firefox.instance_1_42",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            player_names(&names),
            [
                "org.mpris.MediaPlayer2.spotify",
                "org.mpris.MediaPlayer2.firefox.instance_1_42"
            ]
        );
    }

    /// A hung video player was shown as "org.gnome.Showtime", with a play button that did nothing.
    #[test]
    fn a_player_that_does_not_answer_is_not_offered() {
        let Ok(players) = Players::open() else {
            return; // no session bus here
        };
        let name = format!("org.mpris.MediaPlayer2.silent_{}", std::process::id());
        let owned = players.0.call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "RequestName",
            Some(&(name.as_str(), 0u32).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            1000,
            gio::Cancellable::NONE,
        );
        assert!(owned.is_ok(), "{owned:?}");
        let seen = players.read().expect("the bus answers");
        assert!(seen.iter().all(|player| player.bus_name != name));
    }

    #[test]
    fn youtube_pages_give_their_thumbnail() {
        let thumb = |id: &str| Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"));
        for (page, expected) in [
            (
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
                thumb("dQw4w9WgXcQ"),
            ),
            (
                "https://youtube.com/watch?list=PL1&v=dQw4w9WgXcQ&t=42",
                thumb("dQw4w9WgXcQ"),
            ),
            (
                "https://music.youtube.com/watch?v=abc-DEF_123",
                thumb("abc-DEF_123"),
            ),
            (
                "https://m.youtube.com/watch?v=dQw4w9WgXcQ#t=1",
                thumb("dQw4w9WgXcQ"),
            ),
            ("https://youtu.be/dQw4w9WgXcQ?si=xyz", thumb("dQw4w9WgXcQ")),
            (
                "https://www.youtube.com/shorts/dQw4w9WgXcQ",
                thumb("dQw4w9WgXcQ"),
            ),
            (
                "http://www.youtube.com/embed/dQw4w9WgXcQ",
                thumb("dQw4w9WgXcQ"),
            ),
            ("https://www.youtube.com/", None),
            ("https://www.youtube.com/watch?v=short", None),
            ("https://www.youtube.com/watch?v=dQw4w9WgXc%22", None),
            ("https://evil.example/watch?v=dQw4w9WgXcQ", None),
            ("https://youtube.com.evil.example/watch?v=dQw4w9WgXcQ", None),
            ("file:///home/me/song.mp3", None),
        ] {
            assert_eq!(youtube_thumbnail(page), expected, "{page}");
        }
    }

    #[test]
    fn unreadable_local_art_is_found_or_falls_back_to_the_video_thumbnail() {
        use std::path::{Path, PathBuf};
        let page = Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        let chrome = Some("file:///tmp/.com.google.Chrome.Ab12Cd".to_string());
        let thumb = Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg".to_string());
        let nowhere = |_: &Path| None;
        // Chrome's Flatpak /tmp, seen from the host.
        let flatpak = |path: &Path| {
            Some(
                PathBuf::from("/run/user/1000/.flatpak/com.google.Chrome/tmp")
                    .join(path.file_name()?),
            )
        };
        assert_eq!(
            usable_art(chrome.clone(), None, flatpak).as_deref(),
            Some("file:///run/user/1000/.flatpak/com.google.Chrome/tmp/.com.google.Chrome.Ab12Cd")
        );
        assert_eq!(
            usable_art(chrome.clone(), page, nowhere),
            thumb,
            "not found anywhere"
        );
        assert_eq!(usable_art(chrome, None, nowhere), None);
        assert_eq!(usable_art(None, page, nowhere), thumb, "no art at all");
        assert_eq!(
            usable_art(None, Some("https://example.com/"), nowhere),
            None
        );
        let remote = Some("https://example.com/a.jpg".to_string());
        assert_eq!(usable_art(remote.clone(), page, nowhere), remote);
        assert_eq!(
            local_art(Path::new("/tmp/../etc/no-such-desklink-file")),
            None
        );
    }

    #[test]
    fn mpris_metadata_maps_to_the_phones_fields() {
        let dict = glib::VariantDict::new(None);
        dict.insert("xesam:title", "Blurred");
        dict.insert(
            "xesam:artist",
            vec!["Kiasmos".to_string(), "Guest".to_string()],
        );
        dict.insert("xesam:album", "Blurred EP");
        dict.insert("mpris:length", 281_000_000i64);
        dict.insert("mpris:artUrl", "https://example.com/a.jpg");
        let (title, artist, album, length_ms, art, _) = metadata(&dict.end());
        assert_eq!(title, "Blurred");
        assert_eq!(artist, "Kiasmos, Guest");
        assert_eq!(album, "Blurred EP");
        assert_eq!(length_ms, 281_000);
        assert_eq!(art.as_deref(), Some("https://example.com/a.jpg"));
        let (title, _, _, length_ms, art, _) = metadata(&glib::VariantDict::new(None).end());
        assert!(title.is_empty() && length_ms == 0 && art.is_none());
    }
}
