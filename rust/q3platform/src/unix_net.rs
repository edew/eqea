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

use q3shared::cvar::{CvarCell, CvarRef};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, ToSocketAddrs, UdpSocket};

use rustix::event::{poll, PollFd, PollFlags, Timespec};

use crate::engine::*;
use crate::sys::*;
use crate::unix_main::tty;
use q3shared::global::Global;

pub static noudp: CvarCell = CvarCell::new();

pub const MAX_IPS: usize = 16;

/// unix_net.c's state: the socket and the local address table.
struct Net {
    ip_socket: Option<UdpSocket>,
    /// localIP[0..numIP] (see the module doc for entry 0)
    local_ips: Vec<[u8; 4]>,
}

static NET: Global<Net> = Global::new(Net { ip_socket: None, local_ips: Vec::new() });

/// The state, for one step.
#[inline(always)]
fn net() -> &'static mut Net {
    // SAFETY: the engine's thread only, short borrows
    unsafe { NET.get() }
}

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
pub unsafe extern "C-unwind" fn Sys_StringToAdr(s: *const c_char, a: *mut netadr_t) -> c_int {
    match Sys_StringToSockaddr(CStr::from_ptr(s)) {
        Some(ip) => {
            SockadrToNetadr(SocketAddrV4::new(ip, 0), &mut *a);
            1
        }
        None => 0,
    }
}

//=============================================================================

/// `err` for a %s
fn NET_ErrorString(err: &std::io::Error) -> CString {
    CString::new(err.to_string()).unwrap_or_default()
}

pub unsafe fn Sys_GetPacket(net_from: *mut netadr_t, net_message: *mut msg_t) -> c_int {
    // id's looped over the IP and the IPX socket; IPX was never opened
    let Some(sock) = &net().ip_socket else { return 0 };

    let buf = std::slice::from_raw_parts_mut((*net_message).data, (*net_message).maxsize as usize);
    let ret = sock.recv_from(buf);

    let from = match ret {
        Ok((_, SocketAddr::V4(from))) => from,
        _ => SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0),
    };
    SockadrToNetadr(from, &mut *net_from);
    // bk000305: was missing
    (*net_message).readcount = 0;

    let ret = match ret {
        Ok((n, _)) => n,
        Err(err) => {
            use std::io::ErrorKind::{ConnectionRefused, WouldBlock};
            if !matches!(err.kind(), WouldBlock | ConnectionRefused) {
                com_printf!(
                    c"NET_GetPacket: %s from %s\n".as_ptr(),
                    NET_ErrorString(&err).as_ptr(),
                    NET_AdrToString(*net_from)
                );
            }
            return 0;
        }
    };

    if ret as c_int == (*net_message).maxsize {
        com_printf!(c"Oversize packet from %s\n".as_ptr(), NET_AdrToString(*net_from));
        return 0;
    }

    (*net_message).cursize = ret as c_int;
    1
}

//=============================================================================

pub unsafe extern "C-unwind" fn Sys_SendPacket(length: c_int, data: *const c_void, to: netadr_t) {
    if to.type_ != NA_BROADCAST && to.type_ != NA_IP {
        com_error!(ERR_FATAL, c"NET_SendPacket: bad address type".as_ptr());
    }

    let Some(sock) = &net().ip_socket else { return };

    let data = std::slice::from_raw_parts(data as *const u8, length as usize);
    if let Err(err) = sock.send_to(data, NetadrToSockadr(&to)) {
        com_printf!(c"NET_SendPacket ERROR: %s to %s\n".as_ptr(), NET_ErrorString(&err).as_ptr(), NET_AdrToString(to));
    }
}

//=============================================================================

/// LAN clients will have their rate var ignored
pub unsafe extern "C-unwind" fn Sys_IsLANAddress(adr: netadr_t) -> c_int {
    if adr.type_ == NA_LOOPBACK {
        return 1;
    }

    if adr.type_ != NA_IP {
        return 0;
    }

    // choose which comparison to use based on the class of the address being tested
    // any local adresses of a different class than the address being tested will fail based on the first byte

    // Class A
    if (adr.ip[0] & 0x80) == 0x00 {
        for i in 0..net().local_ips.len() {
            if adr.ip[0] == net().local_ips[i][0] {
                return 1;
            }
        }
        // the RFC1918 class a block will pass the above test
        return 0;
    }

    // Class B
    if (adr.ip[0] & 0xc0) == 0x80 {
        for i in 0..net().local_ips.len() {
            if adr.ip[0] == net().local_ips[i][0] && adr.ip[1] == net().local_ips[i][1] {
                return 1;
            }
            // also check against the RFC1918 class b blocks
            if adr.ip[0] == 172
                && net().local_ips[i][0] == 172
                && (adr.ip[1] & 0xf0) == 16
                && (net().local_ips[i][1] & 0xf0) == 16
            {
                return 1;
            }
        }
        return 0;
    }

    // Class C
    for i in 0..net().local_ips.len() {
        if adr.ip[0] == net().local_ips[i][0]
            && adr.ip[1] == net().local_ips[i][1]
            && adr.ip[2] == net().local_ips[i][2]
        {
            return 1;
        }
        // also check against the RFC1918 class c blocks
        if adr.ip[0] == 192 && net().local_ips[i][0] == 192 && adr.ip[1] == 168 && net().local_ips[i][1] == 168 {
            return 1;
        }
    }
    0
}

pub unsafe extern "C-unwind" fn Sys_ShowIP() {
    for i in 0..net().local_ips.len() {
        com_printf!(
            c"IP: %i.%i.%i.%i\n".as_ptr(),
            net().local_ips[i][0] as c_int,
            net().local_ips[i][1] as c_int,
            net().local_ips[i][2] as c_int,
            net().local_ips[i][3] as c_int,
        );
    }
}

pub unsafe fn NET_GetLocalAddress() {
    let uname = rustix::system::uname();
    let hostname = uname.nodename();
    let Some(addrs) = hostname.to_str().ok().and_then(|h| (h, 0).to_socket_addrs().ok()) else { return };

    com_printf!(c"Hostname: %s\n".as_ptr(), hostname.as_ptr());

    // entry 0 is left as it was (0.0.0.0): the C stores from 1 on
    let first = net().local_ips.first().copied().unwrap_or_default();
    net().local_ips = vec![first];
    let v4 = addrs.filter_map(|a| match a {
        SocketAddr::V4(v) => Some(v.ip().octets()),
        SocketAddr::V6(_) => None,
    });
    for ip in v4.take(MAX_IPS - 1) {
        net().local_ips.push(ip);
        com_printf!(c"IP: %i.%i.%i.%i\n".as_ptr(), ip[0] as c_int, ip[1] as c_int, ip[2] as c_int, ip[3] as c_int);
    }
}

pub unsafe fn NET_OpenIP() {
    let ip = Cvar_Get(c"net_ip".as_ptr(), c"localhost".as_ptr(), 0);

    let port = q3shared::c_ftoi((*Cvar_Get(c"net_port".as_ptr(), va!(c"%i".as_ptr(), PORT_SERVER as c_int), 0)).value);

    for i in 0..10 {
        net().ip_socket = NET_IPSocket((*ip).string, port.wrapping_add(i));
        if net().ip_socket.is_some() {
            Cvar_SetValue(c"net_port".as_ptr(), port.wrapping_add(i) as f32);
            NET_GetLocalAddress();
            return;
        }
    }
    com_error!(ERR_FATAL, c"Couldn't allocate IP port".as_ptr());
}

pub unsafe extern "C-unwind" fn NET_Init() {
    noudp.set(CvarRef::from_ptr(Cvar_Get(c"net_noudp".as_ptr(), c"0".as_ptr(), 0)));
    // open sockets
    if noudp.get().value() == 0.0 {
        NET_OpenIP();
    }
}

pub unsafe fn NET_IPSocket(net_interface: *mut c_char, port: c_int) -> Option<UdpSocket> {
    if !net_interface.is_null() {
        com_printf!(c"Opening IP socket: %s:%i\n".as_ptr(), net_interface, port);
    } else {
        com_printf!(c"Opening IP socket: localhost:%i\n".as_ptr(), port);
    }

    let ip = if net_interface.is_null() || *net_interface == 0 || Q_stricmp(net_interface, c"localhost".as_ptr()) == 0 {
        Ipv4Addr::UNSPECIFIED
    } else {
        Sys_StringToSockaddr(CStr::from_ptr(net_interface)).unwrap_or(Ipv4Addr::UNSPECIFIED)
    };
    let port = if port == PORT_ANY { 0 } else { port as i16 as u16 };

    let sock = match UdpSocket::bind(SocketAddrV4::new(ip, port)) {
        Ok(sock) => sock,
        Err(err) => {
            com_printf!(c"ERROR: UDP_OpenSocket: bind: %s\n".as_ptr(), NET_ErrorString(&err).as_ptr());
            return None;
        }
    };

    // make it non-blocking
    if let Err(err) = sock.set_nonblocking(true) {
        com_printf!(c"ERROR: UDP_OpenSocket: ioctl FIONBIO:%s\n".as_ptr(), NET_ErrorString(&err).as_ptr());
        return None;
    }

    // make it broadcast capable
    if let Err(err) = sock.set_broadcast(true) {
        com_printf!(c"ERROR: UDP_OpenSocket: setsockopt SO_BROADCAST:%s\n".as_ptr(), NET_ErrorString(&err).as_ptr());
        return None;
    }

    Some(sock)
}

/// sleeps msec or until net socket is ready
pub unsafe extern "C-unwind" fn NET_Sleep(msec: c_int) {
    let Some(sock) = &net().ip_socket else { return };
    if com_dedicated().get().integer() == 0 {
        return; // we're not a server, just run full speed
    }

    let stdin = rustix::stdio::stdin();
    let mut fds = vec![PollFd::new(sock, PollFlags::IN)]; // network socket
    if tty().stdin_active != 0 {
        fds.push(PollFd::new(&stdin, PollFlags::IN)); // stdin is processed too
    }
    let msec = msec.max(0);
    let timeout = Timespec { tv_sec: (msec / 1000) as _, tv_nsec: ((msec % 1000) * 1_000_000) as _ };
    let _ = poll(&mut fds, Some(&timeout));
}
