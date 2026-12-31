//! "Add by address": an IP address or host name (and optionally a port) the
//! person typed for a paired phone that cannot be found.
//!
//! It is a CANDIDATE address like a beacon's source: dialled, never trusted
//! until the pinned handshake over it verifies the phone (then the address
//! book keeps it as verified). Nothing here widens trust or changes the wire.
//!
//! Owns: parsing what was typed ([`parse`], pure, also used by the window to
//! show its error line) and the one-shot dial ([`DaemonWorker::dial_typed`]).
//! Sibling edges: `discovery` (the address book, known endpoints),
//! `validation` (`connect_to_device`), `network` (ports, handshake slots).

use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::time::Instant;

use super::discovery::{
    addresses, is_own_address, known_endpoints, own_addresses, paired_info, persisted_ip_port,
    unusable,
};
use super::network::{HandshakeSlot, MAX_TCP_PORT, MIN_TCP_PORT};
use super::state::mark_error;
use super::validation::connect_to_device;
use super::DaemonWorker;

/// What was typed: an address or a name, and the port if one was given.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(try_from = "String")]
pub struct TypedAddress {
    pub host: Host,
    pub port: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Host {
    Ip(IpAddr),
    Name(String),
}

/// Reads `192.168.1.5`, `192.168.1.5:1716`, `fd00::5`, `[fd00::5]:1716` or
/// `phone.local[:1716]`. The error is a whole sentence for the person.
pub fn parse(input: &str) -> Result<TypedAddress, &'static str> {
    let input = input.trim();
    if input.is_empty() {
        return Err("Type the device's address, like 192.168.1.20");
    }
    if input.contains(char::is_whitespace) || input.contains('/') {
        return Err("An address has no spaces or slashes, like 192.168.1.20");
    }
    let (host, port) = split_port(input)?;
    let host = match host.parse::<IpAddr>() {
        Ok(ip) if unusable(ip) => return Err("That address cannot reach another device"),
        Ok(ip) => Host::Ip(ip),
        Err(_) => Host::Name(valid_name(host)?),
    };
    Ok(TypedAddress { host, port })
}

fn split_port(input: &str) -> Result<(&str, Option<u16>), &'static str> {
    let (host, port) = if let Some(rest) = input.strip_prefix('[') {
        let (host, after) = rest.split_once(']').ok_or("A bracket was left open")?;
        match after {
            "" => (host, None),
            _ => (
                host,
                Some(
                    after
                        .strip_prefix(':')
                        .ok_or("Put the port after a colon")?,
                ),
            ),
        }
    } else if input.matches(':').count() == 1 {
        let (host, port) = input.split_once(':').unwrap_or((input, ""));
        (host, Some(port))
    } else {
        (input, None) // a name, an IPv4 or a bare IPv6
    };
    let port = match port {
        None => None,
        Some(text) => {
            let port: u16 = text.parse().map_err(|_| "The port is a number")?;
            if !(MIN_TCP_PORT..=MAX_TCP_PORT).contains(&port) {
                return Err("DeskLink devices listen on ports 1716 to 1764");
            }
            Some(port)
        }
    };
    Ok((host, port))
}

fn valid_name(host: &str) -> Result<String, &'static str> {
    let name = host.strip_suffix('.').unwrap_or(host);
    let bad = "That is not an address or a host name";
    let label_ok = |label: &str| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    // "300.1.1.1" or "1.2.3" is a mistyped number, not a name.
    let numeric_tail = name
        .rsplit('.')
        .next()
        .is_some_and(|last| !last.is_empty() && last.chars().all(|c| c.is_ascii_digit()));
    if name.is_empty() || name.len() > 253 || numeric_tail || !name.split('.').all(label_ok) {
        return Err(bad);
    }
    Ok(name.to_ascii_lowercase())
}

impl TryFrom<String> for TypedAddress {
    type Error = &'static str;
    fn try_from(typed: String) -> Result<Self, Self::Error> {
        parse(&typed)
    }
}

impl DaemonWorker {
    /// Tries a typed address for a paired phone, off the command thread (a
    /// name may take a while to resolve). Only a paired phone is dialled; the
    /// address stays a candidate until the pinned handshake verifies it. A
    /// failure is recorded on the device like any outgoing dial's.
    pub(super) fn dial_typed(&self, device_id: &str, target: TypedAddress) {
        if !self
            .config
            .lock()
            .is_ok_and(|config| config.is_trusted(device_id))
        {
            return;
        }
        let (config, devices, sessions, events) = (
            self.config.clone(),
            self.devices.clone(),
            self.sessions.clone(),
            self.events.clone(),
        );
        let id = device_id.to_string();
        let _ = std::thread::Builder::new().spawn(move || {
            let fail = |why: String| mark_error(&devices, &id, why);
            let ips = match &target.host {
                Host::Ip(ip) => vec![*ip],
                Host::Name(name) => {
                    match (name.as_str(), target.port.unwrap_or(MIN_TCP_PORT)).to_socket_addrs() {
                        Ok(found) => found.map(|a| a.ip()).take(2).collect(),
                        Err(_) => return fail(format!("Could not find {name} on this network")),
                    }
                }
            };
            let info = match devices.lock() {
                Ok(devices) => devices.get(&id).map(|device| {
                    known_endpoints()
                        .lock()
                        .ok()
                        .and_then(|known| known.get(&id).map(|(info, _)| info.clone()))
                        .unwrap_or_else(|| paired_info(device))
                }),
                Err(_) => None,
            };
            let Some(info) = info else { return };
            let port = target
                .port
                .or_else(|| {
                    known_endpoints()
                        .lock()
                        .ok()
                        .and_then(|known| known.get(&id).map(|(_, port)| *port))
                })
                .or_else(|| persisted_ip_port(&id).map(|a| a.port()))
                .unwrap_or(MIN_TCP_PORT);
            let own = own_addresses();
            for ip in ips {
                if is_own_address(ip, &own) {
                    continue;
                }
                let leased = addresses().lock().is_ok_and(|mut book| {
                    book.set_own(own.clone());
                    book.candidate(&id, ip);
                    book.try_dial(&id, ip, Instant::now())
                });
                let Some(slot) = leased.then(|| HandshakeSlot::claim(ip)).flatten() else {
                    continue;
                };
                let outcome = connect_to_device(
                    info.clone(),
                    SocketAddr::new(ip, port),
                    port,
                    config.clone(),
                    devices.clone(),
                    sessions.clone(),
                    events.clone(),
                );
                drop(slot);
                if let Ok(mut book) = addresses().lock() {
                    book.dial_ended(&id, ip, &outcome, Instant::now());
                }
                match outcome {
                    Ok(true) => return,
                    Err(error) => fail(error),
                    Ok(false) => {}
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(text: &str) -> TypedAddress {
        parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
    }

    #[test]
    fn addresses_names_and_ports_are_read() {
        assert_eq!(
            ok(" 192.168.1.5 ").host,
            Host::Ip("192.168.1.5".parse().unwrap())
        );
        assert_eq!(ok("192.168.1.5:1716").port, Some(1716));
        assert_eq!(ok("fd00::5").port, None);
        let v6 = ok("[fd00::5]:1720");
        assert_eq!(
            (v6.host, v6.port),
            (Host::Ip("fd00::5".parse().unwrap()), Some(1720))
        );
        let named = ok("Phone.Local:1730");
        assert_eq!(
            (named.host, named.port),
            (Host::Name("phone.local".into()), Some(1730))
        );
        assert_eq!(ok("my-phone.").host, Host::Name("my-phone".into()));
    }

    #[test]
    fn nonsense_gets_a_sentence_not_a_dial() {
        for bad in [
            "",
            "   ",
            "300.1.1.1",
            "1.2.3",
            "a b",
            "http://x/y",
            "-x.local",
            "a..b",
            "192.168.1.5:abc",
            "192.168.1.5:80",
            "192.168.1.5:99999",
            "[fd00::5",
            "[fd00::5]1716",
            "127.0.0.1",
            "0.0.0.0",
            "::1",
            "224.0.0.1",
            "fe80::1",
            "under_score",
        ] {
            let error = parse(bad).expect_err(bad);
            assert!(error.len() > 10 && !error.contains("Err"), "{bad}: {error}");
        }
    }
}
