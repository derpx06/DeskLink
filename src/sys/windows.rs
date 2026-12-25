//! Windows. A user's profile folders are already closed to other people, so "private" needs no extra call.

use std::fs::{File, OpenOptions};
use std::io::{Error, ErrorKind};
use std::net::{IpAddr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{FileExt, OpenOptionsExt};
use std::os::windows::io::{AsRawHandle, AsRawSocket, AsSocket, BorrowedSocket};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use socket2::{Domain, Socket, Type};
use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_SUCCESS};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST,
    GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, IF_TYPE_PPP, IF_TYPE_PROP_VIRTUAL,
    IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, IP_ADAPTER_ADDRESSES_LH,
};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::Networking::WinSock::{
    send, setsockopt, WSAGetLastError, WSAPoll, AF_INET, AF_INET6, AF_UNSPEC, POLLRDNORM, SOCKADDR,
    SOCKADDR_IN, SOCKADDR_IN6, SOL_SOCKET, SO_EXCLUSIVEADDRUSE, WSAESHUTDOWN, WSAPOLLFD,
};
use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::IO::CancelIoEx;

use super::Interface;

pub(crate) fn private_dir_builder() -> std::fs::DirBuilder {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    builder
}

pub(crate) fn private_options() -> OpenOptions {
    OpenOptions::new()
}

pub(crate) fn make_private(_path: &Path) {}

pub(crate) fn make_file_private(_file: &File) {}

pub(crate) fn lock_dir(path: &Path) -> std::io::Result<()> {
    std::fs::metadata(path).map(drop)
}

pub(crate) fn is_wide(_metadata: &std::fs::Metadata) -> bool {
    false
}

pub(crate) fn is_own_dir(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir).is_ok_and(|meta| meta.is_dir())
}

/// Opens a link itself, which then cannot be written like a file.
pub(crate) fn no_follow(options: &mut OpenOptions) -> &mut OpenOptions {
    options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
}

/// A socket of ours, itself: a duplicate has buffer sizes of its own as far as Windows says.
pub(crate) struct OwnedSocket(gtk::gio::Socket);

impl AsSocket for OwnedSocket {
    fn as_socket(&self) -> BorrowedSocket<'_> {
        // SAFETY: open for as long as the object is, which this borrows.
        unsafe { BorrowedSocket::borrow_raw(self.0.as_raw_socket()) }
    }
}

/// The UDP sockets of libnice's `agent` that are bound to `port`.
pub(crate) fn sockets_of_agent(agent: &gst::glib::Object, port: u16) -> Vec<OwnedSocket> {
    use gst::glib::{ffi::GPtrArray, object::ObjectType, translate::FromGlibPtrContainer};
    type GetSockets =
        unsafe extern "C" fn(*mut gst::glib::gobject_ffi::GObject, u32, u32) -> *mut GPtrArray;
    // SAFETY: a library that is loaded (the agent is its), and a name in it.
    let found = unsafe {
        GetProcAddress(
            GetModuleHandleW(windows_sys::w!("nice-10.dll")),
            c"nice_agent_get_sockets".as_ptr().cast(),
        )
    };
    let Some(found) = found else {
        return Vec::new();
    };
    // Everything is bundled: one stream, the first, with one component.
    // SAFETY: libnice's documented function, called with an agent that lives through the call.
    let list = unsafe {
        let get_sockets: GetSockets = std::mem::transmute(found);
        get_sockets(agent.as_ptr(), 1, 1)
    };
    // A connection that is just being closed has no such stream any more.
    if list.is_null() {
        return Vec::new();
    }
    // SAFETY: a list of GSockets that is ours to free.
    let sockets: Vec<gtk::gio::Socket> = unsafe { FromGlibPtrContainer::from_glib_full(list) };
    sockets
        .into_iter()
        .map(OwnedSocket)
        .filter(|socket| {
            let socket = socket2::SockRef::from(socket);
            socket.r#type().ok() == Some(socket2::Type::DGRAM)
                && socket
                    .local_addr()
                    .ok()
                    .and_then(|address| address.as_socket())
                    .is_some_and(|address| address.port() == port)
        })
        .collect()
}

/// A delivered file already has the permissions of the folder it is in. It is marked as come from elsewhere, so
/// Windows asks before it runs a program and Office opens it protected, as for a download.
pub(crate) fn make_shared(path: &Path) {
    let mut mark = path.as_os_str().to_owned();
    mark.push(":Zone.Identifier");
    // A stick formatted as FAT keeps no marks: the file is delivered all the same.
    let time = std::fs::metadata(path).and_then(|about| about.modified());
    let _ = std::fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\n");
    // Marking it counts as a change of the file; its own time is the one to show.
    if let (Ok(time), Ok(file)) = (time, OpenOptions::new().write(true).open(path)) {
        let _ = file.set_modified(time);
    }
}

/// NTFS writes names to its own journal; a directory cannot be flushed by an ordinary user.
pub(crate) fn sync_dir(path: &Path) -> std::io::Result<()> {
    std::fs::metadata(path).map(drop)
}

/// Renames `from` to `to`, in place of what is there. A virus scanner looks into a new file for a moment, and Windows
/// refuses meanwhile ("access denied", "in use by another process"): tried again for about 300 ms.
pub(crate) fn replace_file(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut pause = Duration::from_millis(10);
    loop {
        match std::fs::rename(from, to) {
            Err(error)
                if matches!(error.raw_os_error(), Some(5 | 32)) && pause.as_millis() <= 160 =>
            {
                std::thread::sleep(pause);
                pause *= 2;
            }
            done => return done,
        }
    }
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

pub(crate) fn free_on(path: &Path) -> Option<u64> {
    let mut free = 0u64;
    // SAFETY: a NUL-terminated path and a valid out pointer; the others may be null.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide(path).as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(free)
}

pub(crate) fn file_id(path: &Path) -> Option<(u64, u64)> {
    // No access asked: the identity can be read even while another program holds the file.
    let file = OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
        .ok()?;
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: an open handle and a valid out pointer.
    (unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } != 0).then(|| {
        (
            u64::from(info.dwVolumeSerialNumber),
            u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow),
        )
    })
}

pub(crate) fn read_exact_at(
    file: &File,
    mut buffer: &mut [u8],
    mut offset: u64,
) -> std::io::Result<()> {
    while !buffer.is_empty() {
        match file.seek_read(buffer, offset) {
            Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
            Ok(read) => {
                buffer = &mut buffer[read..];
                offset += read as u64;
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

pub(crate) fn write_all_at(file: &File, mut bytes: &[u8], mut offset: u64) -> std::io::Result<()> {
    while !bytes.is_empty() {
        match file.seek_write(bytes, offset) {
            Ok(0) => return Err(ErrorKind::WriteZero.into()),
            Ok(written) => {
                bytes = &bytes[written..];
                offset += written as u64;
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// FAT and exFAT drives and many network shares have no hard links: "invalid function", "not supported",
/// "another drive", "too many links", or a plain refusal.
pub(crate) fn cannot_link(error: &Error) -> bool {
    matches!(error.raw_os_error(), Some(1 | 5 | 17 | 50 | 1142))
}

/// Ends both directions; whoever waits on the socket wakes at once. Here a shutdown alone wakes nobody: a read that is
/// waiting is cancelled, and [`wait_readable`] looks for it.
pub(crate) fn shut_down(stream: &TcpStream) {
    let _ = stream.shutdown(std::net::Shutdown::Both);
    // SAFETY: a socket `stream` keeps open; null means every operation on it.
    unsafe { CancelIoEx(stream.as_raw_socket() as _, std::ptr::null()) };
}

/// Whether this side has shut `socket` down. Sending nothing puts nothing on the wire.
fn is_shut_down(socket: RawSocket) -> bool {
    // SAFETY: no bytes are read from the pointer, as the length is 0.
    unsafe { send(socket as _, [0u8].as_ptr(), 0, 0) != 0 && WSAGetLastError() == WSAESHUTDOWN }
}

/// `path` without links, as a person would write it: not in the long form Windows answers with (a `?` in front),
/// except when it is too long for the short one.
pub(crate) fn real_path(path: &Path) -> std::io::Result<PathBuf> {
    let real = path.canonicalize()?;
    Ok(plain_path(&real).unwrap_or(real))
}

fn plain_path(path: &Path) -> Option<PathBuf> {
    let text = path.to_str()?.strip_prefix(r"\\?\")?;
    if text.len() > 200 {
        return None;
    }
    match text.strip_prefix(r"UNC\") {
        Some(share) => Some(format!(r"\\{share}").into()),
        None => (text.as_bytes().get(1) == Some(&b':')).then(|| text.into()),
    }
}

/// Listens on `port`, and only if nobody else does. A plain bind here also succeeds beside a program that listens for
/// both kinds of address (KDE Connect does), and then chance decides which of the two a phone reaches. Measured: only
/// asking for both kinds, exclusively, fails beside every such program; and holding the other kind keeps later ones off.
pub(crate) fn listen(port: u16) -> std::io::Result<TcpListener> {
    let both = SocketAddr::from((Ipv6Addr::UNSPECIFIED, port));
    match exclusive(both, false) {
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::AddrInUse | ErrorKind::PermissionDenied
            ) =>
        {
            return Err(error)
        }
        // Free, or a computer without IPv6.
        _ => {}
    }
    let socket = exclusive(SocketAddr::from(([0, 0, 0, 0], port)), false)?;
    socket.listen(128)?;
    // For as long as DeskLink runs, as the listener.
    exclusive(both, true).map(std::mem::forget).ok();
    Ok(socket.into())
}

/// A socket at `address` that no other program can share.
fn exclusive(address: SocketAddr, only_v6: bool) -> std::io::Result<Socket> {
    let socket = Socket::new(Domain::for_address(address), Type::STREAM, None)?;
    if address.is_ipv6() {
        socket.set_only_v6(only_v6)?;
    }
    let (alone, size) = (1i32, size_of::<i32>() as i32);
    // SAFETY: a socket held open above, and an option of `size` bytes that outlives the call.
    let set = unsafe {
        setsockopt(
            socket.as_raw_socket() as _,
            SOL_SOCKET,
            SO_EXCLUSIVEADDRUSE,
            (&raw const alone).cast(),
            size,
        )
    };
    if set != 0 {
        return Err(Error::last_os_error());
    }
    socket.bind(&address.into())?;
    Ok(socket)
}

pub(crate) type RawSocket = std::os::windows::io::RawSocket;
pub(crate) const NO_SOCKET: RawSocket = RawSocket::MAX;

pub(crate) fn raw_socket(stream: &TcpStream) -> RawSocket {
    stream.as_raw_socket()
}

pub(crate) fn wait_readable(socket: RawSocket, wait: Duration) -> bool {
    if socket == NO_SOCKET {
        return true;
    }
    let until = Instant::now() + wait;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        let mut poll = WSAPOLLFD {
            fd: socket as _,
            events: POLLRDNORM,
            revents: 0,
        };
        let millis = left.min(SHUTDOWN_LOOK).as_millis() as i32;
        // SAFETY: one valid WSAPOLLFD, count 1.
        if unsafe { WSAPoll(&mut poll, 1, millis) } != 0 || is_shut_down(socket) {
            return true;
        }
        if left <= SHUTDOWN_LOOK {
            return false;
        }
    }
}

/// How often a wait looks whether its socket was shut down on this side: the poll does not say.
const SHUTDOWN_LOOK: Duration = Duration::from_millis(250);

/// The adapters, as [`GetAdaptersAddresses`] lists them. The buffer is `u64`s for its alignment.
fn adapters() -> Vec<u64> {
    let flags = GAA_FLAG_INCLUDE_GATEWAYS
        | GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_DNS_SERVER;
    let mut bytes = 16 * 1024u32;
    // The list can grow between two calls: a few tries, then none.
    for _ in 0..5 {
        let mut buffer = vec![0u64; bytes as usize / 8 + 1];
        // SAFETY: the buffer is at least `bytes` long and aligned.
        let status = unsafe {
            GetAdaptersAddresses(
                u32::from(AF_UNSPEC),
                flags,
                std::ptr::null(),
                buffer.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        match status {
            ERROR_SUCCESS => return buffer,
            ERROR_BUFFER_OVERFLOW => {}
            _ => break,
        }
    }
    Vec::new()
}

/// Calls `each` for every adapter.
fn each_adapter(mut each: impl FnMut(&IP_ADAPTER_ADDRESSES_LH)) {
    let buffer = adapters();
    let mut next: *const IP_ADAPTER_ADDRESSES_LH = if buffer.is_empty() {
        std::ptr::null()
    } else {
        buffer.as_ptr().cast()
    };
    // SAFETY: the list lives in `buffer`, which outlives the walk.
    while let Some(adapter) = unsafe { next.as_ref() } {
        each(adapter);
        next = adapter.Next;
    }
}

/// The adapter's name in the short words `is_virtual_interface` knows: loopback is `lo`, a VPN `tun`, a virtual
/// machine's private network `vnet`. A Hyper-V switch that has a gateway *is* the computer's real network.
fn interface_name(kind: u32, friendly: &str, description: &str, gateway: bool) -> String {
    let about = description.to_ascii_lowercase();
    let has = |word: &str| about.contains(word);
    if kind == IF_TYPE_SOFTWARE_LOOPBACK {
        return "lo".into();
    }
    let word = if has("tailscale") {
        "" // reachable from the phone too, as on Linux
    } else if has("virtualbox") {
        "vboxnet "
    } else if has("vmware") {
        "vmnet "
    } else if has("tap-windows") {
        "tap "
    } else if matches!(kind, IF_TYPE_TUNNEL | IF_TYPE_PPP | IF_TYPE_PROP_VIRTUAL)
        || has("wireguard")
    {
        "tun "
    } else if has("hyper-v virtual") && !gateway {
        "vnet "
    } else {
        ""
    };
    format!("{word}{friendly}")
}

fn name_of(adapter: &IP_ADAPTER_ADDRESSES_LH) -> String {
    // SAFETY: both are NUL-terminated strings in the list's own buffer.
    let text = |start: *const u16| unsafe {
        if start.is_null() {
            return String::new();
        }
        let length = (0..).take_while(|&i| *start.add(i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(start, length))
    };
    interface_name(
        adapter.IfType,
        &text(adapter.FriendlyName),
        &text(adapter.Description),
        !adapter.FirstGatewayAddress.is_null(),
    )
}

pub(crate) fn interfaces() -> Vec<Interface> {
    let mut found = Vec::new();
    each_adapter(|adapter| {
        let name = name_of(adapter);
        let mut next = adapter.FirstUnicastAddress as *const _;
        // SAFETY: as in `each_adapter`.
        while let Some(address) = unsafe {
            (next as *const windows_sys::Win32::NetworkManagement::IpHelper::IP_ADAPTER_UNICAST_ADDRESS_LH).as_ref()
        } {
            next = address.Next;
            // SAFETY: the address lives in the same buffer.
            if let Some(ip) = unsafe { sockaddr_ip(address.Address.lpSockaddr) } {
                found.push(Interface {
                    name: name.clone(),
                    ip,
                    prefix: Some(address.OnLinkPrefixLength),
                    up: adapter.OperStatus == IfOperStatusUp,
                });
            }
        }
    });
    found
}

/// # Safety
/// `address` is null or points to a valid `SOCKADDR` of the family it names.
unsafe fn sockaddr_ip(address: *const SOCKADDR) -> Option<IpAddr> {
    match address.as_ref()?.sa_family {
        AF_INET => {
            let v4 = &*(address as *const SOCKADDR_IN);
            Some(IpAddr::from(
                u32::from_be(v4.sin_addr.S_un.S_addr).to_be_bytes(),
            ))
        }
        AF_INET6 => {
            let v6 = &*(address as *const SOCKADDR_IN6);
            Some(IpAddr::from(v6.sin6_addr.u.Byte))
        }
        _ => None,
    }
}

/// The interfaces with a gateway.
pub(crate) fn default_route_interfaces() -> Vec<String> {
    let mut found = Vec::new();
    each_adapter(|adapter| {
        if adapter.OperStatus == IfOperStatusUp && !adapter.FirstGatewayAddress.is_null() {
            found.push(name_of(adapter));
        }
    });
    found.sort();
    found.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_delivered_file_is_marked_and_keeps_its_time() {
        let path = std::env::temp_dir().join(format!("desklink-mark-{}.txt", std::process::id()));
        std::fs::write(&path, "hello").unwrap();
        let old = std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let file = OpenOptions::new().write(true).open(&path).unwrap();
        file.set_modified(old).unwrap();
        drop(file);
        make_shared(&path);
        let mut mark = path.clone().into_os_string();
        mark.push(":Zone.Identifier");
        assert!(std::fs::read_to_string(mark).unwrap().contains("ZoneId=3"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "hello");
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), old);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_file_held_for_a_moment_is_replaced_after_all() {
        let dir = std::env::temp_dir().join(format!("desklink-replace-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (from, to) = (dir.join("new"), dir.join("old"));
        std::fs::write(&from, "new").unwrap();
        std::fs::write(&to, "old").unwrap();
        // Shared with nobody, as a scanner may have it.
        let held = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&to)
            .unwrap();
        assert!(std::fs::rename(&from, &to).is_err());
        let scanner = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            drop(held);
        });
        replace_file(&from, &to).unwrap();
        scanner.join().unwrap();
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "new");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_path_is_shown_as_a_person_writes_it() {
        let plain = |path: &str| plain_path(Path::new(path));
        assert_eq!(
            plain(r"\\?\C:\Users\a\x.txt"),
            Some(r"C:\Users\a\x.txt".into())
        );
        assert_eq!(plain(r"\\?\UNC\nas\share\x"), Some(r"\\nas\share\x".into()));
        assert_eq!(plain(r"C:\x"), None);
        assert_eq!(plain(&format!(r"\\?\C:\{}", "x".repeat(250))), None);
        assert_eq!(plain(r"\\?\Volume{1}\x"), None);
    }

    #[test]
    fn an_adapter_that_never_reaches_a_phone_gets_a_name_the_shared_rule_skips() {
        let skipped = |kind, name: &str, about: &str, gateway| {
            crate::device_links::daemon::network::is_virtual_interface(&interface_name(
                kind, name, about, gateway,
            ))
        };
        const ETHERNET: u32 = 6;
        const WIFI: u32 = 71;
        assert!(skipped(
            IF_TYPE_SOFTWARE_LOOPBACK,
            "Loopback Pseudo-Interface 1",
            "Software Loopback Interface 1",
            false
        ));
        assert!(skipped(
            ETHERNET,
            "vEthernet (WSL)",
            "Hyper-V Virtual Ethernet Adapter",
            false
        ));
        assert!(skipped(
            ETHERNET,
            "Ethernet 3",
            "VirtualBox Host-Only Ethernet Adapter",
            false
        ));
        assert!(skipped(
            ETHERNET,
            "VMware Network Adapter VMnet8",
            "VMware Virtual Ethernet Adapter for VMnet8",
            false
        ));
        assert!(skipped(
            IF_TYPE_PROP_VIRTUAL,
            "Work",
            "WireGuard Tunnel",
            true
        ));
        assert!(!skipped(
            WIFI,
            "Wi-Fi",
            "Intel(R) Wi-Fi 6 AX201 160MHz",
            true
        ));
        assert!(!skipped(
            ETHERNET,
            "Ethernet",
            "Realtek PCIe GbE Family Controller",
            true
        ));
        assert!(!skipped(
            ETHERNET,
            "vEthernet (Office)",
            "Hyper-V Virtual Ethernet Adapter #2",
            true
        ));
        assert!(!skipped(
            IF_TYPE_PROP_VIRTUAL,
            "Tailscale",
            "Tailscale Tunnel",
            false
        ));
        assert!(!skipped(
            WIFI,
            "Local Area Connection* 2",
            "Microsoft Wi-Fi Direct Virtual Adapter",
            false
        ));
    }
}
