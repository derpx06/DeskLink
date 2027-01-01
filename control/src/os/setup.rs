//! Turning full control on, which an administrator approves, and off, which anybody may: it only takes power away.

use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use openssl::x509::X509;
use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HANDLE};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenElevation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
    TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcessToken, WaitForSingleObject, INFINITE,
};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_ProgramFiles, SHGetKnownFolderPath, ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS,
    SHELLEXECUTEINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONERROR, MB_ICONQUESTION, MB_OK, MB_SETFOREGROUND,
    MB_YESNO,
};

use super::{service, store, wide, NAME};
use crate::wire::{self, Frame};

/// Said to the app by the way the program ends.
const DONE: i32 = 0;
const DECLINED: i32 = 1;
const FAILED: i32 = 2;

const PROGRAM: &str = "desklink-control.exe";
/// What the program needs beside it, as the app's folder has it.
const PARTS: [&str; 4] = [
    "libssl-3-x64.dll",
    "libcrypto-3-x64.dll",
    "vcruntime140.dll",
    "vcruntime140_1.dll",
];
const PARTS_ARM: [&str; 2] = ["libssl-3-arm64.dll", "libcrypto-3-arm64.dll"];

/// Who may use a thing, from the short form Windows has for it.
pub(super) struct Access {
    pub(super) attributes: SECURITY_ATTRIBUTES,
}

impl Access {
    pub(super) fn of(words: &str) -> Result<Self, String> {
        let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: a NUL-terminated text and a valid out pointer; freed in `drop`.
        let made = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide(words).as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                std::ptr::null_mut(),
            )
        };
        if made == 0 {
            return Err(super::last_error("Windows did not take an access list"));
        }
        Ok(Self {
            attributes: SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor,
                bInheritHandle: 0,
            },
        })
    }
}

impl Drop for Access {
    fn drop(&mut self) {
        // SAFETY: Windows made it for us.
        unsafe { LocalFree(self.attributes.lpSecurityDescriptor) };
    }
}

fn elevated() -> bool {
    let mut token: HANDLE = std::ptr::null_mut();
    let mut answer = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut size = std::mem::size_of::<TOKEN_ELEVATION>() as u32;
    // SAFETY: valid out pointers of the size given; the token is closed.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let told = GetTokenInformation(
            token,
            TokenElevation,
            (&raw mut answer).cast(),
            size,
            &mut size,
        );
        CloseHandle(token);
        told != 0 && answer.TokenIsElevated != 0
    }
}

/// `%ProgramFiles%\DeskLink Control`. Asked of Windows, not of the environment, which the person's own programs can set.
fn home() -> Result<PathBuf, String> {
    let mut path = std::ptr::null_mut();
    // SAFETY: a valid out pointer; Windows' text is copied and given back.
    unsafe {
        if SHGetKnownFolderPath(&FOLDERID_ProgramFiles, 0, std::ptr::null_mut(), &mut path) != 0 {
            return Err("Windows did not say where programs are kept".into());
        }
        let length = (0..).take_while(|at| *path.add(*at) != 0).count();
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(path, length));
        windows_sys::Win32::System::Com::CoTaskMemFree(path.cast());
        Ok(Path::new(&text).join(NAME))
    }
}

fn ask(title: &str, words: &str, buttons: u32) -> i32 {
    // SAFETY: NUL-terminated texts and no parent window.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(words).as_ptr(),
            wide(title).as_ptr(),
            buttons | MB_SETFOREGROUND,
        )
    }
}

/// The name of a device as one plain line: it comes from outside and stands in a question about power.
fn plain(name: &str) -> String {
    let line: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || " -_.'()".contains(*c))
        .take(40)
        .collect();
    match line.trim() {
        "" => "this device".into(),
        line => line.into(),
    }
}

pub(super) fn on(device: &str, name: &str, certificate: &str) -> i32 {
    // Never without a word, whatever went wrong.
    let done = std::panic::catch_unwind(|| turn_on(device, name, certificate));
    match done.unwrap_or_else(|_| {
        Err("DeskLink's helper stopped with an error of its own. Install DeskLink again.".into())
    }) {
        Ok(true) => DONE,
        Ok(false) => DECLINED,
        Err(error) => {
            // Half of it would be of no use to anybody.
            if elevated() && !store::anyone() {
                service::delete();
                store::forget_all();
            } else if let (true, Ok(home)) = (elevated(), home()) {
                // Stopped for this; the others that may still can.
                let _ = service::install(&home.join(PROGRAM));
            }
            ask(
                "DeskLink",
                &format!("Full control could not be turned on.\n\n{error}"),
                MB_OK | MB_ICONERROR,
            );
            FAILED
        }
    }
}

fn turn_on(device: &str, name: &str, certificate: &str) -> Result<bool, String> {
    if !elevated() {
        return Err("Turning it on needs an administrator's approval.".into());
    }
    let fits = |id: &str| {
        !id.is_empty()
            && id.len() <= 128
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
    };
    let certificate = BASE64
        .decode(certificate)
        .ok()
        .and_then(|der| X509::from_der(&der).ok());
    let (true, Some(certificate)) = (fits(device), certificate) else {
        return Err("DeskLink's own request was damaged. Pair the device again.".into());
    };
    // Held from here to the end: what is copied is what is there now, however long the question stays open.
    let parts = Parts::hold()?;
    let der = certificate.to_der().map_err(|error| error.to_string())?;
    // As the phone writes it, and long enough that nobody can make another key with the same beginning.
    let code: Vec<String> = openssl::sha::sha256(&der)[..10]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let (name, code) = (plain(name), code.join(":"));
    let question = format!(
        "Let “{name}” control everything on this computer?\n\nWhile it shows this screen, that device can also use \
         administrator windows, answer permission prompts and type on the lock screen, without anybody here.\n\nOnly say \
         yes if you just asked for this in DeskLink and the device is yours.\n\nIts security code begins with\n{code}\n\
         To compare: on the phone, this computer's settings, Encryption, “This device's security code”."
    );
    if ask(
        "DeskLink: full control",
        &question,
        MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
    ) != IDYES
    {
        return Ok(false);
    }
    service::stop();
    // First: it keeps what an earlier turning off still has to delete (`remove`).
    store::keep_version()?;
    let program = parts.put_in_place()?;
    store::make_own()?;
    store::allow(device, &certificate)?;
    service::install(&program).inspect_err(|_| store::forget(device))?;
    Ok(true)
}

/// This program and its parts, open so that nobody can change or replace them.
struct Parts {
    /// Empty: this program is the one in its place already.
    files: Vec<(&'static str, File)>,
    home: PathBuf,
}

impl Parts {
    fn hold() -> Result<Self, String> {
        const FILE_SHARE_READ: u32 = 1;
        let from = std::env::current_exe().map_err(|error| error.to_string())?;
        let (folder, home) = (
            from.parent().unwrap_or(Path::new("")).to_path_buf(),
            home()?,
        );
        let mut files = Vec::new();
        if folder != home {
            for part in PARTS.iter().chain(&PARTS_ARM).chain([&PROGRAM]) {
                let path = folder.join(part);
                match OpenOptions::new()
                    .read(true)
                    .share_mode(FILE_SHARE_READ)
                    .open(&path)
                {
                    Ok(file) => files.push((*part, file)),
                    // One of the other kind of processor.
                    Err(error)
                        if error.kind() == std::io::ErrorKind::NotFound && *part != PROGRAM => {}
                    Err(error) => return Err(format!("{}: {error}", path.display())),
                }
            }
        }
        Ok(Self { files, home })
    }

    /// Copies them to where only an administrator can change them.
    fn put_in_place(self) -> Result<PathBuf, String> {
        std::fs::create_dir_all(&self.home).map_err(|error| say(&self.home, error))?;
        let mut parts = Vec::new();
        for (part, mut file) in self.files {
            let new = self.home.join(part).with_extension("new");
            let _ = std::fs::remove_file(&new);
            File::create_new(&new)
                .and_then(|mut to| std::io::copy(&mut file, &mut to))
                .map_err(|error| say(&new, error))?;
            parts.push(part);
        }
        swap_in(&self.home, &parts)?;
        Ok(self.home.join(PROGRAM))
    }
}

fn say(path: &Path, error: std::io::Error) -> String {
    format!("{}: {error}", path.display())
}

/// Puts each part's `.new` in its place: all of them, or, when one cannot be, none. Half of them would not start.
fn swap_in(home: &Path, parts: &[&str]) -> Result<(), String> {
    use std::fs::{remove_file, rename};
    let mut done: Vec<(PathBuf, bool)> = Vec::new();
    for part in parts {
        let target = home.join(part);
        let (new, old) = (target.with_extension("new"), target.with_extension("old"));
        let _ = remove_file(&old);
        let had = target.exists();
        // One still in use can be renamed, not overwritten.
        let away = if had { rename(&target, &old) } else { Ok(()) };
        let swapped = away.and_then(|()| {
            rename(&new, &target).inspect_err(|_| {
                if had {
                    let _ = rename(&old, &target);
                }
            })
        });
        if let Err(error) = swapped {
            for (target, had) in done.iter().rev() {
                let _ = remove_file(target);
                if *had {
                    let _ = rename(target.with_extension("old"), target);
                }
            }
            return Err(say(&target, error));
        }
        done.push((target, had));
    }
    for (target, _) in done {
        let _ = remove_file(target.with_extension("old"));
    }
    Ok(())
}

/// Asks the running helper to take itself away, and waits until it has. For the uninstaller.
pub(super) fn off() -> i32 {
    let mut session = 0;
    // SAFETY: a valid out pointer.
    unsafe {
        windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId(
            std::process::id(),
            &mut session,
        );
    }
    let asked = crate::pipe::Pipe::connect(&wire::pipe_name(session)).and_then(|mut pipe| {
        wire::write(
            &mut pipe,
            &Frame::Message(serde_json::json!({ "remove": true })),
        )
        .map(|()| pipe)
    });
    if asked.is_ok() && gone() {
        return DONE;
    }
    // It is not running, or serves another session (Remote Desktop): then an administrator does it.
    if !service::installed() {
        return DONE;
    }
    if elevated() {
        remove();
    } else if !as_administrator("off") {
        return FAILED;
    }
    if gone() {
        DONE
    } else {
        FAILED
    }
}

/// Waits a while for the service to be gone.
fn gone() -> bool {
    let until = Instant::now() + Duration::from_secs(15);
    while service::installed() {
        if Instant::now() > until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    true
}

/// Runs this program again with `words`, after Windows has asked for an administrator, and waits for it.
fn as_administrator(words: &str) -> bool {
    let Ok(program) = std::env::current_exe() else {
        return false;
    };
    let (program, words, verb) = (
        wide(&program.display().to_string()),
        wide(words),
        wide("runas"),
    );
    // SAFETY: the texts outlive the call, and the process handle is closed once.
    unsafe {
        let mut asked: SHELLEXECUTEINFOW = std::mem::zeroed();
        asked.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        asked.fMask = SEE_MASK_NOCLOSEPROCESS;
        asked.lpVerb = verb.as_ptr();
        asked.lpFile = program.as_ptr();
        asked.lpParameters = words.as_ptr();
        if ShellExecuteExW(&mut asked) == 0 || asked.hProcess.is_null() {
            return false;
        }
        WaitForSingleObject(asked.hProcess, INFINITE);
        CloseHandle(asked.hProcess);
    }
    true
}

/// Takes full control off this computer: what it remembers, the service and the files. Runs as the system, inside the
/// helper, so the files go a moment after it has ended.
pub(super) fn remove() {
    super::lid::put_back();
    if let Err(error) = store::give_keys_back() {
        super::log(&error);
    }
    store::forget_all();
    service::delete();
    let Ok(home) = home() else { return };
    let folder = home.display();
    // From Windows itself, not the environment: this runs as an administrator.
    let mut system = [0u16; 260];
    // SAFETY: a buffer of the size it is given with.
    let length = unsafe { GetSystemDirectoryW(system.as_mut_ptr(), system.len() as u32) } as usize;
    if length == 0 || length >= system.len() {
        return super::log(&super::last_error("Windows' own folder"));
    }
    let system = String::from_utf16_lossy(&system[..length]);
    // Turned on again meanwhile, the key is there and the files are the new ones.
    let later = format!(
        "/d /c ping -n 5 127.0.0.1 >nul & {system}\\reg.exe query HKLM\\{} >nul 2>&1 || rmdir /s /q \"{folder}\"",
        store::ROOT
    );
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new(format!(r"{system}\cmd.exe"))
        .raw_arg(later)
        .creation_flags(0x0800_0000) // no window
        .current_dir(&system)
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_are_changed_all_together_or_not_at_all() {
        let home = std::env::temp_dir().join(format!("desklink-parts-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let put = |name: &str, words: &str| std::fs::write(home.join(name), words).unwrap();
        let has = |name: &str| std::fs::read_to_string(home.join(name)).ok();
        let parts = ["a.dll", "b.dll", "c.exe"];
        for (name, words) in [
            ("a.dll", "1"),
            ("c.exe", "1"),
            ("a.new", "2"),
            ("b.new", "2"),
        ] {
            put(name, words);
        }
        // `c` has no new one.
        assert!(swap_in(&home, &parts).is_err());
        assert_eq!(has("a.dll").as_deref(), Some("1"));
        assert_eq!(has("b.dll"), None);
        assert_eq!(has("c.exe").as_deref(), Some("1"));

        for name in ["a.new", "b.new", "c.new"] {
            put(name, "3");
        }
        swap_in(&home, &parts).unwrap();
        for name in parts {
            assert_eq!(has(name).as_deref(), Some("3"));
        }
        assert_eq!(has("a.old"), None);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
