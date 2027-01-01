//! The paired devices under "Send to" in the right-click menu of files: one shortcut per device in the person's own
//! folder for it. A shortcut gets all the chosen files in one start; a menu command of the registry would start
//! DeskLink once per file.

use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use windows::core::{Interface, Result, HSTRING, PCWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile,
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ,
};
use windows::Win32::UI::Shell::{
    CommandLineToArgvW, FOLDERID_SendTo, IShellLinkW, SHGetKnownFolderPath, ShellLink,
    KF_FLAG_CREATE,
};

/// What our shortcuts start with, and how they are told from anybody else's.
const OURS: &str = "--send-files --to ";
/// Windows allows 255 letters; a menu needs fewer.
const NAME_MAX: usize = 60;
const TRY_AGAIN: Duration = Duration::from_secs(60);

/// Keeps the folder at `wanted` (ids and names): called again and again, it writes only when they changed.
pub(crate) fn follow(wanted: Vec<(String, String)>) {
    static LAST: Mutex<Option<Vec<(String, String)>>> = Mutex::new(None);
    /// It could not be written: tried again, but not at every call.
    static FAILED: Mutex<Option<Instant>> = Mutex::new(None);
    let failed = || FAILED.lock().unwrap_or_else(PoisonError::into_inner);
    let again = failed().is_some_and(|at| at.elapsed() > TRY_AGAIN);
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if last.as_ref() == Some(&wanted) && !again {
        return;
    }
    *last = Some(wanted.clone());
    drop(last);
    *failed() = None;
    // Shortcuts are COM objects that want a thread of their own kind.
    std::thread::spawn(move || {
        crate::guard("send to", (), || {
            let done = program().and_then(|program| {
                let explorer = match wanted.is_empty() {
                    true => super::explorer::remove(),
                    false => super::explorer::write(&program, &wanted),
                };
                if let Err(error) = explorer {
                    eprintln!("[DeskLink] Explorer's menu and sidebar could not be kept: {error}");
                    *failed() = Some(Instant::now());
                }
                write(&folder()?, &program, &wanted)
            });
            if let Err(error) = done {
                eprintln!("[DeskLink] The \"Send to\" menu could not be kept: {error}");
                *failed() = Some(Instant::now());
            }
        })
    });
}

/// All of ours go. It is done when this returns.
pub(crate) fn remove() {
    if let Err(error) = super::explorer::remove() {
        eprintln!("[DeskLink] Explorer's menu and sidebar could not be emptied: {error}");
    }
    let done =
        std::thread::spawn(|| folder().and_then(|folder| write(&folder, Path::new(""), &[])));
    if let Ok(Err(error)) = done.join() {
        eprintln!("[DeskLink] The \"Send to\" menu could not be emptied: {error}");
    }
}

fn program() -> Result<PathBuf> {
    Ok(std::env::current_exe()?)
}

fn folder() -> Result<PathBuf> {
    // SAFETY: Windows allocates the text and it is freed once, after it was copied.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_SendTo, KF_FLAG_CREATE, None)?;
        let folder = PathBuf::from(OsString::from_wide(path.as_wide()));
        CoTaskMemFree(Some(path.as_ptr().cast()));
        Ok(folder)
    }
}

/// Makes our shortcuts in `folder` these and no others.
fn write(folder: &Path, program: &Path, wanted: &[(String, String)]) -> Result<()> {
    // SAFETY: this thread was started for this and holds no COM object when it is let go.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    let done = (|| {
        for old in ours(folder)? {
            let _ = std::fs::remove_file(old);
        }
        let mut taken: Vec<String> = Vec::new();
        for (id, name) in wanted.iter().filter(|(id, _)| plain(id)) {
            let file = free_name(name, |name| {
                taken.contains(&name.to_lowercase()) || folder.join(format!("{name}.lnk")).exists()
            });
            taken.push(file.to_lowercase());
            save(&folder.join(format!("{file}.lnk")), program, id, name)?;
        }
        Ok(())
    })();
    // SAFETY: as above; every object of the closure is gone.
    unsafe { CoUninitialize() };
    done
}

fn save(file: &Path, program: &Path, id: &str, name: &str) -> Result<()> {
    // SAFETY: plain COM calls with NUL-terminated texts that outlive them.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(program))?;
        link.SetArguments(&HSTRING::from(format!("{OURS}{id} --")))?;
        link.SetDescription(&HSTRING::from(format!("Send to {name} with DeskLink")))?;
        link.cast::<IPersistFile>()?
            .Save(&HSTRING::from(file), true)
    }
}

/// The shortcuts in `folder` DeskLink made.
fn ours(folder: &Path) -> Result<Vec<PathBuf>> {
    let entries = std::fs::read_dir(folder)?
        .flatten()
        .map(|entry| entry.path());
    Ok(entries
        .filter(|path| {
            path.extension()
                .is_some_and(|kind| kind.eq_ignore_ascii_case("lnk"))
        })
        .filter(|path| arguments(path).is_ok_and(|arguments| arguments.starts_with(OURS)))
        .collect())
}

fn arguments(file: &Path) -> Result<String> {
    let mut text = [0u16; 1024];
    // SAFETY: plain COM calls; the buffer's size goes along with it.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?
            .Load(&HSTRING::from(file), STGM_READ)?;
        link.GetArguments(&mut text)?;
    }
    let end = text
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(text.len());
    Ok(String::from_utf16_lossy(&text[..end]))
}

/// An id is one word of a command line, whoever made it up.
fn plain(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

/// `name` as Windows takes it for a file, with a number when it is taken.
fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                ' '
            } else {
                c
            }
        })
        .take(NAME_MAX)
        .collect();
    // Dots and spaces at the end are dropped by Windows; "CON" and the like are devices of its own.
    let clean = clean.trim().trim_end_matches(['.', ' ']);
    let device = clean
        .split('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_uppercase();
    let numbered = device.len() == 4
        && (device.starts_with("COM") || device.starts_with("LPT"))
        && device.ends_with(|c: char| c.is_ascii_digit());
    let clean = if clean.is_empty() {
        "My device".to_string()
    } else if numbered || ["CON", "PRN", "AUX", "NUL"].contains(&device.as_str()) {
        format!("{clean} (DeskLink)").replacen('.', " ", 1)
    } else {
        clean.to_string()
    };
    if !taken(&clean) {
        return clean;
    }
    (2..)
        .map(|number| format!("{clean} ({number})"))
        .find(|name| !taken(name))
        .unwrap_or(clean)
}

/// A command line in its words, the way Windows cuts it.
pub(crate) fn words(line: &str) -> Vec<OsString> {
    if line.trim().is_empty() {
        // Windows would answer with the program's own name.
        return Vec::new();
    }
    let line: Vec<u16> = OsString::from(line).encode_wide().chain([0]).collect();
    let mut count = 0;
    // SAFETY: Windows allocates one block of `count` NUL-terminated texts; it is freed once, after they were copied.
    unsafe {
        let words = CommandLineToArgvW(PCWSTR(line.as_ptr()), &mut count);
        if words.is_null() {
            return Vec::new();
        }
        let copied = std::slice::from_raw_parts(words, count as usize)
            .iter()
            .map(|word| OsString::from_wide(word.as_wide()))
            .collect();
        let _ = windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(
            words.cast(),
        )));
        copied
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_devices_name_is_a_file_name_here() {
        let free = |name: &str| free_name(name, |_| false);
        assert_eq!(free("Pixel 9 \u{1F4F1}"), "Pixel 9 \u{1F4F1}");
        assert_eq!(free(r#"..\..\Startup\x"#), ".. .. Startup x");
        assert_eq!(free("a:b?\n. "), "a b");
        assert_eq!(free(" . "), "My device");
        assert_eq!(free("con"), "con (DeskLink)");
        assert_eq!(free("COM1.txt"), "COM1 txt (DeskLink)");
        assert_eq!(free("Comet"), "Comet");
        assert_eq!(free(&"x".repeat(300)).len(), NAME_MAX);
        assert_eq!(free_name("Pixel", |name| name == "Pixel"), "Pixel (2)");
    }

    #[test]
    fn a_command_line_is_cut_as_windows_cuts_it() {
        let words =
            words(r#""C:\a b\DeskLink.exe" --send-files --to p1 -- "C:\it's 5% é.txt" C:\x"#);
        assert_eq!(
            words,
            [
                r"C:\a b\DeskLink.exe",
                "--send-files",
                "--to",
                "p1",
                "--",
                r"C:\it's 5% é.txt",
                r"C:\x"
            ]
        );
        assert!(super::words(" ").is_empty());
    }

    #[test]
    fn the_folder_has_our_devices_and_keeps_what_is_not_ours() {
        let folder = std::env::temp_dir().join(format!("desklink-send-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("Mail.lnk"), "not a shortcut").unwrap();
        std::fs::write(folder.join("Desktop.DeskLink"), "x").unwrap();
        let program = std::env::current_exe().unwrap();
        let names = || {
            let mut names: Vec<String> = std::fs::read_dir(&folder)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        };
        let device = |id: &str, name: &str| (id.to_string(), name.to_string());
        let two = [
            device("p1", "Pixel"),
            device("p2", "pixel"),
            device("p3", "Mail"),
            device("bad id\" --x", "Evil"),
        ];
        // Twice: the second time finds its own.
        for _ in 0..2 {
            write(&folder, &program, &two).unwrap();
            assert_eq!(
                names(),
                [
                    "Desktop.DeskLink",
                    "Mail (2).lnk",
                    "Mail.lnk",
                    "Pixel.lnk",
                    "pixel (2).lnk"
                ]
            );
        }
        write(&folder, &program, &[]).unwrap();
        assert_eq!(names(), ["Desktop.DeskLink", "Mail.lnk"]);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
