//! The engine side of missionpack's ui (code/ui) on top of host.rs's (which
//! is q3_ui's): the syscalls q3_ui never makes, or makes differently, after
//! code/client (cl_ui.c's LAN_* functions, cl_main.c's server lists, ping
//! queue and server status requests, cl_cin.c's cinematic handles),
//! code/renderer (tr_font.c's RE_RegisterFont over the paks' prebuilt
//! fonts, RE_ModelBounds from the md3 files) and the botlib's precompiler
//! (q3botlib's PC_*, as the client's botlib_export->PC_* calls are).
//!
//! The hook (`SYSCALL_EXT`) takes the syscalls listed in `MP_SYSCALLS`, the
//! rest go to host.rs. The engine's state of a host is `Mp`, in `Host::ext`.
//!
//! Approximations: the network is the case's made-up servers (host.rs's
//! `FakeServer`): a list arrives 30 ms (LAN) or 120 ms (masters) after the
//! command that asks for it, a ping reply or a status reply the server's
//! ping after the request (never if it has none); addresses are dotted
//! quads (NET_StringToAdr resolves no names); cinematics have no frames;
//! the server cache file is kept in memory per host.

#![allow(dead_code)]

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void};

use crate::host::*;

extern "C" {
    fn q3ru_mp_botlib_take(buf: *mut c_char, size: c_int) -> c_int;
}

pub const AS_LOCAL: i32 = 0;
pub const AS_MPLAYER: i32 = 1;
pub const AS_GLOBAL: i32 = 2;
pub const AS_FAVORITES: i32 = 3;
pub const MAX_OTHER_SERVERS: usize = 128;
pub const MAX_GLOBAL_SERVERS: usize = 4096;
pub const MAX_SERVERSTATUSREQUESTS: usize = 16;
pub const MAX_VIDEO_HANDLES: usize = 16;
const MAX_NAME_LENGTH: usize = 32;

/// netadr_t, as far as the ui can tell
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Adr {
    /// a zeroed netadr_t (type 0, NA_BOT)
    #[default]
    Bot,
    Bad,
    Loopback,
    Ip([u8; 4], u16),
}

impl Adr {
    /// NET_StringToAdr: "localhost", or a dotted quad with an optional port
    pub fn parse(s: &[u8]) -> Adr {
        if s == b"localhost" {
            return Adr::Loopback;
        }
        let (base, port) = match s.iter().position(|&c| c == b':') {
            Some(p) => (&s[..p], Some(&s[p + 1..])),
            None => (s, None),
        };
        let parts: Vec<&[u8]> = base.split(|&c| c == b'.').collect();
        if parts.len() != 4 || parts.iter().any(|p| p.is_empty() || p.len() > 3 || !p.iter().all(|c| c.is_ascii_digit())) {
            return Adr::Bad;
        }
        let mut ip = [0u8; 4];
        for (i, p) in parts.iter().enumerate() {
            let v: u32 = std::str::from_utf8(p).unwrap().parse().unwrap();
            if v > 255 {
                return Adr::Bad;
            }
            ip[i] = v as u8;
        }
        if ip == [255; 4] {
            return Adr::Bad;
        }
        let port = match port {
            Some(p) => (unsafe { c_atoi(p) }) as i16 as u16,
            None => 27960,
        };
        Adr::Ip(ip, port)
    }

    /// NET_AdrToString
    pub fn show(&self) -> Vec<u8> {
        match self {
            Adr::Loopback => b"loopback".to_vec(),
            Adr::Bot => b"bot".to_vec(),
            Adr::Ip(ip, port) => format!("{}.{}.{}.{}:{}", ip[0], ip[1], ip[2], ip[3], port).into_bytes(),
            Adr::Bad => b"00000000.000000000000:0".to_vec(),
        }
    }

    /// The netadr_t's port is zero (an empty ping slot)
    pub fn no_port(&self) -> bool {
        !matches!(self, Adr::Ip(_, p) if *p != 0)
    }
}

/// NET_CompareAdr (prints for two addresses of a type it does not know)
fn compare_adr(h: &mut Host, a: &Adr, b: &Adr) -> bool {
    match (a, b) {
        (Adr::Loopback, Adr::Loopback) => true,
        (Adr::Ip(x, p), Adr::Ip(y, q)) => x == y && p == q,
        (Adr::Bot, Adr::Bot) | (Adr::Bad, Adr::Bad) => {
            h.console.extend_from_slice(b"NET_CompareAdr: bad address type\n");
            false
        }
        _ => false,
    }
}

/// serverInfo_t
#[derive(Clone, Debug, Default)]
pub struct Srv {
    pub adr: Adr,
    pub clients: i32,
    pub host_name: Vec<u8>,
    pub map_name: Vec<u8>,
    pub max_clients: i32,
    pub max_ping: i32,
    pub min_ping: i32,
    pub ping: i32,
    pub game: Vec<u8>,
    pub game_type: i32,
    pub net_type: i32,
    pub punkbuster: i32,
    pub visible: bool,
}

impl Srv {
    /// CL_InitServerInfo
    fn init(adr: Adr, visible: bool) -> Srv {
        Srv { adr, ping: -1, visible, ..Default::default() }
    }
}

#[derive(Clone, Debug, Default)]
pub struct MpPing {
    pub adr: Adr,
    pub start: i32,
    pub time: i32,
    pub info: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub address: Adr,
    pub string: Vec<u8>,
    pub start_time: i32,
    pub time: i32,
    pub pending: bool,
    pub retrieved: bool,
}

/// The engine's state for missionpack's ui, one per host.
pub struct Mp {
    /// cls.localServers, mplayerServers, globalServers, favoriteServers
    pub servers: [Vec<Srv>; 4],
    pub num: [i32; 4],
    /// a list asked for: when it arrives
    pub due: [Option<i32>; 4],
    pub ping_update_source: i32,
    pub pinglist: Vec<MpPing>,
    pub status: Vec<Status>,
    pub status_count: i32,
    /// servercache.dat: the three counts and the lists
    pub cache: Option<([i32; 3], [Vec<Srv>; 3])>,
    /// cinTable: the file name of each handle
    pub cin: Vec<Option<Vec<u8>>>,
    /// the botlib's source handles, by the handle given to the module
    pub pc_handles: Vec<c_int>,
    /// PC_AddGlobalDefine's, this host's own
    pub defines: Vec<Vec<u8>>,
    /// RE_RegisterFont's registeredFont
    pub fonts: HashMap<Vec<u8>, Vec<u8>>,
}

impl Mp {
    pub fn new() -> Mp {
        Mp {
            servers: [
                vec![Srv::default(); MAX_OTHER_SERVERS],
                vec![Srv::default(); MAX_OTHER_SERVERS],
                vec![Srv::default(); MAX_GLOBAL_SERVERS],
                vec![Srv::default(); MAX_OTHER_SERVERS],
            ],
            num: [0; 4],
            due: [None; 4],
            ping_update_source: 0,
            pinglist: vec![MpPing::default(); MAX_PINGREQUESTS],
            status: vec![Status::default(); MAX_SERVERSTATUSREQUESTS],
            status_count: 0,
            cache: None,
            cin: vec![None; MAX_VIDEO_HANDLES],
            pc_handles: Vec::new(),
            defines: Vec::new(),
            fonts: HashMap::new(),
        }
    }
}

/// The host's Mp (made on first use).
fn mp(h: &mut Host) -> &'static mut Mp {
    if h.ext.is_none() {
        h.ext = Some(Box::new(Mp::new()));
    }
    let m = h.ext.as_mut().unwrap().downcast_mut::<Mp>().unwrap();
    // the host outlives every use (a raw borrow, so the host can be used
    // alongside)
    unsafe { &mut *(m as *mut Mp) }
}

/// Installs the hooks.
pub unsafe fn install() {
    SYSCALL_EXT = Some(syscall);
    COMMAND_EXT = Some(command);
}

/// The botlib's printed text since the last call.
pub fn drain_botlib_output() -> Vec<u8> {
    let mut buf = vec![0u8; 65536];
    let n = unsafe { q3ru_mp_botlib_take(buf.as_mut_ptr() as *mut c_char, buf.len() as c_int) };
    buf.truncate(n.max(0) as usize);
    buf
}

fn botlib_output(h: &mut Host) {
    let o = drain_botlib_output();
    if !o.is_empty() {
        h.note(format!("botlib printed: {}", String::from_utf8_lossy(&o)));
    }
}

// ------------------------------------------------------------ info strings

/// Info_ValueForKey (keys compared without case)
pub fn info_value(info: &[u8], key: &[u8]) -> Vec<u8> {
    let mut parts = info.split(|&c| c == b'\\');
    if info.first() == Some(&b'\\') {
        parts.next();
    }
    loop {
        let Some(k) = parts.next() else { return Vec::new() };
        let v = parts.next().unwrap_or(&[]);
        if k.eq_ignore_ascii_case(key) {
            return v.to_vec();
        }
    }
}

/// Info_SetValueForKey (for the keys and values the engine sets: no
/// forbidden characters)
pub fn info_set(info: &mut Vec<u8>, key: &[u8], value: &[u8]) {
    let mut out = Vec::new();
    let mut parts = info.split(|&c| c == b'\\');
    if info.first() == Some(&b'\\') {
        parts.next();
    }
    while let Some(k) = parts.next() {
        let v = parts.next().unwrap_or(&[]);
        if k.eq_ignore_ascii_case(key) {
            continue;
        }
        out.extend_from_slice(b"\\");
        out.extend_from_slice(k);
        out.extend_from_slice(b"\\");
        out.extend_from_slice(v);
    }
    if !value.is_empty() {
        out.extend_from_slice(b"\\");
        out.extend_from_slice(key);
        out.extend_from_slice(b"\\");
        out.extend_from_slice(value);
    }
    if out.len() < 1024 {
        *info = out;
    }
}

fn trunc(s: &[u8], size: usize) -> Vec<u8> {
    s[..s.len().min(size - 1)].to_vec()
}

// ---------------------------------------------------------- the network

/// The made-up server at an address.
fn fake(h: &Host, adr: &Adr) -> Option<FakeServer> {
    let all = [&h.setup.local[..], &h.setup.mplayer[..], &h.setup.global[..]];
    all.iter().flat_map(|l| l.iter()).find(|s| Adr::parse(&s.adr) == *adr).cloned()
}

/// What arrived from the network by now: the lists asked for, ping
/// replies (CL_ServerInfoPacket), status replies (CL_ServerStatusResponse).
unsafe fn packets(h: &mut Host) {
    let m = mp(h);
    let now = h.realtime;
    for s in 0..3 {
        let Some(t) = m.due[s] else { continue };
        if now < t {
            continue;
        }
        m.due[s] = None;
        match s as i32 {
            AS_LOCAL => {
                // each server's infoResponse to the broadcast
                for f in h.setup.local.clone() {
                    let adr = Adr::parse(&f.adr);
                    ping_reply(h, &adr, &f);
                    let m = mp(h);
                    if m.ping_update_source != AS_LOCAL {
                        continue;
                    }
                    let mut i = 0;
                    let mut dup = false;
                    while i < MAX_OTHER_SERVERS {
                        if m.servers[0][i].adr.no_port() {
                            break;
                        }
                        let x = mp(h).servers[0][i].adr.clone();
                        if compare_adr(h, &adr, &x) {
                            dup = true;
                            break;
                        }
                        i += 1;
                    }
                    let m = mp(h);
                    if dup || i == MAX_OTHER_SERVERS {
                        continue;
                    }
                    m.num[0] = i as i32 + 1;
                    let vis = m.servers[0][i].visible;
                    m.servers[0][i] = Srv { net_type: 4, ..Srv::init(adr, vis) };
                }
            }
            _ => {
                // the master's getserversResponse
                if !h.setup.master_answers && s as i32 == AS_GLOBAL {
                    continue;
                }
                let list = if s as i32 == AS_GLOBAL { h.setup.global.clone() } else { h.setup.mplayer.clone() };
                let m = mp(h);
                if m.num[s] == -1 {
                    m.num[s] = 0;
                }
                let max = if s as i32 == AS_GLOBAL { MAX_GLOBAL_SERVERS } else { MAX_OTHER_SERVERS };
                let mut count = m.num[s].max(0) as usize;
                for f in &list {
                    if count >= max {
                        break;
                    }
                    let vis = m.servers[s][count].visible;
                    let keep = Srv { visible: vis, ..m.servers[s][count].clone() };
                    let mut n = Srv::init(Adr::parse(&f.adr), keep.visible);
                    n.punkbuster = keep.punkbuster;
                    m.servers[s][count] = n;
                    count += 1;
                }
                m.num[s] = count as i32;
            }
        }
    }
    // ping replies
    let m = mp(h);
    for i in 0..MAX_PINGREQUESTS {
        let p = m.pinglist[i].clone();
        if p.adr.no_port() || p.time != 0 {
            continue;
        }
        if let Some(f) = fake(h, &p.adr) {
            if let Some(ping) = f.ping {
                if now - p.start >= ping {
                    ping_reply(h, &p.adr, &f);
                }
            }
        }
    }
    // status replies
    for i in 0..MAX_SERVERSTATUSREQUESTS {
        let st = mp(h).status[i].clone();
        if !st.pending {
            continue;
        }
        if let Some(f) = fake(h, &st.address) {
            if let Some(ping) = f.ping {
                if now - st.start_time >= ping {
                    let s = &mut mp(h).status[i];
                    s.string = trunc(&status_string(&f), 8192);
                    s.time = now;
                    s.pending = false;
                }
            }
        }
    }
}

/// A server's statusResponse, as CL_ServerStatusResponse stores it: the
/// info string, then each player line after a backslash, then a backslash.
fn status_string(f: &FakeServer) -> Vec<u8> {
    let mut s = f.info.clone();
    s.extend_from_slice(b"\\sv_hostname\\");
    s.extend_from_slice(&info_value(&f.info, b"hostname"));
    s.extend_from_slice(b"\\g_needpass\\0\\");
    let n = unsafe { c_atoi(&info_value(&f.info, b"clients")) }.clamp(0, 16);
    const P: &[&str] = &["Visor", "^1Red^7Baron", "Sarge", "a_very_long_player_name_indeed", "Doom", "Klesk"];
    for k in 0..n {
        s.extend_from_slice(format!("\\{} {} \"{}\"", (k * 7) % 23 - 2, 20 + k * 13, P[k as usize % P.len()]).as_bytes());
    }
    s.extend_from_slice(b"\\");
    s
}

/// A server's infoResponse: the ping slot it answers (CL_ServerInfoPacket).
unsafe fn ping_reply(h: &mut Host, adr: &Adr, f: &FakeServer) {
    for i in 0..MAX_PINGREQUESTS {
        let p = mp(h).pinglist[i].clone();
        if !p.adr.no_port() && p.time == 0 && compare_adr(h, adr, &p.adr) {
            let time = f.ping.unwrap_or(0) + 1;
            let mut info = trunc(&f.info, 1024);
            info_set(&mut info, b"nettype", b"1");
            let m = mp(h);
            m.pinglist[i].time = time;
            m.pinglist[i].info = info;
            set_server_info_by_address(h, adr, &f.info, time);
            return;
        }
    }
}

/// CL_SetServerInfo
fn set_server_info(s: &mut Srv, info: &[u8], ping: i32) {
    let v = |k: &[u8]| info_value(info, k);
    let i = |k: &[u8]| unsafe { c_atoi(&info_value(info, k)) };
    s.clients = i(b"clients");
    s.host_name = trunc(&v(b"hostname"), MAX_NAME_LENGTH);
    s.map_name = trunc(&v(b"mapname"), MAX_NAME_LENGTH);
    s.max_clients = i(b"sv_maxclients");
    s.game = trunc(&v(b"game"), MAX_NAME_LENGTH);
    s.game_type = i(b"gametype");
    s.net_type = i(b"nettype");
    s.min_ping = i(b"minping");
    s.max_ping = i(b"maxping");
    s.punkbuster = i(b"punkbuster");
    s.ping = ping;
}

/// CL_SetServerInfoByAddress
fn set_server_info_by_address(h: &mut Host, adr: &Adr, info: &[u8], ping: i32) {
    for s in 0..4 {
        let n = if s == 2 { MAX_GLOBAL_SERVERS } else { MAX_OTHER_SERVERS };
        for i in 0..n {
            let a = mp(h).servers[s][i].adr.clone();
            if compare_adr(h, adr, &a) {
                set_server_info(&mut mp(h).servers[s][i], info, ping);
            }
        }
    }
}

fn source_max(source: i32) -> usize {
    if source == AS_GLOBAL {
        MAX_GLOBAL_SERVERS
    } else {
        MAX_OTHER_SERVERS
    }
}

/// LAN_GetServerPtr
fn server_ptr(h: &mut Host, source: i32, n: i32) -> Option<&'static mut Srv> {
    if !(0..4).contains(&source) || n < 0 || n as usize >= source_max(source) {
        return None;
    }
    Some(&mut mp(h).servers[source as usize][n as usize])
}

/// LAN_GetServerInfo's string
unsafe fn server_info(s: &Srv) -> Vec<u8> {
    let mut info = Vec::new();
    info_set(&mut info, b"hostname", &s.host_name);
    info_set(&mut info, b"mapname", &s.map_name);
    info_set(&mut info, b"clients", s.clients.to_string().as_bytes());
    info_set(&mut info, b"sv_maxclients", s.max_clients.to_string().as_bytes());
    info_set(&mut info, b"ping", s.ping.to_string().as_bytes());
    info_set(&mut info, b"minping", s.min_ping.to_string().as_bytes());
    info_set(&mut info, b"maxping", s.max_ping.to_string().as_bytes());
    info_set(&mut info, b"game", &s.game);
    info_set(&mut info, b"gametype", s.game_type.to_string().as_bytes());
    info_set(&mut info, b"nettype", s.net_type.to_string().as_bytes());
    info_set(&mut info, b"addr", &s.adr.show());
    info_set(&mut info, b"punkbuster", s.punkbuster.to_string().as_bytes());
    info
}

/// CL_GetPing (also stores what the slot has into the server lists)
unsafe fn get_ping(h: &mut Host, n: usize) -> (Vec<u8>, i32) {
    let p = mp(h).pinglist[n].clone();
    if p.adr.no_port() {
        return (Vec::new(), 0);
    }
    let mut time = p.time;
    if time == 0 {
        time = h.realtime - p.start;
        let max = h.cvar_int(b"cl_maxPing").max(100);
        if time < max {
            time = 0;
        }
    }
    set_server_info_by_address(h, &p.adr, &p.info, p.time);
    (p.adr.show(), time)
}

/// CL_UpdateVisiblePings_f
unsafe fn update_visible_pings(h: &mut Host, source: i32) -> bool {
    if !(0..=AS_FAVORITES).contains(&source) {
        return false;
    }
    let m = mp(h);
    m.ping_update_source = source;
    let mut status = false;
    let mut slots = m.pinglist.iter().filter(|p| !p.adr.no_port()).count();
    if slots < MAX_PINGREQUESTS {
        let max = m.num[source as usize];
        let mut i = 0;
        while i < max {
            let s = mp(h).servers[source as usize][i as usize].clone();
            if s.visible {
                if s.ping == -1 {
                    if slots >= MAX_PINGREQUESTS {
                        break;
                    }
                    let mut j = 0;
                    while j < MAX_PINGREQUESTS {
                        let a = mp(h).pinglist[j].adr.clone();
                        if !a.no_port() && compare_adr(h, &a, &s.adr) {
                            break;
                        }
                        j += 1;
                    }
                    if j >= MAX_PINGREQUESTS {
                        status = true;
                        let m = mp(h);
                        let j = m.pinglist.iter().position(|p| p.adr.no_port()).unwrap_or(MAX_PINGREQUESTS - 1);
                        m.pinglist[j] = MpPing { adr: s.adr.clone(), start: h.realtime, time: 0, info: m.pinglist[j].info.clone() };
                        slots += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if slots != 0 {
        status = true;
    }
    for i in 0..MAX_PINGREQUESTS {
        if mp(h).pinglist[i].adr.no_port() {
            continue;
        }
        let (_, t) = get_ping(h, i);
        if t != 0 {
            mp(h).pinglist[i].adr = Adr::Bot;
            status = true;
        }
    }
    status
}

/// CL_GetServerStatus
fn get_server_status(h: &mut Host, to: &Adr) -> usize {
    for i in 0..MAX_SERVERSTATUSREQUESTS {
        let a = mp(h).status[i].address.clone();
        if compare_adr(h, to, &a) {
            return i;
        }
    }
    let m = mp(h);
    if let Some(i) = m.status.iter().position(|s| s.retrieved) {
        return i;
    }
    let mut oldest = 0;
    for i in 1..MAX_SERVERSTATUSREQUESTS {
        if m.status[i].start_time < m.status[oldest].start_time {
            oldest = i;
        }
    }
    oldest
}

/// CL_ServerStatus
unsafe fn server_status(h: &mut Host, address: Option<&[u8]>, out: Option<*mut u8>, max_len: i32) -> bool {
    let Some(address) = address else {
        for s in mp(h).status.iter_mut() {
            s.address = Adr::Bot;
            s.retrieved = true;
        }
        return false;
    };
    let to = Adr::parse(address);
    if matches!(to, Adr::Bad) {
        return false;
    }
    let i = get_server_status(h, &to);
    let Some(out) = out else {
        mp(h).status[i].retrieved = true;
        return false;
    };
    let now = h.realtime;
    let resend = 750;
    let st_adr = mp(h).status[i].address.clone();
    if compare_adr(h, &to, &st_adr) {
        let s = &mut mp(h).status[i];
        if !s.pending {
            let st = s.string.clone();
            s.retrieved = true;
            s.start_time = 0;
            h.strncpyz(out, &st, max_len);
            return true;
        } else if s.start_time < now - resend {
            s.pending = true;
            s.retrieved = false;
            s.time = 0;
            s.start_time = now;
            return false;
        }
    } else if mp(h).status[i].retrieved {
        let s = &mut mp(h).status[i];
        s.address = to;
        s.pending = true;
        s.retrieved = false;
        s.start_time = now;
        s.time = 0;
        return false;
    }
    false
}

// --------------------------------------------------------------- commands

/// The commands that ask for server lists (CL_LocalServers_f,
/// CL_GlobalServers_f).
unsafe fn command(h: &mut Host, argv: &[Vec<u8>], _now: bool) -> bool {
    let cmd = lower(&argv[0]);
    let m = mp(h);
    match &cmd[..] {
        b"localservers" => {
            m.num[0] = 0;
            m.ping_update_source = AS_LOCAL;
            for s in m.servers[0].iter_mut() {
                *s = Srv { visible: s.visible, ..Srv::default() };
            }
            m.due[0] = Some(h.realtime + 30);
            true
        }
        b"globalservers" => {
            if argv.len() < 3 {
                h.console.extend_from_slice(b"usage: globalservers <master# 0-1> <protocol> [keywords]\n");
                return true;
            }
            let master = c_atoi(&argv[1]);
            let s = if master == 1 { AS_MPLAYER } else { AS_GLOBAL } as usize;
            m.num[s] = -1;
            m.ping_update_source = s as i32;
            m.due[s] = Some(h.realtime + 120);
            true
        }
        _ => false,
    }
}

// --------------------------------------------------------------- syscalls

/// The syscalls this file answers for missionpack's ui.
pub const MP_SYSCALLS: &[i32] = &[46, 47, 48, 49, 55, 56, 57, 58, 59, 60, 61, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 82, 83, 84, 85, 87];

unsafe fn syscall(h: &mut Host, num: i32, args: *mut isize, idx: usize) -> Option<isize> {
    if !MP_SYSCALLS.contains(&num) {
        return None;
    }
    let a = |i: usize| *args.add(i);
    let ai = |i: usize| *args.add(i) as i32;
    let mut rargs: Vec<A> = Vec::new();
    let mut out: Vec<A> = Vec::new();
    let mut ret: isize = 0;
    macro_rules! args_now {
        () => {
            if let Ev::Sys(r) = &mut h.events[idx] {
                r.args = rargs.clone();
            }
        };
    }
    packets(h);
    match num {
        46 => ret = mp(h).pinglist.iter().filter(|p| !p.adr.no_port()).count() as isize,
        47 => {
            rargs.push(A::I(ai(1)));
            let n = ai(1);
            if (0..MAX_PINGREQUESTS as i32).contains(&n) {
                mp(h).pinglist[n as usize].adr = Adr::Bot;
            }
        }
        48 => {
            // UI_LAN_GETPING
            rargs.push(A::I(ai(1)));
            rargs.push(A::I(ai(3)));
            args_now!();
            let n = ai(1);
            if !(0..MAX_PINGREQUESTS as i32).contains(&n) {
                h.error(format!("CL_GetPing: index {n} out of range (cl_pinglist[{n}])"));
            }
            let (s, t) = get_ping(h, n as usize);
            if s.is_empty() {
                *h.m(a(2)) = 0;
            } else {
                h.strncpyz(h.m(a(2)), &s, ai(3));
            }
            *(h.m(a(4)) as *mut i32) = t;
            out.push(h.str_arg(a(2)));
            out.push(A::I(t));
        }
        49 => {
            rargs.push(A::I(ai(1)));
            rargs.push(A::I(ai(3)));
            args_now!();
            let n = ai(1);
            if !(0..MAX_PINGREQUESTS as i32).contains(&n) {
                h.error(format!("CL_GetPingInfo: index {n} out of range (cl_pinglist[{n}])"));
            }
            let p = mp(h).pinglist[n as usize].clone();
            if p.adr.no_port() {
                *h.m(a(2)) = 0;
            } else {
                h.strncpyz(h.m(a(2)), &p.info, ai(3));
            }
            out.push(h.str_arg(a(2)));
        }
        55 => {
            // UI_R_REGISTERFONT
            rargs.push(h.str_arg(a(1)));
            rargs.push(A::I(ai(2)));
            args_now!();
            register_font(h, ai(2), h.m(a(3)));
            out.push(h.bytes(a(3), FONTINFO_SIZE, "fontInfo_t"));
        }
        56 => {
            // UI_R_MODELBOUNDS
            rargs.push(A::I(ai(1)));
            let (mins, maxs) = model_bounds(h, ai(1));
            for k in 0..3 {
                *(h.m(a(2)) as *mut f32).add(k) = mins[k];
                *(h.m(a(3)) as *mut f32).add(k) = maxs[k];
            }
            out.push(h.floats(a(2), 3));
            out.push(h.floats(a(3), 3));
        }
        57 => {
            let s = read_cstr(h.m(a(1)));
            rargs.push(A::S(s.clone()));
            args_now!();
            mp(h).defines.push(s.clone());
            let c = cstr(&s);
            ret = q3botlib::l_precomp::PC_AddGlobalDefine(c.as_ptr() as *mut c_char) as isize;
            botlib_output(h);
        }
        58 => {
            let s = read_cstr(h.m(a(1)));
            rargs.push(A::S(s.clone()));
            args_now!();
            // the botlib's global defines are this host's
            q3botlib::l_precomp::PC_RemoveAllGlobalDefines();
            for d in mp(h).defines.clone() {
                let c = cstr(&d);
                q3botlib::l_precomp::PC_AddGlobalDefine(c.as_ptr() as *mut c_char);
            }
            let c = cstr(&s);
            let hd = q3botlib::l_precomp::PC_LoadSourceHandle(c.as_ptr() as *const c_char);
            botlib_output(h);
            let m = mp(h);
            ret = if hd == 0 {
                0
            } else {
                let slot = match m.pc_handles.iter().position(|&x| x == 0) {
                    Some(i) => {
                        m.pc_handles[i] = hd;
                        i
                    }
                    None => {
                        m.pc_handles.push(hd);
                        m.pc_handles.len() - 1
                    }
                };
                slot as isize + 1
            };
        }
        59 => {
            rargs.push(A::I(ai(1)));
            args_now!();
            let hd = pc_handle(h, ai(1));
            ret = q3botlib::l_precomp::PC_FreeSourceHandle(hd) as isize;
            if hd != 0 {
                mp(h).pc_handles[ai(1) as usize - 1] = 0;
            }
        }
        60 => {
            rargs.push(A::I(ai(1)));
            args_now!();
            let hd = pc_handle(h, ai(1));
            ret = q3botlib::l_precomp::PC_ReadTokenHandle(hd, a(2) as *mut _) as isize;
            botlib_output(h);
            // pc_token_t: type, subtype, intvalue, floatvalue, string[1024]
            out.push(h.bytes(a(2), 16, "pc_token_t"));
            out.push(h.str_arg(a(2) + 16));
        }
        61 => {
            rargs.push(A::I(ai(1)));
            args_now!();
            let hd = pc_handle(h, ai(1));
            ret = q3botlib::l_precomp::PC_SourceFileAndLine(hd, a(2) as *mut c_char, a(3) as *mut c_int) as isize;
            out.push(h.str_arg(a(2)));
            out.push(A::I(*(a(3) as *const i32)));
        }
        64 => {
            // UI_REAL_TIME (Com_RealTime): a fixed time
            if a(1) != 0 {
                let q = h.m(a(1)) as *mut i32;
                for (k, v) in [56, 34, 12, 8, 11, 126, 2, 341, 0].iter().enumerate() {
                    *q.add(k) = *v;
                }
                out.push(h.bytes(a(1), 36, "qtime_t"));
            }
            ret = 1796733296;
        }
        65 => {
            // UI_LAN_GETSERVERCOUNT
            rargs.push(A::I(ai(1)));
            let s = ai(1);
            ret = if (0..4).contains(&s) { mp(h).num[s as usize] } else { 0 } as isize;
        }
        66 => {
            rargs.push(A::I(ai(1)));
            rargs.push(A::I(ai(2)));
            rargs.push(A::I(ai(4)));
            args_now!();
            match server_ptr(h, ai(1), ai(2)) {
                Some(s) => {
                    let v = s.adr.show();
                    h.strncpyz(h.m(a(3)), &v, ai(4));
                }
                None => *h.m(a(3)) = 0,
            }
            out.push(h.str_arg(a(3)));
        }
        67 => {
            rargs.push(A::I(ai(1)));
            rargs.push(A::I(ai(2)));
            rargs.push(A::I(ai(4)));
            args_now!();
            let s = server_ptr(h, ai(1), ai(2)).map(|s| s.clone());
            if a(3) != 0 {
                match s {
                    Some(s) => {
                        let info = server_info(&s);
                        h.strncpyz(h.m(a(3)), &info, ai(4));
                    }
                    None => *h.m(a(3)) = 0,
                }
                out.push(h.str_arg(a(3)));
            }
        }
        68 => {
            // UI_LAN_MARKSERVERVISIBLE
            rargs.push(A::I(ai(1)));
            rargs.push(A::I(ai(2)));
            rargs.push(A::I(ai(3)));
            let (source, n, vis) = (ai(1), ai(2), ai(3) != 0);
            if n == -1 {
                if (0..4).contains(&source) {
                    let count = if source == AS_GLOBAL { MAX_GLOBAL_SERVERS } else { MAX_OTHER_SERVERS };
                    for s in mp(h).servers[source as usize][..count].iter_mut() {
                        s.visible = vis;
                    }
                }
            } else if let Some(s) = server_ptr(h, source, n) {
                s.visible = vis;
            }
        }
        69 => {
            rargs.push(A::I(ai(1)));
            ret = update_visible_pings(h, ai(1)) as isize;
        }
        70 => {
            rargs.push(A::I(ai(1)));
            let s = ai(1);
            if (0..4).contains(&s) {
                for x in mp(h).servers[s as usize].iter_mut() {
                    x.ping = -1;
                }
            }
        }
        71 => {
            // LAN_LoadCachedServers
            let m = mp(h);
            m.num[1] = 0;
            m.num[2] = 0;
            m.num[3] = 0;
            if let Some((n, lists)) = m.cache.clone() {
                m.num[2] = n[0];
                m.num[1] = n[1];
                m.num[3] = n[2];
                m.servers[2] = lists[0].clone();
                m.servers[1] = lists[1].clone();
                m.servers[3] = lists[2].clone();
            }
        }
        72 => {
            let m = mp(h);
            m.cache = Some(([m.num[2], m.num[1], m.num[3]], [m.servers[2].clone(), m.servers[1].clone(), m.servers[3].clone()]));
        }
        73 => {
            // UI_LAN_ADDSERVER
            rargs.push(A::I(ai(1)));
            rargs.push(h.str_arg(a(2)));
            rargs.push(h.str_arg(a(3)));
            let source = ai(1);
            let name = read_cstr(h.m(a(2)));
            let adr = Adr::parse(&read_cstr(h.m(a(3))));
            ret = -1;
            if (0..4).contains(&source) {
                let max = source_max(source) as i32;
                let count = mp(h).num[source as usize];
                if count < max {
                    let mut i = 0;
                    while i < count {
                        let x = mp(h).servers[source as usize][i as usize].adr.clone();
                        if compare_adr(h, &x, &adr) {
                            break;
                        }
                        i += 1;
                    }
                    if i >= count {
                        // count can be -1 (a list asked for): the C writes servers[-1]
                        let k = count.max(0) as usize;
                        let s = &mut mp(h).servers[source as usize][k];
                        s.adr = adr;
                        s.host_name = trunc(&name, MAX_NAME_LENGTH);
                        s.visible = true;
                        mp(h).num[source as usize] = count + 1;
                        ret = 1;
                    } else {
                        ret = 0;
                    }
                }
            }
        }
        74 => {
            rargs.push(A::I(ai(1)));
            rargs.push(h.str_arg(a(2)));
            let source = ai(1);
            if (0..4).contains(&source) {
                let comp = Adr::parse(&read_cstr(h.m(a(2))));
                let count = mp(h).num[source as usize];
                for i in 0..count.max(0) {
                    let x = mp(h).servers[source as usize][i as usize].adr.clone();
                    if compare_adr(h, &comp, &x) {
                        let l = &mut mp(h).servers[source as usize];
                        for j in i as usize..(count - 1) as usize {
                            l[j] = l[j + 1].clone();
                        }
                        mp(h).num[source as usize] = count - 1;
                        break;
                    }
                }
            }
        }
        75 => {
            // UI_CIN_PLAYCINEMATIC
            rargs.push(h.str_arg(a(1)));
            for i in 2..7 {
                rargs.push(A::I(ai(i)));
            }
            args_now!();
            let arg = read_cstr(h.m(a(1)));
            let name = if arg.contains(&b'/') || arg.contains(&b'\\') { arg.clone() } else { [&b"video/"[..], &arg].concat() };
            ret = -1;
            let mut found = false;
            if ai(6) & 1 == 0 {
                if let Some(i) = mp(h).cin.iter().position(|c| c.as_deref() == Some(&name[..])) {
                    ret = i as isize;
                    found = true;
                }
            }
            if !found {
                let Some(i) = mp(h).cin.iter().position(|c| c.is_none()) else {
                    h.error("CIN_HandleForVideo: none free".into());
                };
                if Host::file_exists(&name) {
                    mp(h).cin[i] = Some(name);
                    ret = i as isize;
                }
            }
        }
        76 => {
            rargs.push(A::I(ai(1)));
            let n = ai(1);
            if (0..MAX_VIDEO_HANDLES as i32).contains(&n) {
                mp(h).cin[n as usize] = None;
            }
            ret = 2; // FMV_EOF
        }
        77 => {
            rargs.push(A::I(ai(1)));
            let n = ai(1);
            ret = if (0..MAX_VIDEO_HANDLES as i32).contains(&n) && mp(h).cin[n as usize].is_some() { 1 } else { 2 };
        }
        78 => rargs.push(A::I(ai(1))),
        79 => {
            for i in 1..6 {
                rargs.push(A::I(ai(i)));
            }
        }
        80 => {
            rargs.push(h.str_arg(a(1)));
            rargs.push(h.str_arg(a(2)));
            rargs.push(h.str_arg(a(3)));
        }
        82 => {
            // UI_LAN_SERVERSTATUS
            rargs.push(h.str_arg(a(1)));
            rargs.push(if a(2) == 0 { A::Null } else { A::I(1) });
            rargs.push(A::I(ai(3)));
            args_now!();
            let addr = if a(1) == 0 { None } else { Some(read_cstr(h.m(a(1)))) };
            let o = if a(2) == 0 { None } else { Some(h.m(a(2))) };
            ret = server_status(h, addr.as_deref(), o, ai(3)) as isize;
            if ret != 0 {
                out.push(h.str_arg(a(2)));
            }
        }
        83 => {
            rargs.push(A::I(ai(1)));
            rargs.push(A::I(ai(2)));
            ret = server_ptr(h, ai(1), ai(2)).map(|s| s.ping).unwrap_or(-1) as isize;
        }
        84 => {
            rargs.push(A::I(ai(1)));
            rargs.push(A::I(ai(2)));
            ret = server_ptr(h, ai(1), ai(2)).map(|s| s.visible).unwrap_or(false) as isize;
        }
        85 => {
            // UI_LAN_COMPARESERVERS
            for i in 1..6 {
                rargs.push(A::I(ai(i)));
            }
            let (source, key, dir, s1, s2) = (ai(1), ai(2), ai(3), ai(4), ai(5));
            let a1 = server_ptr(h, source, s1).map(|s| s.clone());
            let a2 = server_ptr(h, source, s2).map(|s| s.clone());
            ret = match (a1, a2) {
                (Some(x), Some(y)) => {
                    let ord = |p: i32, q: i32| (p > q) as i32 - (p < q) as i32;
                    let res = match key {
                        0 => q_stricmp(&x.host_name, &y.host_name),
                        1 => q_stricmp(&x.map_name, &y.map_name),
                        2 => ord(x.clients, y.clients),
                        3 => ord(x.game_type, y.game_type),
                        4 => ord(x.ping, y.ping),
                        _ => 0,
                    };
                    (if dir != 0 { -res.signum() } else { res }) as isize
                }
                _ => 0,
            };
        }
        87 => rargs.push(A::I(ai(1))),
        _ => unreachable!(),
    }
    if let Ev::Sys(r) = &mut h.events[idx] {
        r.args = rargs;
        r.out = out;
        r.ret = ret as i64;
    }
    Some(ret)
}

/// Q_stricmp (Q_stricmpn with no limit): -1, 0 or 1
fn q_stricmp(a: &[u8], b: &[u8]) -> i32 {
    let mut i = 0;
    loop {
        let c1 = *a.get(i).unwrap_or(&0) as i8 as i32;
        let c2 = *b.get(i).unwrap_or(&0) as i8 as i32;
        i += 1;
        if c1 != c2 {
            let l = |c: i32| if (b'a' as i32..=b'z' as i32).contains(&c) { c - (b'a' as i32 - b'A' as i32) } else { c };
            let (d1, d2) = (l(c1), l(c2));
            if d1 != d2 {
                return if d1 < d2 { -1 } else { 1 };
            }
        }
        if c1 == 0 {
            return 0;
        }
    }
}

fn pc_handle(h: &mut Host, local: i32) -> c_int {
    if local < 1 {
        return 0;
    }
    mp(h).pc_handles.get(local as usize - 1).copied().unwrap_or(0)
}

// --------------------------------------------------------------- renderer

/// sizeof(fontInfo_t): 256 glyphs of 80 bytes, glyphScale, name[64]
pub const FONTINFO_SIZE: usize = 256 * 80 + 4 + 64;

/// RE_RegisterFont without FreeType: the paks' fonts/fontImage_<size>.dat
unsafe fn register_font(h: &mut Host, point_size: i32, font: *mut u8) {
    let size = if point_size <= 0 { 12 } else { point_size };
    let name = format!("fonts/fontImage_{size}.dat").into_bytes();
    if let Some(f) = mp(h).fonts.get(&lower(&name)) {
        std::ptr::copy_nonoverlapping(f.as_ptr(), font, f.len());
        return;
    }
    let data = read_file(&name);
    let Some(data) = data.filter(|d| d.len() == FONTINFO_SIZE) else {
        h.console.extend_from_slice(b"RE_RegisterFont: FreeType code not available\n");
        return;
    };
    std::ptr::copy_nonoverlapping(data.as_ptr(), font, FONTINFO_SIZE);
    // Q_strncpyz(font->name, name, 64)
    let np = font.add(256 * 80 + 4);
    std::ptr::write_bytes(np, 0, 64);
    std::ptr::copy_nonoverlapping(name.as_ptr(), np, name.len().min(63));
    for i in 0..255 {
        let g = font.add(i * 80);
        let sn = read_cstr(g.add(48));
        let sn = &sn[..sn.len().min(32)];
        let hd = h.register(2, sn, |n| shader_exists(n));
        *(g.add(44) as *mut i32) = hd;
    }
    mp(h).fonts.insert(lower(&name), std::slice::from_raw_parts(font, FONTINFO_SIZE).to_vec());
}

/// A file of the paks, whole.
pub unsafe fn read_file(name: &[u8]) -> Option<Vec<u8>> {
    let p = cstr(name);
    let mut buf: *mut c_void = std::ptr::null_mut();
    let len = qcommon::files::FS_ReadFile(p.as_ptr() as *const c_char, &mut buf);
    if len < 0 || buf.is_null() {
        return None;
    }
    let v = std::slice::from_raw_parts(buf as *const u8, len as usize).to_vec();
    qcommon::files::FS_FreeFile(buf);
    Some(v)
}

/// RE_ModelBounds: the first frame's bounds of a model's md3 (zero for a
/// model that is not an md3, or the default model)
unsafe fn model_bounds(h: &mut Host, handle: i32) -> ([f32; 3], [f32; 3]) {
    let name = h.handles.iter().find(|((k, _), &v)| *k == 0 && v == handle && v != 0).map(|((_, n), _)| n.clone());
    let Some(name) = name else { return ([0.0; 3], [0.0; 3]) };
    let Some(d) = read_file(&name) else { return ([0.0; 3], [0.0; 3]) };
    if d.len() < 108 || &d[0..4] != b"IDP3" {
        return ([0.0; 3], [0.0; 3]);
    }
    let rd = |o: usize| -> u32 { u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]) };
    let ofs = rd(92) as usize;
    if ofs + 24 > d.len() {
        return ([0.0; 3], [0.0; 3]);
    }
    let f = |k: usize| f32::from_bits(rd(ofs + 4 * k));
    ([f(0), f(1), f(2)], [f(3), f(4), f(5)])
}
