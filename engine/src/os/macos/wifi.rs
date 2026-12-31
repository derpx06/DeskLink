//! Joining a Wi-Fi network with CoreWLAN.

use objc2_core_wlan::{CWErr, CWNetwork, CWWiFiClient};
use objc2_foundation::{NSData, NSError, NSString};

use crate::device_links::webrtc::capture::Wifi;

const NONE: &str = "This computer has no Wi-Fi";
const OFF: &str = "Wi-Fi is turned off on this computer. Turn it on and try again";
const WRONG_PASSWORD: &str = "The network did not accept the password";
const NOT_NEAR: &str = "The network was not found nearby";
const NO_ANSWER: &str = "The network did not answer";

/// Why a network was not joined.
fn reason_words(code: isize, words: impl FnOnce() -> String) -> String {
    match CWErr(code) {
        CWErr::CWChallengeFailureErr
        | CWErr::CWInvalidPMKErr
        | CWErr::CWSupplicantTimeoutErr
        | CWErr::CWAssociationDeniedErr => WRONG_PASSWORD.into(),
        CWErr::CWTimeoutErr => NO_ANSWER.into(),
        _ => match words().trim().trim_end_matches('.') {
            "" => NO_ANSWER.into(),
            words => words.to_string(),
        },
    }
}

fn why(error: &NSError) -> String {
    reason_words(error.code(), || error.localizedDescription().to_string())
}

/// Joins `network` and waits for how it went: never on the window's thread.
pub(crate) fn join(network: &Wifi) -> Result<(), String> {
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: plain calls on live objects.
        unsafe {
            let adapter = CWWiFiClient::sharedWiFiClient().interface().ok_or(NONE)?;
            if !adapter.powerOn() {
                return Err(OFF.into());
            }
            let name = NSData::with_bytes(network.ssid.as_bytes());
            let found = adapter
                .scanForNetworksWithSSID_includeHidden_error(Some(&name), network.hidden)
                .map_err(|error| why(&error))?;
            // The nearest of those by that name.
            let nearest = found
                .to_vec()
                .into_iter()
                .max_by_key(|one: &objc2::rc::Retained<CWNetwork>| one.rssiValue())
                .ok_or(NOT_NEAR)?;
            let password = NSString::from_str(&network.password);
            let password = (!network.security.is_empty()).then_some(&*password);
            adapter
                .associateToNetwork_password_error(&nearest, password)
                .map_err(|error| why(&error))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrong_password_is_said() {
        let said = |code: CWErr, words: &str| reason_words(code.0, || words.to_string());
        assert_eq!(said(CWErr::CWInvalidPMKErr, "x"), WRONG_PASSWORD);
        assert_eq!(said(CWErr::CWTimeoutErr, "x"), NO_ANSWER);
        assert_eq!(said(CWErr::CWAPFullErr, "It is full."), "It is full");
        assert_eq!(said(CWErr::CWErr, " "), NO_ANSWER);
    }
}
