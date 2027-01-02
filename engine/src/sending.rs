//! Files sent from the right-click menu: DeskLink was started once more, with a command line that names them.

use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Instant;

use serde_json::{json, Value};

use crate::device_links::config;
use crate::device_links::daemon::handle::PairedPhones;
use crate::device_links::daemon::{DaemonCommand, DaemonHandle};
use crate::present::messages::{Message, Tell};
use crate::present::sending::{self, Answer, Sending};

/// The menu shows the paired devices, or none when it is switched off.
pub(crate) fn follow(daemon: &DaemonHandle) {
    if daemon.paired_phones() != PairedPhones::Known {
        return;
    }
    let mut wanted: Vec<(String, String)> = Vec::new();
    if config::app_settings().file_manager_send {
        wanted = daemon
            .devices()
            .into_iter()
            .filter(|device| device.trusted)
            .map(|device| (device.id, device.name))
            .collect();
        wanted.sort();
    }
    #[cfg(windows)]
    crate::os::send_to::follow(wanted);
}

/// The device and the files of a command line, `None` when it is about something else. The first option decides: a link
/// pressed in a browser is one's text (`--open "tel:…"`), and a web page wrote it.
fn read(words: Vec<std::ffi::OsString>) -> Option<(String, Vec<PathBuf>)> {
    let mut words = words
        .into_iter()
        .skip_while(|word| !word.to_string_lossy().starts_with("--"))
        .peekable();
    words.next_if(|word| word == "--send-files")?;
    words.peek()?;
    let mut device = String::new();
    if words.next_if(|word| word == "--to").is_some() {
        device = words.next()?.to_string_lossy().into_owned();
    }
    words.next_if(|word| word == "--");
    Some((device, words.map(PathBuf::from).collect()))
}

/// Whether `line` asks for files to be sent. They are, on a thread of their own, and the person is told what became of
/// it.
pub(crate) fn asked(
    daemon: &'static DaemonHandle,
    words: Vec<std::ffi::OsString>,
    say: impl Fn(Value) + Send + 'static,
) -> bool {
    let Some((device, files)) = read(words) else {
        return false;
    };
    send(daemon, device, files, say);
    true
}

/// Sends `files` to `device` (the one used most, when it is empty), on a thread of its own, and tells the person.
pub(crate) fn send(
    daemon: &'static DaemonHandle,
    device: String,
    files: Vec<PathBuf>,
    say: impl Fn(Value) + Send + 'static,
) {
    std::thread::spawn(move || {
        crate::guard("send files", (), || {
            let answer = answer(daemon, &device, &files);
            if let Some((phone, paths)) = answer.send {
                for path in paths {
                    daemon.send(DaemonCommand::SendFile(phone.clone(), path));
                }
            }
            say(
                json!({ "tell": Tell::Say(Message::new("send-files", answer.title, answer.body)) }),
            );
        });
    });
}

fn answer(daemon: &DaemonHandle, device: &str, files: &[PathBuf]) -> Answer {
    static SENDING: LazyLock<Mutex<Sending>> = LazyLock::new(Mutex::default);
    let sending = || SENDING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(no) = sending().refuse(files.len(), Instant::now()) {
        return no;
    }
    let checked = sending::check(files);
    let mut looks = sending::LOOKS;
    loop {
        let known = daemon.paired_phones() != PairedPhones::Pending;
        let answer = sending().plan(
            (&daemon.devices(), known),
            device,
            &checked,
            looks,
            Instant::now(),
        );
        if let Some(answer) = answer {
            return answer;
        }
        looks -= 1;
        std::thread::sleep(sending::LOOK_AGAIN);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menus_command_line_names_the_device_and_the_files() {
        let read = |line: &[&str]| read(line.iter().map(Into::into).collect());
        let files = |files: &[&str]| files.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(
            read(&[
                "DeskLink.exe",
                "--send-files",
                "--to",
                "p1",
                "--",
                "a",
                "--to"
            ]),
            Some(("p1".into(), files(&["a", "--to"])))
        );
        assert_eq!(read(&["DeskLink.exe"]), None);
        assert_eq!(read(&["DeskLink.exe", "--background"]), None);
        assert_eq!(
            read(&["DeskLink.exe", "--open", "tel:1", "--send-files", r"C:\a"]),
            None,
            "written by a web page"
        );
        assert_eq!(
            read(&["DeskLink.exe", "--send-files", "--to", "p1", "--"]),
            Some(("p1".into(), Vec::new())),
            "nothing chosen is said, too"
        );
    }
}
