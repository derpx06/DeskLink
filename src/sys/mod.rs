//! The few operating-system calls the engine makes itself: files, free space, network interfaces and waiting on a
//! socket. One file per family with the same names, so the code that uses them never says which system it runs on.
//! What a whole *feature* needs from the desktop goes through `platform::Platform` instead.

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub(crate) use unix::*;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::*;

/// One address of one interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Interface {
    pub(crate) name: String,
    pub(crate) ip: std::net::IpAddr,
    /// The length of its subnet's prefix, when the system says.
    pub(crate) prefix: Option<u8>,
    pub(crate) up: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_read_and_written_at_an_offset_and_known_by_its_identity() {
        let dir = std::env::temp_dir().join(format!("desklink-sys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a");
        let file = std::fs::File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .unwrap();
        write_all_at(&file, b"world", 6).unwrap();
        write_all_at(&file, b"hello ", 0).unwrap();
        let mut back = [0u8; 5];
        read_exact_at(&file, &mut back, 6).unwrap();
        assert_eq!(&back, b"world");
        assert_eq!(
            read_exact_at(&file, &mut back, 9).unwrap_err().kind(),
            std::io::ErrorKind::UnexpectedEof
        );
        assert_eq!(file_id(&dir), file_id(&dir.join(".")));
        assert_ne!(file_id(&dir), file_id(&path));
        assert_eq!(file_id(&dir.join("missing")), None);
        assert!(free_on(&dir).is_some_and(|free| free > 0));
        assert_eq!(free_on(&dir.join("missing")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn loopback_is_listed_as_lo_with_its_prefix() {
        let found = interfaces();
        let lo = found
            .iter()
            .find(|one| one.ip == std::net::IpAddr::from([127, 0, 0, 1]))
            .expect("loopback");
        assert!(lo.name.starts_with("lo") && lo.up);
        assert_eq!(lo.prefix, Some(8));
    }

    #[test]
    fn a_socket_is_readable_once_something_arrives_or_it_closes() {
        use std::io::Write;
        use std::time::Duration;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut near = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (far, _) = listener.accept().unwrap();
        assert!(!wait_readable(raw_socket(&far), Duration::from_millis(20)));
        near.write_all(b"x").unwrap();
        assert!(wait_readable(raw_socket(&far), Duration::from_secs(5)));
        drop(near);
        assert!(wait_readable(raw_socket(&far), Duration::from_secs(5)));
        assert!(wait_readable(NO_SOCKET, Duration::from_secs(5)));
    }

    /// A program that listens for both kinds of address, as KDE Connect does, keeps its port to itself.
    #[test]
    fn a_port_in_use_is_not_shared() {
        let other =
            socket2::Socket::new(socket2::Domain::IPV6, socket2::Type::STREAM, None).unwrap();
        other.set_only_v6(false).unwrap();
        let any = std::net::SocketAddr::from((std::net::Ipv6Addr::UNSPECIFIED, 0));
        other.bind(&any.into()).unwrap();
        other.listen(1).unwrap();
        let port = other.local_addr().unwrap().as_socket().unwrap().port();
        assert!(listen(port).is_err());
        drop(other);
        assert_eq!(listen(port).unwrap().local_addr().unwrap().port(), port);
    }
}
