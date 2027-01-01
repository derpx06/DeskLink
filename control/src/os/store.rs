//! What the helper remembers, in the part of the registry only an administrator can write: whose phone it obeys, and its
//! own key, which nobody but the system may read either.

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use openssl::asn1::Asn1Time;
use openssl::bn::{BigNum, MsbOption};
use openssl::ec::{EcGroup, EcKey};
use openssl::hash::MessageDigest;
use openssl::nid::Nid;
use openssl::pkey::PKey;
use openssl::x509::{X509NameBuilder, X509};
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegDeleteKeyW, RegDeleteTreeW, RegFlushKey,
    RegGetValueW, RegOpenKeyExW, RegQueryInfoKeyW, RegSetKeyValueW, RegSetValueExW, HKEY,
    HKEY_LOCAL_MACHINE, KEY_ALL_ACCESS, KEY_READ, REG_DWORD, REG_SZ, RRF_RT_REG_DWORD,
    RRF_RT_REG_SZ,
};

use super::{last_error, wide};
use crate::link::Own;

pub(super) const ROOT: &str = r"SOFTWARE\DeskLink\Control";
/// The app reads this one too, to say whether full control is on for a phone.
const DEVICES: &str = r"SOFTWARE\DeskLink\Control\devices";
const PRIVATE: &str = r"SOFTWARE\DeskLink\Control\own";
/// The system and administrators, and nothing inherited.
const ADMINS_ONLY: &str = "D:P(A;;KA;;;SY)(A;;KA;;;BA)";

fn read(key: &str, name: &str) -> Option<String> {
    let mut units = vec![0u16; 16 * 1024];
    let mut size = (units.len() * 2) as u32;
    // SAFETY: NUL-terminated names and a buffer of the size given.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            units.as_mut_ptr().cast(),
            &mut size,
        )
    };
    units.truncate(size as usize / 2);
    (status == ERROR_SUCCESS).then(|| {
        String::from_utf16_lossy(&units)
            .trim_end_matches('\0')
            .to_string()
    })
}

fn write(key: &str, access: Option<&str>, values: &[(&str, &str)]) -> Result<(), String> {
    let access = access.map(super::setup::Access::of).transpose()?;
    let mut open: HKEY = std::ptr::null_mut();
    let done = |status: u32| match status {
        ERROR_SUCCESS => Ok(()),
        code => Err(format!(
            "Windows did not keep DeskLink's settings: {}",
            std::io::Error::from_raw_os_error(code as i32)
        )),
    };
    // SAFETY: NUL-terminated names, a valid out pointer, values of the size given; the key is closed.
    unsafe {
        done(RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            0,
            std::ptr::null(),
            0,
            KEY_ALL_ACCESS,
            access
                .as_ref()
                .map_or(std::ptr::null(), |access| &access.attributes),
            &mut open,
            std::ptr::null_mut(),
        ))?;
        let mut kept = Ok(());
        for (name, value) in values {
            let value = wide(value);
            kept = kept.and(done(RegSetValueExW(
                open,
                wide(name).as_ptr(),
                0,
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )));
        }
        RegCloseKey(open);
        kept?;
    }
    to_disk(key);
    Ok(())
}

/// Windows writes changes to the disk a while later. Without power meanwhile, a phone that was just forgotten would be
/// allowed again, and the helper would stay without what it remembers.
fn to_disk(key: &str) {
    let mut open: HKEY = std::ptr::null_mut();
    // SAFETY: a NUL-terminated name and a valid out pointer; the key is closed.
    unsafe {
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            0,
            KEY_READ,
            &mut open,
        ) == ERROR_SUCCESS
        {
            RegFlushKey(open);
            RegCloseKey(open);
        }
    }
}

/// The pairing certificate of a phone that may control everything.
pub(super) fn phone(device: &str) -> Option<X509> {
    let der = BASE64.decode(read(DEVICES, device)?).ok()?;
    X509::from_der(&der).ok()
}

pub(super) fn allow(device: &str, certificate: &X509) -> Result<(), String> {
    let der = certificate.to_der().map_err(|error| error.to_string())?;
    write(DEVICES, None, &[(device, &BASE64.encode(der))])
}

pub(super) fn forget(device: &str) {
    // SAFETY: NUL-terminated names.
    unsafe {
        RegDeleteKeyValueW(
            HKEY_LOCAL_MACHINE,
            wide(DEVICES).as_ptr(),
            wide(device).as_ptr(),
        )
    };
    to_disk(DEVICES);
}

pub(super) fn anyone() -> bool {
    let (mut open, mut values): (HKEY, u32) = (std::ptr::null_mut(), 0);
    let none = std::ptr::null_mut();
    // SAFETY: valid out pointers; the key is closed.
    unsafe {
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            wide(DEVICES).as_ptr(),
            0,
            KEY_READ,
            &mut open,
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let told = RegQueryInfoKeyW(
            open,
            none,
            none.cast(),
            std::ptr::null(),
            none.cast(),
            none.cast(),
            none.cast(),
            &mut values,
            none.cast(),
            none.cast(),
            none.cast(),
            none.cast(),
        );
        RegCloseKey(open);
        told == ERROR_SUCCESS && values > 0
    }
}

pub(super) fn forget_all() {
    // SAFETY: NUL-terminated names. The folder around ours goes only when nothing else is in it.
    unsafe {
        RegDeleteTreeW(HKEY_LOCAL_MACHINE, wide(ROOT).as_ptr());
        RegDeleteKeyW(HKEY_LOCAL_MACHINE, wide(r"SOFTWARE\DeskLink").as_ptr());
    }
    to_disk("SOFTWARE");
}

/// The helper's own key, made at the first turning on.
pub(super) fn own() -> Option<Own> {
    Some(Own {
        key: PKey::private_key_from_pem(read(PRIVATE, "key")?.as_bytes()).ok()?,
        certificate: X509::from_pem(read(PRIVATE, "certificate")?.as_bytes()).ok()?,
    })
}

pub(super) fn make_own() -> Result<(), String> {
    if own().is_some() {
        return Ok(());
    }
    let make = || -> Result<(String, String), openssl::error::ErrorStack> {
        let key = PKey::from_ec_key(EcKey::generate(&*EcGroup::from_curve_name(
            Nid::X9_62_PRIME256V1,
        )?)?)?;
        let mut name = X509NameBuilder::new()?;
        name.append_entry_by_text("CN", "DeskLink Control")?;
        let name = name.build();
        let mut number = BigNum::new()?;
        number.rand(127, MsbOption::MAYBE_ZERO, false)?;
        let mut certificate = X509::builder()?;
        certificate.set_version(2)?;
        certificate.set_serial_number(&*number.to_asn1_integer()?)?;
        certificate.set_subject_name(&name)?;
        certificate.set_issuer_name(&name)?;
        certificate.set_pubkey(&key)?;
        // Dates, not a number of days: a hundred years of seconds do not fit in Windows' `long`.
        certificate.set_not_before(&*Asn1Time::from_str_x509("20200101000000Z")?)?;
        certificate.set_not_after(&*Asn1Time::from_str_x509("21200101000000Z")?)?;
        certificate.sign(&key, MessageDigest::sha256())?;
        let text = |pem: Vec<u8>| String::from_utf8_lossy(&pem).into_owned();
        Ok((
            text(key.private_key_to_pem_pkcs8()?),
            text(certificate.build().to_pem()?),
        ))
    };
    let (key, certificate) = make().map_err(|error| error.to_string())?;
    write(
        PRIVATE,
        Some(ADMINS_ONLY),
        &[("key", &key), ("certificate", &certificate)],
    )?;
    own()
        .map(drop)
        .ok_or_else(|| last_error("DeskLink could not read back its own key"))
}

/// Which helper this is: the app compares it with the one it came with.
pub(super) fn keep_version() -> Result<(), String> {
    write(ROOT, None, &[("version", crate::wire::HELPER)])
}

/// The person's lid setting while ours stands in its place: `scheme;plugged in;on battery`.
pub(super) fn lid() -> Option<String> {
    read(ROOT, "lid").filter(|text| !text.is_empty())
}

pub(super) fn keep_lid(text: &str) -> Result<(), String> {
    write(ROOT, None, &[("lid", text)])
}

/// Lets services send Ctrl+Alt+Del, after writing down who might before: [`give_keys_back`] undoes it, also at the next
/// start, should the computer have lost power in between.
pub(super) fn borrow_keys() -> Result<(), String> {
    give_keys_back()?;
    let (key, name) = sas();
    let (mut old, mut size) = (0u32, 4u32);
    // SAFETY: NUL-terminated names and a number of the size given.
    let had = unsafe {
        let (none, old_is) = (std::ptr::null_mut(), &raw mut old);
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            none,
            old_is.cast(),
            &mut size,
        )
    };
    let before = if had == ERROR_SUCCESS {
        old.to_string()
    } else {
        "none".into()
    };
    write(ROOT, None, &[("keys", &before)])?;
    keys_from_services(Some(1))
}

pub(super) fn give_keys_back() -> Result<(), String> {
    let Some(before) = read(ROOT, "keys").filter(|text| !text.is_empty()) else {
        return Ok(());
    };
    keys_from_services(before.parse().ok())?;
    write(ROOT, None, &[("keys", "")])
}

/// Windows' setting for who may send Ctrl+Alt+Del (1: services).
fn sas() -> (Vec<u16>, Vec<u16>) {
    (
        wide(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System"),
        wide("SoftwareSASGeneration"),
    )
}

fn keys_from_services(new: Option<u32>) -> Result<(), String> {
    let (key, name) = sas();
    // SAFETY: NUL-terminated names and numbers of the size given.
    unsafe {
        let set = match new {
            Some(new) => RegSetKeyValueW(
                HKEY_LOCAL_MACHINE,
                key.as_ptr(),
                name.as_ptr(),
                REG_DWORD,
                (&raw const new).cast(),
                4,
            ),
            None => RegDeleteKeyValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr()),
        };
        match set {
            ERROR_SUCCESS => Ok(()),
            ERROR_FILE_NOT_FOUND if new.is_none() => Ok(()),
            code => Err(format!(
                "Windows did not allow Ctrl+Alt+Del: {}",
                std::io::Error::from_raw_os_error(code as i32)
            )),
        }
    }
}
