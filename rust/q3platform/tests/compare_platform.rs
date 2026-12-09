//! q3platform against the original C (q3ref-platform): unix_main.c,
//! unix_net.c, unix_shared.c, linux_common.c and linux_signals.c, each
//! function run on both sides with the same input and the same engine
//! (the shim), and everything compared: return values, the buffers and
//! globals written, and what was printed or logged.
//!
//! What reads stdin, exits or installs signal handlers runs in a child
//! process (this binary again, `child_entry` only), once per side.
#![allow(non_snake_case, non_upper_case_globals, static_mut_refs, clippy::missing_safety_doc)]

mod common;

use common::*;
use proptest::prelude::*;
use q3platform::sys::*;
use q3platform::{linux_common as lc, linux_signals as ls, unix_main as um, unix_net as un, unix_shared as us};
use std::ffi::{c_char, c_int, c_void, CString};
use std::ptr::{addr_of, addr_of_mut, null_mut};

extern "C" {
    // the Rust side's C variadics (q3shared::variadic! defines them)
    #[link_name = "Sys_Error"]
    fn rs_Sys_Error(error: *const c_char, ...) -> !;
}

// The client side unix_main.c and linux_signals.c call (q3sdl or q3null
// in the game): logged, for both sides (the C oracle calls these by name,
// the port through the test host below)
fn log(s: &str) {
    unsafe { cref::plt_out_append(s.as_ptr() as *const c_char, s.len() as c_int) }
}
#[no_mangle]
extern "C" fn CL_Shutdown() {
    log("[CL_Shutdown]");
}
#[no_mangle]
extern "C" fn IN_Init() {
    log("[IN_Init]");
}
#[no_mangle]
extern "C" fn IN_Frame() {
    log("[IN_Frame]");
}
#[no_mangle]
extern "C" fn IN_Shutdown() {
    log("[IN_Shutdown]");
}
#[no_mangle]
extern "C" fn Sys_SendKeyEvents() {
    log("[Sys_SendKeyEvents]");
}
#[no_mangle]
extern "C" fn GLimp_Shutdown() {
    log("[GLimp_Shutdown]");
    unsafe { cref::plt_flush_output() };
}

/// What unix_main.c and linux_signals.c call above the platform layer,
/// installed before anything runs (this binary's children too): the
/// logging client and input functions above, and [`DEDICATED`].
struct TestHost;

/// Whether the installed client is q3ded's (a child sets it)
static DEDICATED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

static HOST: q3host::Host = q3host::Host {
    platform: &q3platform::host::PLATFORM,
    client: &TestHost,
    server: &TestHost,
    devices: &TestHost,
    renderer: None,
};

#[used]
#[link_section = ".init_array"]
static INSTALL_HOST: extern "C" fn() = {
    extern "C" fn install() {
        q3host::install(&HOST);
    }
    install
};

impl q3host::Client for TestHost {
    fn is_dedicated(&self) -> bool {
        DEDICATED.load(std::sync::atomic::Ordering::Relaxed)
    }
    unsafe fn init(&self) {
        unreachable!("not called by the platform layer: init")
    }
    unsafe fn shutdown(&self) {
        CL_Shutdown()
    }
    unsafe fn frame(&self, _msec: c_int) {
        unreachable!("not called by the platform layer: frame")
    }
    unsafe fn console_print(&self, _text: *mut c_char) {
        unreachable!("not called by the platform layer: console_print")
    }
    unsafe fn disconnect(&self, _show_main_menu: bool) {
        unreachable!("not called by the platform layer: disconnect")
    }
    unsafe fn flush_memory(&self) {
        unreachable!("not called by the platform layer: flush_memory")
    }
    unsafe fn map_loading(&self) {
        unreachable!("not called by the platform layer: map_loading")
    }
    unsafe fn shutdown_all(&self) {
        unreachable!("not called by the platform layer: shutdown_all")
    }
    unsafe fn key_event(&self, _key: c_int, _down: bool, _time: c_uint) {
        unreachable!("not called by the platform layer: key_event")
    }
    unsafe fn char_event(&self, _key: c_int) {
        unreachable!("not called by the platform layer: char_event")
    }
    unsafe fn mouse_event(&self, _dx: c_int, _dy: c_int, _time: c_int) {
        unreachable!("not called by the platform layer: mouse_event")
    }
    unsafe fn joystick_event(&self, _axis: c_int, _value: c_int, _time: c_int) {
        unreachable!("not called by the platform layer: joystick_event")
    }
    unsafe fn packet_event(&self, _from: netadr_t, _msg: *mut msg_t) {
        unreachable!("not called by the platform layer: packet_event")
    }
    unsafe fn init_key_commands(&self) {
        unreachable!("not called by the platform layer: init_key_commands")
    }
    unsafe fn start_hunk_users(&self) {
        unreachable!("not called by the platform layer: start_hunk_users")
    }
    unsafe fn cd_key_validate(&self, _key: *const c_char, _checksum: *const c_char) -> bool {
        unreachable!("not called by the platform layer: cd_key_validate")
    }
    unsafe fn shutdown_cgame(&self) {
        unreachable!("not called by the platform layer: shutdown_cgame")
    }
    unsafe fn shutdown_ui(&self) {
        unreachable!("not called by the platform layer: shutdown_ui")
    }
    unsafe fn cin_close_all_videos(&self) {
        unreachable!("not called by the platform layer: cin_close_all_videos")
    }
    unsafe fn ui_uses_unique_cd_key(&self) -> bool {
        unreachable!("not called by the platform layer: ui_uses_unique_cd_key")
    }
    unsafe fn key_write_bindings(&self, _f: c_int) {
        unreachable!("not called by the platform layer: key_write_bindings")
    }
    unsafe fn game_command(&self) -> bool {
        unreachable!("not called by the platform layer: game_command")
    }
    unsafe fn ui_game_command(&self) -> bool {
        unreachable!("not called by the platform layer: ui_game_command")
    }
    unsafe fn forward_command_to_server(&self, _string: *const c_char) {
        unreachable!("not called by the platform layer: forward_command_to_server")
    }
    unsafe fn clear_sound_buffer(&self) {
        unreachable!("not called by the platform layer: clear_sound_buffer")
    }
    unsafe fn shownet(&self) -> c_int {
        unreachable!("not called by the platform layer: shownet")
    }
}

impl q3host::Server for TestHost {
    unsafe fn init(&self) {
        unreachable!("not called by the platform layer: init")
    }
    unsafe fn shutdown(&self, _finalmsg: *const c_char) {
        unreachable!("not called by the platform layer: shutdown")
    }
    unsafe fn frame(&self, _msec: c_int) {
        unreachable!("not called by the platform layer: frame")
    }
    unsafe fn packet_event(&self, _from: netadr_t, _msg: *mut msg_t) {
        unreachable!("not called by the platform layer: packet_event")
    }
    unsafe fn shutdown_game_progs(&self) {
        unreachable!("not called by the platform layer: shutdown_game_progs")
    }
    unsafe fn game_command(&self) -> bool {
        unreachable!("not called by the platform layer: game_command")
    }
    unsafe fn bot_draw_debug_polygons(&self, _draw_poly: q3host::DrawPoly, _value: c_int) {
        unreachable!("not called by the platform layer: bot_draw_debug_polygons")
    }
    unsafe fn pc_add_global_define(&self, _string: *mut c_char) -> c_int {
        unreachable!("not called by the platform layer: PC_AddGlobalDefine")
    }
    unsafe fn pc_load_source_handle(&self, _filename: *const c_char) -> c_int {
        unreachable!("not called by the platform layer: PC_LoadSourceHandle")
    }
    unsafe fn pc_free_source_handle(&self, _handle: c_int) -> c_int {
        unreachable!("not called by the platform layer: PC_FreeSourceHandle")
    }
    unsafe fn pc_read_token_handle(&self, _handle: c_int, _pc_token: *mut q3types::pc_token_t) -> c_int {
        unreachable!("not called by the platform layer: PC_ReadTokenHandle")
    }
    unsafe fn pc_source_file_and_line(&self, _handle: c_int, _filename: *mut c_char, _line: *mut c_int) -> c_int {
        unreachable!("not called by the platform layer: PC_SourceFileAndLine")
    }
}

impl q3host::Devices for TestHost {
    unsafe fn in_init(&self) {
        IN_Init()
    }
    unsafe fn in_frame(&self) {
        IN_Frame()
    }
    unsafe fn in_shutdown(&self) {
        IN_Shutdown()
    }
    unsafe fn send_key_events(&self) {
        Sys_SendKeyEvents()
    }
    unsafe fn glimp_shutdown(&self) {
        GLimp_Shutdown()
    }
    unsafe fn snddma_init(&self) -> bool {
        unreachable!("not called by the platform layer: snddma_init")
    }
    unsafe fn snddma_get_dma_pos(&self) -> c_int {
        unreachable!("not called by the platform layer: snddma_get_dma_pos")
    }
    unsafe fn snddma_shutdown(&self) {
        unreachable!("not called by the platform layer: snddma_shutdown")
    }
    unsafe fn snddma_begin_painting(&self) {
        unreachable!("not called by the platform layer: snddma_begin_painting")
    }
    unsafe fn snddma_submit(&self) {
        unreachable!("not called by the platform layer: snddma_submit")
    }
}

fn rs_adr(a: cref::NetAdr) -> netadr_t {
    unsafe { std::mem::transmute(a) }
}
fn c_adr(a: netadr_t) -> cref::NetAdr {
    unsafe { std::mem::transmute(a) }
}

fn netadr() -> impl Strategy<Value = cref::NetAdr> {
    (0u32..8, any::<[u8; 4]>(), any::<[u8; 10]>(), any::<u16>())
        .prop_map(|(type_, ip, ipx, port)| cref::NetAdr { type_, ip, ipx, port })
}

// ---------------------------------------------------------------------------
// layouts

#[test]
fn layouts() {
    unsafe {
        assert_eq!(std::mem::size_of::<sysEvent_t>() as c_int, cref::ref_sizeof_sysEvent_t());
        assert_eq!(std::mem::size_of::<netadr_t>() as c_int, cref::ref_sizeof_netadr_t());
        assert_eq!(std::mem::size_of::<cref::NetAdr>() as c_int, cref::ref_sizeof_netadr_t());
        assert_eq!(std::mem::size_of::<cref::SysEvent>() as c_int, cref::ref_sizeof_sysEvent_t());
        assert_eq!(std::mem::size_of::<field_t>() as c_int, cref::ref_sizeof_field_t());
        assert_eq!(std::mem::size_of::<msg_t>() as c_int, cref::ref_sizeof_msg_t());
        assert_eq!(std::mem::size_of::<cvar_t>() as c_int, cref::ref_sizeof_cvar_t());
        assert_eq!(MAX_OSPATH as c_int, cref::ref_max_ospath());
    }
}

// ---------------------------------------------------------------------------
// unix_net.c

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

    #[test]
    fn netadr_to_sockadr(a in netadr(), junk in any::<[u8; 16]>()) {
        let _g = lock();
        let mut c = junk;
        let mut r = junk;
        let mut ca = a;
        let mut ra = rs_adr(a);
        unsafe {
            cref::ref_NetadrToSockadr(&mut ca, c.as_mut_ptr() as *mut c_void);
            un::NetadrToSockadr(&mut ra, r.as_mut_ptr() as *mut libc::sockaddr_in);
        }
        prop_assert_eq!(c, r);
        prop_assert_eq!(ca, c_adr(ra));
    }

    #[test]
    fn sockadr_to_netadr(s in any::<[u8; 16]>(), a in netadr()) {
        let _g = lock();
        let mut cs_ = s;
        let mut rs_ = s;
        let mut ca = a;
        let mut ra = rs_adr(a);
        unsafe {
            cref::ref_SockadrToNetadr(cs_.as_mut_ptr() as *mut c_void, &mut ca);
            un::SockadrToNetadr(rs_.as_mut_ptr() as *mut libc::sockaddr_in, &mut ra);
        }
        prop_assert_eq!(ca, c_adr(ra));
        prop_assert_eq!(cs_, rs_);
    }

    /// numeric only (no resolver): inet_addr's forms, and junk after a digit
    #[test]
    fn string_to_adr(s in "[0-9][0-9.:xXa-fA-F ]{0,24}", a in netadr()) {
        let _g = lock();
        let s = cs(&s);
        let mut ca = a;
        let mut ra = rs_adr(a);
        unsafe {
            let c = cref::ref_Sys_StringToAdr(s.as_ptr(), &mut ca);
            let r = un::Sys_StringToAdr(s.as_ptr(), &mut ra);
            prop_assert_eq!(c, r);
            let mut csa = [0x5au8; 16];
            let mut rsa = [0x5au8; 16];
            let c2 = cref::ref_Sys_StringToSockaddr(s.as_ptr(), csa.as_mut_ptr() as *mut c_void);
            let r2 = un::Sys_StringToSockaddr(s.as_ptr(), rsa.as_mut_ptr() as *mut libc::sockaddr);
            prop_assert_eq!(c2, r2);
            prop_assert_eq!(csa, rsa);
        }
        prop_assert_eq!(ca, c_adr(ra));
    }

    /// against fixed local address tables
    #[test]
    fn is_lan_address(a in netadr(), table in 0usize..LAN_TABLES.len(), near in any::<bool>()) {
        let _g = lock();
        let mut a = a;
        let t = LAN_TABLES[table];
        if near && !t.is_empty() {
            // share a prefix with one of the table's addresses
            let l = t[a.ip[3] as usize % t.len()];
            let k = 1 + a.ip[2] as usize % 3;
            a.ip[..k].copy_from_slice(&l[..k]);
        }
        unsafe {
            set_local_ips(t);
            let c = cref::ref_Sys_IsLANAddress(a);
            let r = un::Sys_IsLANAddress(rs_adr(a));
            prop_assert_eq!(c, r, "{:?} against {:?}", a, t);
        }
    }
}

const LAN_TABLES: &[&[[u8; 4]]] = &[
    &[],
    &[[127, 0, 0, 1]],
    &[[192, 168, 1, 20], [10, 0, 0, 5]],
    &[[172, 20, 3, 4], [130, 1, 2, 3], [200, 1, 2, 3]],
    &[[192, 168, 0, 1], [172, 31, 0, 1], [10, 1, 1, 1], [8, 8, 8, 8], [150, 150, 0, 1], [223, 255, 255, 1]],
];

unsafe fn set_local_ips(t: &[[u8; 4]]) {
    let cl = cref::ref_p_localIP();
    std::ptr::write_bytes(cl, 0, 16 * 4);
    un::localIP = [[0; 4]; 16];
    for (i, ip) in t.iter().enumerate() {
        std::ptr::copy_nonoverlapping(ip.as_ptr(), cl.add(i * 4), 4);
        un::localIP[i] = *ip;
    }
    *cref::ref_p_numIP() = t.len() as c_int;
    un::numIP = t.len() as c_int;
}

/// Sys_IsLANAddress's private-range rules (172.16/12 and 192.168/16 match
/// any local address in the same range): every second byte, against
/// tables with and without such addresses
#[test]
fn is_lan_private_ranges() {
    let _g = lock();
    let tables: &[&[[u8; 4]]] = &[
        &[[172, 16, 0, 1]],
        &[[172, 31, 9, 9]],
        &[[172, 40, 1, 1]],
        &[[192, 168, 7, 7]],
        &[[192, 1, 2, 3]],
        &[[10, 0, 0, 1], [192, 168, 1, 1], [172, 20, 0, 1]],
    ];
    let mut n = 0;
    for t in tables {
        unsafe { set_local_ips(t) };
        for first in [10u8, 127, 128, 172, 191, 192, 223, 224] {
            for second in 0..=255u8 {
                let a = cref::NetAdr { type_: 4, ip: [first, second, 5, 5], ipx: [0; 10], port: 0 };
                unsafe {
                    assert_eq!(cref::ref_Sys_IsLANAddress(a), un::Sys_IsLANAddress(rs_adr(a)), "{a:?} against {t:?}");
                    n += cref::ref_Sys_IsLANAddress(a);
                }
            }
        }
    }
    assert!(n > 100, "{n} LAN addresses");
    unsafe { set_local_ips(&[]) };
}

#[test]
fn show_ip() {
    let _g = lock();
    for t in LAN_TABLES {
        unsafe {
            set_local_ips(t);
            cref::ref_Sys_ShowIP();
            let c = out();
            un::Sys_ShowIP();
            let r = out();
            assert_eq!(c, r);
        }
    }
}

/// the host's own addresses (gethostname, gethostbyname): the same machine
/// for both sides
#[test]
fn get_local_address() {
    let _g = lock();
    unsafe {
        set_local_ips(&[]);
        cref::ref_NET_GetLocalAddress();
        let c = out();
        let cn = *cref::ref_p_numIP();
        let cl = std::slice::from_raw_parts(cref::ref_p_localIP(), 64).to_vec();
        un::NET_GetLocalAddress();
        let r = out();
        let rl: Vec<u8> = un::localIP.iter().flatten().copied().collect();
        assert_eq!(c, r);
        assert_eq!(cn, un::numIP);
        assert_eq!(cl, rl);
        set_local_ips(&[]);
    }
}

#[test]
fn error_string() {
    let _g = lock();
    for e in [0, libc::EAGAIN, libc::ECONNREFUSED, libc::EADDRINUSE, 9999] {
        unsafe {
            *libc::__errno_location() = e;
            let c = cstr(cref::ref_NET_ErrorString());
            *libc::__errno_location() = e;
            let r = cstr(un::NET_ErrorString());
            assert_eq!(c, r);
        }
    }
}

/// NET_IPSocket, Sys_SendPacket and Sys_GetPacket (through Sys_GetEvent) on
/// the loopback interface, against a std socket
#[test]
fn udp_loopback() {
    let _g = lock();
    let peer = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    peer.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
    let peer_port = peer.local_addr().unwrap().port();
    let iface = cs("127.0.0.1");
    let payload: Vec<u8> = (0..200u32).map(|i| (i * 7) as u8).collect();
    let mut results = Vec::new();
    for side_c in [true, false] {
        unsafe {
            // open
            let sock = if side_c {
                cref::ref_NET_IPSocket(iface.as_ptr() as *mut c_char, PORT_ANY)
            } else {
                un::NET_IPSocket(iface.as_ptr() as *mut c_char, PORT_ANY)
            };
            assert!(sock > 0);
            let open_log = out();
            let mut sa: libc::sockaddr_in = std::mem::zeroed();
            let mut len = std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t;
            libc::getsockname(sock, &mut sa as *mut _ as *mut libc::sockaddr, &mut len);
            let port = u16::from_be(sa.sin_port);
            if side_c {
                cref::ref_ip_socket = sock;
            } else {
                un::ip_socket = sock;
            }

            // send to the peer
            let to = cref::NetAdr { type_: 4, ip: [127, 0, 0, 1], ipx: [0; 10], port: peer_port.to_be() };
            if side_c {
                cref::ref_Sys_SendPacket(payload.len() as c_int, payload.as_ptr() as *const c_void, to);
            } else {
                un::Sys_SendPacket(payload.len() as c_int, payload.as_ptr() as *const c_void, rs_adr(to));
            }
            let mut buf = [0u8; 1024];
            let (n, from) = peer.recv_from(&mut buf).unwrap();
            assert_eq!(&buf[..n], &payload[..]);
            assert_eq!(from.port(), port);
            let send_log = out();

            // nothing waiting: an empty event
            let empty = get_event(side_c);
            let empty_log = out();

            // the peer sends; the event carries the address and the data
            peer.send_to(&payload[..77], ("127.0.0.1", port)).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
            let ev = get_event(side_c);
            let ev_log = out();

            // an oversize packet (MAX_MSGLEN bytes) is dropped
            let big = vec![0xabu8; MAX_MSGLEN as usize];
            peer.send_to(&big, ("127.0.0.1", port)).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
            let ev2 = get_event(side_c);
            let big_log = out().replace(&port.to_string(), "PORT");

            // shutdown
            if side_c {
                cref::ref_NET_Shutdown();
                assert_eq!(cref::ref_ip_socket, 0);
            } else {
                un::NET_Shutdown();
                assert_eq!(un::ip_socket, 0);
            }
            results.push((open_log, send_log, empty, empty_log, ev, ev_log, ev2, big_log));
        }
    }
    // The packet event's time is the clock's; its netadr_t's ipx[] is
    // what Sys_GetEvent's local held (uninitialised in the C, zero here)
    for r in results.iter_mut() {
        r.4 .0 = 0;
        if let Some(d) = r.4 .5.as_mut() {
            d[8..18].fill(0);
        }
        r.6 .0 = 0;
    }
    let r = results.pop().unwrap();
    let c = results.pop().unwrap();
    assert_eq!(c, r);
    assert_eq!(c.4 .1, 6, "an SE_PACKET event: {c:?}");
}

/// What Sys_GetEvent returned, the pointer's data instead of the pointer,
/// and the time only when it came from the queue.
type Ev = (c_int, c_uint, c_int, c_int, c_int, Option<Vec<u8>>);
use std::ffi::c_uint;

unsafe fn get_event(side_c: bool) -> Ev {
    let (queued, e) = if side_c {
        let q = cref::ref_eventHead > cref::ref_eventTail;
        let e = cref::ref_Sys_GetEvent();
        (q, e)
    } else {
        let q = um::eventHead > um::eventTail;
        let e: cref::SysEvent = std::mem::transmute(um::Sys_GetEvent());
        (q, e)
    };
    let data = if e.evPtr.is_null() {
        None
    } else {
        let v = std::slice::from_raw_parts(e.evPtr as *const u8, e.evPtrLength.max(0) as usize).to_vec();
        libc::free(e.evPtr);
        Some(v)
    };
    let time = if queued || e.evType != 0 { e.evTime } else { -1 };
    (time, e.evType, e.evValue, e.evValue2, e.evPtrLength, data)
}

// ---------------------------------------------------------------------------
// unix_main.c: the event queue

#[derive(Debug, Clone)]
enum EvOp {
    Que { time: c_int, type_: c_uint, value: c_int, value2: c_int, data: Option<u32> },
    Get,
}

fn ev_op() -> impl Strategy<Value = EvOp> {
    prop_oneof![
        4 => (1..100000, 0u32..8, any::<c_int>(), any::<c_int>(), proptest::option::of(any::<u32>()))
            .prop_map(|(time, type_, value, value2, data)| EvOp::Que { time, type_, value, value2, data }),
        1 => Just(EvOp::Get),
    ]
}

unsafe fn reset_queues() {
    std::ptr::write_bytes(addr_of_mut!(cref::ref_eventQue), 0, 1);
    cref::ref_eventHead = 0;
    cref::ref_eventTail = 0;
    std::ptr::write_bytes(addr_of_mut!(um::eventQue), 0, 1);
    um::eventHead = 0;
    um::eventTail = 0;
}

unsafe fn run_events(side_c: bool, ops: &[EvOp]) -> (Vec<Ev>, String, c_int) {
    let mut got = Vec::new();
    let z0 = cref::plt_zfree_count;
    for op in ops {
        match op {
            EvOp::Que { time, type_, value, value2, data } => {
                let (len, p) = match data {
                    Some(d) => {
                        let p = cref::Z_Malloc(4);
                        *(p as *mut u32) = *d;
                        (4, p)
                    }
                    None => (0, null_mut()),
                };
                if side_c {
                    cref::ref_Sys_QueEvent(*time, *type_, *value, *value2, len, p);
                } else {
                    um::Sys_QueEvent(*time, std::mem::transmute::<c_uint, sysEventType_t>(*type_), *value, *value2, len, p);
                }
            }
            EvOp::Get => got.push(get_event(side_c)),
        }
    }
    // drain
    loop {
        let more = if side_c { cref::ref_eventHead > cref::ref_eventTail } else { um::eventHead > um::eventTail };
        if !more {
            break;
        }
        got.push(get_event(side_c));
    }
    (got, out(), cref::plt_zfree_count - z0)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 128, ..ProptestConfig::default() })]

    /// Sys_QueEvent and Sys_GetEvent: the order, the overflow (more than
    /// 256 queued drops the oldest, freeing its data)
    #[test]
    fn event_queue(ops in proptest::collection::vec(ev_op(), 0..700)) {
        let _g = lock();
        unsafe {
            reset_queues();
            let c = run_events(true, &ops);
            let r = run_events(false, &ops);
            prop_assert_eq!(&c, &r);
            prop_assert_eq!(cref::ref_eventHead, um::eventHead);
            prop_assert_eq!(cref::ref_eventTail, um::eventTail);
            reset_queues();
        }
    }
}

// ---------------------------------------------------------------------------
// unix_main.c: the console history

#[derive(Debug, Clone)]
enum HistOp {
    Add(c_int, c_int, c_int, Vec<u8>),
    Prev,
    Next,
}

fn hist_op() -> impl Strategy<Value = HistOp> {
    prop_oneof![
        2 => (any::<c_int>(), any::<c_int>(), any::<c_int>(), proptest::collection::vec(1u8..=255, 0..255))
            .prop_map(|(a, b, c, s)| HistOp::Add(a, b, c, s)),
        2 => Just(HistOp::Prev),
        1 => Just(HistOp::Next),
    ]
}

unsafe fn field_bytes(p: *const c_void) -> Vec<u8> {
    std::slice::from_raw_parts(p as *const u8, std::mem::size_of::<field_t>()).to_vec()
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// Hist_Add, Hist_Prev, Hist_Next: what they return (as an index into
    /// ttyEditLines), the lines and the counters
    #[test]
    fn history(ops in proptest::collection::vec(hist_op(), 0..120)) {
        let _g = lock();
        unsafe {
            let cl = cref::ref_p_ttyEditLines() as *mut field_t;
            std::ptr::write_bytes(cl, 0, 32);
            *cref::ref_p_hist_current() = -1;
            *cref::ref_p_hist_count() = 0;
            std::ptr::write_bytes(addr_of_mut!(um::ttyEditLines), 0, 1);
            um::hist_current = -1;
            um::hist_count = 0;
            let rl = addr_of_mut!(um::ttyEditLines) as *mut field_t;
            for op in &ops {
                let (c, r) = match op {
                    HistOp::Add(cursor, scroll, width, s) => {
                        let mut f: field_t = std::mem::zeroed();
                        f.cursor = *cursor;
                        f.scroll = *scroll;
                        f.widthInChars = *width;
                        for (i, b) in s.iter().enumerate() {
                            f.buffer[i] = *b as c_char;
                        }
                        let mut g = f;
                        cref::ref_Hist_Add(&mut f as *mut field_t as *mut c_void);
                        um::Hist_Add(&mut g);
                        (0, 0)
                    }
                    HistOp::Prev => {
                        let c = cref::ref_Hist_Prev() as *mut field_t;
                        let r = um::Hist_Prev();
                        (if c.is_null() { -1 } else { c.offset_from(cl) }, if r.is_null() { -1 } else { r.offset_from(rl) })
                    }
                    HistOp::Next => {
                        let c = cref::ref_Hist_Next() as *mut field_t;
                        let r = um::Hist_Next();
                        (if c.is_null() { -1 } else { c.offset_from(cl) }, if r.is_null() { -1 } else { r.offset_from(rl) })
                    }
                };
                prop_assert_eq!(c, r, "{:?}", op);
                prop_assert_eq!(*cref::ref_p_hist_current(), um::hist_current);
                prop_assert_eq!(*cref::ref_p_hist_count(), um::hist_count);
            }
            for i in 0..32 {
                prop_assert_eq!(field_bytes(cl.add(i) as *const c_void), field_bytes(rl.add(i) as *const c_void), "line {}", i);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// unix_shared.c

proptest! {
    #![proptest_config(ProptestConfig { cases: 1024, ..ProptestConfig::default() })]

    #[test]
    fn snap_vector(v in any::<[u32; 3]>(), small in any::<[i16; 3]>(), frac in any::<[u8; 3]>(), pick in any::<bool>()) {
        let _g = lock();
        // all bit patterns, or values near the halves
        let v: [f32; 3] = if pick {
            v.map(f32::from_bits)
        } else {
            [0, 1, 2].map(|i| small[i] as f32 + frac[i] as f32 / 256.0)
        };
        let mut c = v;
        let mut r = v;
        unsafe {
            cref::ref_Sys_SnapVector(c.as_mut_ptr());
            us::Sys_SnapVector(r.as_mut_ptr());
        }
        prop_assert_eq!(c.map(f32::to_bits), r.map(f32::to_bits));
    }

    #[test]
    fn memcpy_memset(src in proptest::collection::vec(any::<u8>(), 0..600), val in any::<c_int>(), at in any::<usize>(), n in any::<usize>()) {
        let _g = lock();
        let len = src.len();
        let at = if len == 0 { 0 } else { at % len };
        let n = if len == 0 { 0 } else { n % (len - at + 1) };
        let mut c = vec![0x11u8; len];
        let mut r = c.clone();
        unsafe {
            cref::ref_Com_Memcpy(c.as_mut_ptr().add(at) as *mut c_void, src.as_ptr() as *const c_void, n);
            lc::Com_Memcpy(r.as_mut_ptr().add(at) as *mut c_void, src.as_ptr() as *const c_void, n);
            prop_assert_eq!(&c, &r);
            cref::ref_Com_Memset(c.as_mut_ptr().add(at) as *mut c_void, val, n);
            lc::Com_Memset(r.as_mut_ptr().add(at) as *mut c_void, val, n);
        }
        prop_assert_eq!(c, r);
    }
}

/// Sys_ListFiles' result as strings; frees it
unsafe fn take_list(l: *mut *mut c_char, n: c_int, side_c: bool) -> Vec<String> {
    let mut v = Vec::new();
    if !l.is_null() {
        let mut i = 0;
        while !(*l.add(i)).is_null() {
            v.push(cstr(*l.add(i)));
            i += 1;
        }
        assert_eq!(i as c_int, n);
        if side_c {
            cref::ref_Sys_FreeFileList(l);
        } else {
            us::Sys_FreeFileList(l);
        }
    }
    v
}

fn make_tree(base: &std::path::Path) {
    for f in [
        "a.pk3", "B.PK3", "c.cfg", "d.txt", "noext", ".hidden", "pk3", "x.Pk3", "sub/e.cfg", "sub/f.pk3",
        "sub/deeper/g.cfg", "sub/deeper/h.PK3", "sub2/i.txt", "dir.pk3/j.cfg",
    ] {
        let p = base.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, f).unwrap();
    }
    std::fs::create_dir_all(base.join("empty")).unwrap();
    std::os::unix::fs::symlink("nowhere", base.join("dangling.pk3")).unwrap();
    std::os::unix::fs::symlink("sub", base.join("link")).unwrap();
}

#[test]
fn list_files() {
    let _g = lock();
    let base = scratch("list");
    make_tree(&base);
    let b = base.to_str().unwrap();
    let cases: &[(String, Option<&str>, Option<&str>, c_int)] = &[
        (b.into(), Some(".pk3"), None, 0),
        (b.into(), Some("pk3"), None, 0),
        (b.into(), Some(""), None, 0),
        (b.into(), None, None, 0),
        (b.into(), Some("/"), None, 0),
        (b.into(), Some("/"), None, 1),
        (b.into(), Some(".cfg"), None, 1),
        (b.into(), Some(".cfg"), None, 0),
        (b.into(), Some(".PK3"), None, 0),
        (b.into(), Some("toolongextension.pk3"), None, 0),
        (b.into(), None, Some("*"), 0),
        (b.into(), None, Some("*.cfg"), 0),
        (b.into(), None, Some("sub/*"), 0),
        (b.into(), None, Some("*/*.PK3"), 0),
        (b.into(), None, Some("nomatch"), 0),
        (format!("{b}/sub"), Some(".cfg"), None, 0),
        (format!("{b}/empty"), None, None, 0),
        (format!("{b}/missing"), None, None, 0),
        (format!("{b}/missing"), None, Some("*"), 0),
        (format!("{b}/a.pk3"), None, None, 0),
    ];
    for (dir, ext, filter, wantsubs) in cases {
        let d = cs(dir);
        let e = ext.map(cs);
        let ep = e.as_ref().map_or(std::ptr::null(), |e| e.as_ptr());
        let f = filter.map(cs);
        let fp = f.as_ref().map_or(null_mut(), |f| f.as_ptr() as *mut c_char);
        unsafe {
            let z0 = cref::plt_zfree_count;
            let mut cn = -5;
            let cl = cref::ref_Sys_ListFiles(d.as_ptr(), ep, fp, &mut cn, *wantsubs);
            let c = (cn, take_list(cl, cn, true), out());
            let z1 = cref::plt_zfree_count;
            let mut rn = -5;
            let rl = us::Sys_ListFiles(d.as_ptr(), ep, fp, &mut rn, *wantsubs);
            let r = (rn, take_list(rl, rn, false), out());
            let z2 = cref::plt_zfree_count;
            assert_eq!(c, r, "{dir} {ext:?} {filter:?} {wantsubs}");
            assert_eq!(z1 - z0, z2 - z1);
        }
    }
    // Sys_ListFilteredFiles directly, appending to a list
    unsafe {
        let mut cl = vec![null_mut::<c_char>(); 4096];
        let mut rl = vec![null_mut::<c_char>(); 4096];
        let mut cn = 2;
        let mut rn = 2;
        let d = cs(b);
        let sub = cs("sub");
        let filt = cs("sub/*");
        cref::ref_Sys_ListFilteredFiles(d.as_ptr(), sub.as_ptr() as *mut c_char, filt.as_ptr() as *mut c_char, cl.as_mut_ptr(), &mut cn);
        us::Sys_ListFilteredFiles(d.as_ptr(), sub.as_ptr() as *mut c_char, filt.as_ptr() as *mut c_char, rl.as_mut_ptr(), &mut rn);
        assert_eq!(cn, rn);
        for i in 2..cn as usize {
            assert_eq!(cstr(cl[i]), cstr(rl[i]));
            cref::Z_Free(cl[i] as *mut c_void);
            cref::Z_Free(rl[i] as *mut c_void);
        }
        assert!(cl[cn as usize].is_null() && rl[rn as usize].is_null());
        out();
    }
    std::fs::remove_dir_all(&base).unwrap();
}

/// MAX_FOUND_FILES: a directory of more files than the list holds
#[test]
fn list_files_bound() {
    let _g = lock();
    let base = scratch("bound");
    for i in 0..4200 {
        std::fs::write(base.join(format!("f{i:04}.dat")), "").unwrap();
    }
    std::fs::create_dir_all(base.join("d")).unwrap();
    for i in 0..10 {
        std::fs::write(base.join(format!("d/g{i}.dat")), "").unwrap();
    }
    let d = cs(base.to_str().unwrap());
    for (ext, filter) in [(Some(".dat"), None), (None, Some("*")), (None, Some("d/*"))] {
        let e = ext.map(cs);
        let ep = e.as_ref().map_or(std::ptr::null(), |e| e.as_ptr());
        let f = filter.map(cs);
        let fp = f.as_ref().map_or(null_mut(), |f| f.as_ptr() as *mut c_char);
        unsafe {
            let mut cn = 0;
            let cl = cref::ref_Sys_ListFiles(d.as_ptr(), ep, fp, &mut cn, 0);
            let c = take_list(cl, cn, true);
            let mut rn = 0;
            let rl = us::Sys_ListFiles(d.as_ptr(), ep, fp, &mut rn, 0);
            let r = take_list(rl, rn, false);
            assert_eq!(cn, rn);
            assert_eq!(c, r);
            out();
        }
    }
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn paths_and_stubs() {
    let _g = lock();
    unsafe {
        // set and read back the default paths
        for p in ["", "/usr/local/games/quake3", "relative/path", &"x".repeat(5000)] {
            let s = cs(p);
            if !p.is_empty() {
                // (empty: it would make $HOME/.q3a; a child process does that)
                cref::ref_Sys_SetDefaultHomePath(s.as_ptr());
                us::Sys_SetDefaultHomePath(s.as_ptr());
                assert_eq!(cbytes(cref::ref_Sys_DefaultHomePath()), cbytes(us::Sys_DefaultHomePath()));
            }
        }
        // the install path: never set (nothing calls Sys_SetDefaultInstallPath)
        assert_eq!(cbytes(cref::ref_Sys_DefaultInstallPath()), cbytes(us::Sys_DefaultInstallPath()));

        assert_eq!(cstr(cref::ref_Sys_Cwd()), cstr(us::Sys_Cwd()));
        assert_eq!(cstr(cref::ref_Sys_GetCurrentUser()), cstr(us::Sys_GetCurrentUser()));
        cref::ref_Sys_ShowConsole(1, 1);
        us::Sys_ShowConsole(1, 1);

        // Sys_Mkdir
        let dir = scratch("mkdir");
        let m1 = cs(dir.join("m1").to_str().unwrap());
        let m2 = cs(dir.join("m2").to_str().unwrap());
        cref::ref_Sys_Mkdir(m1.as_ptr());
        us::Sys_Mkdir(m2.as_ptr());
        assert!(dir.join("m1").is_dir() && dir.join("m2").is_dir());
        std::fs::remove_dir_all(&dir).unwrap();

        // the stubs of unix_main.c
        assert_eq!(cref::ref_Sys_LowPhysicalMemory(), um::Sys_LowPhysicalMemory());
        assert_eq!(cref::ref_Sys_GetClipboardData(), um::Sys_GetClipboardData());
        cref::ref_Sys_BeginProfiling();
        um::Sys_BeginProfiling();
        assert_eq!(out(), "");

        // what calls the engine
        cref::ref_Sys_In_Restart_f();
        let co = out();
        um::Sys_In_Restart_f();
        assert_eq!(co, out());
        cref::ref_Sys_Init();
        let co = out();
        um::Sys_Init();
        assert_eq!(co, out());
        cref::ref_Sys_UnloadDll(null_mut());
        let co = out();
        um::Sys_UnloadDll(null_mut());
        assert_eq!(co, out());
        // tty_FlushIn: stdin of the test is not a terminal; only that it returns
        // is checked in the child tests
        cref::ref_Sys_ConsoleInputShutdown();
        um::Sys_ConsoleInputShutdown();
        assert_eq!(out(), "");
    }
}

/// Sys_Milliseconds: the time since the first call, from the same time base
#[test]
fn milliseconds() {
    let _g = lock();
    unsafe {
        let now = libc::time(null_mut()) as libc::c_ulong;
        for base in [now - 100, now - 3_000_000, now + 5, 1] {
            cref::ref_sys_timeBase = base;
            us::sys_timeBase = base;
            let c = cref::ref_Sys_Milliseconds();
            let r = us::Sys_Milliseconds();
            let d = r.wrapping_sub(c);
            assert!((0..1000).contains(&d), "base {base}: C {c}, Rust {r}");
            assert_eq!(c, cref::ref_curtime);
            assert_eq!(r, us::curtime);
        }
        // the first call sets the base
        cref::ref_sys_timeBase = 0;
        us::sys_timeBase = 0;
        let c = cref::ref_Sys_Milliseconds();
        let r = us::Sys_Milliseconds();
        assert!((0..1000).contains(&c) && (0..1000).contains(&r));
        assert!(cref::ref_sys_timeBase.abs_diff(us::sys_timeBase) <= 1);
    }
}

/// Sys_LoadDll of a module that loads (from fs_basepath, after the current
/// directory and fs_homepath fail)
#[test]
fn load_dll() {
    let _g = lock();
    let home = scratch("dllhome");
    let base = scratch("dllbase");
    std::fs::create_dir_all(base.join("baseq3")).unwrap();
    std::fs::copy(
        std::path::Path::new(cref::TESTDLL_DIR).join("qagamex86_64.so"),
        base.join("baseq3/qagamex86_64.so"),
    )
    .unwrap();
    // `intptr_t (*)(intptr_t, ...)`, called with two integers: on x86_64
    // a non-variadic function of two takes them the same way
    unsafe extern "C" fn syscall2(arg: isize, a: isize) -> isize {
        SYSCALLS.lock().unwrap().push((arg, a));
        0
    }
    let syscall: unsafe extern "C" fn(isize, ...) -> isize = unsafe { std::mem::transmute(syscall2 as unsafe extern "C" fn(isize, isize) -> isize) };
    static SYSCALLS: std::sync::Mutex<Vec<(isize, isize)>> = std::sync::Mutex::new(Vec::new());
    unsafe {
        cref::plt_cvar(c"fs_homepath".as_ptr(), cs(home.to_str().unwrap()).as_ptr());
        cref::plt_cvar(c"fs_basepath".as_ptr(), cs(base.to_str().unwrap()).as_ptr());
        cref::plt_cvar(c"fs_game".as_ptr(), c"".as_ptr());
        let name = cs("qagame");
        let mut res = Vec::new();
        for side_c in [true, false] {
            let mut fq = [0x55 as c_char; 64];
            let mut entry: um::VmMainFn = None;
            let h = if side_c {
                let mut e: cref::VmMainFn = None;
                let h = cref::ref_Sys_LoadDll(name.as_ptr(), fq.as_mut_ptr(), &mut e, Some(syscall));
                entry = std::mem::transmute::<cref::VmMainFn, um::VmMainFn>(e);
                h
            } else {
                um::Sys_LoadDll(name.as_ptr(), fq.as_mut_ptr(), &mut entry, Some(syscall))
            };
            assert!(!h.is_null());
            let ret = (entry.unwrap())(21);
            let log = out();
            let sc = std::mem::take(&mut *SYSCALLS.lock().unwrap());
            if side_c {
                cref::ref_Sys_UnloadDll(h);
            } else {
                um::Sys_UnloadDll(h);
            }
            res.push((cstr(fq.as_ptr()), ret, log, sc, out(), entry.map(|f| f as usize)));
        }
        assert_eq!(res[0], res[1]);
        assert_eq!(res[0].1, 42);
    }
    std::fs::remove_dir_all(&home).unwrap();
    std::fs::remove_dir_all(&base).unwrap();
}

// ---------------------------------------------------------------------------
// child processes

/// Both sides of a scenario, in child processes; the outputs compared after
/// `norm`.
fn both(scenario: &str, env: &[(&str, &str)], norm: impl Fn(&Child) -> (String, String)) -> (Child, Child) {
    let c = child(scenario, "c", env);
    let r = child(scenario, "rust", env);
    let (cn, rn) = (norm(&c), norm(&r));
    assert_eq!(cn, rn, "{scenario} {env:?}");
    assert_eq!((c.status, c.signal), (r.status, r.signal), "{scenario} {env:?}");
    (c, r)
}

fn plain(ch: &Child) -> (String, String) {
    (ch.text(), String::from_utf8_lossy(&ch.stderr).into_owned())
}

/// stderr without the assertion messages (glibc's names the file and line)
fn no_assert(ch: &Child) -> (String, String) {
    let e: String = String::from_utf8_lossy(&ch.stderr)
        .lines()
        .filter(|l| !l.contains("Assertion"))
        .map(|l| format!("{l}\n"))
        .collect();
    (ch.text(), e)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

/// tty line editing: the input through a pipe on stdin
fn tty(input: &[u8], erase: u8) -> Child {
    let h = hex(input);
    let e = erase.to_string();
    both("tty", &[("Q3PLT_INPUT", &h), ("Q3PLT_ERASE", &e)], plain).1
}

#[test]
fn tty_editing() {
    let cases: &[&[u8]] = &[
        b"",
        b"hello\n",
        b"status\nmap q3dm1\n",
        b"abc\x7f\x7fd\n",
        b"\x08\x08x\x08\n",
        b"ab\tc\n",
        b"\t\n",
        b"one\ntwo\nthree\n\x1b[A\x1b[A\n",
        b"one\ntwo\n\x1b[A\x1b[A\x1b[A\x1b[B\x1b[B\x1b[B\n",
        b"x\x1b[C\x1b[D\x1bOA\n",
        b"\x1b[Z\x01\x02y\n",
        b"\x1b",
        b"\x1b[",
        b"\x03rest is flushed\n",
        b"\x00\x00z\n",
        b"\xff\xfe\x80\n",
    ];
    for c in cases {
        tty(c, 127);
    }
    // a line that fills the buffer (the C writes past it after 255
    // characters: Rust only, below)
    let mut long = vec![b'q'; 255];
    long.push(b'\n');
    tty(&long, 127);
    let mut long = vec![b'w'; 254];
    long.extend_from_slice(b"\t\n");
    tty(&long, 127);
    // another erase character
    tty(b"abc\x15d\x7f\n", 0x15);
    // more lines than the history holds
    let mut many = Vec::new();
    for i in 0..40 {
        many.extend_from_slice(format!("line{i}\n").as_bytes());
    }
    for _ in 0..35 {
        many.extend_from_slice(b"\x1b[A");
    }
    many.extend_from_slice(b"\n");
    tty(&many, 127);
}

/// Past MAX_EDIT_LINE - 1 characters the C writes beyond tty_con.buffer
/// (glibc's fortify stops it); the port drops the characters.
#[test]
fn tty_line_full() {
    let mut long = vec![b'q'; 300];
    long.push(b'\n');
    let h = hex(&long);
    let r = child("tty", "rust", &[("Q3PLT_INPUT", &h), ("Q3PLT_ERASE", "127")]);
    assert_eq!(r.status, Some(0));
    let line = format!("<<{}>>", "q".repeat(255));
    assert!(r.text().contains(&line), "{}", r.text());
}

fn tty_byte() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        6 => (b'a'..=b'z').prop_map(|b| vec![b]),
        1 => Just(vec![b' ']),
        2 => Just(vec![b'\n']),
        2 => Just(vec![0x7f]),
        1 => Just(vec![8]),
        1 => Just(vec![b'\t']),
        2 => Just(b"\x1b[A".to_vec()),
        2 => Just(b"\x1b[B".to_vec()),
        1 => Just(b"\x1b[C".to_vec()),
        1 => Just(b"\x1bOD".to_vec()),
        1 => (1u8..32).prop_map(|b| vec![b]),
        1 => any::<u8>().prop_map(|b| vec![b]),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    #[test]
    fn tty_random(keys in proptest::collection::vec(tty_byte(), 0..80)) {
        let input: Vec<u8> = keys.concat();
        tty(&input, 127);
    }
}

/// the dedicated server's console: lines from stdin, through Sys_GetEvent
#[test]
fn dedicated_console() {
    for input in [&b"status\n"[..], b"a\nb\nc\n", b"no newline", b"\n", &[b'k'; 300][..]] {
        let h = hex(input);
        both("ded", &[("Q3PLT_INPUT", &h)], plain);
    }
}

#[test]
fn errors_and_exits() {
    both("error", &[], no_assert);
    both("error_tty", &[], no_assert);
    both("print", &[], plain);
    both("quit", &[], plain);
    let (c, _) = both("exit0", &[], plain);
    assert_eq!(c.status, Some(0));
    let (c, _) = both("exit3", &[], no_assert);
    if cfg!(debug_assertions) {
        assert_eq!(c.signal, Some(libc::SIGABRT));
    } else {
        assert_eq!(c.status, Some(3));
    }
    // Sys_LoadDll's failures: Com_Error in a debug build
    both("loaddll_missing", &[], plain);
    both("loaddll_nomain", &[], plain);
}

/// the date and time of the build differ
fn no_date(ch: &Child) -> (String, String) {
    let t = ch.text();
    let t = match (t.find('['), t.find(']')) {
        (Some(a), Some(b)) if a < b => format!("{}[DATE]{}", &t[..a], &t[b + 1..]),
        _ => t,
    };
    (t, String::from_utf8_lossy(&ch.stderr).into_owned())
}

#[test]
fn main_and_version() {
    let (c, _) = both("version", &[("Q3PLT_ARGS", "q3\x1f--version")], no_date);
    // Under NDEBUG (release) Sys_Exit is _exit, and the banner, still in
    // stdio's buffer for a pipe, is lost on both sides: id's behaviour
    if cfg!(debug_assertions) {
        assert!(c.text().contains("Linux Quake3 Full Executable"), "{}", c.text());
    }
    both("version", &[("Q3PLT_ARGS", "q3\x1f-v")], no_date);
    both("main", &[("Q3PLT_ARGS", "./quake3\x1f+set\x1ffs_game\x1fx\x1f+map\x1fq3dm1")], plain);
    both("main", &[("Q3PLT_ARGS", "q3")], plain);
    both("main", &[("Q3PLT_ARGS", "q3\x1f--version\x1fextra")], plain);
    // the dedicated server's banner (Rust only: the C reference is the client)
    let r = child("version", "rust", &[("Q3PLT_ARGS", "q3ded\x1f--version"), ("Q3PLT_DEDICATED", "1")]);
    if cfg!(debug_assertions) {
        // lost to _exit under NDEBUG, as above
        assert!(r.text().contains("Linux Quake3 Dedicated Server"), "{}", r.text());
    }
}

#[test]
fn home_path() {
    let home = scratch("home");
    let h = home.to_str().unwrap();
    both("homepath", &[("HOME", h)], plain);
    assert!(home.join(".q3a").is_dir());
    both("homepath", &[("Q3PLT_NOHOME", "1")], plain);
    // a HOME where .q3a cannot be made: Sys_Error
    let f = home.join("file");
    std::fs::write(&f, "").unwrap();
    both("homepath", &[("HOME", f.to_str().unwrap())], no_assert);
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn signals() {
    // a request to stop: print, the window shut down, exit 0
    for sig in [libc::SIGTERM, libc::SIGHUP, libc::SIGQUIT] {
        let s = sig.to_string();
        let (c, r) = both("signal", &[("Q3PLT_SIG", &s)], plain);
        for ch in [&c, &r] {
            assert!(ch.text().contains(&format!("Received signal {sig}, exiting")), "{ch:?}");
            assert!(ch.text().contains("[GLimp_Shutdown]"), "{ch:?}");
            assert_eq!((ch.status, ch.signal), (Some(0), None), "{ch:?}");
        }
    }
    // a crash: reported on stderr, no window teardown, and the process dies
    // of the signal (a shell sees 128+sig, not 0)
    for sig in [libc::SIGSEGV, libc::SIGBUS, libc::SIGILL, libc::SIGFPE, libc::SIGABRT, libc::SIGTRAP] {
        let s = sig.to_string();
        let (c, r) = both("signal", &[("Q3PLT_SIG", &s)], plain);
        for ch in [&c, &r] {
            let err = String::from_utf8_lossy(&ch.stderr);
            assert_eq!(err, format!("Received signal {sig}, crashing...\n"), "{ch:?}");
            assert!(!ch.text().contains("GLimp_Shutdown"), "{ch:?}");
            assert!(!ch.text().contains("not reached"), "{ch:?}");
            assert_eq!((ch.status, ch.signal), (None, Some(sig)), "{ch:?}");
        }
    }
    // a real fault (a write to an unmapped page), not a raise
    let (c, _) = both("segv", &[], plain);
    assert_eq!(c.signal, Some(libc::SIGSEGV), "{c:?}");
    assert!(String::from_utf8_lossy(&c.stderr).contains("Received signal 11, crashing"), "{c:?}");
    // a stop request while handling one
    both("signal_double", &[], no_assert);
    // a crash while handling one (say, inside GLimp_Shutdown): still a crash
    let (c, _) = both("signal_double", &[("Q3PLT_SIG", "11")], plain);
    assert_eq!(c.signal, Some(libc::SIGSEGV), "{c:?}");
    assert!(String::from_utf8_lossy(&c.stderr).contains("DOUBLE SIGNAL FAULT: Received signal 11"), "{c:?}");
    // SIGINT is not caught
    let (c, _) = both("signal", &[("Q3PLT_SIG", "2")], plain);
    assert_eq!(c.signal, Some(libc::SIGINT));
    // the dedicated server leaves the window alone (Rust only)
    let r = child("signal", "rust", &[("Q3PLT_SIG", "15"), ("Q3PLT_DEDICATED", "1")]);
    assert!(!r.text().contains("GLimp_Shutdown"), "{r:?}");
    assert_eq!(r.status, Some(0), "{r:?}");
    if cfg!(debug_assertions) {
        // lost to _exit under NDEBUG (main_and_version)
        assert!(r.text().contains("Received signal 15"), "{r:?}");
    }
}

/// tty_FlushIn reads stdin until nothing is left: until EAGAIN on an open
/// pipe, and until end of file on a closed one (where id's looped for ever;
/// an alarm turns that into SIGALRM)
#[test]
fn tty_flush_in() {
    for input in [&b""[..], b"abc\n", &[b'k'; 5000][..]] {
        for eof in ["0", "1"] {
            let (c, _) = both("flushin", &[("Q3PLT_INPUT", &hex(input)), ("Q3PLT_EOF", eof)], plain);
            assert_eq!((c.status, c.signal), (Some(0), None), "{c:?}");
            assert!(c.text().contains("[flushed, then 0 bytes]"), "{c:?}");
        }
    }
}

/// Sys_ConsoleInputInit on a pseudo-terminal, then line editing on it
#[test]
fn console_init_pty() {
    both("pty", &[], plain);
    both("pty", &[("Q3PLT_TTYCON", "0")], plain);
}

/// Runs a scenario in a child process (see `child`); does nothing in the
/// test run itself.
#[test]
fn child_entry() {
    let Ok(scenario) = std::env::var("Q3PLT_CHILD") else { return };
    let c = side_is_c();
    child_start();
    unsafe {
        if std::env::var("Q3PLT_DEDICATED").is_ok() {
            DEDICATED.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        run_child(&scenario, c);
    }
    child_end();
}

unsafe fn stdin_pipe(input: &[u8]) {
    let mut fds = [0; 2];
    assert_eq!(libc::pipe(fds.as_mut_ptr()), 0);
    assert_eq!(libc::write(fds[1], input.as_ptr() as *const c_void, input.len()), input.len() as isize);
    libc::dup2(fds[0], 0);
    libc::close(fds[0]);
    // the writer stays open: an empty pipe is EAGAIN, not end of file
    libc::fcntl(0, libc::F_SETFL, libc::fcntl(0, libc::F_GETFL, 0) | libc::O_NONBLOCK);
}

unsafe fn stdin_pending() -> c_int {
    let mut n: c_int = 0;
    libc::ioctl(0, libc::FIONREAD, &mut n);
    n
}

unsafe fn say(s: &str) {
    cref::plt_flush_output();
    libc::write(1, s.as_ptr() as *const c_void, s.len());
}

unsafe fn tty_on(c: bool, line: &str) {
    let tc = cref::plt_cvar(c"ttycon".as_ptr(), c"1".as_ptr());
    let mut f: field_t = std::mem::zeroed();
    for (i, b) in line.bytes().enumerate() {
        f.buffer[i] = b as c_char;
    }
    f.cursor = line.len() as c_int;
    if c {
        *cref::ref_p_ttycon() = tc;
        *cref::ref_p_ttycon_on() = 1;
        *(cref::ref_p_tty_con() as *mut field_t) = f;
    } else {
        um::ttycon = tc as *mut cvar_t;
        um::ttycon_on = 1;
        um::tty_con = f;
    }
}

unsafe fn args() -> (Vec<CString>, Vec<*mut c_char>) {
    let a: Vec<CString> = std::env::var("Q3PLT_ARGS").unwrap().split('\x1f').map(cs).collect();
    let mut p: Vec<*mut c_char> = a.iter().map(|s| s.as_ptr() as *mut c_char).collect();
    p.push(null_mut());
    (a, p)
}

unsafe fn run_child(scenario: &str, c: bool) {
    match scenario {
        "tty" => {
            let input = unhex(&std::env::var("Q3PLT_INPUT").unwrap());
            let erase: c_int = std::env::var("Q3PLT_ERASE").unwrap().parse().unwrap();
            stdin_pipe(&input);
            tty_on(c, "");
            if c {
                *cref::ref_p_tty_erase() = erase;
            } else {
                um::tty_erase = erase;
            }
            let mut calls = 0;
            while stdin_pending() > 0 && calls < 10000 {
                let l = if c { cref::ref_Sys_ConsoleInput() } else { um::Sys_ConsoleInput() };
                if !l.is_null() {
                    say(&format!("<<{}>>", cstr(l)));
                }
                calls += 1;
            }
            let (con, hc, hn) = if c {
                (field_bytes(cref::ref_p_tty_con()), *cref::ref_p_hist_current(), *cref::ref_p_hist_count())
            } else {
                (field_bytes(addr_of!(um::tty_con) as *const c_void), um::hist_current, um::hist_count)
            };
            let all_lines = if c {
                std::slice::from_raw_parts(cref::ref_p_ttyEditLines() as *const u8, 32 * std::mem::size_of::<field_t>())
                    .to_vec()
            } else {
                std::slice::from_raw_parts(addr_of!(um::ttyEditLines) as *const u8, 32 * std::mem::size_of::<field_t>())
                    .to_vec()
            };
            say(&format!("\n[calls {calls} hist {hc}/{hn}]\n[con {}]\n[lines {}]\n", hex(&con), hex(&all_lines)));
        }
        "ded" => {
            let input = unhex(&std::env::var("Q3PLT_INPUT").unwrap());
            stdin_pipe(&input);
            cref::com_dedicated = cref::plt_cvar(c"dedicated".as_ptr(), c"1".as_ptr());
            let mut n = 0;
            while stdin_pending() > 0 && n < 100 {
                let (q, e) = if c {
                    (cref::ref_eventHead > cref::ref_eventTail, cref::ref_Sys_GetEvent())
                } else {
                    (um::eventHead > um::eventTail, std::mem::transmute::<sysEvent_t, cref::SysEvent>(um::Sys_GetEvent()))
                };
                let data = if e.evPtr.is_null() { "-".into() } else { cstr(e.evPtr as *const c_char) };
                say(&format!("<{q} {} {} {} {} {}>\n", e.evType, e.evValue, e.evValue2, e.evPtrLength, data));
                n += 1;
            }
            let active = if c { cref::ref_stdin_active } else { um::stdin_active };
            say(&format!("[stdin_active {active}]\n"));
        }
        "error" => {
            if c {
                cref::ref_Sys_Error(c"bad %s %d".as_ptr(), c"thing".as_ptr(), 42 as c_int);
            } else {
                rs_Sys_Error(c"bad %s %d".as_ptr(), c"thing".as_ptr(), 42 as c_int);
            }
        }
        "error_tty" => {
            tty_on(c, "half a line");
            let long = cs(&"y".repeat(1000)); // (the C's vsprintf overflows its 1024 bytes past that)
            if c {
                cref::ref_Sys_Error(c"%s".as_ptr(), long.as_ptr());
            } else {
                rs_Sys_Error(c"%s".as_ptr(), long.as_ptr());
            }
        }
        "print" => {
            tty_on(c, "abc");
            if c {
                cref::ref_Sys_Print(c"hello\n".as_ptr());
                *cref::ref_p_ttycon_on() = 0;
                cref::ref_Sys_Print(c"plain\n".as_ptr());
            } else {
                um::Sys_Print(c"hello\n".as_ptr());
                um::ttycon_on = 0;
                um::Sys_Print(c"plain\n".as_ptr());
            }
        }
        "quit" => {
            if c {
                cref::ref_Sys_Quit();
            } else {
                um::Sys_Quit();
            }
        }
        "exit0" | "exit3" => {
            let ex = if scenario == "exit0" { 0 } else { 3 };
            tty_on(c, "x");
            if c {
                cref::ref_Sys_Exit(ex);
            } else {
                um::Sys_Exit(ex);
            }
        }
        "loaddll_missing" | "loaddll_nomain" => {
            let dir = cs(cref::TESTDLL_DIR);
            cref::plt_cvar(c"fs_homepath".as_ptr(), c"/nonexistent/home".as_ptr());
            cref::plt_cvar(c"fs_basepath".as_ptr(), dir.as_ptr());
            cref::plt_cvar(c"fs_game".as_ptr(), c"..".as_ptr());
            let name = if scenario == "loaddll_missing" { cs("missing") } else { cs("nomain") };
            let mut fq = [0x55 as c_char; 64];
            let h = if c {
                let mut e: cref::VmMainFn = None;
                cref::ref_Sys_LoadDll(name.as_ptr(), fq.as_mut_ptr(), &mut e, None)
            } else {
                let mut e: um::VmMainFn = None;
                um::Sys_LoadDll(name.as_ptr(), fq.as_mut_ptr(), &mut e, None)
            };
            say(&format!("[handle null {} fqpath '{}']\n", h.is_null(), cstr(fq.as_ptr())));
        }
        "version" | "main" => {
            let (_a, mut p) = args();
            cref::plt_cvar(c"net_ip".as_ptr(), c"127.0.0.1".as_ptr());
            cref::plt_cvar(c"net_port".as_ptr(), c"0".as_ptr());
            if c {
                cref::ref_main(p.len() as c_int - 1, p.as_mut_ptr());
            } else {
                um::sys_main(p.len() as c_int - 1, p.as_mut_ptr());
            }
        }
        "homepath" => {
            if std::env::var("Q3PLT_NOHOME").is_ok() {
                std::env::remove_var("HOME");
            }
            let p = if c { cref::ref_Sys_DefaultHomePath() } else { us::Sys_DefaultHomePath() };
            say(&format!("[{}]\n", cstr(p)));
        }
        "flushin" => {
            let input = unhex(&std::env::var("Q3PLT_INPUT").unwrap());
            let mut fds = [0; 2];
            assert_eq!(libc::pipe(fds.as_mut_ptr()), 0);
            assert_eq!(libc::write(fds[1], input.as_ptr() as *const c_void, input.len()), input.len() as isize);
            libc::dup2(fds[0], 0);
            libc::close(fds[0]);
            if std::env::var("Q3PLT_EOF").unwrap() == "1" {
                libc::close(fds[1]);
            }
            libc::fcntl(0, libc::F_SETFL, libc::fcntl(0, libc::F_GETFL, 0) | libc::O_NONBLOCK);
            libc::alarm(10);
            if c {
                cref::ref_tty_FlushIn();
            } else {
                um::tty_FlushIn();
            }
            libc::alarm(0);
            let mut b = [0u8; 16];
            let n = libc::read(0, b.as_mut_ptr() as *mut c_void, b.len()).max(0);
            say(&format!("[flushed, then {n} bytes]\n"));
        }
        "segv" => {
            if c {
                cref::ref_InitSig();
            } else {
                ls::InitSig();
            }
            std::ptr::write_volatile(8 as *mut c_int, 1);
            say("[not reached]\n");
        }
        "signal" | "signal_double" => {
            if c {
                cref::ref_InitSig();
            } else {
                ls::InitSig();
            }
            if scenario == "signal_double" {
                if c {
                    *cref::ref_p_signalcaught() = 1;
                } else {
                    ls::signalcaught = 1;
                }
                let sig: c_int = std::env::var("Q3PLT_SIG").map_or(libc::SIGQUIT, |s| s.parse().unwrap());
                libc::raise(sig);
            } else {
                let sig: c_int = std::env::var("Q3PLT_SIG").unwrap().parse().unwrap();
                libc::raise(sig);
            }
            say("[not reached]\n");
        }
        "pty" => {
            let mut master = 0;
            let mut slave = 0;
            assert_eq!(libc::openpty(&mut master, &mut slave, null_mut(), null_mut(), null_mut()), 0);
            libc::dup2(slave, 0);
            if std::env::var("Q3PLT_TTYCON").is_ok() {
                cref::plt_cvar(c"ttycon".as_ptr(), c"0".as_ptr());
            }
            if c {
                cref::ref_Sys_ConsoleInputInit();
            } else {
                um::Sys_ConsoleInputInit();
            }
            let mut tc: libc::termios = std::mem::zeroed();
            libc::tcgetattr(0, &mut tc);
            let (on, erase, eof) = if c {
                (*cref::ref_p_ttycon_on(), *cref::ref_p_tty_erase(), *cref::ref_p_tty_eof())
            } else {
                (um::ttycon_on, um::tty_erase, um::tty_eof)
            };
            say(&format!(
                "[on {on} erase {erase} eof {eof} lflag {:o} iflag {:o} vmin {} vtime {}]\n",
                tc.c_lflag,
                tc.c_iflag,
                tc.c_cc[libc::VMIN],
                tc.c_cc[libc::VTIME]
            ));
            if on != 0 {
                // a line typed on the terminal
                libc::write(master, b"ab\x7fc\n".as_ptr() as *const c_void, 5);
                libc::fcntl(0, libc::F_SETFL, libc::fcntl(0, libc::F_GETFL, 0) | libc::O_NONBLOCK);
                std::thread::sleep(std::time::Duration::from_millis(50));
                for _ in 0..5 {
                    let l = if c { cref::ref_Sys_ConsoleInput() } else { um::Sys_ConsoleInput() };
                    if !l.is_null() {
                        say(&format!("<<{}>>", cstr(l)));
                    }
                }
            }
            if c {
                cref::ref_Sys_ConsoleInputShutdown();
            } else {
                um::Sys_ConsoleInputShutdown();
            }
            libc::tcgetattr(0, &mut tc);
            say(&format!("\n[after: lflag {:o}]\n", tc.c_lflag));
            // the handlers it installed
            let mut sa: libc::sigaction = std::mem::zeroed();
            libc::sigaction(libc::SIGTTIN, null_mut(), &mut sa);
            say(&format!("[SIGTTIN ignored {}]\n", sa.sa_sigaction == libc::SIG_IGN));
        }
        s => panic!("unknown scenario {s}"),
    }
}
