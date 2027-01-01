//! DeskLink in File Explorer: sending in the right-click menu of files, and the received files in the sidebar.
//!
//! The menu hands over all chosen files in one call, however many (a plain command of the registry would be started once
//! per file, and "Send to" takes what fits on a command line). Windows calls an object of the DeskLink that runs, or
//! starts one. So no part of DeskLink is ever loaded into Explorer. Everything is this person's only; no administrator
//! is asked.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use windows::core::{implement, IUnknown, Interface, Ref, Result, BOOL, GUID, PCWSTR};
use windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, E_FAIL, E_POINTER, POINT};
use windows::Win32::System::Com::StructuredStorage::IPropertyBag;
use windows::Win32::System::Com::{
    CoInitializeEx, CoRegisterClassObject, CoTaskMemFree, IClassFactory, IClassFactory_Impl,
    CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, REGCLS_MULTIPLEUSE,
};
use windows::Win32::UI::Shell::{
    IExecuteCommand, IExecuteCommand_Impl, IInitializeCommand, IInitializeCommand_Impl,
    IObjectWithSelection, IObjectWithSelection_Impl, IShellItemArray, SHChangeNotify,
    SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SIGDN_FILESYSPATH,
};

use super::registry::{self, Value};

/// The object the menu calls.
const SENDER: GUID = GUID::from_u128(0x3b0c5a52_7d0e_4c66_9d0b_6a5b5b1f7e21);
/// The folder in the sidebar.
const FOLDER: GUID = GUID::from_u128(0x9f2d64a8_15c3_4e0b_8f57_c1d3a0b4e962);

const FILES: &str = r"Software\Classes\*\shell";
const NAMESPACE: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Desktop\NameSpace";
const HIDDEN_ICONS: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel";
/// Our keys start with this; the device's id comes after the last dot.
const OURS: &str = "DeskLink";
/// So many devices have a line in the menu; "Send to" has them all. One submenu would be tidier, but of more than 100
/// files Explorer gives a submenu's command only one.
const MOST: usize = 5;

fn class(id: GUID) -> String {
    format!(r"Software\Classes\CLSID\{{{id:?}}}")
}

type Entry = (String, &'static str, Value);

/// What the registry has to say for these devices (ids and names).
fn entries(program: &Path, received: &Path, wanted: &[(String, String)]) -> Vec<Entry> {
    let text = |words: &str| Value::Text(words.to_string());
    let program = program.display();
    let picture = format!("{program},0");
    let mut all: Vec<Entry> = Vec::new();

    let sender = class(SENDER);
    all.push((sender.clone(), "", text("DeskLink")));
    let server = format!(r#""{program}" --background"#);
    all.push((format!(r"{sender}\LocalServer32"), "", Value::Text(server)));
    for (at, (id, name)) in wanted.iter().take(MOST).enumerate() {
        // Windows sorts them by their keys.
        let key = format!(r"{FILES}\{OURS}.{at:02}.{id}");
        let words = format!("Send to {}", plain_words(name));
        all.extend([
            (key.clone(), "MUIVerb", Value::Text(words)),
            (key.clone(), "Icon", text(&picture)),
            (key.clone(), "MultiSelectModel", text("Player")),
            // Of many files, or of ones no program opens, Windows takes the first command for Enter.
            (key.clone(), "NeverDefault", text("")),
            (
                format!(r"{key}\command"),
                "DelegateExecute",
                Value::Text(format!("{{{SENDER:?}}}")),
            ),
        ]);
    }

    // The way Windows documents for the folders of cloud drives, which are ordinary folders too.
    let folder = class(FOLDER);
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let bag = format!(r"{folder}\Instance\InitPropertyBag");
    let id = format!("{{{FOLDER:?}}}");
    all.extend([
        (folder.clone(), "", text("DeskLink")),
        (
            folder.clone(),
            "System.IsPinnedToNameSpaceTree",
            Value::Number(1),
        ),
        (folder.clone(), "SortOrderIndex", Value::Number(0x42)),
        (format!(r"{folder}\DefaultIcon"), "", text(&picture)),
        (
            format!(r"{folder}\InProcServer32"),
            "",
            Value::Text(format!(r"{system}\System32\shell32.dll")),
        ),
        (
            format!(r"{folder}\Instance"),
            "CLSID",
            text("{0E5AAE11-A475-4c5b-AB00-C66DE400274E}"),
        ),
        (bag.clone(), "Attributes", Value::Number(0x11)),
        (
            bag,
            "TargetFolderPath",
            Value::Text(received.display().to_string()),
        ),
        (
            format!(r"{folder}\ShellFolder"),
            "FolderValueFlags",
            Value::Number(0x28),
        ),
        (
            format!(r"{folder}\ShellFolder"),
            "Attributes",
            Value::Number(0xF080_004D),
        ),
        (format!(r"{NAMESPACE}\{id}"), "", text("DeskLink")),
    ]);
    all
}

/// A name in a menu: "&" would underline the next letter.
fn plain_words(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(60).collect();
    let name = name.replace('&', "&&");
    match name.trim() {
        "" => "My device".to_string(),
        name => name.to_string(),
    }
}

/// Keeps Explorer at `wanted` (ids and names). Nothing is written when it says that already: each change makes Windows
/// draw every icon again.
pub(super) fn write(
    program: &Path,
    wanted: &[(String, String)],
) -> std::result::Result<(), String> {
    let received = crate::device_links::transfer_log::downloads_dir()
        .ok_or("there is no folder for received files")?;
    let entries = entries(program, &received, wanted);
    let said = format!("{entries:?}");
    let folder = class(FOLDER);
    if registry::user_text(&folder, "Written").as_deref() == Some(&said) {
        return Ok(());
    }
    clear()?;
    std::fs::create_dir_all(&received).map_err(|error| error.to_string())?;
    for (key, name, value) in &entries {
        registry::set_user(key, name, value)?;
    }
    // In the sidebar, not on the desktop too.
    registry::set_user(HIDDEN_ICONS, &format!("{{{FOLDER:?}}}"), &Value::Number(1))?;
    registry::set_user_text(&folder, "Written", &said)?;
    tell_explorer();
    Ok(())
}

/// Everything of ours goes.
pub(super) fn remove() -> std::result::Result<(), String> {
    let there = registry::user_text(&class(FOLDER), "").is_some();
    clear()?;
    if there {
        tell_explorer();
    }
    Ok(())
}

fn clear() -> std::result::Result<(), String> {
    for key in registry::user_keys(FILES) {
        if key == OURS
            || key
                .strip_prefix(OURS)
                .is_some_and(|rest| rest.starts_with('.'))
        {
            registry::remove_user_tree(&format!(r"{FILES}\{key}"))?;
        }
    }
    let id = format!("{{{FOLDER:?}}}");
    registry::remove_user_tree(&format!(r"{NAMESPACE}\{id}"))?;
    registry::remove_user_value(HIDDEN_ICONS, &id)?;
    registry::remove_user_tree(&class(SENDER))?;
    registry::remove_user_tree(&class(FOLDER))
}

fn tell_explorer() {
    // SAFETY: this notice has no items.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

type Send = dyn Fn(String, Vec<PathBuf>) + std::marker::Send + Sync;

/// Takes the files of the menu from now on, for as long as DeskLink runs: `send` gets the device's id and the files.
pub(crate) fn serve(send: impl Fn(String, Vec<PathBuf>) + std::marker::Send + Sync + 'static) {
    std::thread::spawn(move || {
        crate::guard("explorer", (), || {
            let menu: IClassFactory = Menu(std::sync::Arc::new(send)).into();
            // SAFETY: plain COM calls; this thread stays, and its objects with it.
            let done = unsafe {
                CoInitializeEx(None, COINIT_MULTITHREADED)
                    .ok()
                    .and_then(|()| {
                        CoRegisterClassObject(
                            &SENDER,
                            &menu,
                            CLSCTX_LOCAL_SERVER,
                            REGCLS_MULTIPLEUSE,
                        )
                    })
            };
            match done {
                Ok(_) => loop {
                    std::thread::park();
                },
                Err(error) => {
                    eprintln!("[DeskLink] Explorer's menu cannot hand files over: {error}");
                }
            }
        })
    });
}

#[implement(IClassFactory)]
struct Menu(std::sync::Arc<Send>);

impl IClassFactory_Impl for Menu_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<'_, IUnknown>,
        id: *const GUID,
        object: *mut *mut core::ffi::c_void,
    ) -> Result<()> {
        if object.is_null() || id.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: both were checked; COM owns what is put there.
        unsafe {
            *object = std::ptr::null_mut();
            if !outer.is_null() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            let chosen: IExecuteCommand = Chosen {
                send: std::sync::Arc::clone(&self.0),
                verb: Mutex::default(),
                files: Mutex::default(),
            }
            .into();
            chosen.query(id, object).ok()
        }
    }

    fn LockServer(&self, _lock: BOOL) -> Result<()> {
        Ok(())
    }
}

/// One choice in the menu: which command, and the files it was made on.
#[implement(IExecuteCommand, IInitializeCommand, IObjectWithSelection)]
struct Chosen {
    send: std::sync::Arc<Send>,
    verb: Mutex<String>,
    files: Mutex<Option<IShellItemArray>>,
}

impl IInitializeCommand_Impl for Chosen_Impl {
    fn Initialize(&self, name: &PCWSTR, _bag: Ref<'_, IPropertyBag>) -> Result<()> {
        // SAFETY: COM hands over a NUL-terminated text.
        let name = unsafe { name.to_string() }.map_err(|_| E_FAIL)?;
        *self.verb.lock().map_err(|_| E_FAIL)? = name;
        Ok(())
    }
}

impl IObjectWithSelection_Impl for Chosen_Impl {
    fn SetSelection(&self, files: Ref<'_, IShellItemArray>) -> Result<()> {
        *self.files.lock().map_err(|_| E_FAIL)? = files.cloned();
        Ok(())
    }

    fn GetSelection(&self, id: *const GUID, object: *mut *mut core::ffi::c_void) -> Result<()> {
        let files = self.files.lock().map_err(|_| E_FAIL)?;
        // SAFETY: as COM promises for this call.
        unsafe { files.as_ref().ok_or(E_FAIL)?.query(id, object).ok() }
    }
}

impl IExecuteCommand_Impl for Chosen_Impl {
    fn SetKeyState(&self, _keys: u32) -> Result<()> {
        Ok(())
    }
    fn SetParameters(&self, _words: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn SetPosition(&self, _at: &POINT) -> Result<()> {
        Ok(())
    }
    fn SetShowWindow(&self, _show: i32) -> Result<()> {
        Ok(())
    }
    fn SetNoShowUI(&self, _quiet: BOOL) -> Result<()> {
        Ok(())
    }
    fn SetDirectory(&self, _folder: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn Execute(&self) -> Result<()> {
        let files = self
            .files
            .lock()
            .map_err(|_| E_FAIL)?
            .take()
            .ok_or(E_FAIL)?;
        let verb = self.verb.lock().map_err(|_| E_FAIL)?.clone();
        let device = device_of(&verb);
        // SAFETY: plain COM calls; each path is freed once, after it was copied.
        let paths = unsafe {
            let count = files.GetCount()?;
            (0..count)
                .filter_map(|at| {
                    let path = files
                        .GetItemAt(at)
                        .ok()?
                        .GetDisplayName(SIGDN_FILESYSPATH)
                        .ok()?;
                    let copied = PathBuf::from(OsString::from_wide(path.as_wide()));
                    CoTaskMemFree(Some(path.as_ptr().cast()));
                    Some(copied)
                })
                .collect()
        };
        (self.send)(device, paths);
        Ok(())
    }
}

/// The device's id in a command's name.
fn device_of(verb: &str) -> String {
    verb.rsplit_once('.')
        .map(|(_, id)| id.to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, name: &str) -> (String, String) {
        (id.to_string(), name.to_string())
    }

    fn menu(wanted: &[(String, String)]) -> Vec<(String, String)> {
        entries(
            Path::new(r"C:\a b\DeskLink.exe"),
            Path::new(r"C:\got"),
            wanted,
        )
        .into_iter()
        .filter(|(key, name, _)| key.starts_with(FILES) && *name == "MUIVerb")
        .map(|(key, _, words)| match words {
            Value::Text(words) => (device_of(&key), words),
            Value::Number(_) => unreachable!(),
        })
        .collect()
    }

    #[test]
    fn each_device_has_its_own_line() {
        assert!(menu(&[]).is_empty());
        assert_eq!(
            menu(&[device("p1", "Tom & Jo"), device("p2", "@x.dll,-1")]),
            [
                device("p1", "Send to Tom && Jo"),
                device("p2", "Send to @x.dll,-1")
            ]
        );
        let many: Vec<_> = (0..40)
            .map(|at| device(&format!("p{at}"), "Pixel"))
            .collect();
        assert_eq!(menu(&many).len(), MOST);
    }

    /// Asks the object as Explorer does, without Explorer.
    #[test]
    fn the_menu_hands_over_every_file_at_once() {
        use windows::Win32::UI::Shell::{
            Common::ITEMIDLIST, ILCreateFromPathW, ILFree, SHCreateShellItemArrayFromIDLists,
        };
        let folder = std::env::temp_dir().join(format!("desklink-menu-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        let wanted: Vec<PathBuf> = (0..600)
            .map(|at| folder.join(format!("é {at}.txt")))
            .collect();
        wanted
            .iter()
            .for_each(|file| std::fs::write(file, "x").unwrap());
        let (said, heard) = std::sync::mpsc::channel();
        let said = Mutex::new(said);
        let factory: IClassFactory = Menu(std::sync::Arc::new(move |device, files| {
            said.lock().unwrap().send((device, files)).unwrap();
        }))
        .into();
        // SAFETY: plain COM calls with objects and texts that outlive them.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            let items: Vec<*const ITEMIDLIST> = wanted
                .iter()
                .map(|file| {
                    ILCreateFromPathW(&windows::core::HSTRING::from(file.as_path())).cast_const()
                })
                .collect();
            let files = SHCreateShellItemArrayFromIDLists(&items).unwrap();
            items.iter().for_each(|item| ILFree(Some(*item)));
            let chosen: IExecuteCommand = factory.CreateInstance(None).unwrap();
            let start: IInitializeCommand = chosen.cast().unwrap();
            start
                .Initialize(windows::core::w!("DeskLink.03.p1"), None)
                .unwrap();
            chosen
                .cast::<IObjectWithSelection>()
                .unwrap()
                .SetSelection(&files)
                .unwrap();
            chosen.Execute().unwrap();
        }
        let (device, files) = heard.recv().unwrap();
        // By name: a temporary folder may be given in its short form (RUNNER~1), and Explorer says the long one.
        let names = |files: &[PathBuf]| {
            let mut names: Vec<_> = files
                .iter()
                .map(|file| file.file_name().unwrap().to_owned())
                .collect();
            names.sort();
            names
        };
        assert_eq!((device.as_str(), names(&files)), ("p1", names(&wanted)));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
