//! What the right-click menu of DeskLink's button in the taskbar and in Start offers. Each command starts DeskLink once
//! more, and the one that runs takes it (`Shell/Taskbar.cs`).

use windows::core::{Interface, Result, HSTRING};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::Common::{IObjectArray, IObjectCollection};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{
    DestinationList, EnumerableObjectCollection, ICustomDestinationList, IShellLinkW, ShellLink,
};

/// What the command opens (and its picture, `Assets/Menu/*.ico`), and its words.
const COMMANDS: [(&str, &str); 4] = [
    ("files", "Send files\u{2026}"),
    ("note", "New note"),
    ("screen", "See the device's screen"),
    ("history", "Connection history"),
];

/// System.Title: a command's words.
const TITLE: PROPERTYKEY = PROPERTYKEY {
    fmtid: windows::core::GUID::from_u128(0xf29f85e0_4ff9_1068_ab91_08002b27b3d9),
    pid: 2,
};

/// Writes the menu, on a thread of the kind these COM objects want. It stays until it is written again.
pub(crate) fn keep() {
    std::thread::spawn(|| {
        crate::guard("jump list", (), || {
            // SAFETY: this thread was started for this and holds no COM object when it is let go.
            let done = unsafe {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                    .ok()
                    .and_then(|()| {
                        let done = write();
                        CoUninitialize();
                        done
                    })
            };
            if let Err(error) = done {
                eprintln!("[DeskLink] The taskbar menu could not be written: {error}");
            }
        })
    });
}

fn write() -> Result<()> {
    let program = std::env::current_exe()?;
    let pictures = program.with_file_name(r"Assets\Menu");
    // SAFETY: plain COM calls with texts that outlive them.
    unsafe {
        let commands: IObjectCollection =
            CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
        for (opens, words) in COMMANDS {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(program.as_path()))?;
            link.SetArguments(&HSTRING::from(format!("--open {opens}")))?;
            let picture = pictures.join(format!("{opens}.ico"));
            link.SetIconLocation(&HSTRING::from(picture.as_path()), 0)?;
            let about: IPropertyStore = link.cast()?;
            about.SetValue(&TITLE, &PROPVARIANT::from(words))?;
            about.Commit()?;
            commands.AddObject(&link)?;
        }
        let list: ICustomDestinationList =
            CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
        let mut room = 0;
        let _taken_out: IObjectArray = list.BeginList(&mut room)?;
        list.AddUserTasks(&commands)?;
        list.CommitList()
    }
}

#[cfg(test)]
mod tests {
    /// Written for the test program, whose menu nobody sees.
    #[test]
    fn windows_takes_the_menu() {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
        std::thread::spawn(|| {
            // SAFETY: this thread ends with the test.
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() };
            super::write().unwrap();
        })
        .join()
        .unwrap();
    }
}
