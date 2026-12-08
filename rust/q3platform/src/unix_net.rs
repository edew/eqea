//! unix_net.c: the UDP socket, address conversion and the local address
//! table (Linux: the MACOS_X variant of NET_GetLocalAddress is not built).
//!
//! Found in the C (undefined behaviour, stopped at the bound here):
//! - Sys_GetPacket converts `from` to a netadr_t even when recvfrom failed
//!   and wrote nothing to it, then prints it when the error is not
//!   EWOULDBLOCK/ECONNREFUSED; here `from` starts zeroed, so that address
//!   is 0.0.0.0:0.
//!
//! Kept as the C has it (defined, if odd): NET_GetLocalAddress stores the
//! host's addresses from `localIP[1]` on (it indexes with the counter after
//! incrementing it), so `localIP[0]` stays 0.0.0.0 and `numIP` ends one
//! past the last address; Sys_IsLANAddress compares against that table.

use std::ffi::{c_char, c_int, c_void};
use std::ptr::{addr_of_mut, null_mut};

use crate::engine::*;
use crate::sys::*;
use crate::unix_main::stdin_active;

pub static mut noudp: *mut cvar_t = null_mut();

#[no_mangle]
pub static mut net_local_adr: netadr_t = unsafe { std::mem::zeroed() };

#[no_mangle]
pub static mut ip_socket: c_int = 0;
#[no_mangle]
pub static mut ipx_socket: c_int = 0;

pub const MAX_IPS: usize = 16;
pub static mut numIP: c_int = 0;
pub static mut localIP: [[u8; 4]; MAX_IPS] = [[0; 4]; MAX_IPS];

//=============================================================================

#[no_mangle]
pub unsafe extern "C" fn NetadrToSockadr(a: *mut netadr_t, s: *mut libc::sockaddr_in) {
    libc::memset(s as *mut c_void, 0, std::mem::size_of::<libc::sockaddr_in>());

    if (*a).type_ == netadrtype_t_NA_BROADCAST {
        (*s).sin_family = libc::AF_INET as libc::sa_family_t;

        (*s).sin_port = (*a).port;
        *(addr_of_mut!((*s).sin_addr) as *mut c_int) = -1;
    } else if (*a).type_ == netadrtype_t_NA_IP {
        (*s).sin_family = libc::AF_INET as libc::sa_family_t;

        *(addr_of_mut!((*s).sin_addr) as *mut c_int) = *(addr_of_mut!((*a).ip) as *mut c_int);
        (*s).sin_port = (*a).port;
    }
}

#[no_mangle]
pub unsafe extern "C" fn SockadrToNetadr(s: *mut libc::sockaddr_in, a: *mut netadr_t) {
    *(addr_of_mut!((*a).ip) as *mut c_int) = *(addr_of_mut!((*s).sin_addr) as *mut c_int);
    (*a).port = (*s).sin_port;
    (*a).type_ = netadrtype_t_NA_IP;
}

static mut base_adr_string: [c_char; 64] = [0; 64];

#[no_mangle]
pub unsafe extern "C" fn NET_BaseAdrToString(a: netadr_t) -> *mut c_char {
    let s = addr_of_mut!(base_adr_string) as *mut c_char;

    Com_sprintf(
        s,
        64,
        c"%i.%i.%i.%i".as_ptr(),
        a.ip[0] as c_int,
        a.ip[1] as c_int,
        a.ip[2] as c_int,
        a.ip[3] as c_int,
    );

    s
}

/// idnewt
/// 192.246.40.70
#[no_mangle]
pub unsafe extern "C" fn Sys_StringToSockaddr(s: *const c_char, sadr: *mut libc::sockaddr) -> c_int {
    let h: *mut hostent;

    libc::memset(sadr as *mut c_void, 0, std::mem::size_of::<libc::sockaddr>());
    (*(sadr as *mut libc::sockaddr_in)).sin_family = libc::AF_INET as libc::sa_family_t;

    (*(sadr as *mut libc::sockaddr_in)).sin_port = 0;

    if *s >= b'0' as c_char && *s <= b'9' as c_char {
        *(addr_of_mut!((*(sadr as *mut libc::sockaddr_in)).sin_addr) as *mut c_int) = inet_addr(s) as c_int;
    } else {
        h = gethostbyname(s);
        if h.is_null() {
            return 0;
        }
        *(addr_of_mut!((*(sadr as *mut libc::sockaddr_in)).sin_addr) as *mut c_int) =
            *(*(*h).h_addr_list as *const c_int);
    }

    1
}

/// localhost
/// idnewt
/// idnewt:28000
/// 192.246.40.70
/// 192.246.40.70:28000
#[no_mangle]
pub unsafe extern "C" fn Sys_StringToAdr(s: *const c_char, a: *mut netadr_t) -> c_int {
    let mut sadr: libc::sockaddr_in = std::mem::zeroed();

    if Sys_StringToSockaddr(s, &mut sadr as *mut libc::sockaddr_in as *mut libc::sockaddr) == 0 {
        return 0;
    }

    SockadrToNetadr(&mut sadr, a);

    1
}

//=============================================================================

#[no_mangle]
pub unsafe extern "C" fn Sys_GetPacket(net_from: *mut netadr_t, net_message: *mut msg_t) -> c_int {
    let mut ret: isize;
    // zeroed: the C reads it uninitialised when recvfrom fails
    let mut from: libc::sockaddr_in = std::mem::zeroed();
    let mut fromlen: libc::socklen_t;
    let mut net_socket: c_int;
    let mut err: c_int;

    for protocol in 0..2 {
        if protocol == 0 {
            net_socket = ip_socket;
        } else {
            net_socket = ipx_socket;
        }

        if net_socket == 0 {
            continue;
        }

        fromlen = std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t;
        ret = libc::recvfrom(
            net_socket,
            (*net_message).data as *mut c_void,
            (*net_message).maxsize as usize,
            0,
            &mut from as *mut libc::sockaddr_in as *mut libc::sockaddr,
            &mut fromlen,
        );

        SockadrToNetadr(&mut from, net_from);
        // bk000305: was missing
        (*net_message).readcount = 0;

        if ret == -1 {
            err = errno();

            if err == libc::EWOULDBLOCK || err == libc::ECONNREFUSED {
                continue;
            }
            Com_Printf(c"NET_GetPacket: %s from %s\n".as_ptr(), NET_ErrorString(), NET_AdrToString(*net_from));
            continue;
        }

        if ret as c_int == (*net_message).maxsize {
            Com_Printf(c"Oversize packet from %s\n".as_ptr(), NET_AdrToString(*net_from));
            continue;
        }

        (*net_message).cursize = ret as c_int;
        return 1;
    }

    0
}

//=============================================================================

#[no_mangle]
pub unsafe extern "C" fn Sys_SendPacket(length: c_int, data: *const c_void, mut to: netadr_t) {
    let ret: isize;
    let mut addr: libc::sockaddr_in = std::mem::zeroed();
    let net_socket: c_int;

    if to.type_ == netadrtype_t_NA_BROADCAST {
        net_socket = ip_socket;
    } else if to.type_ == netadrtype_t_NA_IP {
        net_socket = ip_socket;
    } else if to.type_ == netadrtype_t_NA_IPX {
        net_socket = ipx_socket;
    } else if to.type_ == netadrtype_t_NA_BROADCAST_IPX {
        net_socket = ipx_socket;
    } else {
        Com_Error(ERR_FATAL, c"NET_SendPacket: bad address type".as_ptr());
    }

    if net_socket == 0 {
        return;
    }

    NetadrToSockadr(&mut to, &mut addr);

    ret = libc::sendto(
        net_socket,
        data,
        length as usize,
        0,
        &addr as *const libc::sockaddr_in as *const libc::sockaddr,
        std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
    );
    if ret == -1 {
        Com_Printf(c"NET_SendPacket ERROR: %s to %s\n".as_ptr(), NET_ErrorString(), NET_AdrToString(to));
    }
}

//=============================================================================

/// LAN clients will have their rate var ignored
#[no_mangle]
pub unsafe extern "C" fn Sys_IsLANAddress(adr: netadr_t) -> c_int {
    if adr.type_ == netadrtype_t_NA_LOOPBACK {
        return 1;
    }

    if adr.type_ == netadrtype_t_NA_IPX {
        return 1;
    }

    if adr.type_ != netadrtype_t_NA_IP {
        return 0;
    }

    // choose which comparison to use based on the class of the address being tested
    // any local adresses of a different class than the address being tested will fail based on the first byte

    // Class A
    if (adr.ip[0] & 0x80) == 0x00 {
        for i in 0..numIP.max(0) as usize {
            if adr.ip[0] == localIP[i][0] {
                return 1;
            }
        }
        // the RFC1918 class a block will pass the above test
        return 0;
    }

    // Class B
    if (adr.ip[0] & 0xc0) == 0x80 {
        for i in 0..numIP.max(0) as usize {
            if adr.ip[0] == localIP[i][0] && adr.ip[1] == localIP[i][1] {
                return 1;
            }
            // also check against the RFC1918 class b blocks
            if adr.ip[0] == 172 && localIP[i][0] == 172 && (adr.ip[1] & 0xf0) == 16 && (localIP[i][1] & 0xf0) == 16 {
                return 1;
            }
        }
        return 0;
    }

    // Class C
    for i in 0..numIP.max(0) as usize {
        if adr.ip[0] == localIP[i][0] && adr.ip[1] == localIP[i][1] && adr.ip[2] == localIP[i][2] {
            return 1;
        }
        // also check against the RFC1918 class c blocks
        if adr.ip[0] == 192 && localIP[i][0] == 192 && adr.ip[1] == 168 && localIP[i][1] == 168 {
            return 1;
        }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn Sys_ShowIP() {
    for i in 0..numIP.max(0) as usize {
        Com_Printf(
            c"IP: %i.%i.%i.%i\n".as_ptr(),
            localIP[i][0] as c_int,
            localIP[i][1] as c_int,
            localIP[i][2] as c_int,
            localIP[i][3] as c_int,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn NET_GetLocalAddress() {
    let mut hostname = [0 as c_char; 256];
    let mut p: *mut c_char;
    let mut ip: c_int;
    let mut n: usize;

    if libc::gethostname(hostname.as_mut_ptr(), 256) == -1 {
        return;
    }

    let hostInfo = gethostbyname(hostname.as_ptr());
    if hostInfo.is_null() {
        return;
    }

    Com_Printf(c"Hostname: %s\n".as_ptr(), (*hostInfo).h_name);
    n = 0;
    loop {
        p = *(*hostInfo).h_aliases.add(n);
        n += 1;
        if p.is_null() {
            break;
        }
        Com_Printf(c"Alias: %s\n".as_ptr(), p);
    }

    if (*hostInfo).h_addrtype != libc::AF_INET {
        return;
    }

    numIP = 0;
    loop {
        p = *(*hostInfo).h_addr_list.offset(numIP as isize);
        numIP += 1;
        if p.is_null() || numIP >= MAX_IPS as c_int {
            break;
        }
        ip = c_int::from_be(*(p as *const c_int));
        localIP[numIP as usize][0] = *p as u8;
        localIP[numIP as usize][1] = *p.add(1) as u8;
        localIP[numIP as usize][2] = *p.add(2) as u8;
        localIP[numIP as usize][3] = *p.add(3) as u8;
        Com_Printf(
            c"IP: %i.%i.%i.%i\n".as_ptr(),
            (ip >> 24) & 0xff,
            (ip >> 16) & 0xff,
            (ip >> 8) & 0xff,
            ip & 0xff,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn NET_OpenIP() {
    let ip = Cvar_Get(c"net_ip".as_ptr(), c"localhost".as_ptr(), 0);

    let port =
        q3shared::c_ftoi((*Cvar_Get(c"net_port".as_ptr(), va(c"%i".as_ptr(), PORT_SERVER as c_int), 0)).value);

    for i in 0..10 {
        ip_socket = NET_IPSocket((*ip).string, port.wrapping_add(i));
        if ip_socket != 0 {
            Cvar_SetValue(c"net_port".as_ptr(), port.wrapping_add(i) as f32);
            NET_GetLocalAddress();
            return;
        }
    }
    Com_Error(ERR_FATAL, c"Couldn't allocate IP port".as_ptr());
}

#[no_mangle]
pub unsafe extern "C" fn NET_Init() {
    noudp = Cvar_Get(c"net_noudp".as_ptr(), c"0".as_ptr(), 0);
    // open sockets
    if (*noudp).value == 0.0 {
        NET_OpenIP();
    }
}

#[no_mangle]
pub unsafe extern "C" fn NET_IPSocket(net_interface: *mut c_char, port: c_int) -> c_int {
    let newsocket: c_int;
    let mut address: libc::sockaddr_in = std::mem::zeroed();
    let mut _qtrue: c_int = 1;
    let i: c_int = 1;

    if !net_interface.is_null() {
        Com_Printf(c"Opening IP socket: %s:%i\n".as_ptr(), net_interface, port);
    } else {
        Com_Printf(c"Opening IP socket: localhost:%i\n".as_ptr(), port);
    }

    newsocket = libc::socket(libc::PF_INET, libc::SOCK_DGRAM, libc::IPPROTO_UDP);
    if newsocket == -1 {
        Com_Printf(c"ERROR: UDP_OpenSocket: socket: %s".as_ptr(), NET_ErrorString());
        return 0;
    }

    // make it non-blocking
    if libc::ioctl(newsocket, libc::FIONBIO, &mut _qtrue) == -1 {
        Com_Printf(c"ERROR: UDP_OpenSocket: ioctl FIONBIO:%s\n".as_ptr(), NET_ErrorString());
        return 0;
    }

    // make it broadcast capable
    if libc::setsockopt(
        newsocket,
        libc::SOL_SOCKET,
        libc::SO_BROADCAST,
        &i as *const c_int as *const c_void,
        std::mem::size_of::<c_int>() as libc::socklen_t,
    ) == -1
    {
        Com_Printf(c"ERROR: UDP_OpenSocket: setsockopt SO_BROADCAST:%s\n".as_ptr(), NET_ErrorString());
        return 0;
    }

    if net_interface.is_null() || *net_interface == 0 || Q_stricmp(net_interface, c"localhost".as_ptr()) == 0 {
        address.sin_addr.s_addr = libc::INADDR_ANY;
    } else {
        Sys_StringToSockaddr(net_interface, &mut address as *mut libc::sockaddr_in as *mut libc::sockaddr);
    }

    if port == PORT_ANY {
        address.sin_port = 0;
    } else {
        address.sin_port = (port as i16 as u16).to_be();
    }

    address.sin_family = libc::AF_INET as libc::sa_family_t;

    if libc::bind(
        newsocket,
        &address as *const libc::sockaddr_in as *const libc::sockaddr,
        std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
    ) == -1
    {
        Com_Printf(c"ERROR: UDP_OpenSocket: bind: %s\n".as_ptr(), NET_ErrorString());
        libc::close(newsocket);
        return 0;
    }

    newsocket
}

#[no_mangle]
pub unsafe extern "C" fn NET_Shutdown() {
    if ip_socket != 0 {
        libc::close(ip_socket);
        ip_socket = 0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn NET_ErrorString() -> *mut c_char {
    let code = errno();
    libc::strerror(code)
}

/// sleeps msec or until net socket is ready
#[no_mangle]
pub unsafe extern "C" fn NET_Sleep(msec: c_int) {
    let mut timeout: libc::timeval = std::mem::zeroed();
    let mut fdset: libc::fd_set = std::mem::zeroed();

    if ip_socket == 0 || (*com_dedicated).integer == 0 {
        return; // we're not a server, just run full speed
    }

    libc::FD_ZERO(&mut fdset);
    if stdin_active != 0 {
        libc::FD_SET(0, &mut fdset); // stdin is processed too
    }
    libc::FD_SET(ip_socket, &mut fdset); // network socket
    timeout.tv_sec = (msec / 1000) as libc::time_t;
    timeout.tv_usec = ((msec % 1000) * 1000) as libc::suseconds_t;
    libc::select(ip_socket + 1, &mut fdset, null_mut(), null_mut(), &mut timeout);
}
