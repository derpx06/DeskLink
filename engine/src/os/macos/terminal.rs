//! What shared terminals ask of macOS, beside what every Unix gives (`device_links/pty/unix.rs`).

use std::ffi::CStr;
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::time::Duration;

pub(crate) use crate::device_links::pty::unix::*;

// ---- the helper process ----------------------------------------------------

/// The kernel's word on who connected: only this user may reach a shell.
pub(crate) fn same_user(stream: &UnixStream) -> bool {
    let (mut user, mut group) = (u32::MAX, u32::MAX);
    // SAFETY: an open socket and valid places for the answers.
    unsafe {
        libc::getpeereid(stream.as_raw_fd(), &mut user, &mut group) == 0 && user == libc::getuid()
    }
}

/// The program that holds the sessions and shows one in a window: the console one beside the app.
pub(crate) fn helper() -> PathBuf {
    crate::device_links::pty::host::own_executable(false).with_file_name("desklink-terminal")
}

/// Starts `command` as a session of its own, so that it outlives the app. No fork without a new program: macOS' own
/// libraries do not work after one.
pub(crate) fn start_detached(command: &mut std::process::Command) -> std::io::Result<()> {
    // SAFETY: only a system call between the fork and the new program.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = command.spawn()?;
    // Collected when it ends while the app still runs.
    let _ = std::thread::Builder::new()
        .name("desklink-terminal-host".into())
        .spawn(move || {
            let _ = child.wait();
        });
    Ok(())
}

/// The helper is apart already ([`start_detached`]): only its log is set up.
pub(crate) fn daemonize(log: Option<PathBuf>) -> bool {
    stdio_to(log);
    true
}

// ---- one session -----------------------------------------------------------

/// Environment a phone-driven shell may inherit from DeskLink: an allow-list, as on Linux and for the same reason.
const ALLOWED_ENVIRONMENT: &[&str] = &[
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "PATH",
    "LANG",
    "TMPDIR",
    "SSH_AUTH_SOCK",
    "__CF_USER_TEXT_ENCODING",
];

/// Whether a phone's shell may see DeskLink's own variable `name`.
pub(crate) fn may_inherit(name: &str) -> bool {
    ALLOWED_ENVIRONMENT.contains(&name) || name.starts_with("LC_")
}

/// Asks the kernel for one of its structures about process `pid`.
fn about<T>(pid: i32, which: libc::c_int) -> Option<T> {
    let size = std::mem::size_of::<T>() as libc::c_int;
    // SAFETY: only called with the plain structure Apple documents for `which`, and its size.
    unsafe {
        let mut info: T = std::mem::zeroed();
        let got = libc::proc_pidinfo(pid, which, 0, std::ptr::from_mut(&mut info).cast(), size);
        (got == size).then_some(info)
    }
}

fn process(pid: i32) -> Option<libc::proc_bsdinfo> {
    about(pid, libc::PROC_PIDTBSDINFO)
}

pub(crate) fn cwd(pid: i32) -> Option<PathBuf> {
    let paths: libc::proc_vnodepathinfo = about(pid, libc::PROC_PIDVNODEPATHINFO)?;
    // SAFETY: the kernel ends the path with a NUL inside the array.
    let path = unsafe { CStr::from_ptr(paths.pvi_cdir.vip_path.as_ptr().cast()) };
    let path = PathBuf::from(std::ffi::OsStr::new(path.to_str().ok()?));
    path.is_absolute().then_some(path)
}

pub(crate) fn process_name(pid: i32) -> Option<String> {
    let info = process(pid)?;
    // SAFETY: both names end with a NUL inside their arrays, which were all zero before.
    let read = |name: &[libc::c_char]| {
        let end = name.iter().position(|byte| *byte == 0)?;
        let bytes: Vec<u8> = name[..end].iter().map(|byte| *byte as u8).collect();
        Some(String::from_utf8_lossy(&bytes).into_owned()).filter(|name| !name.is_empty())
    };
    let name = read(&info.pbi_name).or_else(|| read(&info.pbi_comm))?;
    let name = name.trim_start_matches('-');
    (!name.is_empty()).then(|| name.to_string())
}

/// Whether process `pid` is stopped (e.g. by Ctrl-Z).
pub(crate) fn is_stopped(pid: i32) -> bool {
    process(pid).is_some_and(|info| info.pbi_status == libc::SSTOP)
}

/// Live processes belonging to session `session_id`; dead ones waiting to be collected are left out.
pub(crate) fn session_members(session_id: i32) -> Vec<i32> {
    // SAFETY: an array and its size in bytes; `getsid` only asks.
    unsafe {
        let count = libc::proc_listallpids(std::ptr::null_mut(), 0);
        // Some may start in between.
        let mut pids = vec![0i32; count.max(0) as usize + 64];
        let bytes = std::mem::size_of_val(pids.as_slice()) as libc::c_int;
        let count = libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes);
        pids.truncate(count.max(0) as usize);
        pids.retain(|pid| {
            *pid > 0
                && libc::getsid(*pid) == session_id
                && process(*pid).is_none_or(|info| info.pbi_status != libc::SZOMB)
        });
        pids
    }
}

// ---- the terminal of a desk window -------------------------------------------

/// macOS opens a `.command` file in the person's own terminal app: Terminal, or another they chose for such files.
pub(crate) const TERMINALS: &[(&str, &[&str])] = &[("open", &[])];

/// What opens a window with a terminal app: `program` with `args`.
pub(crate) fn window_command(program: &str, args: &[String]) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    if program != "open" {
        command.args(args);
        return command;
    }
    match written_script(args) {
        Ok(script) => command.arg(script),
        Err(error) => {
            eprintln!("[DeskLink] The terminal window could not be prepared: {error}");
            // Nothing there: `open` fails, and the caller says that no window came up.
            command.arg("/nonexistent/desklink.command")
        }
    };
    command
}

fn written_script(client: &[String]) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let dir = dirs::cache_dir()
        .ok_or(std::io::ErrorKind::NotFound)?
        .join("desklink")
        .join("windows");
    crate::device_links::private_fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}.command", uuid::Uuid::new_v4().simple()));
    crate::device_links::private_fs::write(&path, script(client).as_bytes())?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700))?;
    Ok(path)
}

/// Takes itself away and becomes the client.
fn script(client: &[String]) -> String {
    let words: Vec<String> = client
        .iter()
        .map(|word| format!("'{}'", word.replace('\'', r"'\''")))
        .collect();
    format!(
        "#!/bin/sh\nrm -f -- \"$0\"\nclear\nexec {}\n",
        words.join(" ")
    )
}

/// Tells when to look at the window's size again. macOS has no way to wait for a signal and a time at once, and a look
/// costs one system call.
pub(crate) struct SizeChanges;

impl SizeChanges {
    pub(crate) fn watch() -> Self {
        Self
    }

    pub(crate) fn wait(&self) {
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_is_found_with_its_folder_and_session() {
        let me = std::process::id() as i32;
        // SAFETY: asks about this process.
        let session = unsafe { libc::getsid(0) };
        assert!(session_members(session).contains(&me));
        assert_eq!(
            cwd(me).and_then(|dir| dir.canonicalize().ok()),
            std::env::current_dir()
                .ok()
                .and_then(|dir| dir.canonicalize().ok())
        );
        assert!(process_name(me).is_some_and(|name| !name.is_empty()));
        assert!(!is_stopped(me));
        assert_eq!(process_name(i32::MAX), None);
    }

    #[test]
    fn a_path_with_a_quote_stays_one_word() {
        let client = ["/A b/it's".to_string(), "--attach-terminal".into()];
        assert!(script(&client).ends_with("exec '/A b/it'\\''s' '--attach-terminal'\n"));
    }

    #[test]
    fn a_shell_does_not_see_desklinks_own_settings() {
        assert!(may_inherit("PATH") && may_inherit("LC_ALL"));
        assert!(!may_inherit("DESKLINK_TURN_SERVERS") && !may_inherit("GST_REGISTRY_1_0"));
    }
}
