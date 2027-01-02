//! Reading and writing the few registry values DeskLink uses.

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteKeyValueW, RegDeleteTreeW, RegEnumKeyExW, RegEnumValueW, RegGetValueW,
    RegOpenKeyExW, RegSetKeyValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ,
    REG_DWORD, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};

use super::wide;

fn read(root: HKEY, key: &str, name: &str, kind: u32) -> Option<Vec<u8>> {
    let mut data = vec![0u8; 16 * 1024];
    let mut size = data.len() as u32;
    // SAFETY: NUL-terminated names and a buffer of the size given.
    let status = unsafe {
        RegGetValueW(
            root,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            kind,
            std::ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    data.truncate(size as usize);
    (status == ERROR_SUCCESS).then_some(data)
}

fn text(root: HKEY, key: &str, name: &str) -> Option<String> {
    let units: Vec<u16> = read(root, key, name, RRF_RT_REG_SZ)?
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    Some(
        String::from_utf16_lossy(&units)
            .trim_end_matches('\0')
            .to_string(),
    )
}

pub(super) fn user_text(key: &str, name: &str) -> Option<String> {
    text(HKEY_CURRENT_USER, key, name)
}

pub(super) fn machine_text(key: &str, name: &str) -> Option<String> {
    text(HKEY_LOCAL_MACHINE, key, name)
}

/// Every text in a key of the computer's; none when it cannot be read.
pub(super) fn machine_texts(key: &str) -> Vec<String> {
    let mut texts = Vec::new();
    let mut open: HKEY = std::ptr::null_mut();
    // SAFETY: a NUL-terminated name and a valid out pointer; the key is closed once below.
    if unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            0,
            KEY_READ,
            &mut open,
        )
    } != ERROR_SUCCESS
    {
        return texts;
    }
    let (mut name, mut data) = (vec![0u16; 16384], vec![0u16; 16384]);
    for at in 0.. {
        let (mut name_size, mut size, mut kind) =
            (name.len() as u32, (data.len() * 2) as u32, 0u32);
        // SAFETY: two buffers of the sizes given.
        let status = unsafe {
            RegEnumValueW(
                open,
                at,
                name.as_mut_ptr(),
                &mut name_size,
                std::ptr::null(),
                &mut kind,
                data.as_mut_ptr().cast(),
                &mut size,
            )
        };
        match status {
            ERROR_SUCCESS if kind == REG_SZ => {
                let text = String::from_utf16_lossy(&data[..size as usize / 2]);
                texts.push(text.trim_end_matches('\0').to_string());
            }
            // One that is no text, or too long to be one of ours.
            ERROR_SUCCESS | ERROR_MORE_DATA => {}
            _ => break,
        }
    }
    // SAFETY: opened above.
    unsafe { RegCloseKey(open) };
    texts
}

pub(super) fn user_bytes(key: &str, name: &str) -> Option<Vec<u8>> {
    read(HKEY_CURRENT_USER, key, name, RRF_RT_REG_BINARY)
}

pub(super) fn user_number(key: &str, name: &str) -> Option<u32> {
    let bytes = read(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

fn done(status: u32) -> Result<(), String> {
    match status {
        ERROR_SUCCESS => Ok(()),
        code => Err(std::io::Error::from_raw_os_error(code as i32).to_string()),
    }
}

pub(super) fn set_user_text(key: &str, name: &str, value: &str) -> Result<(), String> {
    let value = wide(value);
    // SAFETY: NUL-terminated names and a value of the size given, in bytes.
    done(unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            REG_SZ,
            value.as_ptr().cast(),
            (value.len() * 2) as u32,
        )
    })
}

/// What DeskLink writes there.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Value {
    Text(String),
    Number(u32),
}

pub(super) fn set_user(key: &str, name: &str, value: &Value) -> Result<(), String> {
    match value {
        Value::Text(text) => set_user_text(key, name, text),
        // SAFETY: NUL-terminated names and the four bytes of a number.
        Value::Number(number) => done(unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                wide(key).as_ptr(),
                wide(name).as_ptr(),
                REG_DWORD,
                std::ptr::from_ref(number).cast(),
                4,
            )
        }),
    }
}

/// The names of the keys in `key`; none when it cannot be read.
pub(super) fn user_keys(key: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut open: HKEY = std::ptr::null_mut();
    // SAFETY: a NUL-terminated name and a valid out pointer; the key is closed once below.
    unsafe {
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            0,
            KEY_READ,
            &mut open,
        ) != ERROR_SUCCESS
        {
            return names;
        }
        // A key's name has at most 255 letters.
        let mut name = [0u16; 256];
        for at in 0.. {
            let mut size = name.len() as u32;
            let (none, no_size) = (std::ptr::null_mut(), std::ptr::null_mut());
            if RegEnumKeyExW(
                open,
                at,
                name.as_mut_ptr(),
                &mut size,
                std::ptr::null(),
                none,
                no_size,
                std::ptr::null_mut(),
            ) != ERROR_SUCCESS
            {
                break;
            }
            names.push(String::from_utf16_lossy(&name[..size as usize]));
        }
        RegCloseKey(open);
    }
    names
}

/// The key `key` with all that is in it. One that is not there counts as removed.
pub(super) fn remove_user_tree(key: &str) -> Result<(), String> {
    // An empty name would mean everything of this person's.
    assert!(
        key.starts_with(r"Software\") && !key.ends_with('\\'),
        "{key}"
    );
    // SAFETY: a NUL-terminated name.
    match unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(key).as_ptr()) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        status => done(status),
    }
}

/// A value that is not there counts as removed.
pub(super) fn remove_user_value(key: &str, name: &str) -> Result<(), String> {
    // SAFETY: NUL-terminated names.
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr()) }
    {
        ERROR_FILE_NOT_FOUND => Ok(()),
        status => done(status),
    }
}
