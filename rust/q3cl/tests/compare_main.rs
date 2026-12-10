//! cl_main.c, port against the C (q3ref-client, `ref_*`): the cd key check,
//! reliable commands, every connectionless packet (challenge, connect,
//! info, status, disconnect, echo, motd, print, server lists, unknown),
//! the master server list parser, server status requests, the ping list
//! (CL_GetPing .. CL_UpdateVisiblePings_f, CL_Ping_f), CL_CheckForResend
//! with the authorization request, rcon, connect, the server browser
//! commands, forwarding commands, timeouts and userinfo, configstrings,
//! the download list, CL_Disconnect, CL_RefPrintf and the demo names. Each
//! case puts the same generated state in both sides' cls/clc/cl/ping and
//! status lists, runs one side then the other (the shared state they read:
//! the tokenizer, cvars, the clock, rand, put back between them), and
//! compares the log (prints, packets sent), what the ui and cgame see of
//! the client (common::client_view) and what its next packets carry
//! (net_view); with `Q3H_STATE=1` also cls/clc/cl and the ping and status
//! lists byte for byte.
//!
//! Not exercised here (they need a file system, a renderer that starts, a
//! VM, the server or a demo file): demo recording/playback, CL_Init and
//! CL_Shutdown, CL_InitRef, CL_Frame, CL_MapLoading, CL_Vid_Restart_f,
//! CL_DownloadsComplete, CL_InitDownloads, CL_SendPureChecksums, the
//! sequenced packet path of CL_PacketEvent; nor CL_RequestMotd past the
//! name lookup (the shim resolves numeric addresses only), nor the C's
//! overflows (port-only checks).
#![allow(static_mut_refs, non_snake_case, clippy::missing_safety_doc)]

mod common;

use q3shared::cvar::CvarRef;
use std::ffi::{c_char, c_int, CString};
use std::mem::{size_of, zeroed};
use std::ptr::{addr_of, addr_of_mut, null, null_mut};

use common::*;
use proptest::prelude::*;
use q3cl::cl_main as pm;

extern "C" {
    static mut ref_cl: clientActive_t;
    static mut ref_clc: clientConnection_t;
    static mut ref_cls: clientStatic_t;
    static mut ref_cl_pinglist: [ping_t; MAX_PINGREQUESTS as usize];
    static mut ref_cl_serverStatusList: [serverStatus_t; MAX_SERVERSTATUSREQUESTS as usize];
    static mut ref_serverStatusCount: c_int;
    static mut ref_cl_motd: *mut cvar_t;
    static mut ref_rcon_client_password: *mut cvar_t;
    static mut ref_rconAddress: *mut cvar_t;
    static mut ref_cl_timeout: *mut cvar_t;
    static mut ref_cl_serverStatusResendTime: *mut cvar_t;
    static mut ref_cl_connectedToPureServer: c_int;

    fn ref_CL_CDKeyValidate(key: *const c_char, checksum: *const c_char) -> c_int;
    fn ref_CL_AddReliableCommand(cmd: *const c_char);
    fn ref_CL_ChangeReliableCommand();
    fn ref_CL_ConnectionlessPacket(from: netadr_t, msg: *mut msg_t);
    fn ref_CL_PacketEvent(from: netadr_t, msg: *mut msg_t);
    fn ref_CL_ServerStatus(addr: *mut c_char, out: *mut c_char, maxLen: c_int) -> c_int;
    fn ref_CL_ServerStatus_f();
    fn ref_CL_GetPing(n: c_int, buf: *mut c_char, buflen: c_int, pingtime: *mut c_int);
    fn ref_CL_GetPingInfo(n: c_int, buf: *mut c_char, buflen: c_int);
    fn ref_CL_ClearPing(n: c_int);
    fn ref_CL_GetPingQueueCount() -> c_int;
    fn ref_CL_GetFreePing() -> *mut ping_t;
    fn ref_CL_UpdateServerInfo(n: c_int);
    fn ref_CL_UpdateVisiblePings_f(source: c_int) -> c_int;
    fn ref_CL_Ping_f();
    fn ref_CL_CheckForResend();
    fn ref_CL_RequestAuthorization();
    fn ref_CL_RequestMotd();
    fn ref_CL_Rcon_f();
    fn ref_CL_Setenv_f();
    fn ref_CL_Connect_f();
    fn ref_CL_Reconnect_f();
    fn ref_CL_LocalServers_f();
    fn ref_CL_GlobalServers_f();
    fn ref_CL_ForwardCommandToServer(s: *const c_char);
    fn ref_CL_ForwardToServer_f();
    fn ref_CL_CheckTimeout();
    fn ref_CL_CheckUserinfo();
    fn ref_CL_Configstrings_f();
    fn ref_CL_Clientinfo_f();
    fn ref_CL_NextDownload();
    fn ref_CL_Disconnect(showMainMenu: c_int);
    fn ref_CL_DemoFilename(number: c_int, fileName: *mut c_char);
    fn ref_CL_InitServerInfo(server: *mut serverInfo_t, address: *mut serverAddress_t);
    fn ref_CL_ScaledMilliseconds() -> c_int;
    fn ref_CL_RefPrintf(level: c_int, fmt: *const c_char, ...);
    // cl_main_ref.c's accessors
    fn ref_CL_SetServerInfoByAddress(from: netadr_t, info: *const c_char, ping: c_int);


    // qcommon's (shared by both sides)
    fn Cmd_TokenizeString(text: *const c_char);
    fn MSG_Init(buf: *mut msg_t, data: *mut u8, length: c_int);
    static mut com_cl_running: *mut cvar_t;
    static mut com_sv_running: *mut cvar_t;
    static mut com_timescale: *mut cvar_t;
    static mut com_version: *mut cvar_t;
    static mut cl_paused: *mut cvar_t;
    static mut sv_paused: *mut cvar_t;
    static mut cvar_modifiedFlags: c_int;
    static mut showpackets: *mut cvar_t;
    // the shim's
    static mut cl_cdkey: [c_char; 34];

    fn srand(seed: u32);
    fn rand() -> c_int;
    fn getenv(name: *const c_char) -> *mut c_char;
}

fn cfg(cases: u32) -> ProptestConfig {
    ProptestConfig { cases, failure_persistence: None, ..ProptestConfig::default() }
}

// ---------------------------------------------------------------------------
// helpers

/// One side's cl_main state.
#[derive(Clone, Copy)]
struct Side {
    cls: *mut clientStatic_t,
    clc: *mut clientConnection_t,
    cl: *mut clientActive_t,
    ping: *mut ping_t,
    status: *mut serverStatus_t,
    status_count: *mut c_int,
}

unsafe fn port_side() -> Side {
    Side {
        cls: addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).cls),
        clc: addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).clc),
        cl: addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).cl),
        ping: addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).cl_pinglist) as *mut ping_t,
        status: addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).cl_serverStatusList) as *mut serverStatus_t,
        status_count: addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).serverStatusCount),
    }
}

unsafe fn ref_side() -> Side {
    Side {
        cls: addr_of_mut!(ref_cls),
        clc: addr_of_mut!(ref_clc),
        cl: addr_of_mut!(ref_cl),
        ping: addr_of_mut!(ref_cl_pinglist) as *mut ping_t,
        status: addr_of_mut!(ref_cl_serverStatusList) as *mut serverStatus_t,
        status_count: addr_of_mut!(ref_serverStatusCount),
    }
}

impl Side {
    unsafe fn cls(&self) -> &mut clientStatic_t {
        &mut *self.cls
    }
    unsafe fn clc(&self) -> &mut clientConnection_t {
        &mut *self.clc
    }
    unsafe fn cl(&self) -> &mut clientActive_t {
        &mut *self.cl
    }
    unsafe fn ping(&self, i: usize) -> &mut ping_t {
        &mut *self.ping.add(i)
    }
    unsafe fn status(&self, i: usize) -> &mut serverStatus_t {
        &mut *self.status.add(i)
    }
}

/// Applies the same setup to both sides.
unsafe fn both(f: impl Fn(&Side)) {
    f(&port_side());
    f(&ref_side());
}

unsafe fn cvar(name: &str, value: &str) -> *mut cvar_t {
    set_cvar(name, value);
    let n = CString::new(name).unwrap();
    let v = CString::new(value).unwrap();
    Cvar_Get(n.as_ptr(), v.as_ptr(), 0)
}

/// Zeroes both sides' state and points both sides' cvars at the (shared)
/// cvars.
unsafe fn reset() {
    both(|s| {
        std::ptr::write_bytes(s.cls, 0, 1);
        std::ptr::write_bytes(s.clc, 0, 1);
        std::ptr::write_bytes(s.cl, 0, 1);
        std::ptr::write_bytes(s.ping, 0, MAX_PINGREQUESTS as usize);
        std::ptr::write_bytes(s.status, 0, MAX_SERVERSTATUSREQUESTS as usize);
        *s.status_count = 0;
    });
    com_cl_running = cvar("cl_running", "0");
    com_sv_running = cvar("sv_running", "0");
    com_timescale = cvar("timescale", "1");
    com_version = cvar("version", "Q3 test");
    cl_paused = cvar("cl_paused", "0");
    sv_paused = cvar("sv_paused", "0");
    showpackets = cvar("showpackets", "0");
    let motd = cvar("cl_motd", "0");
    pm::cl_motd.set(CvarRef::from_ptr(motd));
    ref_cl_motd = motd;
    let pw = cvar("rconPassword", "");
    pm::rcon_client_password.set(CvarRef::from_ptr(pw));
    ref_rcon_client_password = pw;
    let ra = cvar("rconAddress", "");
    pm::rconAddress.set(CvarRef::from_ptr(ra));
    ref_rconAddress = ra;
    let to = cvar("cl_timeout", "200");
    pm::cl_timeout.set(CvarRef::from_ptr(to));
    ref_cl_timeout = to;
    let rs = cvar("cl_serverStatusResendTime", "750");
    pm::cl_serverStatusResendTime.set(CvarRef::from_ptr(rs));
    ref_cl_serverStatusResendTime = rs;
    q3ref_client::shim_lan_address = 1;
}

/// Runs the port then the oracle, with `shared` (the shared state they
/// read) put in before each; returns the two logs.
unsafe fn run(shared: impl Fn(), p: impl FnOnce(), o: impl FnOnce()) -> (String, String) {
    shared();
    take_log();
    p();
    let lp = take_log();
    shared();
    take_log();
    o();
    let lo = take_log();
    (lp, lo)
}

/// Compares the logs, what the ui and cgame see (common::client_view, with
/// the snapshots and usercmds when `with_cl`) and net_view; in state mode
/// both sides' state too (cl when `with_cl`).
unsafe fn compare(what: &str, logs: (String, String), with_cl: bool) {
    assert_eq!(logs.0, logs.1, "{what}: log");
    same_view(what, with_cl);
    same_net(what);
    if !state() {
        return;
    }
    assert_same(&format!("{what}: cls"), &*addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).cls), &*addr_of!(ref_cls));
    assert_same(&format!("{what}: clc"), &*addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).clc), &*addr_of!(ref_clc));
    if with_cl {
        assert_same(&format!("{what}: cl"), &*addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).cl), &*addr_of!(ref_cl));
    }
    assert_same(&format!("{what}: cl_pinglist"), &*addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).cl_pinglist), &*addr_of!(ref_cl_pinglist));
    assert_same(
        &format!("{what}: cl_serverStatusList"),
        &*addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).cl_serverStatusList),
        &*addr_of!(ref_cl_serverStatusList),
    );
    assert_eq!((*q3cl::cl_main::CLIENT.as_ptr()).serverStatusCount, ref_serverStatusCount, "{what}: serverStatusCount");
}

fn tokenize(s: &str) {
    let c = CString::new(s).unwrap();
    unsafe { Cmd_TokenizeString(c.as_ptr()) }
}

const IPS: [[u8; 4]; 3] = [[1, 2, 3, 4], [5, 6, 7, 8], [1, 2, 3, 5]];

/// One of six NA_IP addresses (3 hosts, ports 27960/27961).
fn adr(k: usize) -> netadr_t {
    let mut a: netadr_t = unsafe { zeroed() };
    a.type_ = NA_IP;
    a.ip = IPS[k % 3];
    a.port = (27960u16 + ((k / 3) % 2) as u16).to_be();
    a
}

fn adr_string(k: usize) -> String {
    let a = adr(k);
    format!("{}.{}.{}.{}:{}", a.ip[0], a.ip[1], a.ip[2], a.ip[3], u16::from_be(a.port))
}

/// A message buffer holding `bytes` (MAX_MSGLEN, zeroes past them).
struct Msg {
    buf: Vec<u8>,
    msg: msg_t,
}

impl Msg {
    fn new(bytes: &[u8]) -> Msg {
        let mut buf = vec![0u8; MAX_MSGLEN as usize];
        buf[..bytes.len()].copy_from_slice(bytes);
        let mut msg: msg_t = unsafe { zeroed() };
        unsafe { MSG_Init(&mut msg, buf.as_mut_ptr(), MAX_MSGLEN) };
        msg.cursize = bytes.len() as c_int;
        Msg { buf, msg }
    }
    fn ptr(&mut self) -> *mut msg_t {
        self.msg.data = self.buf.as_mut_ptr();
        &mut self.msg
    }
}

fn oob(body: &[u8]) -> Vec<u8> {
    let mut v = vec![0xffu8; 4];
    v.extend_from_slice(body);
    v
}

fn info_string(pairs: &[(&str, String)]) -> String {
    pairs.iter().map(|(k, v)| format!("\\{k}\\{v}")).collect()
}

fn cbuf(s: &str, size: usize) -> Vec<c_char> {
    let mut v = vec![0 as c_char; size];
    for (i, b) in s.bytes().take(size - 1).enumerate() {
        v[i] = b as c_char;
    }
    v
}

unsafe fn set_str(dst: &mut [c_char], s: &str) {
    dst.fill(0);
    for (i, b) in s.bytes().take(dst.len() - 1).enumerate() {
        dst[i] = b as c_char;
    }
}

/// A short printable string without the characters that the tokenizer or
/// info strings treat specially.
fn word() -> impl Strategy<Value = String> {
    "[a-zA-Z0-9_.]{1,10}"
}

// ---------------------------------------------------------------------------
// CL_CDKeyValidate

fn key_sum(key: &str) -> String {
    let mut sum = 0u8;
    for b in key.bytes() {
        sum = sum.wrapping_add(b.to_ascii_uppercase());
    }
    format!("{sum:02x}")
}

proptest! {
    #![proptest_config(cfg(512))]
    #[test]
    fn cdkey_validate(
        key in "[2378ABCDGHJLPRSTWabcdghjlprstw0x -]{14,18}",
        chk in prop::option::of("[0-9a-fA-Fxz]{1,3}"),
        right in any::<bool>(),
        upper in any::<bool>(),
    ) {
        let _g = setup();
        let chk = if right && chk.is_some() {
            let s = key_sum(&key);
            Some(if upper { s.to_uppercase() } else { s })
        } else {
            chk
        };
        let k = CString::new(key).unwrap();
        let c = chk.map(|c| CString::new(c).unwrap());
        let cp = c.as_ref().map_or(null(), |c| c.as_ptr());
        unsafe {
            let p = pm::CL_CDKeyValidate(k.as_ptr(), cp);
            let o = ref_CL_CDKeyValidate(k.as_ptr(), cp);
            prop_assert_eq!(p, o);
        }
    }
}

// ---------------------------------------------------------------------------
// CL_AddReliableCommand, CL_ChangeReliableCommand

proptest! {
    #![proptest_config(cfg(128))]
    #[test]
    fn reliable_commands(
        seq in -5i32..300,
        gap in 0i32..=60,
        cmds in prop::collection::vec(prop_oneof!["[ -~]{0,40}", "[a-z]{1020,1030}"], 1..5),
        change in any::<bool>(),
        seed in any::<u32>(),
    ) {
        let _g = setup();
        unsafe {
            reset();
            both(|s| {
                s.clc().reliableSequence = seq;
                s.clc().reliableAcknowledge = seq - gap;
            });
            let cs: Vec<CString> = cmds.iter().map(|c| CString::new(c.as_str()).unwrap()).collect();
            let logs = run(
                || srand(seed),
                || {
                    for c in &cs {
                        pm::CL_AddReliableCommand(c.as_ptr());
                    }
                    if change {
                        pm::CL_ChangeReliableCommand(pm::CLIENT.get());
                    }
                },
                || {
                    for c in &cs {
                        ref_CL_AddReliableCommand(c.as_ptr());
                    }
                    if change {
                        ref_CL_ChangeReliableCommand();
                    }
                },
            );
            compare("reliable", logs, false);
            // both took the same number of rand() calls
            srand(seed);
            if change {
                pm::CL_ChangeReliableCommand(pm::CLIENT.get());
            }
            let p = rand();
            srand(seed);
            if change {
                ref_CL_ChangeReliableCommand();
            }
            let o = rand();
            prop_assert_eq!(p, o);
        }
    }
}

// ---------------------------------------------------------------------------
// CL_ConnectionlessPacket (and CL_PacketEvent's connectionless path)

const COMMANDS: [&str; 12] = [
    "challengeResponse",
    "connectResponse",
    "infoResponse",
    "statusResponse",
    "disconnect",
    "echo",
    "keyAuthorize",
    "motd",
    "print",
    "getserversResponse",
    "whatever",
    "INFORESPONSE",
];

#[derive(Debug, Clone)]
struct PacketCase {
    cmd: usize,
    state: u32,
    from: usize,
    server: usize,
    remote: usize,
    realtime: i32,
    last: i32,
    arg: String,
    tail: String,
    proto: i32,
    hostname: String,
    players: Vec<(i32, i32, String)>,
    right_challenge: bool,
    via_event: bool,
}

fn packet_case() -> impl Strategy<Value = PacketCase> {
    (
        (0usize..COMMANDS.len(), 0u32..10, 0usize..6, 0usize..6, 0usize..6, -5000i32..10000, -5000i32..10000),
        (
            word(),
            "[ -~]{0,60}",
            prop_oneof![Just(68), Just(67)],
            "[a-zA-Z ]{0,40}",
            prop::collection::vec((-5i32..100, 0i32..999, word()), 0..4),
            any::<bool>(),
            any::<bool>(),
        ),
    )
        .prop_map(|((cmd, state, from, server, remote, realtime, last), (arg, tail, proto, hostname, players, right, ev))| {
            PacketCase {
                cmd,
                state,
                from,
                server,
                remote,
                realtime,
                last,
                arg,
                tail,
                proto,
                hostname,
                players,
                right_challenge: right,
                via_event: ev,
            }
        })
}

fn packet_bytes(c: &PacketCase) -> Vec<u8> {
    let cmd = COMMANDS[c.cmd];
    let mut body: Vec<u8> = Vec::new();
    match cmd {
        "challengeResponse" => body.extend_from_slice(format!("{cmd} {}", c.realtime).as_bytes()),
        "infoResponse" | "INFORESPONSE" => {
            body.extend_from_slice(format!("{cmd}\n").as_bytes());
            let info = info_string(&[
                ("protocol", c.proto.to_string()),
                ("hostname", c.hostname.clone()),
                ("mapname", c.arg.clone()),
                ("clients", c.players.len().to_string()),
                ("sv_maxclients", "8".into()),
                ("gametype", "3".into()),
            ]);
            body.extend_from_slice(info.as_bytes());
            body.push(0);
            body.extend_from_slice(c.tail.as_bytes());
            body.push(0);
        }
        "statusResponse" => {
            body.extend_from_slice(format!("{cmd}\n").as_bytes());
            body.extend_from_slice(info_string(&[("sv_hostname", c.hostname.clone()), ("g_gametype", c.arg.clone())]).as_bytes());
            body.push(b'\n');
            for (score, ping, name) in &c.players {
                body.extend_from_slice(format!("{score} {ping} \"{name}\"\n").as_bytes());
            }
        }
        "echo" => body.extend_from_slice(format!("{cmd} {}", c.arg).as_bytes()),
        "motd" => {
            let ch = if c.right_challenge { "777" } else { "778" };
            body.extend_from_slice(format!("{cmd} \"\\challenge\\{ch}\\motd\\{}\"", c.arg).as_bytes());
        }
        "print" => {
            body.extend_from_slice(format!("{cmd}\n").as_bytes());
            body.extend_from_slice(c.tail.as_bytes());
            body.push(0);
        }
        "getserversResponse" => {
            body.extend_from_slice(cmd.as_bytes());
            for (k, (score, ping, _)) in c.players.iter().enumerate() {
                body.push(b'\\');
                body.extend_from_slice(&IPS[k % 3]);
                body.extend_from_slice(&[(*score as u8), (*ping as u8)]);
            }
            body.extend_from_slice(b"\\EOT");
        }
        _ => body.extend_from_slice(format!("{cmd} {}", c.arg).as_bytes()),
    }
    oob(&body)
}

proptest! {
    #![proptest_config(cfg(256))]
    #[test]
    fn connectionless_packets(c in packet_case()) {
        let _g = setup();
        unsafe {
            reset();
            let bytes = packet_bytes(&c);
            both(|s| {
                s.cls().state = c.state;
                s.cls().realtime = c.realtime;
                s.cls().pingUpdateSource = (c.cmd % 4) as c_int;
                s.cls().updateServer = adr(c.server);
                set_str(&mut s.cls().updateChallenge, "777");
                s.clc().serverAddress = adr(c.server);
                s.clc().netchan.remoteAddress = adr(c.remote);
                s.clc().lastPacketTime = c.last;
                // a few local servers, one of them maybe the sender
                for k in 0..(c.remote % 4) {
                    s.cls().localServers[k].adr = adr((c.server + k) % 6);
                }
                s.cls().numlocalservers = (c.remote % 4) as c_int;
                // pings waiting for answers
                for k in 0..3 {
                    let p = s.ping(k * 7);
                    p.adr = adr((c.remote + k) % 6);
                    p.start = c.last + k as i32;
                    p.time = if k == 1 { 40 } else { 0 };
                }
                // a status request from the sender, or not
                let st = s.status(c.server % 16);
                st.address = adr(c.from + (c.cmd % 2) * (c.server % 2));
                st.print = c.right_challenge as qboolean;
                st.pending = qtrue;
            });
            let from = adr(c.from);
            let mut mp = Msg::new(&bytes);
            let mut mo = Msg::new(&bytes);
            let logs = run(
                || {
                    set_msec(c.realtime.wrapping_add(17));
                    set_cvar("net_qport", "1234");
                },
                || {
                    if c.via_event {
                        pm::CL_PacketEvent(from, mp.ptr())
                    } else {
                        pm::CL_ConnectionlessPacket(from, &mut *mp.ptr())
                    }
                },
                || {
                    if c.via_event {
                        ref_CL_PacketEvent(from, mo.ptr())
                    } else {
                        ref_CL_ConnectionlessPacket(from, mo.ptr())
                    }
                },
            );
            compare(COMMANDS[c.cmd], logs, false);
        }
    }
}

// ---------------------------------------------------------------------------
// CL_PacketEvent: the paths before the netchan

proptest! {
    #![proptest_config(cfg(128))]
    #[test]
    fn packet_event(
        bytes in prop::collection::vec(any::<u8>(), 0..10),
        state in 0u32..10,
        from in 0usize..6,
        realtime in any::<i32>(),
    ) {
        let _g = setup();
        unsafe {
            reset();
            // a sequenced packet would go to the netchan: not from the
            // server here
            let remote = (from + 1) % 6;
            let mut bytes = bytes;
            if bytes.len() >= 4 && bytes[..4] == [0xff; 4] {
                bytes[0] = 0;
            }
            both(|s| {
                s.cls().state = state;
                s.cls().realtime = realtime;
                s.clc().netchan.remoteAddress = adr(remote);
            });
            let mut mp = Msg::new(&bytes);
            let mut mo = Msg::new(&bytes);
            let logs = run(
                || {},
                || pm::CL_PacketEvent(adr(from), mp.ptr()),
                || ref_CL_PacketEvent(adr(from), mo.ptr()),
            );
            compare("CL_PacketEvent", logs, false);
        }
    }
}

// ---------------------------------------------------------------------------
// CL_ServersResponsePacket (through CL_ConnectionlessPacket)

#[derive(Debug, Clone)]
struct ServerEntry {
    ip: [u8; 4],
    port: u16,
    sep: u8,
}

fn server_entry() -> impl Strategy<Value = ServerEntry> {
    (any::<[u8; 4]>(), any::<u16>(), prop_oneof![8 => Just(b'\\'), 1 => any::<u8>()])
        .prop_map(|(ip, port, sep)| ServerEntry { ip, port, sep })
}

proptest! {
    #![proptest_config(cfg(256))]
    #[test]
    fn servers_response(
        entries in prop::collection::vec(server_entry(), 0..300),
        junk in prop::collection::vec(any::<u8>(), 0..8),
        eot in any::<bool>(),
        cut in 0usize..8,
        master in 0i32..3,
        nglobal in prop_oneof![Just(-1), Just(0), Just(5), Just(4000), Just(4090), Just(4096)],
        // (more than 4096 - 256 overruns globalServerAddresses in the C:
        // servers_response_address_overflow)
        naddr in prop_oneof![Just(0), Just(3), Just(3000), Just(3840), Just(4096)],
        nmplayer in prop_oneof![Just(-1), Just(0), Just(5), Just(120), Just(128)],
    ) {
        let _g = setup();
        unsafe {
            reset();
            let mut body = b"getserversResponse".to_vec();
            body.extend_from_slice(&junk);
            for e in &entries {
                body.push(b'\\');
                body.extend_from_slice(&e.ip);
                body.extend_from_slice(&e.port.to_be_bytes());
                if e.sep != b'\\' {
                    body.push(e.sep);
                }
            }
            if eot {
                body.extend_from_slice(b"\\EOT\0\0\0");
            }
            let n = body.len().saturating_sub(cut);
            body.truncate(n.max(18));
            let bytes = oob(&body);
            both(|s| {
                s.cls().masterNum = master;
                s.cls().numglobalservers = nglobal;
                s.cls().numGlobalServerAddresses = naddr;
                s.cls().nummplayerservers = nmplayer;
                s.cls().globalServers[3].punkbuster = 9;
                s.cls().globalServers[3].visible = qtrue;
            });
            let mut mp = Msg::new(&bytes);
            let mut mo = Msg::new(&bytes);
            let logs = run(
                || {},
                || pm::CL_ConnectionlessPacket(adr(0), &mut *mp.ptr()),
                || ref_CL_ConnectionlessPacket(adr(0), mo.ptr()),
            );
            compare("CL_ServersResponsePacket", logs, false);
        }
    }
}

/// The C checks globalServerAddresses' bound once, before storing a whole
/// packet's addresses: the port stops at the array's end.
#[test]
fn servers_response_address_overflow() {
    let _g = setup();
    unsafe {
        reset();
        let mut body = b"getserversResponse".to_vec();
        for k in 0..256u32 {
            body.push(b'\\');
            body.extend_from_slice(&[10, 0, (k >> 8) as u8, k as u8, 0x6d, 0x38]);
        }
        body.extend_from_slice(b"\\EOT");
        (*q3cl::cl_main::CLIENT.as_ptr()).cls.masterNum = 0;
        (*q3cl::cl_main::CLIENT.as_ptr()).cls.numglobalservers = MAX_GLOBAL_SERVERS;
        (*q3cl::cl_main::CLIENT.as_ptr()).cls.numGlobalServerAddresses = MAX_GLOBAL_SERVERS - 6;
        (*q3cl::cl_main::CLIENT.as_ptr()).cls.numfavoriteservers = 77;
        let mut m = Msg::new(&oob(&body));
        take_log();
        pm::CL_ConnectionlessPacket(adr(0), &mut *m.ptr());
        let log = take_log();
        assert_eq!((*q3cl::cl_main::CLIENT.as_ptr()).cls.numGlobalServerAddresses, MAX_GLOBAL_SERVERS);
        assert_eq!((*q3cl::cl_main::CLIENT.as_ptr()).cls.numfavoriteservers, 77);
        assert_eq!((*q3cl::cl_main::CLIENT.as_ptr()).cls.globalServerAddresses[MAX_GLOBAL_SERVERS as usize - 1].ip, [10, 0, 0, 5]);
        assert!(log.ends_with("256 servers parsed (total 8192)\n"), "{log}");
    }
}

// ---------------------------------------------------------------------------
// CL_ServerStatus, CL_ServerStatus_f (and so CL_GetServerStatus)

#[derive(Debug, Clone)]
struct StatusSlot {
    addr: Option<usize>,
    pending: bool,
    print: bool,
    retrieved: bool,
    start: i32,
    text: String,
}

fn status_slot() -> impl Strategy<Value = StatusSlot> {
    (prop::option::of(0usize..6), any::<bool>(), any::<bool>(), any::<bool>(), -2000i32..2000, "[a-z\\\\]{0,30}")
        .prop_map(|(addr, pending, print, retrieved, start, text)| StatusSlot { addr, pending, print, retrieved, start, text })
}

proptest! {
    #![proptest_config(cfg(256))]
    #[test]
    fn server_status(
        slots in prop::collection::vec(status_slot(), 16),
        target in prop_oneof![Just(None), (0usize..6).prop_map(Some), Just(Some(99))],
        with_out in any::<bool>(),
        maxlen in 1i32..40,
        msec in -1000i32..3000,
        count in any::<i32>(),
        command in any::<bool>(),
        state in 0u32..10,
        demo in any::<bool>(),
        fresh in prop::bool::weighted(0.25),
    ) {
        let _g = setup();
        unsafe {
            reset();
            both(|s| {
                for (i, sl) in slots.iter().enumerate() {
                    let st = s.status(i);
                    // fresh: no address, nothing retrieved and start times
                    // that tie, for CL_GetServerStatus's oldest-slot search
                    if let Some(a) = sl.addr.filter(|_| !fresh) {
                        st.address = adr(a);
                    }
                    st.pending = sl.pending as qboolean;
                    st.print = sl.print as qboolean;
                    st.retrieved = (sl.retrieved && !fresh) as qboolean;
                    st.startTime = if fresh { sl.start.rem_euclid(3) } else { sl.start };
                    set_str(&mut st.string, &sl.text);
                }
                *s.status_count = count;
                s.cls().state = state;
                s.clc().demoplaying = demo as qboolean;
                set_str(&mut s.cls().servername, "5.6.7.8:27961");
            });
            let addr = target.map(|t| if t == 99 { CString::new("no such host").unwrap() } else { CString::new(adr_string(t)).unwrap() });
            let ap = addr.as_ref().map_or(null_mut(), |a| a.as_ptr() as *mut c_char);
            let mut outp = vec![0 as c_char; 64];
            let mut outo = vec![0 as c_char; 64];
            let mut rp = 0;
            let mut ro = 0;
            let logs = run(
                || {
                    set_msec(msec);
                    match &target {
                        Some(t) if *t != 99 => tokenize(&format!("serverstatus {}", adr_string(*t))),
                        _ => tokenize("serverstatus"),
                    }
                },
                || {
                    if command {
                        pm::CL_ServerStatus_f();
                    } else {
                        rp = pm::CL_ServerStatus(ap, if with_out { outp.as_mut_ptr() } else { null_mut() }, maxlen);
                    }
                },
                || {
                    if command {
                        ref_CL_ServerStatus_f();
                    } else {
                        ro = ref_CL_ServerStatus(ap, if with_out { outo.as_mut_ptr() } else { null_mut() }, maxlen);
                    }
                },
            );
            compare("CL_ServerStatus", logs, false);
            prop_assert_eq!(rp, ro);
            prop_assert_eq!(outp, outo);
        }
    }
}

// ---------------------------------------------------------------------------
// the ping list

#[derive(Debug, Clone)]
enum PingOp {
    GetPing(i32),
    GetPingInfo(i32, i32),
    Clear(i32),
    Count,
    Free,
    UpdateServerInfo(i32),
    Visible(i32),
    Ping(Option<usize>),
    Advance(i32),
}

fn ping_op() -> impl Strategy<Value = PingOp> {
    // (buflen 0 with a used slot is Q_strncpyz's Com_Error)
    prop_oneof![
        1 => (-2i32..34).prop_map(PingOp::GetPing),
        1 => ((-2i32..34), (1i32..40)).prop_map(|(n, l)| PingOp::GetPingInfo(n, l)),
        1 => (-2i32..34).prop_map(PingOp::Clear),
        1 => Just(PingOp::Count),
        1 => Just(PingOp::Free),
        1 => (-2i32..34).prop_map(PingOp::UpdateServerInfo),
        3 => (-1i32..5).prop_map(PingOp::Visible),
        1 => prop::option::of(0usize..6).prop_map(PingOp::Ping),
        1 => (0i32..1500).prop_map(PingOp::Advance),
    ]
}

#[derive(Debug, Clone)]
struct ServerSlot {
    adr: usize,
    visible: bool,
    ping: i32,
}

fn server_slot() -> impl Strategy<Value = ServerSlot> {
    (0usize..6, any::<bool>(), prop_oneof![Just(-1), Just(0), Just(30)])
        .prop_map(|(adr, visible, ping)| ServerSlot { adr, visible, ping })
}

#[derive(Debug, Clone)]
struct PingSlot {
    adr: Option<usize>,
    start: i32,
    time: i32,
    info: String,
}

fn ping_slot() -> impl Strategy<Value = PingSlot> {
    (prop::option::of(0usize..6), -1000i32..1000, prop_oneof![Just(0), 1i32..1000], "[a-z0-9\\\\]{0,20}")
        .prop_map(|(adr, start, time, info)| PingSlot { adr, start, time, info })
}

proptest! {
    #![proptest_config(cfg(256))]
    #[test]
    fn pings(
        pings in prop::collection::vec(ping_slot(), 32),
        lists in prop::collection::vec(prop::collection::vec(server_slot(), 0..8), 4),
        naddr in 0i32..4,
        realtime in -1000i32..2000,
        maxping in prop_oneof![Just("0"), Just("150"), Just("800")],
        ops in prop::collection::vec(ping_op(), 1..12),
    ) {
        let _g = setup();
        unsafe {
            reset();
            set_cvar("cl_maxPing", maxping);
            both(|s| {
                for (i, p) in pings.iter().enumerate() {
                    let q = s.ping(i);
                    if let Some(a) = p.adr {
                        q.adr = adr(a);
                    }
                    q.start = p.start;
                    q.time = p.time;
                    set_str(&mut q.info, &p.info);
                }
                let cls = s.cls();
                cls.realtime = realtime;
                for (l, list) in lists.iter().enumerate() {
                    let arr: &mut [serverInfo_t] = match l {
                        0 => &mut cls.localServers,
                        1 => &mut cls.mplayerServers,
                        2 => &mut cls.globalServers,
                        _ => &mut cls.favoriteServers,
                    };
                    for (i, sv) in list.iter().enumerate() {
                        arr[i].adr = adr(sv.adr);
                        arr[i].visible = sv.visible as qboolean;
                        arr[i].ping = sv.ping;
                    }
                }
                cls.numlocalservers = lists[0].len() as c_int;
                cls.nummplayerservers = lists[1].len() as c_int;
                cls.numglobalservers = lists[2].len() as c_int;
                cls.numfavoriteservers = lists[3].len() as c_int;
                cls.numGlobalServerAddresses = naddr;
                for k in 0..naddr as usize {
                    cls.globalServerAddresses[k].ip = IPS[k % 3];
                    cls.globalServerAddresses[k].port = (27000 + k as u16).to_be();
                }
            });
            for (step, op) in ops.iter().enumerate() {
                let mut bp = vec![0 as c_char; 64];
                let mut bo = vec![0 as c_char; 64];
                let (mut tp, mut to) = (-7, -7);
                let (mut rp, mut ro) = (0isize, 0isize);
                let logs = run(
                    || {
                        if let PingOp::Ping(a) = op {
                            match a {
                                Some(a) => tokenize(&format!("ping {}", adr_string(*a))),
                                None => tokenize("ping"),
                            }
                        }
                    },
                    || match *op {
                        PingOp::GetPing(n) => pm::CL_GetPing(n, bp.as_mut_ptr(), 64, &mut tp),
                        PingOp::GetPingInfo(n, l) => pm::CL_GetPingInfo(n, bp.as_mut_ptr(), l),
                        PingOp::Clear(n) => pm::CL_ClearPing(n),
                        PingOp::Count => rp = pm::CL_GetPingQueueCount() as isize,
                        PingOp::Free => {
                            rp = (pm::CL_GetFreePing() as isize - addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).cl_pinglist) as isize)
                                / size_of::<ping_t>() as isize
                        }
                        PingOp::UpdateServerInfo(n) => pm::CL_UpdateServerInfo(pm::CLIENT.get(), n),
                        PingOp::Visible(src) => rp = pm::CL_UpdateVisiblePings_f(src) as isize,
                        PingOp::Ping(_) => pm::CL_Ping_f(),
                        PingOp::Advance(ms) => (*q3cl::cl_main::CLIENT.as_ptr()).cls.realtime += ms,
                    },
                    || match *op {
                        PingOp::GetPing(n) => ref_CL_GetPing(n, bo.as_mut_ptr(), 64, &mut to),
                        PingOp::GetPingInfo(n, l) => ref_CL_GetPingInfo(n, bo.as_mut_ptr(), l),
                        PingOp::Clear(n) => ref_CL_ClearPing(n),
                        PingOp::Count => ro = ref_CL_GetPingQueueCount() as isize,
                        PingOp::Free => {
                            ro = (ref_CL_GetFreePing() as isize - addr_of!(ref_cl_pinglist) as isize)
                                / size_of::<ping_t>() as isize
                        }
                        PingOp::UpdateServerInfo(n) => ref_CL_UpdateServerInfo(n),
                        PingOp::Visible(src) => ro = ref_CL_UpdateVisiblePings_f(src) as isize,
                        PingOp::Ping(_) => ref_CL_Ping_f(),
                        PingOp::Advance(ms) => ref_cls.realtime += ms,
                    },
                );
                let what = format!("step {step} {op:?}");
                compare(&what, logs, false);
                prop_assert_eq!(&bp, &bo, "{}: buffer", what);
                prop_assert_eq!(tp, to, "{}: pingtime", what);
                prop_assert_eq!(rp, ro, "{}: return", what);
            }
        }
    }
}

// CL_SetServerInfoByAddress (static, through the accessor) and
// CL_InitServerInfo
proptest! {
    #![proptest_config(cfg(128))]
    #[test]
    fn server_info(
        from in 0usize..6,
        slots in prop::collection::vec((0usize..4, 0usize..8, 0usize..6), 0..12),
        info in prop::option::of(prop::collection::vec((prop_oneof![
            Just("clients"), Just("hostname"), Just("mapname"), Just("sv_maxclients"), Just("game"),
            Just("gametype"), Just("nettype"), Just("minping"), Just("maxping"), Just("punkbuster"), Just("x"),
        ], "[a-zA-Z0-9 -]{0,40}"), 0..8)),
        ping in any::<i32>(),
        ip in any::<[u8; 4]>(),
        port in any::<u16>(),
    ) {
        let _g = setup();
        unsafe {
            reset();
            both(|s| {
                let cls = s.cls();
                for &(l, i, a) in &slots {
                    let arr: &mut [serverInfo_t] = match l {
                        0 => &mut cls.localServers,
                        1 => &mut cls.mplayerServers,
                        2 => &mut cls.globalServers,
                        _ => &mut cls.favoriteServers,
                    };
                    arr[i].adr = adr(a);
                    arr[i].punkbuster = 3;
                }
            });
            let text = info.map(|pairs| {
                let p: Vec<(&str, String)> = pairs.iter().map(|(k, v)| (*k, v.clone())).collect();
                CString::new(info_string(&p)).unwrap()
            });
            let tp = text.as_ref().map_or(null(), |t| t.as_ptr());
            let logs = run(
                || {},
                || pm::CL_SetServerInfoByAddress(adr(from), tp, ping),
                || ref_CL_SetServerInfoByAddress(adr(from), tp, ping),
            );
            compare("CL_SetServerInfoByAddress", logs, false);

            let mut sa = serverAddress_t { ip, port };
            let mut p: serverInfo_t = zeroed();
            let mut o: serverInfo_t = zeroed();
            p.visible = qtrue;
            p.punkbuster = 5;
            set_str(&mut p.hostName, "old");
            o.visible = qtrue;
            o.punkbuster = 5;
            set_str(&mut o.hostName, "old");
            pm::CL_InitServerInfo(&mut p, &mut sa);
            ref_CL_InitServerInfo(&mut o, &mut sa);
            assert_same("CL_InitServerInfo", &p, &o);
        }
    }
}

// ---------------------------------------------------------------------------
// CL_CheckForResend (and CL_RequestAuthorization)

proptest! {
    #![proptest_config(cfg(256))]
    #[test]
    fn check_for_resend(
        state in 0u32..10,
        demo in any::<bool>(),
        realtime in any::<i32>(),
        connect_time in prop_oneof![Just(-99999), -5000i32..5000],
        challenge in any::<i32>(),
        name in "[a-zA-Z0-9 ]{0,60}",
        qport in prop_oneof![Just("1234"), Just("-7"), Just("65.9"), Just("1e12")],
        lan in any::<bool>(),
        auth in prop::option::of(0usize..6),
        cdkey in "[a-zA-Z0-9 -]{0,33}",
        restrict in any::<bool>(),
        flags in any::<i32>(),
    ) {
        let _g = setup();
        unsafe {
            reset();
            {
                let n = CString::new(name.as_str()).unwrap();
                Cvar_Get(c"name".as_ptr(), n.as_ptr(), CVAR_USERINFO);
                Cvar_Set(c"name".as_ptr(), n.as_ptr());
            }
            both(|s| {
                s.cls().state = state;
                s.cls().realtime = realtime;
                s.clc().demoplaying = demo as qboolean;
                s.clc().connectTime = connect_time;
                s.clc().challenge = challenge;
                s.clc().serverAddress = adr(1);
                if let Some(a) = auth {
                    s.cls().authorizeServer = adr(a);
                }
            });
            let mut fp = 0;
            let logs = run(
                || {
                    set_cvar("net_qport", qport);
                    set_cvar("fs_restrict", if restrict { "1" } else { "0" });
                    q3ref_client::shim_lan_address = lan as c_int;
                    let k = cbuf(&cdkey, 34);
                    for (i, b) in k.iter().enumerate() {
                        cl_cdkey[i] = *b;
                    }
                    cvar_modifiedFlags = flags;
                },
                || {
                    pm::CL_CheckForResend();
                    fp = cvar_modifiedFlags;
                },
                || ref_CL_CheckForResend(),
            );
            compare("CL_CheckForResend", logs, false);
            prop_assert_eq!(fp, cvar_modifiedFlags);
        }
    }
}

proptest! {
    #![proptest_config(cfg(128))]
    #[test]
    fn request_authorization_and_motd(
        auth in prop::option::of((0usize..6, any::<bool>())),
        // the long ones reach CL_RequestAuthorization's 32-character cut
        cdkey in prop_oneof!["[a-zA-Z0-9 -]{0,33}", "[a-zA-Z0-9]{31,33}"],
        restrict in any::<bool>(),
        anonymous in any::<bool>(),
        motd in any::<bool>(),
    ) {
        let _g = setup();
        unsafe {
            reset();
            set_cvar("cl_motd", if motd { "1" } else { "0" });
            both(|s| {
                if let Some((a, bad)) = auth {
                    s.cls().authorizeServer = adr(a);
                    if bad {
                        s.cls().authorizeServer.type_ = NA_BAD;
                    }
                }
            });
            let logs = run(
                || {
                    set_cvar("fs_restrict", if restrict { "1" } else { "0" });
                    set_cvar("cl_anonymous", if anonymous { "1" } else { "0" });
                    let k = cbuf(&cdkey, 34);
                    for (i, b) in k.iter().enumerate() {
                        cl_cdkey[i] = *b;
                    }
                },
                || {
                    pm::CL_RequestAuthorization();
                    pm::CL_RequestMotd();
                },
                || {
                    ref_CL_RequestAuthorization();
                    ref_CL_RequestMotd();
                },
            );
            compare("CL_RequestAuthorization", logs, false);
        }
    }
}

/// The C overruns its buffer for a userinfo over 1013 characters: the port
/// sends the first 1013.
#[test]
fn check_for_resend_long_userinfo() {
    let _g = setup();
    unsafe {
        reset();
        let long = "x".repeat(1000);
        let n = CString::new(long).unwrap();
        Cvar_Get(c"name".as_ptr(), n.as_ptr(), CVAR_USERINFO);
        Cvar_Set(c"name".as_ptr(), n.as_ptr());
        Cvar_Get(c"zlong".as_ptr(), c"yyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyy".as_ptr(), CVAR_USERINFO);
        (*q3cl::cl_main::CLIENT.as_ptr()).cls.state = CA_CHALLENGING;
        (*q3cl::cl_main::CLIENT.as_ptr()).cls.realtime = 100000;
        (*q3cl::cl_main::CLIENT.as_ptr()).clc.serverAddress = adr(0);
        take_log();
        pm::CL_CheckForResend();
        let log = take_log();
        assert!(log.contains("[packet "), "{log}");
        // the packet: 4 bytes of -1, then at most 1023 bytes of data
        let len: i32 = log.split("[packet ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
        assert!(len <= 4 + 1023, "{log}");
        set_cvar("name", "UnnamedPlayer");
        set_cvar("zlong", "");
    }
}

// ---------------------------------------------------------------------------
// rcon

proptest! {
    #![proptest_config(cfg(256))]
    #[test]
    fn rcon(
        password in "[a-zA-Z0-9]{0,20}",
        args in "[a-z0-9 ]{0,60}",
        bare in any::<bool>(),
        state in 0u32..10,
        remote in 0usize..6,
        // ":0" leaves NET_StringToAdr's port 0, for CL_Rcon_f's default
        address in prop_oneof![Just(String::new()), Just("1.2.3.4".to_string()), Just("5.6.7.8:27961".to_string()), Just("1.2.3.4:0".to_string()), Just("no such host".to_string())],
    ) {
        let _g = setup();
        unsafe {
            reset();
            set_cvar("rconPassword", &password);
            set_cvar("rconAddress", &address);
            both(|s| {
                s.cls().state = state;
                s.clc().netchan.remoteAddress = adr(remote);
            });
            let line = if bare { "rcon".to_string() } else { format!("rcon {args}") };
            let logs = run(|| tokenize(&line), || pm::CL_Rcon_f(), || ref_CL_Rcon_f());
            compare("CL_Rcon_f", logs, false);
        }
    }
}

/// The C overruns its 1024-byte message for a long password: the port
/// sends 1023 characters and the terminator.
#[test]
fn rcon_long_password() {
    let _g = setup();
    unsafe {
        reset();
        set_cvar("rconPassword", &"p".repeat(1500));
        set_cvar("rconAddress", "1.2.3.4");
        tokenize("rcon status");
        take_log();
        pm::CL_Rcon_f();
        let log = take_log();
        assert!(log.starts_with("[packet 1024 to "), "{log}");
        set_cvar("rconPassword", "");
    }
}

// ---------------------------------------------------------------------------
// setenv

#[test]
fn setenv() {
    let _g = setup();
    unsafe {
        reset();
        for line in ["setenv", "setenv HOME", "setenv Q3CL_SURELY_NOT_SET_ANYWHERE"] {
            let logs = run(|| tokenize(line), || pm::CL_Setenv_f(), || ref_CL_Setenv_f());
            compare(line, logs, false);
        }
        // the port's own setting (the C's leaves the environment pointing
        // into a dead stack frame: not compared)
        tokenize("setenv Q3CL_MAIN_TEST a b");
        pm::CL_Setenv_f();
        let v = getenv(c"Q3CL_MAIN_TEST".as_ptr());
        assert_eq!(cstr(v), "a b ");
        tokenize(&format!("setenv Q3CL_MAIN_LONG {}", "v".repeat(1200)));
        pm::CL_Setenv_f();
        let v = cstr(getenv(c"Q3CL_MAIN_LONG".as_ptr()));
        assert_eq!(v.len(), 1023 - "Q3CL_MAIN_LONG=".len());
        take_log();
    }
}

// ---------------------------------------------------------------------------
// connect, reconnect, the server browser commands

proptest! {
    #![proptest_config(cfg(128))]
    #[test]
    fn connect(
        target in prop_oneof![
            Just(None),
            Just(Some("localhost".to_string())),
            Just(Some("no such host".to_string())),
            (0usize..6).prop_map(|a| Some(adr_string(a))),
            (0usize..3).prop_map(|a| Some(format!("{}.{}.{}.{}", IPS[a][0], IPS[a][1], IPS[a][2], IPS[a][3]))),
        ],
        sv_running in any::<bool>(),
        motd in any::<bool>(),
        state in 0u32..10,
        servername in prop_oneof![Just(""), Just("localhost"), Just("1.2.3.4")],
    ) {
        let _g = setup();
        unsafe {
            reset();
            set_cvar("sv_running", if sv_running { "1" } else { "0" });
            set_cvar("cl_motd", if motd { "1" } else { "0" });
            both(|s| {
                s.cls().state = state;
                s.cls().keyCatchers = 3;
                set_str(&mut s.cls().servername, servername);
                set_str(&mut s.clc().serverMessage, "server full");
            });
            let line = match &target {
                Some(t) => format!("connect \"{t}\""),
                None => "connect".to_string(),
            };
            let logs = run(|| tokenize(&line), || pm::CL_Connect_f(), || ref_CL_Connect_f());
            compare("CL_Connect_f", logs, false);
            if servername != "1.2.3.4" {
                // the other case adds to the command buffer
                let logs = run(|| {}, || pm::CL_Reconnect_f(), || ref_CL_Reconnect_f());
                compare("CL_Reconnect_f", logs, false);
            }
        }
    }
}

proptest! {
    #![proptest_config(cfg(128))]
    #[test]
    fn server_browser_commands(
        master in prop_oneof![Just("0"), Just("1"), Just("2"), Just("x")],
        protocol in word(),
        keywords in prop::collection::vec(prop_oneof!["[a-z]{1,8}", Just("%%".to_string()), Just("a%%b".to_string())], 0..5),
        short in any::<bool>(),
        restrict in any::<bool>(),
        visible in prop::collection::vec(any::<bool>(), 128),
    ) {
        let _g = setup();
        unsafe {
            reset();
            set_cvar("fs_restrict", if restrict { "1" } else { "0" });
            both(|s| {
                for (i, v) in visible.iter().enumerate() {
                    s.cls().localServers[i].visible = *v as qboolean;
                    s.cls().localServers[i].ping = i as c_int;
                    s.cls().localServers[i].adr = adr(i);
                }
                s.cls().numlocalservers = 9;
                s.cls().numglobalservers = 4;
                s.cls().nummplayerservers = 5;
            });
            let line = if short {
                format!("globalservers {master}")
            } else {
                format!("globalservers {master} {protocol} {}", keywords.join(" "))
            };
            let logs = run(|| tokenize(&line), || pm::CL_GlobalServers_f(), || ref_CL_GlobalServers_f());
            compare("CL_GlobalServers_f", logs, false);
            let logs = run(|| {}, || pm::CL_LocalServers_f(), || ref_CL_LocalServers_f());
            compare("CL_LocalServers_f", logs, false);
        }
    }
}

// ---------------------------------------------------------------------------
// forwarding commands, CL_CheckUserinfo, CL_CheckTimeout

proptest! {
    #![proptest_config(cfg(256))]
    #[test]
    fn forward_commands(
        name in prop_oneof![word(), "[+-][a-z]{1,6}"],
        args in prop::collection::vec(word(), 0..3),
        state in 0u32..10,
        demo in any::<bool>(),
        seq in 0i32..100,
        gap in 0i32..60,
        direct in any::<bool>(),
        string in "[ -~]{0,30}",
    ) {
        let _g = setup();
        unsafe {
            reset();
            both(|s| {
                s.cls().state = state;
                s.clc().demoplaying = demo as qboolean;
                s.clc().reliableSequence = seq;
                s.clc().reliableAcknowledge = seq - gap;
            });
            let line = format!("{name} {}", args.join(" "));
            let st = CString::new(string).unwrap();
            let logs = if direct {
                run(|| tokenize(&line), || pm::CL_ForwardCommandToServer(st.as_ptr()), || ref_CL_ForwardCommandToServer(st.as_ptr()))
            } else {
                run(|| tokenize(&line), || pm::CL_ForwardToServer_f(), || ref_CL_ForwardToServer_f())
            };
            compare("forward", logs, false);
        }
    }
}

proptest! {
    #![proptest_config(cfg(256))]
    #[test]
    fn timeout_and_userinfo(
        state in 0u32..10,
        paused in (any::<bool>(), any::<bool>()),
        realtime in any::<i32>(),
        last in any::<i32>(),
        timeout in prop_oneof![Just("200"), Just("0.5"), Just("-1"), Just("1e9")],
        count in 0i32..8,
        flags in any::<i32>(),
        seq in 0i32..100,
        gap in 0i32..60,
    ) {
        let _g = setup();
        unsafe {
            reset();
            set_cvar("cl_timeout", timeout);
            both(|s| {
                s.cls().state = state;
                s.cls().realtime = realtime;
                s.clc().lastPacketTime = last;
                s.cl().timeoutcount = count;
                s.clc().reliableSequence = seq;
                s.clc().reliableAcknowledge = seq - gap;
            });
            let shared = || {
                set_cvar("cl_paused", if paused.0 { "1" } else { "0" });
                set_cvar("sv_paused", if paused.1 { "1" } else { "0" });
                cvar_modifiedFlags = flags;
            };
            let logs = run(&shared, || pm::CL_CheckTimeout(), || ref_CL_CheckTimeout());
            compare("CL_CheckTimeout", logs, false);
            prop_assert_eq!((*q3cl::cl_main::CLIENT.as_ptr()).cl.timeoutcount, ref_cl.timeoutcount);
            let mut fp = 0;
            let logs = run(
                &shared,
                || {
                    pm::CL_CheckUserinfo();
                    fp = cvar_modifiedFlags;
                },
                || ref_CL_CheckUserinfo(),
            );
            compare("CL_CheckUserinfo", logs, false);
            prop_assert_eq!(fp, cvar_modifiedFlags);
        }
    }
}

// ---------------------------------------------------------------------------
// configstrings, clientinfo

proptest! {
    #![proptest_config(cfg(64))]
    #[test]
    fn configstrings(
        strings in prop::collection::vec((0usize..1024, "[ -~]{0,30}"), 0..20),
        active in any::<bool>(),
        servername in word(),
        state in 0u32..10,
    ) {
        let _g = setup();
        unsafe {
            reset();
            both(|s| {
                let gs = &mut s.cl().gameState;
                let mut at = 1usize;
                for (i, text) in &strings {
                    gs.stringOffsets[*i] = at as c_int;
                    for b in text.bytes() {
                        gs.stringData[at] = b as c_char;
                        at += 1;
                    }
                    gs.stringData[at] = 0;
                    at += 1;
                }
                gs.dataCount = at as c_int;
                s.cls().state = if active { CA_ACTIVE } else { state };
                set_str(&mut s.cls().servername, &servername);
            });
            let logs = run(|| {}, || pm::CL_Configstrings_f(), || ref_CL_Configstrings_f());
            compare("CL_Configstrings_f", logs, true);
            let logs = run(|| {}, || pm::CL_Clientinfo_f(), || ref_CL_Clientinfo_f());
            compare("CL_Clientinfo_f", logs, false);
        }
    }
}

// ---------------------------------------------------------------------------
// CL_NextDownload (lists that always hold a remote@local pair: the end of
// the list goes to CL_DownloadsComplete, which starts the game)

proptest! {
    #![proptest_config(cfg(256))]
    #[test]
    fn next_download(
        lead in any::<bool>(),
        // (an empty first remote name reads as "@" + nothing: the end of the list)
        pairs in prop::collection::vec(("[a-z/.]{1,12}", "[a-z/.]{0,12}"), 1..4),
        realtime in any::<i32>(),
        seq in 0i32..100,
        gap in 0i32..60,
    ) {
        let _g = setup();
        unsafe {
            reset();
            let mut list = String::new();
            for (i, (r, l)) in pairs.iter().enumerate() {
                if i > 0 || lead {
                    list.push('@');
                }
                list.push_str(&format!("{r}@{l}"));
            }
            both(|s| {
                set_str(&mut s.clc().downloadList, &list);
                s.cls().realtime = realtime;
                s.clc().downloadBlock = 7;
                s.clc().downloadCount = 9;
                s.clc().reliableSequence = seq;
                s.clc().reliableAcknowledge = seq - gap;
            });
            let logs = run(|| {}, || pm::CL_NextDownload(), || ref_CL_NextDownload());
            compare("CL_NextDownload", logs, false);
        }
    }
}

// ---------------------------------------------------------------------------
// CL_Disconnect before a connection (no packets to send)

proptest! {
    #![proptest_config(cfg(64))]
    #[test]
    fn disconnect(
        running in any::<bool>(),
        state in 0u32..5,
        realtime in any::<i32>(),
        menu in any::<bool>(),
        name in word(),
    ) {
        let _g = setup();
        unsafe {
            reset();
            set_cvar("cl_running", if running { "1" } else { "0" });
            both(|s| {
                s.cls().state = state;
                s.cls().realtime = realtime;
                s.clc().challenge = 99;
                set_str(&mut s.clc().downloadName, &name);
                set_str(&mut s.clc().downloadTempName, &name);
                s.cl().serverTime = 1234;
            });
            (*q3cl::cl_main::CLIENT.as_ptr()).cl_connectedToPureServer = 1;
            ref_cl_connectedToPureServer = 1;
            let logs = run(
                || {},
                || pm::CL_Disconnect(menu as c_int),
                || ref_CL_Disconnect(menu as c_int),
            );
            compare("CL_Disconnect", logs, true);
            prop_assert_eq!((*q3cl::cl_main::CLIENT.as_ptr()).cl_connectedToPureServer, ref_cl_connectedToPureServer);
            set_cvar("cl_running", "0");
        }
    }
}

// ---------------------------------------------------------------------------
// CL_DemoFilename, CL_RefPrintf, CL_ScaledMilliseconds

proptest! {
    #![proptest_config(cfg(256))]
    #[test]
    fn small_functions(
        number in prop_oneof![-5i32..10005, any::<i32>()],
        level in -1i32..4,
        text in "[ -~]{0,30}",
        value in any::<i32>(),
        f in any::<f64>(),
        msec in any::<i32>(),
        timescale in prop_oneof![Just("1"), Just("0.5"), Just("3"), Just("-2"), Just("1e30")],
    ) {
        let _g = setup();
        unsafe {
            reset();
            let mut bp = vec![0 as c_char; MAX_OSPATH as usize];
            let mut bo = vec![0x55 as c_char; MAX_OSPATH as usize];
            bp.fill(0x55);
            pm::CL_DemoFilename(number, bp.as_mut_ptr());
            ref_CL_DemoFilename(number, bo.as_mut_ptr());
            prop_assert_eq!(&bp, &bo);

            let t = CString::new(text).unwrap();
            let logs = run(
                || {},
                || {
                    // as the renderer's ri_printf! formats for ri.Printf
                    let mut m = [0 as c_char; 4096];
                    q3shared::libc::snprintf(m.as_mut_ptr(), m.len(), c"%s|%d|%.3f|%x\n".as_ptr(), t.as_ptr(), value, f, value);
                    pm::CL_RefPrint(level, m.as_ptr())
                },
                || ref_CL_RefPrintf(level, c"%s|%d|%.3f|%x\n".as_ptr(), t.as_ptr(), value, f, value),
            );
            compare("CL_RefPrintf", logs, false);

            set_cvar("timescale", timescale);
            set_msec(msec);
            prop_assert_eq!(pm::CL_ScaledMilliseconds(), ref_CL_ScaledMilliseconds());
        }
    }
}

// ---------------------------------------------------------------------------
// targeted cases for paths the broad tests above reach too rarely

// CL_GetFreePing: busy slots waiting just under or over 500 msec
proptest! {
    #![proptest_config(cfg(128))]
    #[test]
    fn free_ping(
        slots in prop::collection::vec((prop::bool::weighted(0.9), 300i32..700, prop_oneof![3 => Just(0), 1 => 1i32..1000]), 32),
        realtime in -1000i32..2000,
    ) {
        let _g = setup();
        unsafe {
            reset();
            both(|s| {
                s.cls().realtime = realtime;
                for (i, (used, ago, time)) in slots.iter().enumerate() {
                    let p = s.ping(i);
                    if *used {
                        p.adr = adr(i % 6);
                    }
                    p.start = realtime.wrapping_sub(*ago);
                    p.time = *time;
                }
            });
            let (mut rp, mut ro) = (0isize, 0isize);
            let logs = run(
                || {},
                || rp = (pm::CL_GetFreePing() as isize - addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).cl_pinglist) as isize) / size_of::<ping_t>() as isize,
                || ro = (ref_CL_GetFreePing() as isize - addr_of!(ref_cl_pinglist) as isize) / size_of::<ping_t>() as isize,
            );
            compare("CL_GetFreePing", logs, false);
            prop_assert_eq!(rp, ro);
        }
    }
}

// CL_DisconnectPacket: from our server or not, the last packet a little
// under or over three seconds ago
proptest! {
    #![proptest_config(cfg(64))]
    #[test]
    fn disconnect_packet(
        state in 0u32..10,
        same in prop::bool::weighted(0.8),
        realtime in -5000i32..10000,
        ago in -500i32..4500,
    ) {
        let _g = setup();
        unsafe {
            reset();
            both(|s| {
                s.cls().state = state;
                s.cls().realtime = realtime;
                s.clc().serverAddress = adr(0);
                s.clc().netchan.remoteAddress = adr(0);
                s.clc().lastPacketTime = realtime.wrapping_sub(ago);
            });
            let from = adr(if same { 0 } else { 1 });
            let bytes = oob(b"disconnect");
            let mut mp = Msg::new(&bytes);
            let mut mo = Msg::new(&bytes);
            let logs = run(
                || {
                    set_msec(realtime.wrapping_add(17));
                    set_cvar("net_qport", "1234");
                },
                || pm::CL_ConnectionlessPacket(from, &mut *mp.ptr()),
                || ref_CL_ConnectionlessPacket(from, mo.ptr()),
            );
            compare("CL_DisconnectPacket", logs, false);
        }
    }
}
