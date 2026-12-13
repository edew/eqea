//! unix_net.c: the UDP socket, address conversion and the local address
//! table (Linux: the MACOS_X variant of NET_GetLocalAddress is not built),
//! on std's UdpSocket and resolver (getaddrinfo, where the C had
//! gethostbyname: the host's aliases are not printed).
//!
//! Found in the C (undefined behaviour, stopped at the bound here):
//! - Sys_GetPacket converts `from` to a netadr_t even when recvfrom failed
//!   and wrote nothing to it, then prints it when the error is not
//!   EWOULDBLOCK/ECONNREFUSED; here that address is 0.0.0.0:0.
//!
//! Kept as the C has it (defined, if odd): NET_GetLocalAddress stores the
//! host's addresses from `localIP[1]` on (it indexes with the counter after
//! incrementing it), so `localIP[0]` stays 0.0.0.0 and `numIP` ends one
//! past the last address; Sys_IsLANAddress compares against that table.

use q3shared::cvar::CvarCell;
use q3shared::global::Global;
use std::ffi::{c_int, CStr, CString};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, ToSocketAddrs, UdpSocket};

use rustix::event::{poll, PollFd, PollFlags, Timespec};

use crate::engine::*;
use crate::sys::*;

pub static noudp: CvarCell = CvarCell::new();

pub const MAX_IPS: usize = 16;

/// unix_net.c's state: the socket and the local address table.
struct Net {
    ip_socket: Option<UdpSocket>,
    /// localIP[0..numIP] (see the module doc for entry 0)
    local_ips: Vec<[u8; 4]>,
}

/// Entered for one step, never across a print.
q3shared::platform_global!(static NET: Net = Net { ip_socket: None, local_ips: Vec::new() };);

//=============================================================================

fn NetadrToSockadr(a: &netadr_t) -> SocketAddrV4 {
    let ip = if a.type_ == NA_BROADCAST { Ipv4Addr::BROADCAST } else { Ipv4Addr::from(a.ip) };
    SocketAddrV4::new(ip, u16::from_be(a.port))
}

fn SockadrToNetadr(s: SocketAddrV4, a: &mut netadr_t) {
    a.ip = s.ip().octets();
    a.port = s.port().to_be();
    a.type_ = NA_IP;
}

/// idnewt
/// 192.246.40.70
///
/// A string starting with a digit is inet_addr's (255.255.255.255 when it
/// does not parse), anything else a host name to look up.
fn Sys_StringToSockaddr(s: &CStr) -> Option<Ipv4Addr> {
    let s = s.to_str().ok()?;
    if s.starts_with(|c: char| c.is_ascii_digit()) {
        return Some(s.parse().unwrap_or(Ipv4Addr::BROADCAST));
    }
    (s, 0).to_socket_addrs().ok()?.find_map(|a| match a {
        SocketAddr::V4(v) => Some(*v.ip()),
        SocketAddr::V6(_) => None,
    })
}

/// localhost
/// idnewt
/// idnewt:28000
/// 192.246.40.70
/// 192.246.40.70:28000
pub fn Sys_StringToAdr(s: &CStr) -> Option<netadr_t> {
    let ip = Sys_StringToSockaddr(s)?;
    let mut a = netadr_t::default();
    SockadrToNetadr(SocketAddrV4::new(ip, 0), &mut a);
    Some(a)
}

//=============================================================================

/// `err` for a %s
fn NET_ErrorString(err: &std::io::Error) -> String {
    err.to_string()
}

fn adr_string(a: netadr_t) -> String {
    NET_AdrToString(a).to_string_lossy().into_owned()
}

/// The next packet into `buf` (its length is the C's `maxsize`): the sender
/// and the packet's length
pub fn Sys_GetPacket(buf: &mut [u8]) -> Option<(netadr_t, usize)> {
    // id's looped over the IP and the IPX socket; IPX was never opened
    let ret = {
        let net = NET.enter();
        net.ip_socket.as_ref()?.recv_from(buf)
    };

    let from = match ret {
        Ok((_, SocketAddr::V4(from))) => from,
        _ => SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0),
    };
    let mut net_from = netadr_t::default();
    SockadrToNetadr(from, &mut net_from);

    let ret = match ret {
        Ok((n, _)) => n,
        Err(err) => {
            use std::io::ErrorKind::{ConnectionRefused, WouldBlock};
            if !matches!(err.kind(), WouldBlock | ConnectionRefused) {
                com_print(&format!("NET_GetPacket: {} from {}\n", NET_ErrorString(&err), adr_string(net_from)));
            }
            return None;
        }
    };

    if ret == buf.len() {
        com_print(&format!("Oversize packet from {}\n", adr_string(net_from)));
        return None;
    }

    Some((net_from, ret))
}

//=============================================================================

pub fn Sys_SendPacket(data: &[u8], to: netadr_t) {
    if to.type_ != NA_BROADCAST && to.type_ != NA_IP {
        com_fatal("NET_SendPacket: bad address type");
    }

    let res = {
        let net = NET.enter();
        let Some(sock) = &net.ip_socket else { return };
        sock.send_to(data, NetadrToSockadr(&to))
    };
    if let Err(err) = res {
        com_print(&format!("NET_SendPacket ERROR: {} to {}\n", NET_ErrorString(&err), adr_string(to)));
    }
}

//=============================================================================

/// LAN clients will have their rate var ignored
pub fn Sys_IsLANAddress(adr: netadr_t) -> bool {
    if adr.type_ == NA_LOOPBACK {
        return true;
    }

    if adr.type_ != NA_IP {
        return false;
    }

    let net = NET.enter();
    let ips = &net.local_ips;

    // choose which comparison to use based on the class of the address being tested
    // any local adresses of a different class than the address being tested will fail based on the first byte

    // Class A
    if (adr.ip[0] & 0x80) == 0x00 {
        // the RFC1918 class a block will pass the above test
        return ips.iter().any(|l| adr.ip[0] == l[0]);
    }

    // Class B
    if (adr.ip[0] & 0xc0) == 0x80 {
        return ips.iter().any(|l| {
            (adr.ip[0] == l[0] && adr.ip[1] == l[1])
                // also check against the RFC1918 class b blocks
                || (adr.ip[0] == 172 && l[0] == 172 && (adr.ip[1] & 0xf0) == 16 && (l[1] & 0xf0) == 16)
        });
    }

    // Class C
    ips.iter().any(|l| {
        (adr.ip[0] == l[0] && adr.ip[1] == l[1] && adr.ip[2] == l[2])
            // also check against the RFC1918 class c blocks
            || (adr.ip[0] == 192 && l[0] == 192 && adr.ip[1] == 168 && l[1] == 168)
    })
}

pub fn Sys_ShowIP() {
    let ips = NET.enter().local_ips.clone();
    for ip in ips {
        com_print(&format!("IP: {}.{}.{}.{}\n", ip[0], ip[1], ip[2], ip[3]));
    }
}

pub fn NET_GetLocalAddress() {
    let uname = rustix::system::uname();
    let hostname = uname.nodename();
    let Some(addrs) = hostname.to_str().ok().and_then(|h| (h, 0).to_socket_addrs().ok()) else { return };

    com_print(&format!("Hostname: {}\n", hostname.to_string_lossy()));

    // entry 0 is left as it was (0.0.0.0): the C stores from 1 on
    let first = NET.enter().local_ips.first().copied().unwrap_or_default();
    let mut ips = vec![first];
    let v4 = addrs.filter_map(|a| match a {
        SocketAddr::V4(v) => Some(v.ip().octets()),
        SocketAddr::V6(_) => None,
    });
    for ip in v4.take(MAX_IPS - 1) {
        ips.push(ip);
        com_print(&format!("IP: {}.{}.{}.{}\n", ip[0], ip[1], ip[2], ip[3]));
    }
    NET.enter().local_ips = ips;
}

pub fn NET_OpenIP() {
    let ip = Cvar_Get(c"net_ip", c"localhost", 0);

    let default_port = CString::new(PORT_SERVER.to_string()).unwrap_or_default();
    let port = q3shared::c_ftoi(Cvar_Get(c"net_port", &default_port, 0).value());

    for i in 0..10 {
        let sock = NET_IPSocket(Some(&ip.string()), port.wrapping_add(i));
        let opened = sock.is_some();
        NET.enter().ip_socket = sock;
        if opened {
            Cvar_SetValue(c"net_port", port.wrapping_add(i) as f32);
            NET_GetLocalAddress();
            return;
        }
    }
    com_fatal("Couldn't allocate IP port");
}

pub fn NET_Init() {
    noudp.set(Some(Cvar_Get(c"net_noudp", c"0", 0)));
    // open sockets
    if noudp.get().value() == 0.0 {
        NET_OpenIP();
    }
}

pub fn NET_IPSocket(net_interface: Option<&CStr>, port: c_int) -> Option<UdpSocket> {
    match net_interface {
        Some(i) => com_print(&format!("Opening IP socket: {}:{}\n", i.to_string_lossy(), port)),
        None => com_print(&format!("Opening IP socket: localhost:{}\n", port)),
    }

    let ip = match net_interface {
        None => Ipv4Addr::UNSPECIFIED,
        Some(i) if i.is_empty() || Q_stricmp(i, c"localhost") == 0 => Ipv4Addr::UNSPECIFIED,
        Some(i) => Sys_StringToSockaddr(i).unwrap_or(Ipv4Addr::UNSPECIFIED),
    };
    let port = if port == PORT_ANY { 0 } else { port as i16 as u16 };

    let sock = match UdpSocket::bind(SocketAddrV4::new(ip, port)) {
        Ok(sock) => sock,
        Err(err) => {
            com_print(&format!("ERROR: UDP_OpenSocket: bind: {}\n", NET_ErrorString(&err)));
            return None;
        }
    };

    // make it non-blocking
    if let Err(err) = sock.set_nonblocking(true) {
        com_print(&format!("ERROR: UDP_OpenSocket: ioctl FIONBIO:{}\n", NET_ErrorString(&err)));
        return None;
    }

    // make it broadcast capable
    if let Err(err) = sock.set_broadcast(true) {
        com_print(&format!("ERROR: UDP_OpenSocket: setsockopt SO_BROADCAST:{}\n", NET_ErrorString(&err)));
        return None;
    }

    Some(sock)
}

/// sleeps msec or until net socket is ready
pub fn NET_Sleep(msec: c_int) {
    let net = NET.enter();
    let Some(sock) = &net.ip_socket else { return };
    if com_dedicated().get().integer() == 0 {
        return; // we're not a server, just run full speed
    }

    let stdin = rustix::stdio::stdin();
    let mut fds = vec![PollFd::new(sock, PollFlags::IN)]; // network socket
    if crate::unix_main::stdin_active() {
        fds.push(PollFd::new(&stdin, PollFlags::IN)); // stdin is processed too
    }
    let msec = msec.max(0);
    let timeout = Timespec { tv_sec: (msec / 1000) as _, tv_nsec: ((msec % 1000) * 1_000_000) as _ };
    let _ = poll(&mut fds, Some(&timeout));
}
