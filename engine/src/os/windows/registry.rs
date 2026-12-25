//! Reading and writing the few registry values DeskLink uses.

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};

use super::wide;

fn read(root: HKEY, key: &str, name: &str, kind: u32) -> Option<Vec<u8>> {
    let mut data = vec![0u8; 4096];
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

/// A value that is not there counts as removed.
pub(super) fn remove_user_value(key: &str, name: &str) -> Result<(), String> {
    // SAFETY: NUL-terminated names.
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr()) }
    {
        ERROR_FILE_NOT_FOUND => Ok(()),
        status => done(status),
    }
}
