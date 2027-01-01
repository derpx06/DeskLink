//! One side of the two-network lab (`relay/lab/lab.py`): the whole daemon, with
//! a fresh identity, in a network namespace of its own. Ignored in an ordinary
//! run. It prints one line per change of the connection and obeys lines
//! appended to `<role>.cmd` in the lab folder:
//! `send <path>`, `network` (the network changed), `woke` (from sleep),
//! `retry`, `quit`. Without `DESKLINK_RELAY_LAB=1` it is the released app: no
//! relay. Its settings and pairing stay in `<role>.home`, so a second start is
//! the same device; it then trusts only what it stored itself.

use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::device_links::config::Config;
use crate::device_links::daemon::handle::DaemonHandle;
use crate::device_links::daemon::DaemonCommand;
use crate::device_links::device_info::DeviceInfo;
use crate::device_links::packet::NetworkPacket;

#[test]
#[ignore = "run by relay/lab/lab.py inside a network namespace"]
fn lab_peer() {
    let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
    let folder = PathBuf::from(var("LAB_DIR"));
    let (role, other) = (var("LAB_ROLE"), var("LAB_OTHER"));

    let home = folder.join(format!("{role}.home"));
    let known = home.exists();
    std::fs::create_dir_all(home.join("files")).unwrap();
    std::env::set_var("XDG_CONFIG_HOME", &home);
    std::env::set_var("HOME", home.join("files"));

    // Pair by exchanging identities through the lab folder: pairing itself is
    // LAN-only and tested elsewhere.
    let mut config = Config::load().unwrap();
    config
        .update_settings(|settings| {
            settings.relay_url = var("LAB_RELAY");
            settings.start_at_login = Some(false);
        })
        .unwrap();
    let identity = config
        .local_device_info()
        .to_identity_packet(0)
        .serialize_line()
        .unwrap();
    let pem = String::from_utf8(config.certificate().to_pem().unwrap()).unwrap();
    let staged = folder.join(format!("{role}.tmp"));
    std::fs::write(&staged, [identity, pem.into_bytes()].concat()).unwrap();
    std::fs::rename(staged, folder.join(format!("{role}.id"))).unwrap();
    let theirs = folder.join(format!("{other}.id"));
    let until = Instant::now() + Duration::from_secs(30);
    while !theirs.exists() {
        assert!(Instant::now() < until, "the other side never came");
        std::thread::sleep(Duration::from_millis(50));
    }
    let theirs = std::fs::read_to_string(theirs).unwrap();
    let (line, pem) = theirs.split_once('\n').unwrap();
    let info =
        DeviceInfo::from_identity_packet(&NetworkPacket::deserialize(line.as_bytes()).unwrap())
            .unwrap();
    if !known {
        config.trust_device(&info, pem.to_string()).unwrap();
    }
    drop(config);

    let (_fakes, platform) = crate::platform::fake::Fakes::new();
    let daemon = DaemonHandle::start(platform);
    let started = Instant::now();
    let say = |what: &str| {
        let mut out = std::io::stderr().lock();
        let _ = writeln!(
            out,
            "LAB {role} {:.1} {what}",
            started.elapsed().as_secs_f32()
        );
    };
    let commands = folder.join(format!("{role}.cmd"));
    // A second start leaves the first one's commands alone.
    let already = std::fs::read_to_string(&commands).map_or(0, |text| text.lines().count());
    let (mut last, mut seen, mut moved) = (String::new(), already, Instant::now());
    loop {
        for error in daemon.drain_errors() {
            say(&format!("error {error}"));
        }
        let peer = daemon
            .devices()
            .into_iter()
            .find(|device| device.id == info.id);
        let now = format!(
            "relay={:?} ready={} path={:?} nearby={} rtt={} words={:?}",
            super::client::status(),
            peer.as_ref()
                .is_some_and(|peer| peer.feature_transport_ready),
            peer.as_ref().and_then(|peer| peer.connection_path.clone()),
            peer.as_ref().is_some_and(|peer| peer.connection_nearby),
            peer.as_ref().is_some_and(|peer| peer.rtt_ms.is_some()),
            peer.as_ref().and_then(|peer| peer.last_error.clone()),
        );
        if now != last {
            say(&now);
            last = now;
        }
        if moved.elapsed() >= Duration::from_secs(1) {
            moved = Instant::now();
            for row in daemon.transfer_rows() {
                say(&format!(
                    "transfer {} {}/{} paused={}",
                    row.name, row.done, row.total, row.paused
                ));
            }
        }
        for done in daemon.take_finished_transfers() {
            say(&format!("finished {} {:?}", done.name, done.outcome));
        }
        let text = std::fs::read_to_string(&commands).unwrap_or_default();
        for line in text.lines().skip(seen) {
            seen += 1;
            say(&format!("command {line}"));
            match line.split_once(' ').unwrap_or((line, "")) {
                ("send", path) => {
                    daemon.send(DaemonCommand::SendFile(info.id.clone(), path.into()))
                }
                ("network", _) => daemon.send(DaemonCommand::NetworkChanged),
                ("woke", _) => daemon.send(DaemonCommand::Resumed),
                ("retry", _) => daemon.send(DaemonCommand::Reconnect(info.id.clone())),
                ("quit", _) => return,
                _ => panic!("unknown command {line}"),
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
