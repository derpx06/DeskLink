//! Shared terminals on Windows: ConPTY, the helper process that keeps them, and the console of a desk window. The rules
//! are in `device_links::pty`; its Linux half is `pty/system.rs`, with the same names.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, IntoRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use portable_pty::{CommandBuilder, MasterPty, PtySize};
use windows_sys::Win32::Foundation::{FILETIME, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    LockFileEx, LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY,
};
use windows_sys::Win32::System::Console::*;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::System::IO::OVERLAPPED;

pub(crate) use uds_windows::{UnixListener, UnixStream};

type Master = Arc<Mutex<Box<dyn MasterPty + Send>>>;

/// The console program beside the app: it holds the sessions and shows one in a window.
const HELPER: &str = "desklink-terminal.exe";

// ---- the helper process ----------------------------------------------------

/// The socket is in the user's own profile, which Windows closes to other people.
pub(crate) fn owned_by_us(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

pub(crate) fn same_user(_stream: &UnixStream) -> bool {
    true
}

pub(crate) fn helper() -> PathBuf {
    std::env::current_exe().map_or_else(|_| HELPER.into(), |exe| exe.with_file_name(HELPER))
}

/// Starts `command` so that it outlives this process.
pub(crate) fn start_detached(command: &mut std::process::Command) -> std::io::Result<()> {
    command
        .creation_flags(DETACHED_PROCESS | CREATE_BREAKAWAY_FROM_JOB)
        .spawn()
        // Refused where whatever started DeskLink keeps its programs together.
        .or_else(|_| command.creation_flags(DETACHED_PROCESS).spawn())
        .map(drop)
}

/// The helper is apart already: only Ctrl+C and its log are set up.
pub(crate) fn daemonize(log: Option<PathBuf>) -> bool {
    // A program can be started deaf to Ctrl+C, and every shell started from here would be too.
    // SAFETY: no handler is given, only this process's own switch.
    unsafe { SetConsoleCtrlHandler(None, 0) };
    if let Some(file) = log.and_then(|log| {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .ok()
    }) {
        let handle = file.into_raw_handle();
        // SAFETY: a file handle this process keeps open to its end.
        unsafe {
            SetStdHandle(STD_OUTPUT_HANDLE, handle);
            SetStdHandle(STD_ERROR_HANDLE, handle);
        }
    }
    true
}

/// Locks `file` for as long as it is open; false when another process has it.
pub(crate) fn lock_alone(file: &std::fs::File) -> bool {
    // SAFETY: an open file and a zeroed place in it, as asked.
    unsafe {
        let mut at: OVERLAPPED = std::mem::zeroed();
        LockFileEx(
            file.as_raw_handle(),
            LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
            0,
            1,
            0,
            &mut at,
        ) != 0
    }
}

/// Windows ends a detached process with the user's session by itself.
pub(crate) fn stop_on_signals() {}

pub(crate) fn stop_asked() -> bool {
    false
}

// ---- one session -----------------------------------------------------------

/// Sent to a new pseudo console at once. It asks where the cursor is and shows nothing until it is told.
pub(crate) const GREETING: &[u8] = b"\x1b[1;1R";
/// That question, kept from the screens: each would answer it into the shell.
pub(crate) const GREETING_ASKED: &[u8] = b"\x1b[6n";

const INHERITED: &[&str] = &[
    "ALLUSERSPROFILE",
    "APPDATA",
    "CommonProgramFiles",
    "CommonProgramFiles(x86)",
    "CommonProgramW6432",
    "COMPUTERNAME",
    "ComSpec",
    "HOME",
    "HOMEDRIVE",
    "HOMEPATH",
    "LANG",
    "LOCALAPPDATA",
    "NUMBER_OF_PROCESSORS",
    "OneDrive",
    "OS",
    "PATH",
    "PATHEXT",
    "PROCESSOR_ARCHITECTURE",
    "ProgramData",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "ProgramW6432",
    "PSModulePath",
    "PUBLIC",
    "SESSIONNAME",
    "SystemDrive",
    "SystemRoot",
    "TEMP",
    "TMP",
    "USERDOMAIN",
    "USERNAME",
    "USERPROFILE",
    "windir",
];

/// Whether a phone's shell may see DeskLink's own variable `name`.
pub(crate) fn may_inherit(name: &str) -> bool {
    INHERITED
        .iter()
        .any(|known| known.eq_ignore_ascii_case(name))
}

pub(crate) fn locale_is_utf8(_name: &str) -> bool {
    true
}

/// PowerShell 7 when it is installed, else Windows' own, else the command prompt.
pub(crate) fn login_shell() -> CommandBuilder {
    let path = std::env::var_os("PATH").unwrap_or_default();
    match ["pwsh", "powershell"]
        .iter()
        .find_map(|shell| find_program(OsStr::new(shell), &path))
    {
        Some(shell) => {
            let mut command = CommandBuilder::new(shell);
            command.arg("-NoLogo");
            command
        }
        None => CommandBuilder::new_default_prog(),
    }
}

/// Times a read of the session's output; Windows' pipe cannot be waited on, so the read itself decides.
pub(crate) struct Readable;

impl Readable {
    pub(crate) fn of(_master: &dyn MasterPty) -> Self {
        Self
    }

    pub(crate) fn within(&self, _wait: Duration) -> bool {
        true
    }
}

/// Stands where a session's pseudo console was.
struct Closed;

impl MasterPty for Closed {
    fn resize(&self, _size: PtySize) -> anyhow::Result<()> {
        Ok(())
    }
    fn get_size(&self) -> anyhow::Result<PtySize> {
        Ok(PtySize::default())
    }
    fn try_clone_reader(&self) -> anyhow::Result<Box<dyn Read + Send>> {
        Ok(Box::new(std::io::empty()))
    }
    fn take_writer(&self) -> anyhow::Result<Box<dyn Write + Send>> {
        Ok(Box::new(std::io::sink()))
    }
}

/// Closes the pseudo console: the programs in it are told to end, and its output ends once all of it was read.
fn close_console(master: &Master) {
    let console = master
        .lock()
        .map(|mut master| std::mem::replace(&mut *master, Box::new(Closed)));
    // Closing can wait for the last output to be read, so nobody's lock is held.
    drop(console);
}

/// A pseudo console outlives its shell; this closes it when the shell has ended.
pub(crate) fn end_with_shell(pid: Option<u32>, master: &Master) {
    let Some(shell) = pid.and_then(|pid| open(pid, PROCESS_SYNCHRONIZE)) else {
        return;
    };
    let master = Arc::clone(master);
    let _ = std::thread::Builder::new()
        .name("desklink-terminal-end".into())
        .spawn(move || {
            // SAFETY: a process handle this thread owns.
            unsafe { WaitForSingleObject(shell.as_raw_handle(), INFINITE) };
            close_console(&master);
        });
}

/// What the console is sent for what was typed. It loses every character beyond the first 65,536 (emoji) that comes as
/// plain UTF-8, so those go as its own key presses (win32-input-mode), one for each UTF-16 half. Called only while the
/// console asks for those (`KeyPresses`).
/// `cut` keeps the start of one whose rest is still to come.
pub(crate) fn typed(bytes: Vec<u8>, cut: &mut Vec<u8>) -> Vec<u8> {
    // Only a character of four bytes starts so.
    let long = |byte: &u8| (0xf0..=0xf4).contains(byte);
    if cut.is_empty() && !bytes.iter().any(long) {
        return bytes;
    }
    let mut bytes = [std::mem::take(cut), bytes].concat();
    let tail = bytes.len().saturating_sub(3);
    if let Some(at) = bytes[tail..].iter().position(long) {
        *cut = bytes.split_off(tail + at);
    }
    let mut sent = Vec::with_capacity(bytes.len());
    let mut rest = &bytes[..];
    while let Some(at) = rest.iter().position(long) {
        sent.extend_from_slice(&rest[..at]);
        rest = &rest[at..];
        let Some(one) = rest
            .get(..4)
            .and_then(|four| std::str::from_utf8(four).ok())
        else {
            sent.push(rest[0]);
            rest = &rest[1..];
            continue;
        };
        for half in one.encode_utf16() {
            sent.extend(format!("\x1b[0;0;{half};1;0;1_\x1b[0;0;{half};0;0;1_").bytes());
        }
        rest = &rest[4..];
    }
    sent.extend_from_slice(rest);
    sent
}

pub(crate) fn hang_up(_session: i32, master: &Master) {
    let master = Arc::clone(master);
    let _ = std::thread::Builder::new()
        .name("desklink-terminal-close".into())
        .spawn(move || close_console(&master));
}

/// Ends what is left of session `session` after its time to leave.
pub(crate) fn kill_session(session: i32) {
    for pid in session_members(session) {
        if let Some(process) = open(pid as u32, PROCESS_TERMINATE) {
            // SAFETY: a process handle owned here.
            unsafe { TerminateProcess(process.as_raw_handle(), 1) };
        }
    }
}

/// Runs `-c <script>`.
#[cfg(test)]
pub(crate) const TEST_SHELL: &str = "powershell.exe";

#[cfg(test)]
pub(crate) fn alive(pid: i32) -> bool {
    // SAFETY: a process handle owned here; zero only asks.
    open(pid as u32, PROCESS_SYNCHRONIZE)
        .is_some_and(|process| unsafe { WaitForSingleObject(process.as_raw_handle(), 0) } != 0)
}

/// Programs draw again by themselves when the console asks; there is no signal for it.
pub(crate) fn ask_redraw(_group: i32) {}

/// The newest program the shell runs, else the shell.
pub(crate) fn foreground(_master: &dyn MasterPty, shell: Option<i32>) -> Option<i32> {
    let shell = shell?;
    let processes = processes();
    let newest = processes
        .iter()
        .filter(|(pid, process)| process.parent == shell && is_child(&processes, **pid, shell))
        .max_by_key(|(_, process)| process.started)
        .map(|(pid, _)| *pid);
    Some(newest.unwrap_or(shell))
}

/// Windows does not tell another process's folder.
pub(crate) fn cwd(_pid: i32) -> Option<PathBuf> {
    None
}

/// "powershell", "node".
pub(crate) fn process_name(pid: i32) -> Option<String> {
    Some(
        process_file(pid)?
            .file_stem()?
            .to_string_lossy()
            .into_owned(),
    )
}

/// The processes that run this very file, in any session.
pub(super) fn running(file: &Path) -> Vec<u32> {
    let same = |pid: &i32| {
        process_file(*pid)
            .is_some_and(|found| found.as_os_str().eq_ignore_ascii_case(file.as_os_str()))
    };
    processes()
        .into_keys()
        .filter(same)
        .map(|pid| pid as u32)
        .collect()
}

pub(super) fn process_file(pid: i32) -> Option<PathBuf> {
    let process = open(pid as u32, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    // SAFETY: a handle owned here and a buffer of the length given.
    if unsafe {
        QueryFullProcessImageNameW(process.as_raw_handle(), 0, path.as_mut_ptr(), &mut len)
    } == 0
    {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(
        &path[..len as usize],
    )))
}

pub(crate) fn is_stopped(_pid: i32) -> bool {
    false
}

struct Process {
    parent: i32,
    started: u64,
}

fn open(pid: u32, access: u32) -> Option<OwnedHandle> {
    // SAFETY: a new handle, owned from here on.
    let handle = unsafe { OpenProcess(access, 0, pid) };
    (!handle.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(handle) })
}

/// When process `pid` started, in Windows' ticks; 0 for one that is not ours to ask about.
fn started(pid: u32) -> u64 {
    let Some(process) = open(pid, PROCESS_QUERY_LIMITED_INFORMATION) else {
        return 0;
    };
    let none = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut ended, mut kernel, mut user) = (none, none, none, none);
    // SAFETY: a handle owned here and four valid out pointers.
    unsafe {
        GetProcessTimes(
            process.as_raw_handle(),
            &mut created,
            &mut ended,
            &mut kernel,
            &mut user,
        )
    };
    (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime)
}

/// Every process by its number.
fn processes() -> HashMap<i32, Process> {
    let mut found = HashMap::new();
    // SAFETY: the list is a handle owned here; the entry has its size set as asked.
    unsafe {
        let list: HANDLE = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return found;
        }
        let list = OwnedHandle::from_raw_handle(list);
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(list.as_raw_handle(), &mut entry);
        while more != 0 {
            let parent = entry.th32ParentProcessID as i32;
            found.insert(entry.th32ProcessID as i32, Process { parent, started: 0 });
            more = Process32NextW(list.as_raw_handle(), &mut entry);
        }
    }
    found
        .into_iter()
        .map(|(pid, process)| {
            (
                pid,
                Process {
                    started: started(pid as u32),
                    ..process
                },
            )
        })
        .collect()
}

/// Whether `pid` was really started by `parent`: numbers are used again, so a child must be the younger one.
fn is_child(processes: &HashMap<i32, Process>, pid: i32, parent: i32) -> bool {
    match (processes.get(&pid), processes.get(&parent)) {
        (Some(child), Some(older)) => {
            child.parent == parent
                && pid != parent
                && older.started != 0
                && child.started >= older.started
        }
        _ => false,
    }
}

/// The shell and everything started from it.
pub(crate) fn session_members(session: i32) -> Vec<i32> {
    let processes = processes();
    if !processes.contains_key(&session) {
        return Vec::new();
    }
    let mut members = vec![session];
    let mut next = 0;
    while next < members.len() {
        let parent = members[next];
        next += 1;
        let children: Vec<i32> = processes
            .keys()
            .copied()
            .filter(|pid| !members.contains(pid) && is_child(&processes, *pid, parent))
            .collect();
        members.extend(children);
    }
    members
}

// ---- finding programs ------------------------------------------------------

/// Terminal apps and what comes before the command (`{title}` is the window's title).
pub(crate) const TERMINALS: &[(&str, &[&str])] = &[
    ("wt", &["--window", "new", "new-tab", "--title", "{title}"]),
    (DEFAULT_TERMINAL, &[]),
];

/// Always there; it stands for whichever terminal the person chose in Windows' settings.
const DEFAULT_TERMINAL: &str = "conhost";

/// What opens a window with a terminal app: `program` with `args`.
pub(crate) fn window_command(program: &str, args: &[String]) -> std::process::Command {
    let mut command;
    match args.split_first() {
        // A program that gets a console of its own gets it in the person's default terminal.
        Some((client, args)) if program == DEFAULT_TERMINAL => {
            command = std::process::Command::new(client);
            command.args(args).creation_flags(CREATE_NEW_CONSOLE);
        }
        _ => {
            command = std::process::Command::new(program);
            command.args(args);
        }
    }
    command
}

/// Reads and writes the window, whatever DeskLink's own input and output were when it opened it.
pub(crate) fn take_console() {
    // SAFETY: a NUL-terminated name.
    unsafe { SetConsoleTitleW(super::wide("DeskLink terminal").as_ptr()) };
    for (name, handle) in [
        ("CONIN$", STD_INPUT_HANDLE),
        ("CONOUT$", STD_OUTPUT_HANDLE),
        ("CONOUT$", STD_ERROR_HANDLE),
    ] {
        let console = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(name);
        if let Ok(console) = console {
            // SAFETY: a console handle this process keeps open to its end.
            unsafe { SetStdHandle(handle, console.into_raw_handle()) };
        }
    }
}

/// Windows gives every program the person's own `PATH`.
pub(crate) fn probe_login_path() -> Option<OsString> {
    std::env::var_os("PATH")
}

/// `program` in `path`, by the endings Windows runs. An installed command-line tool often has a file without one too,
/// which is a script for another system.
pub(crate) fn find_program(program: &OsStr, path: &OsStr) -> Option<PathBuf> {
    let program = Path::new(program);
    if program.components().count() != 1 {
        return None;
    }
    let ready = program.extension().is_some_and(|ending| {
        ENDINGS
            .iter()
            .any(|known| ending.eq_ignore_ascii_case(known))
    });
    std::env::split_paths(path)
        .filter(|dir| dir.is_absolute())
        .find_map(|dir| {
            let file = dir.join(program);
            if ready {
                return is_there(&file).then_some(file);
            }
            ENDINGS.iter().find_map(|ending| {
                let mut name = file.clone().into_os_string();
                name.push(".");
                name.push(ending);
                let file = PathBuf::from(name);
                is_there(&file).then_some(file)
            })
        })
}

const ENDINGS: [&str; 4] = ["exe", "com", "cmd", "bat"];

/// A Store app's program is a link that cannot be looked through.
fn is_there(file: &Path) -> bool {
    std::fs::symlink_metadata(file).is_ok_and(|meta| !meta.is_dir())
}

// ---- the console of a desk window -------------------------------------------

/// Puts the console back as it was, however the client ends.
pub(crate) struct RawMode {
    keys: u32,
    screen: u32,
    code_pages: (u32, u32),
}

const UTF8: u32 = 65001;

impl RawMode {
    pub(crate) fn enable() -> Option<Self> {
        // SAFETY: this process's own console handles and valid out pointers.
        unsafe {
            let (input, output) = (
                GetStdHandle(STD_INPUT_HANDLE),
                GetStdHandle(STD_OUTPUT_HANDLE),
            );
            let (mut keys, mut screen) = (0, 0);
            if GetConsoleMode(input, &mut keys) == 0 || GetConsoleMode(output, &mut screen) == 0 {
                return None;
            }
            let before = Self {
                keys,
                screen,
                code_pages: (GetConsoleCP(), GetConsoleOutputCP()),
            };
            SetConsoleCP(UTF8);
            SetConsoleOutputCP(UTF8);
            SetConsoleMode(input, ENABLE_VIRTUAL_TERMINAL_INPUT);
            SetConsoleMode(
                output,
                ENABLE_PROCESSED_OUTPUT
                    | ENABLE_WRAP_AT_EOL_OUTPUT
                    | ENABLE_VIRTUAL_TERMINAL_PROCESSING
                    | DISABLE_NEWLINE_AUTO_RETURN,
            );
            Some(before)
        }
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        // SAFETY: as in `enable`.
        unsafe {
            SetConsoleMode(GetStdHandle(STD_INPUT_HANDLE), self.keys);
            SetConsoleMode(GetStdHandle(STD_OUTPUT_HANDLE), self.screen);
            SetConsoleCP(self.code_pages.0);
            SetConsoleOutputCP(self.code_pages.1);
        }
    }
}

/// The keys typed in the window, as a terminal sends them. The standard library's reader takes Ctrl+Z for the end.
#[derive(Default)]
pub(crate) struct Keys {
    /// The first half of a character that came in two.
    half: Option<u16>,
}

impl Keys {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Waits for keys. Empty only at the end of the input.
    pub(crate) fn read(&mut self) -> std::io::Result<Vec<u8>> {
        let mut units = [0u16; 1024];
        loop {
            let mut read = 0u32;
            // SAFETY: this process's console and a buffer of the length given.
            let ok = unsafe {
                ReadConsoleW(
                    GetStdHandle(STD_INPUT_HANDLE),
                    units.as_mut_ptr().cast(),
                    units.len() as u32,
                    &mut read,
                    std::ptr::null(),
                )
            };
            if ok == 0 {
                return Err(std::io::Error::last_os_error());
            }
            let keys = self.take(&units[..read as usize]);
            // Nothing yet when only the first half of a character came: the caller would take that for the end.
            if read == 0 || !keys.is_empty() {
                return Ok(keys.into_bytes());
            }
        }
    }

    fn take(&mut self, units: &[u16]) -> String {
        let mut all: Vec<u16> = self
            .half
            .take()
            .into_iter()
            .chain(units.iter().copied())
            .collect();
        if all
            .last()
            .is_some_and(|last| (0xd800..0xdc00).contains(last))
        {
            self.half = all.pop();
        }
        String::from_utf16_lossy(&all)
    }
}

/// Tells when to look at the window's size again.
pub(crate) struct SizeChanges;

impl SizeChanges {
    pub(crate) fn watch() -> Self {
        Self
    }

    /// Windows reports a new size only among the keys, so it is looked at a few times a second.
    pub(crate) fn wait(&self) {
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Rows and columns.
pub(crate) fn window_size() -> (u16, u16) {
    // SAFETY: this process's own console and a valid out pointer.
    let window = unsafe {
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
        if GetConsoleScreenBufferInfo(GetStdHandle(STD_OUTPUT_HANDLE), &mut info) == 0 {
            return (24, 80);
        }
        info.srWindow
    };
    let long = |from: i16, to: i16| {
        u16::try_from(i32::from(to) - i32::from(from) + 1)
            .unwrap_or(1)
            .max(1)
    };
    (
        long(window.Top, window.Bottom),
        long(window.Left, window.Right),
    )
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::device_links::pty::session::{LocalSession, Resync};

    #[test]
    fn the_processes_of_a_file_are_found_whatever_its_case() {
        let me = std::env::current_exe().expect("this program");
        let shouted = PathBuf::from(me.to_string_lossy().to_uppercase());
        assert!(super::running(&shouted).contains(&std::process::id()));
        assert!(super::running(&me.with_file_name("no such program.exe")).is_empty());
    }

    #[test]
    fn an_emoji_is_typed_as_the_console_takes_it() {
        const KEYS: &str =
            "\x1b[0;0;55357;1;0;1_\x1b[0;0;55357;0;0;1_\x1b[0;0;56832;1;0;1_\x1b[0;0;56832;0;0;1_";
        let all = |chunks: &[&[u8]]| {
            let mut cut = Vec::new();
            let sent: Vec<u8> = chunks
                .iter()
                .flat_map(|one| typed(one.to_vec(), &mut cut))
                .collect();
            assert!(cut.is_empty());
            String::from_utf8_lossy(&sent).into_owned()
        };
        assert_eq!(all(&["é漢 ls\r\x1b[A".as_bytes()]), "é漢 ls\r\x1b[A");
        assert_eq!(all(&["a😀b".as_bytes()]), format!("a{KEYS}b"));
        let emoji = "a😀b".as_bytes();
        for at in 1..emoji.len() {
            assert_eq!(
                all(&[&emoji[..at], &emoji[at..]]),
                format!("a{KEYS}b"),
                "cut at {at}"
            );
        }
        assert_eq!(
            typed(vec![0xf0, b'a', b'b', b'c', b'd'], &mut Vec::new()),
            [0xf0, b'a', b'b', b'c', b'd']
        );
    }

    #[test]
    fn a_child_is_younger_than_its_parent() {
        let at = |parent, started| Process { parent, started };
        let list = HashMap::from([
            (10, at(1, 100)),
            (11, at(10, 200)),
            (12, at(10, 50)),
            (13, at(9, 300)),
            (14, at(10, 0)),
        ]);
        assert!(is_child(&list, 11, 10));
        assert!(
            !is_child(&list, 12, 10),
            "an older process whose real parent had the same number"
        );
        assert!(!is_child(&list, 13, 10) && !is_child(&list, 14, 10) && !is_child(&list, 10, 10));
    }

    #[test]
    fn this_test_and_what_it_starts_are_one_session() {
        let mut child = std::process::Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .spawn()
            .unwrap();
        let members = session_members(std::process::id() as i32);
        assert!(members.contains(&(child.id() as i32)));
        assert_eq!(
            process_name(child.id() as i32)
                .map(|name| name.to_lowercase())
                .as_deref(),
            Some("ping")
        );
        kill_session(child.id() as i32);
        assert_eq!(child.wait().unwrap().code(), Some(1));
    }

    #[test]
    fn the_command_a_tool_installed_for_windows_is_found_not_its_unix_script() {
        let dir = std::env::temp_dir().join(format!("desklink-find-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("claude"), "#!/bin/sh").unwrap();
        assert_eq!(find_program(OsStr::new("claude"), dir.as_os_str()), None);
        std::fs::write(dir.join("claude.cmd"), "").unwrap();
        assert_eq!(
            find_program(OsStr::new("claude"), dir.as_os_str()),
            Some(dir.join("claude.cmd"))
        );
        assert_eq!(
            find_program(OsStr::new("claude.CMD"), dir.as_os_str()),
            Some(dir.join("claude.CMD"))
        );
        assert_eq!(
            find_program(OsStr::new(r"..\claude"), dir.as_os_str()),
            None
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_character_typed_in_two_halves_arrives_whole() {
        let mut keys = Keys::default();
        let emoji: Vec<u16> = "a😀".encode_utf16().collect();
        assert_eq!(keys.take(&emoji[..2]), "a");
        assert_eq!(keys.take(&emoji[2..]), "😀");
        assert_eq!(keys.take(&[0x1a]), "\u{1a}");
        assert_eq!(keys.take(&emoji[1..2]), "", "`read` waits for the rest");
        assert_eq!(keys.take(&emoji[2..]), "😀");
    }

    /// A whole session, as a phone starts one: the console's opening question is answered, what the program prints
    /// arrives, typing reaches it, DeskLink's own variables do not, and closing ends what it started.
    #[test]
    fn a_phones_shell_works_and_sees_nothing_of_desklink() {
        std::env::set_var("DESKLINK_TEST_SECRET", "leak");
        let mut command = CommandBuilder::new(TEST_SHELL);
        command.args([
            "-NoProfile",
            "-Command",
            "$p = Start-Process ping '-n 60 127.0.0.1' -NoNewWindow -PassThru -RedirectStandardOutput $env:TEMP\\p.txt; \
             'pid=' + $p.Id + ' secret=[' + $env:DESKLINK_TEST_SECRET + '] root=[' + $env:SystemRoot + '] end'; \
             $line = Read-Host; 'got:' + $line; Start-Sleep 60",
        ]);
        let session = LocalSession::spawn(Some(command), 24, 100).unwrap();
        let shown = |what: &str| {
            let until = Instant::now() + Duration::from_secs(30);
            loop {
                let text = session.screen_text();
                if text.contains(what) {
                    return text;
                }
                assert!(Instant::now() < until, "no {what:?} in {text}");
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        let text = shown(" end");
        assert!(
            text.contains("secret=[]") && !text.contains("root=[]"),
            "{text}"
        );
        let child: i32 = text
            .split("pid=")
            .nth(1)
            .unwrap()
            .split(' ')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(alive(child));
        session.write_input("héllo\r".as_bytes()).unwrap();
        shown("got:héllo");
        session.close();
        let until = Instant::now() + Duration::from_secs(10);
        while alive(child) {
            assert!(
                Instant::now() < until,
                "the shell's own program was left running"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Runs PowerShell's `script` and waits until the screen has `shown`.
    fn running(script: &str, shown: &str) -> LocalSession {
        let mut command = CommandBuilder::new(TEST_SHELL);
        command.args(["-NoProfile", "-c", script]);
        let session = LocalSession::spawn(Some(command), 24, 80).unwrap();
        until(&session, |text| text.contains(shown));
        session
    }

    fn until(session: &LocalSession, met: impl Fn(&str) -> bool) {
        let end = Instant::now() + Duration::from_secs(30);
        while !met(&session.screen_text()) {
            assert!(Instant::now() < end, "it shows {}", session.screen_text());
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// DeskLink itself may have been started by a program that was.
    #[test]
    fn ctrl_c_stops_a_program_though_we_were_started_deaf_to_it() {
        // SAFETY: only this process's own switch.
        unsafe { SetConsoleCtrlHandler(None, 1) };
        daemonize(None);
        let session = running("'ready'; while (1) {}", "ready");
        session.write_input(b"\x03").unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        while session.exit_status().is_none() {
            assert!(Instant::now() < end, "it runs on");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn what_was_on_the_screen_is_there_at_every_size() {
        let session = running("1..5 | % { \"line $_ .\" }; Start-Sleep 60", "line 5 .");
        let mut said = String::new();
        for (rows, cols) in [(16, 60), (32, 69), (25, 61), (32, 69), (40, 120)] {
            let head = session.head();
            session.resize(rows, cols).unwrap();
            std::thread::sleep(Duration::from_millis(700));
            if let Ok(Resync::Bytes { data, .. }) = session.resync(Some(head), usize::MAX) {
                said += &format!("{rows}x{cols}: {:?}\n", String::from_utf8_lossy(&data));
            }
            let text = session.screen_text();
            assert!(
                (1..=5).all(|line| text.contains(&format!("line {line} ."))),
                "{rows} rows: {text}\n{said}"
            );
        }
        session.close();
    }
}
