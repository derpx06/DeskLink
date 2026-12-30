//! Files sent from outside DeskLink's window (a file manager's menu, a command line): what a request may carry, where
//! it goes, and what the person is told. Every system brings the request its own way and shows the answer its own way.
//!
//! A request names paths, which are read as the person, the same as dragging a file onto the window. Each is checked
//! when it arrives (an ordinary, readable file, none of DeskLink's own), requests are counted, and the answer is always
//! said. The file itself is read later, possibly from the waiting queue (up to 24 h).

use std::path::PathBuf;
use std::time::Instant;

use crate::device_links::device::DeviceView;
use crate::device_links::own_files::{is_protected, protected_set};

/// Entries one request may carry.
pub(crate) const MAX_ENTRIES: usize = 500;

/// Why entries of a request were not sent.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Skipped {
    pub(crate) folders: usize,
    pub(crate) missing: usize,
    pub(crate) unreadable: usize,
    pub(crate) special: usize,
    pub(crate) protected: usize,
    pub(crate) remote: usize,
    /// File names that are not valid text (cannot cross to the desk intact).
    pub(crate) badname: usize,
}

fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

impl Skipped {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Skipped::default()
    }

    /// What to tell the person, `None` when nothing was skipped.
    pub(crate) fn message(&self) -> Option<String> {
        if self.is_empty() {
            return None;
        }
        let only_folders = Skipped {
            folders: self.folders,
            ..Skipped::default()
        } == *self;
        if only_folders {
            return Some("Folders aren't sent yet. Select files.".into());
        }
        let mut parts = Vec::new();
        if self.folders > 0 {
            parts.push("Folders aren't sent yet.".to_string());
        }
        if self.remote > 0 {
            parts.push(format!(
                "{} stored on this computer (network, trash or recent location): copy {} to a folder first.",
                if self.remote == 1 {
                    "1 item isn't".to_string()
                } else {
                    format!("{} items aren't", self.remote)
                },
                if self.remote == 1 { "it" } else { "them" }
            ));
        }
        if self.badname > 0 {
            parts.push(format!(
                "{} {} not valid text and can't be sent.",
                count(self.badname, "file name", "file names"),
                if self.badname == 1 { "is" } else { "are" }
            ));
        }
        if self.missing > 0 {
            parts.push(if self.missing == 1 {
                "1 file no longer exists.".to_string()
            } else {
                format!("{} files no longer exist.", self.missing)
            });
        }
        if self.unreadable > 0 {
            parts.push(if self.unreadable == 1 {
                "1 file can't be read.".to_string()
            } else {
                format!("{} files can't be read.", self.unreadable)
            });
        }
        if self.special > 0 {
            parts.push(if self.special == 1 {
                "1 item isn't an ordinary file.".to_string()
            } else {
                format!("{} items aren't ordinary files.", self.special)
            });
        }
        if self.protected > 0 {
            parts.push("DeskLink's own files aren't sent.".to_string());
        }
        Some(parts.join(" "))
    }
}

/// Re-checks every path at action time: an existing, readable, ordinary file
/// (symlinks followed), not under DeskLink's own folders. Returns the
/// sendable paths and why the others are not.
pub(crate) fn classify(paths: &[PathBuf]) -> (Vec<String>, Skipped) {
    let (protected, protected_ids) = protected_set();
    let mut sendable = Vec::new();
    let mut skipped = Skipped::default();
    for path in paths {
        let Some(text) = path.to_str() else {
            skipped.badname += 1;
            continue;
        };
        if text.contains('\u{FFFD}') {
            skipped.badname += 1;
            continue;
        }
        if !path.is_absolute() {
            skipped.missing += 1;
            continue;
        }
        let meta = match std::fs::metadata(path) {
            Ok(meta) => meta,
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                skipped.unreadable += 1;
                continue;
            }
            Err(_) => {
                skipped.missing += 1;
                continue;
            }
        };
        if meta.is_dir() {
            skipped.folders += 1;
        } else if !meta.is_file() {
            // A device, FIFO or socket: opening one can block forever.
            skipped.special += 1;
        } else if is_protected(path, &protected, &protected_ids) {
            skipped.protected += 1;
        } else if std::fs::File::open(path).is_err() {
            skipped.unreadable += 1;
        } else {
            sendable.push(text.to_string());
        }
    }
    (sendable, skipped)
}

/// The files of a request that can go, and why the others cannot. It reads the disk, which can take long when that is
/// on the network: never on a window's thread.
pub(crate) struct Checked {
    files: Vec<(String, (u64, i64))>,
    skipped: Skipped,
}

pub(crate) fn check(paths: &[PathBuf]) -> Checked {
    let (files, skipped) = classify(paths);
    let files = files
        .into_iter()
        .map(|path| {
            let key = fingerprint(&path);
            (path, key)
        })
        .collect();
    Checked { files, skipped }
}

/// At most [`Burst::MAX`] requests in [`Burst::WINDOW`]: a runaway script
/// cannot flood the queue. The rest are ignored (and said).
#[derive(Default)]
pub(crate) struct Burst(std::collections::VecDeque<std::time::Instant>);

impl Burst {
    pub(crate) const MAX: usize = 5;
    pub(crate) const WINDOW: std::time::Duration = std::time::Duration::from_secs(10);

    pub(crate) fn allow(&mut self, now: std::time::Instant) -> bool {
        while self
            .0
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= Self::WINDOW)
        {
            self.0.pop_front();
        }
        if self.0.len() >= Self::MAX {
            return false;
        }
        self.0.push_back(now);
        true
    }
}

/// Files already sent a moment ago (by path, size and modification time):
/// an identical second request inside the window is not queued twice.
#[derive(Default)]
pub(crate) struct Recent(Vec<((String, u64, i64), std::time::Instant)>);

impl Recent {
    /// Whether `key` is new (and remembers it).
    pub(crate) fn fresh(&mut self, key: (String, u64, i64), now: std::time::Instant) -> bool {
        self.0
            .retain(|(_, at)| now.saturating_duration_since(*at) < Burst::WINDOW);
        if self.0.iter().any(|(seen, _)| *seen == key) {
            return false;
        }
        self.0.push((key, now));
        true
    }
}

/// Size and modification time (seconds), for [`Recent`].
fn fingerprint(path: &str) -> (u64, i64) {
    std::fs::metadata(path).map_or((0, 0), |meta| {
        let changed = meta.modified().ok();
        let since = changed.and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok());
        (meta.len(), since.map_or(0, |age| age.as_secs() as i64))
    })
}

/// The body of "Sending…" when the phone is not connected.
pub(crate) fn waiting_body(phone: &str) -> String {
    format!(
        "{} isn't connected. Your files are waiting (up to 200, for 24 hours) and will be sent when it connects.",
        phone
    )
}

pub(crate) fn too_many_message(entries: usize) -> String {
    // The count is not shown: the file manager's extension stops at 501.
    let _ = entries;
    format!("More than {MAX_ENTRIES} files selected. Send up to {MAX_ENTRIES} at a time.")
}

/// Whether it is still open which phone is meant: none named, several paired and
/// none of them connected.
fn is_open(devices: &[DeviceView], named: &str) -> bool {
    let mut paired = devices.iter().filter(|device| device.trusted);
    named.is_empty()
        && !devices
            .iter()
            .any(|d| d.trusted && d.feature_transport_ready)
        && paired.nth(1).is_some()
}

/// The phone to send to: the one named (and only it: a phone that is not
/// paired, or gone, gets nothing), else the connected one, else any paired.
fn choose_phone<'a>(devices: &'a [DeviceView], named: &str) -> Option<&'a DeviceView> {
    let paired = || devices.iter().filter(|candidate| candidate.trusted);
    if !named.is_empty() {
        return paired().find(|candidate| candidate.id == named);
    }
    paired()
        .find(|candidate| candidate.feature_transport_ready)
        .or_else(|| paired().next())
}

/// A DeskLink that has only just started has no phone ready yet: it looks this many times, a quarter second apart
/// (five seconds), before saying so.
pub(crate) const LOOKS: u32 = 20;
pub(crate) const LOOK_AGAIN: std::time::Duration = std::time::Duration::from_millis(250);

const CANNOT: &str = "Can't send to phone";

/// What came of a request: the words to show, and what goes where.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Answer {
    pub(crate) title: String,
    pub(crate) body: String,
    /// The phone's id and the files.
    pub(crate) send: Option<(String, Vec<PathBuf>)>,
}

impl Answer {
    fn no(title: &str, body: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            send: None,
        }
    }
}

/// What the requests so far leave to be allowed.
#[derive(Default)]
pub(crate) struct Sending {
    burst: Burst,
    recent: Recent,
}

impl Sending {
    /// Whether another request may come in now.
    pub(crate) fn allow(&mut self, now: Instant) -> bool {
        self.burst.allow(now)
    }

    /// Before anything is read: too many files, or too many requests.
    pub(crate) fn refuse(&mut self, files: usize, now: Instant) -> Option<Answer> {
        if files > MAX_ENTRIES {
            return Some(Answer::no(CANNOT, too_many_message(files)));
        }
        (!self.allow(now)).then(|| {
            Answer::no(
                "Too many send requests",
                "Wait a few seconds and try again.",
            )
        })
    }

    /// Where the files go. `None`: DeskLink may have started for this very request, and which phones there are (`known`),
    /// or which of several is here, is known a moment later: look again. `escaped` makes a phone's name fit for a body.
    pub(crate) fn plan(
        &mut self,
        (devices, known): (&[DeviceView], bool),
        named: &str,
        checked: &Checked,
        looks_left: u32,
        now: Instant,
        escaped: impl Fn(&str) -> String,
    ) -> Option<Answer> {
        if looks_left > 0 && (!known || is_open(devices, named)) {
            return None;
        }
        let Checked { files, skipped } = checked;
        let Some(phone) = choose_phone(devices, named) else {
            let body = match (files.is_empty(), named.is_empty()) {
                (true, _) => return Some(Answer::no(CANNOT, nothing(skipped))),
                (_, true) => "Pair a device in DeskLink first.",
                _ => "That device isn't paired with this computer.",
            };
            return Some(Answer::no("No device to send to", body));
        };
        let paths: Vec<PathBuf> = files
            .iter()
            .filter(|(path, (size, changed))| {
                self.recent.fresh((path.clone(), *size, *changed), now)
            })
            .map(|(path, _)| PathBuf::from(path))
            .collect();
        let again = files.len() - paths.len();
        if paths.is_empty() {
            let body = if again > 0 && skipped.is_empty() {
                "Those files were just sent.".into()
            } else {
                nothing(skipped)
            };
            return Some(Answer::no(CANNOT, body));
        }
        let what = match paths.as_slice() {
            [one] => one
                .file_name()
                .map_or_else(|| "1 file".into(), |name| name.to_string_lossy()),
            many => format!("{} files", many.len()).into(),
        };
        let mut body = Vec::new();
        if !phone.feature_transport_ready {
            body.push(waiting_body(&escaped(&phone.name)));
        }
        if again > 0 {
            body.push(format!("{again} were just sent and are not sent twice."));
        }
        body.extend(skipped.message());
        Some(Answer {
            title: format!("Sending {what} to {}", phone.name),
            body: body.join(" "),
            send: Some((phone.id.clone(), paths)),
        })
    }
}

fn nothing(skipped: &Skipped) -> String {
    skipped
        .message()
        .unwrap_or_else(|| "Select one or more files to send.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn phone(id: &str, trusted: bool, ready: bool) -> DeviceView {
        let info = crate::device_links::device_info::DeviceInfo::local(id.into(), id.into());
        let mut device = DeviceView::from_info(&info, String::new(), trusted);
        device.trusted = trusted;
        device.feature_transport_ready = ready;
        device
    }

    #[test]
    fn every_refusal_is_worded() {
        let skip = |f| Skipped {
            folders: f,
            ..Skipped::default()
        };
        assert_eq!(skip(0).message(), None);
        assert_eq!(
            skip(2).message().as_deref(),
            Some("Folders aren't sent yet. Select files.")
        );
        let mixed = Skipped {
            folders: 1,
            remote: 2,
            missing: 1,
            unreadable: 3,
            special: 1,
            protected: 1,
            badname: 1,
        };
        let text = mixed.message().unwrap();
        for part in [
            "Folders aren't sent yet.",
            "2 items aren't stored on this computer",
            "copy them to a folder first",
            "1 file no longer exists.",
            "3 files can't be read.",
            "1 item isn't an ordinary file.",
            "DeskLink's own files",
        ] {
            assert!(text.contains(part), "{part} in {text}");
        }
        let one = Skipped {
            missing: 1,
            unreadable: 1,
            special: 1,
            remote: 1,
            ..Skipped::default()
        };
        let many = Skipped {
            missing: 4,
            unreadable: 4,
            special: 4,
            remote: 4,
            ..Skipped::default()
        };
        let (one, many) = (one.message().unwrap(), many.message().unwrap());
        for part in [
            "1 item isn't stored on this computer",
            "copy it to a folder first",
            "1 file no longer exists.",
            "1 file can't be read.",
            "1 item isn't an ordinary file.",
        ] {
            assert!(one.contains(part), "{part} in {one}");
        }
        for part in [
            "4 items aren't stored on this computer",
            "copy them to a folder first",
            "4 files no longer exist.",
            "4 files can't be read.",
            "4 items aren't an ordinary file",
        ] {
            if part.contains("an ordinary") {
                assert!(many.contains("4 items aren't ordinary files."), "{many}");
            } else {
                assert!(many.contains(part), "{part} in {many}");
            }
        }
        assert!(too_many_message(900).starts_with("More than 500 files"));
        assert_eq!(
            Skipped {
                badname: 2,
                ..Skipped::default()
            }
            .message()
            .as_deref(),
            Some("2 file names are not valid text and can't be sent.")
        );
    }

    #[test]
    fn a_burst_of_requests_is_cut_off() {
        let (mut burst, t0) = (Burst::default(), Instant::now());
        for n in 0..Burst::MAX as u64 {
            assert!(burst.allow(t0 + Duration::from_millis(n)), "{n}");
        }
        assert!(!burst.allow(t0 + Duration::from_secs(5)), "a sixth in 10 s");
        assert!(
            burst.allow(t0 + Duration::from_secs(11)),
            "the window moved on"
        );
    }

    #[test]
    fn a_named_phone_gets_the_files_or_nobody_does() {
        let devices = [
            phone("p1", true, true),
            phone("p2", true, false),
            phone("x", false, true),
        ];
        let id = |found: Option<&DeviceView>| found.map(|d| d.id.clone());
        assert_eq!(
            id(choose_phone(&devices, "p2")),
            Some("p2".into()),
            "the one named"
        );
        assert_eq!(
            id(choose_phone(&devices, "gone")),
            None,
            "never another phone"
        );
        assert_eq!(id(choose_phone(&devices, "x")), None, "not paired");
        assert_eq!(
            id(choose_phone(&devices, "")),
            Some("p1".into()),
            "unnamed: the connected one"
        );
        // Several paired and none here yet: worth a moment's wait. Not otherwise.
        let away = [phone("p1", true, false), phone("p2", true, false)];
        assert!(is_open(&away, ""));
        assert!(!is_open(&away, "p2"));
        assert!(!is_open(&away[..1], ""));
        assert!(!is_open(&devices, ""));
    }

    #[test]
    fn an_identical_request_inside_the_window_is_not_queued_twice() {
        let (mut recent, t0) = (Recent::default(), Instant::now());
        let key = ("/a/b".to_string(), 10, 5);
        assert!(recent.fresh(key.clone(), t0));
        assert!(!recent.fresh(key.clone(), t0 + Duration::from_secs(3)));
        assert!(
            recent.fresh(("/a/b".into(), 11, 5), t0 + Duration::from_secs(3)),
            "changed size"
        );
        assert!(
            recent.fresh(key, t0 + Duration::from_secs(11)),
            "window over"
        );
    }

    #[test]
    fn a_request_is_answered_in_words_whatever_becomes_of_it() {
        let t0 = Instant::now();
        let here = [phone("p1", true, true)];
        let checked = |files: &[&str], skipped| Checked {
            files: files.iter().map(|f| (f.to_string(), (1, 1))).collect(),
            skipped,
        };
        let one = checked(&["/tmp/a.txt"], Skipped::default());
        let same = |name: &str| name.to_string();
        let mut sending = Sending::default();
        // Started for this: which phones there are is not known yet.
        assert_eq!(
            sending.plan((&[], false), "p1", &one, 1, t0, same),
            None,
            "it looks again"
        );
        let gone = sending.plan((&[], false), "p1", &one, 0, t0, same).unwrap();
        assert_eq!(
            (gone.title.as_str(), gone.send),
            ("No device to send to", None)
        );
        let sent = sending
            .plan((&here, true), "p1", &one, 9, t0, same)
            .unwrap();
        assert_eq!(sent.title, "Sending a.txt to p1");
        assert_eq!((sent.body.as_str(), sent.send.unwrap().1.len()), ("", 1));
        let twice = sending
            .plan((&here, true), "p1", &one, 9, t0, same)
            .unwrap();
        assert_eq!(
            (twice.body.as_str(), twice.send),
            ("Those files were just sent.", None)
        );
        let folder = Skipped {
            folders: 1,
            ..Skipped::default()
        };
        let mixed = checked(&["/tmp/a.txt", "/tmp/b", "/tmp/c"], folder);
        let mixed = sending
            .plan((&[phone("p1", true, false)], true), "", &mixed, 9, t0, same)
            .unwrap();
        assert_eq!(mixed.title, "Sending 2 files to p1");
        for part in [
            "p1 isn't connected",
            "1 were just sent",
            "Folders aren't sent",
        ] {
            assert!(mixed.body.contains(part), "{part} in {}", mixed.body);
        }
        let none = sending
            .plan(
                (&here, true),
                "p1",
                &checked(&[], Skipped::default()),
                9,
                t0,
                same,
            )
            .unwrap();
        assert_eq!(none.body, "Select one or more files to send.");
        assert!(sending.refuse(MAX_ENTRIES + 1, t0).is_some());
        assert_eq!(sending.refuse(1, t0), None);
    }
}
