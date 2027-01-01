//! Linux (and any other Unix).

use std::fs::{File, OpenOptions};
use std::net::{IpAddr, TcpStream};
use std::os::fd::{AsRawFd, BorrowedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, FileExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::time::Duration;

use super::Interface;

/// Directories made with this are its user's only.
pub(crate) fn private_dir_builder() -> std::fs::DirBuilder {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true).mode(0o700);
    builder
}

/// A file created with these options is its user's only.
pub(crate) fn private_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.mode(0o600);
    options
}

/// Makes `path` its user's only (what is there already).
pub(crate) fn make_private(path: &Path) {
    if let Ok(metadata) = std::fs::metadata(path) {
        let mode = if metadata.is_dir() { 0o700 } else { 0o600 };
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
    }
}

/// [`make_private`] for an open file.
pub(crate) fn make_file_private(file: &File) {
    let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
}

/// Makes directory `path` its user's only, unless it is everybody's.
pub(crate) fn lock_dir(path: &Path) -> std::io::Result<()> {
    // A shared sticky directory (/tmp, /var/tmp) is nobody's to lock: as root
    // that would cut every other user off from it.
    // One that is private already is left alone: on a read-only disk even that
    // change is refused, and the app would not start over a healthy folder.
    let mode = std::fs::metadata(path)?.permissions().mode();
    if mode & 0o1000 != 0 || mode & 0o777 == 0o700 {
        return Ok(());
    }
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
}

/// Whether anyone but its user may use what `metadata` describes.
pub(crate) fn is_wide(metadata: &std::fs::Metadata) -> bool {
    let want = if metadata.is_dir() { 0o700 } else { 0o600 };
    metadata.permissions().mode() & 0o777 & !want != 0
}

/// A directory itself (not a link to one), owned by this user, with no group
/// or other write permission.
pub(crate) fn is_own_dir(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir).is_ok_and(|meta| {
        // SAFETY: no arguments.
        meta.is_dir() && meta.uid() == unsafe { libc::getuid() } && meta.mode() & 0o022 == 0
    })
}

/// Makes `options` refuse a link instead of following it.
pub(crate) fn no_follow(options: &mut OpenOptions) -> &mut OpenOptions {
    options.custom_flags(libc::O_NOFOLLOW)
}

/// This process's umask, from `/proc` (reading it with `umask(2)` would
/// change it for a moment, for every thread).
fn current_umask() -> u32 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find_map(|line| line.strip_prefix("Umask:"))
                .and_then(|value| u32::from_str_radix(value.trim(), 8).ok())
        })
        .unwrap_or(0o022)
}

/// The mode of a delivered file: `0666 & !umask`.
pub(crate) fn download_mode() -> u32 {
    0o666 & !current_umask()
}

/// Gives a delivered file the permissions any new file of the user's has.
pub(crate) fn make_shared(path: &Path) {
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(download_mode()));
    #[cfg(target_os = "macos")]
    quarantine(path);
}

/// Marks a file as come from elsewhere, as a download is: macOS then checks it and asks before it opens a program,
/// a disk image or an installer (the Windows build writes its own mark). A disk that keeps no marks still gets the file.
#[cfg(target_os = "macos")]
fn quarantine(path: &Path) {
    let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return;
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let mark = format!("0081;{now:08x};DeskLink;");
    // SAFETY: two C strings, and a buffer of the length given; the call keeps none of them.
    unsafe {
        libc::setxattr(
            path.as_ptr(),
            c"com.apple.quarantine".as_ptr(),
            mark.as_ptr().cast(),
            mark.len(),
            0,
            0,
        );
    }
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn a_delivered_file_is_marked_as_a_download() {
    let path = std::env::temp_dir().join(format!("desklink-mark-{}", std::process::id()));
    std::fs::write(&path, "x").unwrap();
    make_shared(&path);
    let name = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
    // SAFETY: two C strings; a null buffer of size 0 asks only for the length.
    let length = unsafe {
        libc::getxattr(
            name.as_ptr(),
            c"com.apple.quarantine".as_ptr(),
            std::ptr::null_mut(),
            0,
            0,
            0,
        )
    };
    let _ = std::fs::remove_file(&path);
    assert!(length > 0);
}

/// Makes the names in directory `path` survive a power cut.
pub(crate) fn sync_dir(path: &Path) -> std::io::Result<()> {
    File::open(path)?.sync_all()
}

/// Renames `from` to `to`, in place of what is there.
pub(crate) fn replace_file(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::rename(from, to)
}

/// Free bytes for this user on the disk holding `path`.
pub(crate) fn free_on(path: &Path) -> Option<u64> {
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `path` is a valid C string and `stat` a valid out pointer.
    (unsafe { libc::statvfs(path.as_ptr(), &mut stat) } == 0)
        .then(|| (stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
}

/// Which file or directory `path` is, whatever name it was reached by: the
/// disk and the number on it.
pub(crate) fn file_id(path: &Path) -> Option<(u64, u64)> {
    std::fs::metadata(path)
        .ok()
        .map(|metadata| (metadata.dev(), metadata.ino()))
}

pub(crate) fn read_exact_at(file: &File, buffer: &mut [u8], offset: u64) -> std::io::Result<()> {
    file.read_exact_at(buffer, offset)
}

pub(crate) fn write_all_at(file: &File, bytes: &[u8], offset: u64) -> std::io::Result<()> {
    file.write_all_at(bytes, offset)
}

/// Ends both directions; whoever waits on the socket wakes at once.
pub(crate) fn shut_down(stream: &std::net::TcpStream) {
    let _ = stream.shutdown(std::net::Shutdown::Both);
}

/// Listens on `port`, and only if nobody else does.
pub(crate) fn listen(port: u16) -> std::io::Result<std::net::TcpListener> {
    std::net::TcpListener::bind(("0.0.0.0", port))
}

/// `path` without links, as a person would write it.
pub(crate) fn real_path(path: &Path) -> std::io::Result<std::path::PathBuf> {
    path.canonicalize()
}

pub(crate) fn cannot_link(error: &std::io::Error) -> bool {
    matches!(
        error.raw_os_error(),
        Some(libc::EXDEV | libc::EPERM | libc::ENOTSUP | libc::EMLINK)
    )
}

/// A connected socket, to wait on without its lock.
pub(crate) type RawSocket = RawFd;
pub(crate) const NO_SOCKET: RawSocket = -1;

pub(crate) fn raw_socket(stream: &TcpStream) -> RawSocket {
    stream.as_raw_fd()
}

/// Waits at most `wait` for input. Errors and hang-ups count as readable, so
/// the read that follows reports them.
pub(crate) fn wait_readable(fd: RawSocket, wait: Duration) -> bool {
    if fd < 0 {
        return true;
    }
    let mut poll = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    let millis = wait.as_millis().min(i32::MAX as u128) as i32;
    // SAFETY: one valid pollfd, count 1.
    let ready = unsafe { libc::poll(&mut poll, 1, millis) };
    ready != 0
}

/// A socket of ours.
pub(crate) type OwnedSocket = std::os::fd::OwnedFd;

/// This process's UDP sockets bound to `port`, duplicated.
pub(crate) fn udp_sockets_on(port: u16) -> Vec<OwnedSocket> {
    const OPEN: &str = if cfg!(target_os = "macos") {
        "/dev/fd"
    } else {
        "/proc/self/fd"
    };
    let Ok(entries) = std::fs::read_dir(OPEN) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse::<i32>().ok())
        // SAFETY: borrowed only to duplicate it at once; a descriptor closed
        // in between fails the duplication.
        .filter_map(|fd| {
            unsafe { BorrowedFd::borrow_raw(fd) }
                .try_clone_to_owned()
                .ok()
        })
        .filter(|fd| {
            let socket = socket2::SockRef::from(fd);
            socket.r#type().ok() == Some(socket2::Type::DGRAM)
                && socket
                    .local_addr()
                    .ok()
                    .and_then(|address| address.as_socket())
                    .is_some_and(|address| address.port() == port)
        })
        .collect()
}

/// Every address of every interface.
pub(crate) fn interfaces() -> Vec<Interface> {
    let mut found = Vec::new();
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: `getifaddrs` fills `list` with a linked list we only read and
    // then free once; every pointer is checked before it is dereferenced.
    unsafe {
        if libc::getifaddrs(&mut list) != 0 {
            return found;
        }
        let mut cursor = list;
        while !cursor.is_null() {
            let entry = &*cursor;
            cursor = entry.ifa_next;
            let Some(ip) = sockaddr_ip(entry.ifa_addr) else {
                continue;
            };
            found.push(Interface {
                name: std::ffi::CStr::from_ptr(entry.ifa_name)
                    .to_string_lossy()
                    .into_owned(),
                ip,
                prefix: sockaddr_ip(entry.ifa_netmask).map(prefix_of),
                up: entry.ifa_flags & libc::IFF_UP as u32 != 0,
            });
        }
        libc::freeifaddrs(list);
    }
    found
}

/// # Safety
/// `address` is null or points to a valid `sockaddr` of the family it names.
unsafe fn sockaddr_ip(address: *const libc::sockaddr) -> Option<IpAddr> {
    if address.is_null() {
        return None;
    }
    match i32::from((*address).sa_family) {
        libc::AF_INET => {
            let v4 = &*(address as *const libc::sockaddr_in);
            Some(IpAddr::from(u32::from_be(v4.sin_addr.s_addr).to_be_bytes()))
        }
        libc::AF_INET6 => {
            let v6 = &*(address as *const libc::sockaddr_in6);
            Some(IpAddr::from(v6.sin6_addr.s6_addr))
        }
        _ => None,
    }
}

fn prefix_of(mask: IpAddr) -> u8 {
    match mask {
        IpAddr::V4(mask) => u32::from(mask).count_ones() as u8,
        IpAddr::V6(mask) => u128::from(mask).count_ones() as u8,
    }
}

/// The interfaces the way out goes through: the ones holding the address a socket to far away is given. Connecting a UDP
/// socket sends nothing; both places are kept free for documentation (RFC 5737, RFC 3849).
#[cfg(target_os = "macos")]
pub(crate) fn default_route_interfaces() -> Vec<String> {
    let ours: Vec<IpAddr> = [("0.0.0.0:0", "192.0.2.1:9"), ("[::]:0", "[2001:db8::1]:9")]
        .iter()
        .filter_map(|(here, there)| {
            let socket = std::net::UdpSocket::bind(here).ok()?;
            socket.connect(there).ok()?;
            Some(socket.local_addr().ok()?.ip())
        })
        .collect();
    let mut found: Vec<String> = interfaces()
        .into_iter()
        .filter(|one| ours.contains(&one.ip))
        .map(|one| one.name)
        .collect();
    found.sort();
    found.dedup();
    found
}

/// The interfaces holding a default route, from `/proc/net/route` (IPv4)
/// and `/proc/net/ipv6_route`.
#[cfg(not(target_os = "macos"))]
pub(crate) fn default_route_interfaces() -> Vec<String> {
    let read = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
    let mut found = default_routes(&read("/proc/net/route"), &read("/proc/net/ipv6_route"));
    found.sort();
    found.dedup();
    found
}

/// [`default_route_interfaces`] from the two files' text.
#[cfg(any(test, not(target_os = "macos")))]
pub(crate) fn default_routes(ipv4: &str, ipv6: &str) -> Vec<String> {
    let v4 = ipv4.lines().skip(1).filter_map(|line| {
        let cols: Vec<&str> = line.split_whitespace().collect();
        // Iface Destination Gateway Flags RefCnt Use Metric Mask ...; flag 1 = up.
        let up = cols
            .get(3)
            .and_then(|flags| u32::from_str_radix(flags, 16).ok())
            .is_some_and(|flags| flags & 1 != 0);
        (cols.len() > 7 && cols[1] == "00000000" && cols[7] == "00000000" && up)
            .then(|| cols[0].to_string())
    });
    let v6 = ipv6.lines().filter_map(|line| {
        let cols: Vec<&str> = line.split_whitespace().collect();
        // dest prefix src prefix next-hop metric refcnt use flags iface
        (cols.len() == 10
            && cols[0].bytes().all(|b| b == b'0')
            && cols[1] == "00"
            && cols[9] != "lo")
            .then(|| cols[9].to_string())
    });
    v4.chain(v6).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_routes_are_read_from_the_kernel_tables() {
        let v4 =
            "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n\
            wlp2s0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
            wlp2s0\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0\n\
            docker0\t000011AC\t00000000\t0001\t0\t0\t0\t0000FFFF\t0\t0\t0\n";
        let v6 = "00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000258 00000001 00000000 00000003 wlp2s0\n\
            00000000000000000000000000000000 00 00000000000000000000000000000000 00 00000000000000000000000000000000 ffffffff 00000001 00000000 00200200 lo\n\
            fe800000000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001 veth1\n";
        assert_eq!(
            default_routes(v4, v6),
            vec!["wlp2s0".to_string(), "wlp2s0".to_string()]
        );
    }
}
