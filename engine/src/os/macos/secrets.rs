//! The keys DeskLink seals its files with (contacts, notes, snippets), in the login keychain.
//!
//! macOS ties a keychain item to the app's signature. A copy signed with an Apple certificate stays the same app from
//! one version to the next; one that is not (built by hand, or not signed for release) counts as a new app every time,
//! and the person would be asked for their password at every update. So only a properly signed copy puts keys there;
//! the others keep them in a file only this user can read, as DeskLink does on the other systems. A key that is in the
//! keychain already is used by any copy: making a second one would leave the sealed files unreadable.

use std::path::Path;

use security_framework::os::macos::code_signing::{Flags, SecCode, SecRequirement};
use security_framework::passwords::{get_generic_password, set_generic_password};

const SERVICE: &str = "DeskLink";
/// errSecItemNotFound
const NOT_THERE: i32 = -25300;

/// Which of DeskLink's keys belongs to the folder `dir`.
fn account(dir: &Path) -> Option<String> {
    Some(format!("key for {}", dir.file_name()?.to_str()?))
}

/// The key of the files in `dir`: `Ok(None)` when it is not in the keychain and is to be kept in a file.
pub(crate) fn key(
    dir: &Path,
    new: impl FnOnce() -> Result<[u8; 32], String>,
) -> Result<Option<[u8; 32]>, String> {
    // Tests have folders of their own, and must not touch the person's keychain.
    let Some(account) = account(dir).filter(|_| !cfg!(test)) else {
        return Ok(None);
    };
    match get_generic_password(SERVICE, &account) {
        Ok(bytes) => <[u8; 32]>::try_from(bytes).map(Some).map_err(|_| {
            "The encryption key in the keychain is damaged. Remove \u{201c}DeskLink\u{201d} in Keychain Access to start \
             anew."
                .into()
        }),
        Err(error) if error.code() == NOT_THERE => {
            if !signed_by_apple() {
                return Ok(None);
            }
            let key = new()?;
            set_generic_password(SERVICE, &account, &key)
                .map(|()| Some(key))
                .map_err(|error| format!("The keychain did not take the encryption key: {error}"))
        }
        // The person said no, or the keychain is locked: never a reason to make another key.
        Err(error) => Err(format!("The keychain did not give the encryption key: {error}")),
    }
}

/// Whether this copy carries a signature Apple stands behind, so that it stays the same app when it is updated.
fn signed_by_apple() -> bool {
    let check = || -> Result<(), security_framework::base::Error> {
        let requirement: SecRequirement = "anchor apple generic".parse()?;
        SecCode::for_self(Flags::NONE)?.check_validity(Flags::NONE, &requirement)
    };
    check().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_keeps_out_of_the_keychain() {
        assert_eq!(key(Path::new("/tmp/notes"), || Ok([0; 32])), Ok(None));
        assert_eq!(
            account(Path::new("/a/notes")).as_deref(),
            Some("key for notes")
        );
    }
}
