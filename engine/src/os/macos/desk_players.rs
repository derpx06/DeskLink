//! What plays on this Mac, and its buttons.
//!
//! macOS has "Now Playing" for every app, but shows it to no other one. Music and Spotify can be asked directly, which
//! the person allows once for each; nothing else that plays can be seen.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2_app_kit::NSRunningApplication;
use objc2_foundation::{NSDistributedNotificationCenter, NSNotification, NSString};

use crate::device_links::mpris::{Act, Player};

/// How long a player may take. The first time macOS asks the person, who needs a moment.
const ANSWER_WITHIN: Duration = Duration::from_secs(20);
/// Between the parts of an answer: no title has it.
const BETWEEN: char = '\u{1f}';
/// macOS' number for "the person did not allow this" (`errAEEventNotPermitted`).
const NOT_ALLOWED: &str = "-1743";

struct App {
    id: &'static str,
    name: &'static str,
    /// What it posts when something about its playing changes.
    news: &'static str,
    /// AppleScript for the track's own id, its length in milliseconds and its picture's address.
    track: &'static str,
    length: &'static str,
    art: &'static str,
    stop: &'static str,
}

const APPS: [App; 2] = [
    App {
        id: "com.apple.Music",
        name: "Music",
        news: "com.apple.Music.playerInfo",
        track: "persistent ID of current track",
        length: "((duration of current track) * 1000) as integer",
        art: "\"\"",
        stop: "stop",
    },
    App {
        id: "com.spotify.client",
        name: "Spotify",
        news: "com.spotify.client.PlaybackStateChanged",
        track: "id of current track",
        length: "(duration of current track) as integer",
        art: "artwork url of current track",
        stop: "pause",
    },
];

impl App {
    fn running(&self) -> bool {
        objc2::rc::autoreleasepool(|_| {
            !NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(
                self.id,
            ))
            .is_empty()
        })
    }

    /// Runs `body` inside a `tell` to this app, with `arguments` as `argv`.
    fn tell(&self, body: &str, arguments: &[&str]) -> Result<String, String> {
        let script = format!(
            "on run argv\ntell application id \"{}\"\n{body}\nend tell\nend run",
            self.id
        );
        let answer = run_script(&script, arguments);
        if answer
            .as_ref()
            .is_err_and(|error| error.contains(NOT_ALLOWED))
        {
            let words = format!(
                "macOS does not let DeskLink ask {0} what it plays. Allow it in System Settings, Privacy & Security, \
                 Automation, DeskLink, {0}.",
                self.name
            );
            // Said once: the players are looked at every few seconds.
            static SAID: Mutex<Vec<&str>> = Mutex::new(Vec::new());
            if let Ok(mut said) = SAID.lock() {
                if !said.contains(&self.id) {
                    said.push(self.id);
                    super::notice(words.clone());
                }
            }
            return Err(words);
        }
        answer.map_err(|error| {
            debug_log!("[Media] {}: {}", self.name, error.trim());
            "The player did not take it".to_string()
        })
    }

    fn read(&self) -> Option<Player> {
        // Whole numbers only: a fraction is written with the comma or the point of the person's language.
        let body = format!(
            "set s to character id 31\n\
             if player state is stopped then return \"\"\n\
             set p to \"0\"\n\
             if player state is playing then set p to \"1\"\n\
             return p & s & (name of current track) & s & (artist of current track) & s & (album of current track) & s \
             & ({}) & s & ((player position * 1000) as integer) & s & (sound volume as integer) & s & ({}) & s & ({})",
            self.length, self.track, self.art
        );
        let mut player = self.parse(&self.tell(&body, &[]).ok()?)?;
        if player.art_url.is_none() {
            player.art_url = self.art_file(player.track_id.as_deref()?);
        }
        Some(player)
    }

    fn parse(&self, answer: &str) -> Option<Player> {
        let parts: Vec<&str> = answer.trim_end_matches('\n').split(BETWEEN).collect();
        let [playing, title, artist, album, length, position, volume, track, art] = parts[..]
        else {
            return None;
        };
        let number = |text: &str| text.trim().parse::<i64>().unwrap_or(0).max(0);
        let some = |text: &str| Some(text.to_string()).filter(|text| !text.is_empty());
        let length = number(length);
        Some(Player {
            bus_name: self.id.into(),
            name: self.name.into(),
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            length_ms: length,
            position_ms: number(position),
            playing: playing == "1",
            can_play: true,
            can_pause: true,
            can_go_next: true,
            can_go_previous: true,
            can_seek: length > 0,
            volume: number(volume).min(100),
            art_url: some(art),
            track_id: some(track),
        })
    }

    /// Music's own picture as a file the shared artwork code can read, written once for each track.
    fn art_file(&self, track: &str) -> Option<String> {
        static LAST: Mutex<Option<(String, Option<String>)>> = Mutex::new(None);
        let mut last = LAST.lock().ok()?;
        if let Some((of, url)) = &*last {
            if of == track {
                return url.clone();
            }
        }
        let dir: PathBuf = gtk::glib::user_cache_dir().join("desklink").join("art");
        crate::device_links::private_fs::create_dir_all(&dir).ok()?;
        // A new name for each picture: the artwork is remembered by its address.
        let path = dir.join(format!("{}.img", uuid::Uuid::new_v4().simple()));
        let written = self.tell(
            "set picture to raw data of artwork 1 of current track\n\
             set f to open for access (POSIX file (item 1 of argv)) with write permission\n\
             write picture to f\n\
             close access f",
            &[path.to_str()?],
        );
        let url = (written.ok())
            .and_then(|_| gtk::glib::filename_to_uri(&path, None).ok())
            .map(|url| url.to_string());
        if let Some((_, Some(old))) = last.replace((track.to_string(), url.clone())) {
            if let Ok((old, _)) = gtk::glib::filename_from_uri(&old) {
                let _ = std::fs::remove_file(old);
            }
        }
        url
    }
}

/// Runs an AppleScript, for [`ANSWER_WITHIN`] at most.
fn run_script(script: &str, arguments: &[&str]) -> Result<String, String> {
    let mut child = Command::new("/usr/bin/osascript")
        .args(["-e", script])
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    let until = Instant::now() + ANSWER_WITHIN;
    let status = loop {
        match child.try_wait().map_err(|error| error.to_string())? {
            Some(status) => break status,
            None if Instant::now() >= until => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("The player did not answer".into());
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    // An answer is a few lines, which wait in the pipe.
    let read = |pipe: Option<&mut dyn Read>| {
        let mut bytes = Vec::new();
        if let Some(pipe) = pipe {
            let _ = pipe.take(64 * 1024).read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    };
    if status.success() {
        Ok(read(
            child.stdout.as_mut().map(|pipe| pipe as &mut dyn Read),
        ))
    } else {
        Err(read(
            child.stderr.as_mut().map(|pipe| pipe as &mut dyn Read),
        ))
    }
}

pub(crate) struct Players;

impl Players {
    pub(crate) fn open() -> Result<Self, String> {
        Ok(Self)
    }

    pub(crate) fn read(&self) -> Option<Vec<Player>> {
        Some(
            APPS.iter()
                .filter(|app| app.running())
                .filter_map(App::read)
                .collect(),
        )
    }

    pub(crate) fn watch(&self, changed: Sender<()>) {
        DispatchQueue::main().exec_async(move || {
            for app in &APPS {
                let changed = changed.clone();
                let news = RcBlock::new(move |_: std::ptr::NonNull<NSNotification>| {
                    let _ = changed.send(());
                });
                // SAFETY: the block takes what it documents, and is called on this thread.
                let watcher = unsafe {
                    NSDistributedNotificationCenter::defaultCenter()
                        .addObserverForName_object_queue_usingBlock(
                            Some(&NSString::from_str(app.news)),
                            None,
                            None,
                            &news,
                        )
                };
                // For as long as DeskLink runs.
                std::mem::forget(watcher);
            }
        });
    }

    pub(crate) fn act(&self, id: &str, act: Act) -> Result<(), String> {
        let app = APPS
            .iter()
            .find(|app| app.id == id && app.running())
            .ok_or("That player has closed")?;
        let (body, number) = match act {
            Act::Button("Play") => ("play", 0),
            Act::Button("Pause") => ("pause", 0),
            Act::Button("PlayPause") => ("playpause", 0),
            Act::Button("Next") => ("next track", 0),
            Act::Button("Previous") => ("previous track", 0),
            Act::Button("Stop") => (app.stop, 0),
            Act::Button(other) => return Err(format!("Unknown media action {other}")),
            Act::Seek { micros } => (
                "set player position to (player position + ((item 1 of argv) as integer) / 1000)",
                micros / 1000,
            ),
            Act::SetPosition { micros, .. } => (
                "set player position to (((item 1 of argv) as integer) / 1000)",
                (micros / 1000).max(0),
            ),
            Act::Volume(volume) => (
                "set sound volume to ((item 1 of argv) as integer)",
                (volume.clamp(0.0, 1.0) * 100.0).round() as i64,
            ),
        };
        app.tell(body, &[&number.to_string()]).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_players_answer_is_read() {
        let answer = [
            "1", "Så", "Artist", "Album", "215000", "4200", "80", "4F2A", "",
        ]
        .join(&BETWEEN.to_string());
        let player = APPS[0].parse(&format!("{answer}\n")).unwrap();
        assert_eq!((player.title.as_str(), player.playing), ("Så", true));
        assert_eq!((player.length_ms, player.position_ms), (215_000, 4200));
        assert_eq!(player.track_id.as_deref(), Some("4F2A"));
        assert_eq!(player.art_url, None);
        assert!(APPS[0].parse("\n").is_none(), "stopped");
    }

    #[test]
    fn a_closed_player_is_not_opened_to_press_its_button() {
        assert!(Players.act("no.such.player", Act::Button("Play")).is_err());
    }
}
