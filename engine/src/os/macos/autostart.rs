//! Starting at login: macOS' own list (System Settings, General, Login Items), where the person can switch it too.

use objc2::rc::Retained;
use objc2_service_management::{SMAppService, SMAppServiceStatus as Status};

fn service() -> Retained<SMAppService> {
    // SAFETY: no arguments.
    unsafe { SMAppService::mainAppService() }
}

/// Run from the disk image, or from where macOS puts a download it does not trust yet, DeskLink is in no lasting place.
fn passing_through(program: &std::path::Path) -> bool {
    program.starts_with("/Volumes")
        || (program.components()).any(|part| part.as_os_str() == "AppTranslocation")
}

pub fn set(enabled: bool) -> Result<(), String> {
    if enabled && std::env::current_exe().is_ok_and(|program| passing_through(&program)) {
        return Err(
            "Move DeskLink to the Applications folder first. Then it can start at login.".into(),
        );
    }
    let service = service();
    // SAFETY: plain calls on a live object.
    unsafe {
        let status = service.status();
        if enabled {
            if status == Status::Enabled {
                return Ok(());
            }
            let asked = service.registerAndReturnError();
            // Switched off in System Settings, macOS keeps it so whatever an app says.
            if service.status() == Status::RequiresApproval {
                return Err(
                    "macOS has DeskLink switched off as a login item. Turn it on in System Settings, General, Login \
                     Items."
                        .into(),
                );
            }
            asked.map_err(|error| error.localizedDescription().to_string())
        } else if status == Status::NotRegistered || status == Status::NotFound {
            Ok(())
        } else {
            service
                .unregisterAndReturnError()
                .map_err(|error| error.localizedDescription().to_string())
        }
    }
}

pub fn turned_off_elsewhere() -> bool {
    // SAFETY: a plain call on a live object.
    unsafe { service().status() != Status::Enabled }
}

/// macOS follows an app that is moved.
pub fn repair_stale_entry() {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn only_an_app_that_stays_where_it_is_starts_at_login() {
        let inside = "DeskLink.app/Contents/MacOS/DeskLink";
        assert!(passing_through(
            &Path::new("/Volumes/DeskLink").join(inside)
        ));
        assert!(passing_through(
            &Path::new("/private/var/folders/x/T/AppTranslocation/1-2/d").join(inside)
        ));
        assert!(!passing_through(&Path::new("/Applications").join(inside)));
    }
}
