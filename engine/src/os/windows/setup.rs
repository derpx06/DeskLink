//! What the installer (windows/DeskLink.iss) has done by `desklink-terminal`: the last steps of an installation, and the
//! goodbye.

use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Memory::{CreateFileMappingW, PAGE_READONLY, SEC_IMAGE};
use windows_sys::Win32::System::Threading::{
    OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetWindowThreadProcessId, SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_ENDSESSION,
};

use super::terminal::running;
use super::{autostart, firewall, send_to, wide};

/// `WM_ENDSESSION`: only this program is asked to end, for its files to be replaced.
const ENDSESSION_CLOSEAPP: isize = 1;
const PATIENCE_MS: u32 = 10_000;

/// So many files are checked at once. Four times as many save one second.
const AT_ONCE: usize = 8;

/// The first start is as quick as every other, and the devices get in. The exit code: 0, or 1 when the firewall is shut.
pub(crate) fn installed() -> i32 {
    crate::guard("installed: sign-in", (), || {
        let restored = std::env::current_exe()
            .map_err(|error| error.to_string())
            .and_then(|exe| autostart::restore(&exe.with_file_name("DeskLink.exe")));
        if let Err(error) = restored {
            eprintln!("[DeskLink] The sign-in entry could not be written again: {error}");
        }
    });
    crate::guard("installed: files", (), || {
        if let Some(app) = std::env::current_exe()
            .ok()
            .as_deref()
            .and_then(Path::parent)
        {
            have_checked(programs(app));
        }
    });
    crate::guard("installed: parts", (), || {
        super::use_own_parts();
        if let Err(error) = gst::init() {
            eprintln!("[DeskLink] The sound and picture parts do not start: {error}");
        }
    });
    crate::guard("installed: firewall", 1, firewall::let_in_app)
}

/// Every program file in `folder` and below.
fn programs(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(programs(&path));
        } else if path
            .extension()
            .is_some_and(|kind| kind == "dll" || kind == "exe")
        {
            found.push(path);
        }
    }
    found
}

/// Windows' virus scanner looks at each program file it does not know when it is first loaded, about a second each, and
/// a program loads one after the other: the first start took over a minute. Asked for together they take five seconds.
fn have_checked(files: Vec<PathBuf>) {
    let files = Mutex::new(files.into_iter());
    let next = || files.lock().ok()?.next();
    std::thread::scope(|scope| {
        for _ in 0..AT_ONCE {
            scope.spawn(|| {
                while let Some(path) = next() {
                    let Ok(file) = std::fs::File::open(path) else {
                        continue;
                    };
                    // SAFETY: the file is open; what is made of it is closed at once.
                    unsafe {
                        let image = CreateFileMappingW(
                            file.as_raw_handle(),
                            std::ptr::null(),
                            PAGE_READONLY | SEC_IMAGE,
                            0,
                            0,
                            std::ptr::null(),
                        );
                        if !image.is_null() {
                            CloseHandle(image);
                        }
                    }
                }
            });
        }
    });
}

/// DeskLink is being uninstalled: what it put into Windows goes. The person's pairings, notes and settings are the
/// uninstaller's to ask about.
pub(crate) fn leave() {
    crate::guard("leave: app", (), quit_app);
    crate::guard("leave: terminals", (), || {
        crate::device_links::pty::remote::end_all()
    });
    crate::guard("leave: sign-in", (), || {
        if let Err(error) = autostart::remove() {
            eprintln!("[DeskLink] The sign-in entry could not be removed: {error}");
        }
    });
    crate::guard("leave: send to", (), send_to::remove);
}

/// No DeskLink of this folder runs after this: its files are about to go.
fn quit_app() {
    let asked = ask_to_end();
    let Ok(app) = std::env::current_exe().map(|exe| exe.with_file_name("DeskLink.exe")) else {
        return;
    };
    // One that is still starting has no window to ask yet.
    let patience = Instant::now() + Duration::from_millis(PATIENCE_MS.into());
    while !asked && !running(&app).is_empty() && Instant::now() < patience && !ask_to_end() {
        std::thread::sleep(Duration::from_millis(100));
    }
    for id in running(&app) {
        // SAFETY: plain calls; the process handle is closed once.
        unsafe {
            let process = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, 0, id);
            if !process.is_null() {
                TerminateProcess(process, 1);
                WaitForSingleObject(process, 2_000);
                CloseHandle(process);
            }
        }
    }
}

/// Asks the running DeskLink to end, as the installer's own question does (`Shell/Tray.cs`). One that hangs is ended.
/// False when there is none to ask.
fn ask_to_end() -> bool {
    // SAFETY: a NUL-terminated name and plain calls; the process handle is closed once.
    unsafe {
        let window = FindWindowW(wide("DeskLink.Tray").as_ptr(), std::ptr::null());
        let mut id = 0;
        if window.is_null() || GetWindowThreadProcessId(window, &mut id) == 0 {
            return false;
        }
        let process = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, 0, id);
        SendMessageTimeoutW(
            window,
            WM_ENDSESSION,
            1,
            ENDSESSION_CLOSEAPP,
            SMTO_ABORTIFHUNG,
            PATIENCE_MS,
            std::ptr::null_mut(),
        );
        if process.is_null() {
            return true;
        }
        if WaitForSingleObject(process, PATIENCE_MS) != 0 {
            TerminateProcess(process, 1);
        }
        CloseHandle(process);
    }
    true
}
