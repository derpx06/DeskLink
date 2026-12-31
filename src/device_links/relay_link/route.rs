//! Which local addresses the internet path will use.
//!
//! Off the LAN there is no bootstrap socket to say which interface reaches the
//! peer, but gathering on every interface brings back `docker0`/`virbr0`
//! (see `IceServerConfig::local_ips`). "Connecting" a UDP socket sends nothing
//! yet makes the kernel pick the source address of the default route, per
//! family — exactly the interfaces a phone on 5G can reach.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::Duration;

/// Any routable destination works; nothing is sent to it.
const PROBE_V4: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1)), 9);
const PROBE_V6: SocketAddr = SocketAddr::new(
    IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1)),
    9,
);

/// The default-route source addresses, IPv6 first (no NAT, so the likeliest
/// direct path to a phone on mobile data).
pub fn default_route_addresses() -> Vec<IpAddr> {
    [("[::]:0", PROBE_V6), ("0.0.0.0:0", PROBE_V4)]
        .into_iter()
        .filter_map(|(bind, probe)| {
            let socket = UdpSocket::bind(bind).ok()?;
            socket.connect(probe).ok()?;
            let ip = socket.local_addr().ok()?.ip();
            (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
        })
        .collect()
}

/// The TURN addresses to give webrtcbin: those over UDP when UDP reaches the
/// server, else the others.
///
/// libnice keeps one relay candidate per server address and drops the rest as
/// redundant (`priv_add_local_candidate_pruned`), and webrtcbin hands it the
/// addresses in no particular order: given all of them, half the computers
/// relayed over TCP on networks where UDP works, where one lost packet holds
/// up the picture and every key press behind it.
pub fn best_turn(turn: Vec<String>) -> Vec<String> {
    let over_udp = |uri: &String| uri.starts_with("turn://") && !uri.contains("transport=tcp");
    let (udp, other): (Vec<_>, Vec<_>) = turn.into_iter().partition(over_udp);
    if other.is_empty() || udp.iter().any(|uri| udp_answers(uri, 4)) {
        udp
    } else {
        other
    }
}

/// Whether the server of a `turn://user:secret@host:port?…` address answers a
/// STUN binding request over UDP, asked `tries` times, 200 ms apart.
fn udp_answers(uri: &str, tries: u32) -> bool {
    let host = uri.rsplit('@').next().unwrap_or_default();
    let host = host.split('?').next().unwrap_or_default();
    let Ok(addresses) = host.to_socket_addrs() else {
        return false;
    };
    let sockets: Vec<UdpSocket> = addresses
        .take(4)
        .filter_map(|address| {
            let any = if address.is_ipv6() {
                "[::]:0"
            } else {
                "0.0.0.0:0"
            };
            let socket = UdpSocket::bind(any).ok()?;
            socket.connect(address).ok()?;
            let wait = Duration::from_millis(200);
            socket.set_read_timeout(Some(wait)).ok()?;
            Some(socket)
        })
        .collect();
    // RFC 8489: binding request, no attributes, magic cookie, transaction id.
    let mut request = [0u8; 20];
    request[1] = 1;
    request[4..8].copy_from_slice(&[0x21, 0x12, 0xa4, 0x42]);
    if openssl::rand::rand_bytes(&mut request[8..]).is_err() {
        return false;
    }
    for _ in 0..tries {
        for socket in &sockets {
            let _ = socket.send(&request);
        }
        for socket in &sockets {
            let mut answer = [0u8; 512];
            if socket
                .recv(&mut answer)
                .is_ok_and(|read| read >= 20 && answer[4..20] == request[4..20])
            {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turn_goes_over_udp_exactly_when_udp_reaches_the_server() {
        let server = UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let uris = [
            format!("turns://u:p@127.0.0.1:{port}?transport=tcp"),
            format!("turn://u:p@127.0.0.1:{port}?transport=tcp"),
            format!("turn://u:p@127.0.0.1:{port}?transport=udp"),
        ];
        // Silent: a network that lets no UDP out.
        assert_eq!(best_turn(uris.to_vec()), uris[..2]);
        std::thread::spawn(move || {
            let mut request = [0u8; 64];
            while let Ok((read, from)) = server.recv_from(&mut request) {
                request[0] = 1;
                let _ = server.send_to(&request[..read], from);
            }
        });
        assert_eq!(best_turn(uris.to_vec()), uris[2..]);
        // Nothing to choose from.
        assert_eq!(best_turn(uris[2..].to_vec()), uris[2..]);
        assert_eq!(best_turn(uris[..2].to_vec()), uris[..2]);
        assert!(best_turn(Vec::new()).is_empty());
    }

    #[test]
    fn never_returns_unspecified_or_loopback() {
        for ip in super::default_route_addresses() {
            assert!(!ip.is_unspecified() && !ip.is_loopback());
        }
    }
}
