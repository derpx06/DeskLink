//! The media players on Windows: the same list the volume flyout shows (System Media Transport Controls).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};

use windows::ApplicationModel::AppInfo;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};

use crate::device_links::mpris::{Act, Player};

/// Windows counts time in tenths of a microsecond.
const TICKS_PER_MS: i64 = 10_000;
/// The player's own picture is not read beyond this.
const MAX_ART: u64 = 8 * 1024 * 1024;

static CHANGED: OnceLock<Sender<()>> = OnceLock::new();
/// Players whose changes are listened to (dropping one ends that).
static HEARD: Mutex<Option<HashMap<String, Session>>> = Mutex::new(None);

/// Players whose track details changed since their picture was read: a cover often comes after the title.
static NEW_ART: Mutex<Option<HashSet<String>>> = Mutex::new(None);

pub(crate) struct Players(Manager);

fn words(error: windows::core::Error) -> String {
    error.message()
}

impl Players {
    pub(crate) fn open() -> Result<Self, String> {
        Manager::RequestAsync()
            .and_then(|asked| asked.join())
            .map(Self)
            .map_err(words)
    }

    /// Every player with its id: the app's, and `|2`, `|3` behind it for more players of one app.
    fn sessions(&self) -> windows::core::Result<Vec<(String, Session)>> {
        let sessions = self.0.GetSessions()?;
        let mut seen = HashMap::new();
        let mut found = Vec::new();
        for index in 0..sessions.Size()? {
            let session = sessions.GetAt(index)?;
            if let Ok(app) = session.SourceAppUserModelId() {
                found.push((numbered(&mut seen, &app.to_string()), session));
            }
        }
        Ok(found)
    }

    pub(crate) fn read(&self) -> Option<Vec<Player>> {
        let sessions: Vec<(String, Session)> = self
            .sessions()
            .ok()?
            .into_iter()
            // DeskLink's own entry is the phone's music: never told back to a phone.
            .filter(|(app, _)| !is_ours(app))
            .collect();
        listen(&sessions);
        Some(
            sessions
                .iter()
                .filter_map(|(app, session)| player(app, session).ok())
                .collect(),
        )
    }

    pub(crate) fn watch(&self, changed: Sender<()>) {
        let _ = CHANGED.set(changed);
        let _ = self.0.SessionsChanged(&TypedEventHandler::new(|_, _| {
            tell();
            Ok(())
        }));
    }

    pub(crate) fn act(&self, id: &str, act: Act) -> Result<(), String> {
        let sessions = self.sessions().map_err(words)?;
        let (_, session) = sessions
            .into_iter()
            .find(|(known, _)| known == id)
            .ok_or("That player has closed")?;
        let asked = match act {
            Act::Button("Play") => session.TryPlayAsync(),
            Act::Button("Pause") => session.TryPauseAsync(),
            Act::Button("PlayPause") => session.TryTogglePlayPauseAsync(),
            Act::Button("Next") => session.TrySkipNextAsync(),
            Act::Button("Previous") => session.TrySkipPreviousAsync(),
            Act::Button("Stop") => session.TryStopAsync(),
            Act::Button(other) => return Err(format!("Unknown media action {other}")),
            Act::Seek { micros } => position(&session)
                .and_then(|now| session.TryChangePlaybackPositionAsync((now + micros * 10).max(0))),
            Act::SetPosition { micros, .. } => {
                session.TryChangePlaybackPositionAsync(micros.max(0) * 10)
            }
            Act::Volume(_) => {
                return Err("Windows does not let your device change this player's volume".into())
            }
        };
        match asked.and_then(|asked| asked.join()).map_err(words)? {
            true => Ok(()),
            false => Err("The player did not take it".into()),
        }
    }
}

// ponytail: by Windows' order, so when the first of two closes the second takes its id.
fn numbered(seen: &mut HashMap<String, usize>, app: &str) -> String {
    let count = seen.entry(app.to_string()).or_insert(0);
    *count += 1;
    if *count == 1 {
        app.to_string()
    } else {
        format!("{app}|{count}")
    }
}

/// The app of a player's id.
fn app_of(id: &str) -> &str {
    id.split('|').next().unwrap_or(id)
}

fn is_ours(app: &str) -> bool {
    app.to_ascii_lowercase().contains("desklink")
}

fn tell() {
    if let Some(changed) = CHANGED.get() {
        let _ = changed.send(());
    }
}

/// Hears of changes from every player, new ones included.
fn listen(sessions: &[(String, Session)]) {
    if CHANGED.get().is_none() {
        return;
    }
    let Ok(mut heard) = HEARD.lock() else {
        return;
    };
    let heard = heard.get_or_insert_with(HashMap::new);
    heard.retain(|app, _| sessions.iter().any(|(known, _)| known == app));
    for (app, session) in sessions {
        if heard.contains_key(app) {
            continue;
        }
        let _ = session.PlaybackInfoChanged(&TypedEventHandler::new(|_, _| {
            tell();
            Ok(())
        }));
        let id = app.clone();
        let _ = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            if let Ok(mut new) = NEW_ART.lock() {
                new.get_or_insert_with(HashSet::new).insert(id.clone());
            }
            tell();
            Ok(())
        }));
        heard.insert(app.clone(), session.clone());
    }
}

/// Where the track is now, in Windows' ticks: the last report, moved on while it plays.
fn position(session: &Session) -> windows::core::Result<i64> {
    let timeline = session.GetTimelineProperties()?;
    let mut at = timeline.Position()?.Duration;
    if session.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing {
        let reported = timeline.LastUpdatedTime()?.UniversalTime;
        // SAFETY: no arguments.
        let now = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() };
        let now = (i64::from(now.dwHighDateTime) << 32) | i64::from(now.dwLowDateTime);
        // A player that never reports has the year 1601 here.
        if reported > 0 {
            at += (now - reported).max(0);
        }
    }
    Ok(at.min(timeline.EndTime()?.Duration.max(0)))
}

fn player(app: &str, session: &Session) -> windows::core::Result<Player> {
    let media = session.TryGetMediaPropertiesAsync()?.join()?;
    let info = session.GetPlaybackInfo()?;
    let controls = info.Controls()?;
    let timeline = session.GetTimelineProperties()?;
    let title = media.Title()?.to_string();
    let artist = media.Artist()?.to_string();
    let album = media.AlbumTitle()?.to_string();
    let art_url = media
        .Thumbnail()
        .ok()
        .and_then(|picture| art_file(app, &format!("{title}|{artist}|{album}"), &picture));
    Ok(Player {
        bus_name: app.to_string(),
        name: app_name(app_of(app)),
        length_ms: (timeline.EndTime()?.Duration - timeline.StartTime()?.Duration).max(0)
            / TICKS_PER_MS,
        position_ms: position(session)? / TICKS_PER_MS,
        playing: info.PlaybackStatus()? == Status::Playing,
        can_play: controls.IsPlayEnabled()?,
        can_pause: controls.IsPauseEnabled()?,
        can_go_next: controls.IsNextEnabled()?,
        can_go_previous: controls.IsPreviousEnabled()?,
        can_seek: controls.IsPlaybackPositionEnabled()?,
        // Below zero: Windows lets nobody set one player's volume, and the phone shows no slider then.
        volume: -1,
        // `media_seek` moves to a place only in a track that has a name.
        track_id: Some(format!("/desklink/{}", title.len())),
        title,
        artist,
        album,
        art_url,
    })
}

/// The app's name for people: from Windows, else from its id (`Spotify.exe`, `Mozilla.Firefox_x!App`).
fn app_name(app: &str) -> String {
    AppInfo::GetFromAppUserModelId(&app.into())
        .and_then(|info| info.DisplayInfo()?.DisplayName())
        .map(|name| name.to_string())
        .ok()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| name_from_id(app))
}

fn name_from_id(app: &str) -> String {
    let file = app.rsplit(['\\', '/']).next().unwrap_or(app);
    let package = file.split(['!', '_']).next().unwrap_or(file);
    let name = package
        .strip_suffix(".exe")
        .unwrap_or(package)
        .rsplit('.')
        .next()
        .unwrap_or(package);
    let mut letters = name.chars();
    letters.next().map_or_else(
        || app.to_string(),
        |first| first.to_uppercase().chain(letters).collect(),
    )
}

/// The player's picture as a file the shared artwork code can read. One per player, read once per track and again when
/// the player says its details changed.
fn art_file(app: &str, track: &str, picture: &IRandomAccessStreamReference) -> Option<String> {
    static LAST: Mutex<Option<HashMap<String, (String, String)>>> = Mutex::new(None);
    let known = LAST
        .lock()
        .ok()?
        .as_ref()
        .and_then(|last| last.get(app).cloned());
    let changed = NEW_ART
        .lock()
        .ok()?
        .as_mut()
        .is_some_and(|new| new.remove(app));
    let same_track = known.filter(|(of, _)| of == track).map(|(_, url)| url);
    if same_track.is_some() && !changed {
        return same_track;
    }
    let Ok(bytes) = read_picture(picture) else {
        return same_track;
    };
    // The same picture keeps its address, so it is not sent to the phones again.
    let on_disk = same_track
        .as_ref()
        .and_then(|url| gtk::glib::filename_from_uri(url).ok())
        .and_then(|(path, _)| std::fs::read(path).ok());
    if on_disk.as_ref() == Some(&bytes) {
        return same_track;
    }
    let dir: PathBuf = gtk::glib::user_cache_dir().join("desklink").join("art");
    crate::device_links::private_fs::create_dir_all(&dir).ok()?;
    // A new name per picture: the artwork is remembered by its address.
    let path = dir.join(format!("{}.img", uuid::Uuid::new_v4().simple()));
    crate::device_links::private_fs::write(&path, &bytes).ok()?;
    let url = gtk::glib::filename_to_uri(&path, None).ok()?.to_string();
    let old = LAST
        .lock()
        .ok()?
        .get_or_insert_with(HashMap::new)
        .insert(app.to_string(), (track.to_string(), url.clone()));
    if let Some((old, _)) = old.and_then(|(_, url)| gtk::glib::filename_from_uri(&url).ok()) {
        let _ = std::fs::remove_file(old);
    }
    Some(url)
}

fn read_picture(picture: &IRandomAccessStreamReference) -> windows::core::Result<Vec<u8>> {
    let stream = picture.OpenReadAsync()?.join()?;
    let size = stream.Size()?;
    if size > MAX_ART {
        // Half a picture is a broken one: better none.
        return Err(windows::core::Error::empty());
    }
    let reader = DataReader::CreateDataReader(&stream)?;
    let read = reader.LoadAsync(size as u32)?.join()?;
    let mut bytes = vec![0u8; read as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_is_named_for_people() {
        assert_eq!(name_from_id("Spotify.exe"), "Spotify");
        assert_eq!(
            name_from_id(r"C:\Program Files\VideoLAN\VLC\vlc.exe"),
            "Vlc"
        );
        assert_eq!(
            name_from_id("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"),
            "SpotifyMusic"
        );
        assert!(is_ours("DeskLink.App") && !is_ours("Spotify.exe"));
    }

    #[test]
    fn two_players_of_one_app_have_their_own_ids() {
        let mut seen = HashMap::new();
        let ids = ["Chrome", "Spotify.exe", "Chrome"].map(|app| numbered(&mut seen, app));
        assert_eq!(ids, ["Chrome", "Spotify.exe", "Chrome|2"]);
        assert_eq!(app_of(&ids[2]), "Chrome");
        assert_eq!(app_of(&ids[1]), "Spotify.exe");
    }

    #[test]
    fn the_players_can_be_asked() {
        let players = Players::open().expect("media controls");
        assert!(players.read().is_some());
        assert!(players.act("no.such.player", Act::Button("Play")).is_err());
    }
}
