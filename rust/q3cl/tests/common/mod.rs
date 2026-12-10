//! What every q3cl comparison test shares: one-time engine setup, the lock
//! that serialises tests (the port, the C oracle and qcommon are all global
//! state), the shim's log, and the logging renderer put into `re` on both
//! sides.
//!
//! The oracle's names are `ref_*`: each test file declares the ones it
//! calls (and the accessors in q3ref-client/src/<file>_ref.c) in its own
//! `extern "C"` block. q3cl's are reached as `q3cl::<module>::<name>`.
//!
//! Com_Error longjmps to common.c's abortframe, which only Com_Init and
//! Com_Frame set: a test must not reach Com_Error.
#![allow(dead_code)]

extern crate q3ref_client;

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::{Mutex, MutexGuard, Once};

pub use q3cl::types::*;
pub use q3ref_client::take_log;

static LOCK: Mutex<()> = Mutex::new(());

/// What qcommon and the port's client call upward: shim.c (as the oracle
/// client calls it), and q3cl's client
static HOST: qcommon::host::Host = q3ref_client::host::host_with(&q3cl::host::CLIENT);
static INIT: Once = Once::new();

extern "C" {
    fn Com_InitMemoryForTests(zone: c_int, small_zone: c_int, hunk: c_int);
    fn Hunk_ClearForTests();
    pub fn Cvar_Get(name: *const c_char, value: *const c_char, flags: c_int) -> *mut cvar_t;
    pub fn Cvar_Set(name: *const c_char, value: *const c_char);
    pub static mut com_developer: *mut cvar_t;
    pub static mut ref_re: refexport_t;
    static mut ref_clc: clientConnection_t;
    fn ref_CL_UISystemCalls(args: *mut isize) -> isize;
    fn ref_CL_CgameSystemCalls(args: *mut isize) -> isize;
}

/// Takes the test lock (poison-tolerant) and does the one-time setup: the
/// zones and the hunk, developer 1 (so Com_DPrintf prints on both sides),
/// the logging renderer in both sides' `re`, the botlib stand-in, and the
/// host (HOST).
pub fn setup() -> MutexGuard<'static, ()> {
    let g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    INIT.call_once(|| unsafe {
        qcommon::host::install(&HOST);
        Com_InitMemoryForTests(64 << 20, 4 << 20, 256 << 20);
        com_developer = Cvar_Get(c"developer".as_ptr(), c"1".as_ptr(), 0);
        q3ref_client::shim_init_botlib();
        q3ref_client::shim_get_re(std::ptr::addr_of_mut!(ref_re) as *mut c_void);
        set_port_re();
    });
    take_log();
    g
}

/// The logging renderer in the port's `re` (cl_main.rs).
pub fn set_port_re() {
    unsafe { q3ref_client::shim_get_re(std::ptr::addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).re) as *mut c_void) }
}

/// Clears the hunk (both sides allocate from rust/qcommon's).
pub fn hunk_clear() {
    unsafe { Hunk_ClearForTests() }
}

pub fn set_cvar(name: &str, value: &str) {
    let n = CString::new(name).unwrap();
    let v = CString::new(value).unwrap();
    unsafe {
        Cvar_Get(n.as_ptr(), v.as_ptr(), 0);
        Cvar_Set(n.as_ptr(), v.as_ptr());
    }
}

pub fn set_msec(ms: c_int) {
    unsafe { q3ref_client::shim_msec = ms }
}

/// A C string's bytes (empty for NULL).
pub fn cstr(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(p).to_string_lossy().into_owned() }
}

/// The bytes of a value, for comparing C structs.
pub fn bytes_of<T>(v: &T) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v as *const T as *const u8, std::mem::size_of::<T>()) }
}

/// Asserts two structs are byte-identical, naming the first differing
/// offset.
pub fn assert_same<T>(what: &str, port: &T, oracle: &T) {
    let a = bytes_of(port);
    let b = bytes_of(oracle);
    if let Some(i) = (0..a.len()).find(|&i| a[i] != b[i]) {
        panic!("{what}: differs at byte {i} of {} (port {:#04x}, C {:#04x})", a.len(), a[i], b[i]);
    }
}

/// Internal-state comparison (`Q3H_STATE=1`, q3testkit::state): the
/// client's globals (cls, clc, cl, con, keys, fields, the sound system's
/// channels ...) byte for byte. Off by default: what the tests compare
/// then is what the client shows (client_view, the console drawn, ...).
pub fn state() -> bool {
    q3testkit::state::enabled()
}

/// assert_same of internal state: only in state mode.
pub fn assert_state<T>(what: &str, port: &T, oracle: &T) {
    if state() {
        assert_same(what, port, oracle);
    }
}

unsafe extern "C" fn fake_entry(
    _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int,
    _: c_int, _: c_int,
) -> isize {
    0
}

/// A native module's Vm in currentVM: VM_ArgPtr(p), and the Vm's own
/// pointer arguments, are then p.
pub fn fake_vm() {
    unsafe {
        if !qcommon::vm::currentVM.is_null() {
            return;
        }
        let vm = qcommon::vm::Vm::native(c"fake", qcommon::vm::Syscalls::Rust(q3cl::cl_ui::CL_UISystemCalls), fake_entry);
        qcommon::vm::currentVM = Box::into_raw(Box::new(vm));
    }
}

/// One system call of the ui (or the cgame) on one side, with the shim's
/// log it made.
unsafe fn trap(port: bool, cg: bool, a: &[isize]) -> isize {
    let mut args = [0isize; 16];
    args[..a.len()].copy_from_slice(a);
    match (port, cg) {
        (true, false) => q3cl::cl_ui::CL_UISystemCalls(&*qcommon::vm::currentVM, &args),
        (true, true) => q3cl::cl_cgame::CL_CgameSystemCalls(&*qcommon::vm::currentVM, &args),
        (false, false) => ref_CL_UISystemCalls(args.as_mut_ptr()),
        (false, true) => ref_CL_CgameSystemCalls(args.as_mut_ptr()),
    }
}

fn hash(b: &[u8]) -> u64 {
    q3testkit::golden::fnv64(b)
}

/// What the ui and the cgame see of one side's client through their system
/// calls (the default check in place of comparing cls/clc/cl): the client
/// state (connection state, servername, update info, message), the key
/// catchers, the four server lists (address, info, ping, visibility of
/// each), the ping queue (each ping's info), the gamestate, and with
/// `snaps` the snapshot and command numbers, the usercmds and snapshots
/// still kept. Labelled pieces, with what each call printed.
pub unsafe fn client_view(port: bool, snaps: bool) -> Vec<(String, String)> {
    fake_vm();
    take_log();
    let mut v = Vec::new();
    let mut buf = vec![0u8; 1 << 16];
    let b = buf.as_mut_ptr() as isize;
    let text = |buf: &[u8]| {
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf8_lossy(&buf[..n]).into_owned()
    };
    buf.fill(0);
    trap(port, false, &[UI_GETCLIENTSTATE as isize, b]);
    v.push(("client state".into(), format!("{:02x?}", &buf[..std::mem::size_of::<uiClientState_t>()])));
    v.push(("key catchers".into(), trap(port, false, &[UI_KEY_GETCATCHER as isize]).to_string()));
    for (source, max) in [(AS_LOCAL, MAX_OTHER_SERVERS), (AS_MPLAYER, MAX_OTHER_SERVERS), (AS_GLOBAL, MAX_GLOBAL_SERVERS), (AS_FAVORITES, MAX_OTHER_SERVERS)] {
        let s = source as isize;
        let count = trap(port, false, &[UI_LAN_GETSERVERCOUNT as isize, s]);
        let mut l = format!("{count}\n");
        for n in 0..count.clamp(0, max as isize) {
            buf[..1100].fill(0);
            trap(port, false, &[UI_LAN_GETSERVERADDRESSSTRING as isize, s, n, b, 64]);
            l += &text(&buf[..64]);
            buf[..1100].fill(0);
            trap(port, false, &[UI_LAN_GETSERVERINFO as isize, s, n, b, 1024]);
            l += &format!(" {} ", text(&buf[..1024]));
            l += &trap(port, false, &[UI_LAN_GETSERVERPING as isize, s, n]).to_string();
            l += &format!(" {}\n", trap(port, false, &[UI_LAN_SERVERISVISIBLE as isize, s, n]));
        }
        v.push((format!("servers {source}"), l));
    }
    let mut l = format!("{}\n", trap(port, false, &[UI_LAN_GETPINGQUEUECOUNT as isize]));
    for n in 0..MAX_PINGREQUESTS as isize {
        buf[..1024].fill(0);
        trap(port, false, &[UI_LAN_GETPINGINFO as isize, n, b, 1024]);
        l += &format!("{}\n", text(&buf[..1024]));
    }
    v.push(("ping queue".into(), l));
    buf.fill(0);
    trap(port, true, &[CG_GETGAMESTATE as isize, b]);
    v.push(("gamestate".into(), format!("{:016x}", hash(&buf[..std::mem::size_of::<gameState_t>()]))));
    v.push(("log".into(), take_log()));
    if !snaps {
        return v;
    }
    let mut nums = [0 as c_int; 2];
    trap(port, true, &[CG_GETCURRENTSNAPSHOTNUMBER as isize, nums.as_mut_ptr() as isize, nums.as_mut_ptr().add(1) as isize]);
    let cmd = trap(port, true, &[CG_GETCURRENTCMDNUMBER as isize]) as c_int;
    v.push(("numbers".into(), format!("snapshot {} server time {} cmd {cmd}", nums[0], nums[1])));
    if cmd > c_int::MIN + CMD_BACKUP {
        let mut l = String::new();
        for n in cmd - CMD_BACKUP + 1..=cmd {
            buf.fill(0);
            let r = trap(port, true, &[CG_GETUSERCMD as isize, n as isize, b]);
            l += &format!("{r} {:02x?}\n", &buf[..std::mem::size_of::<usercmd_t>()]);
        }
        v.push(("usercmds".into(), l));
    }
    if nums[0] > c_int::MIN + PACKET_BACKUP {
        let mut l = String::new();
        for n in nums[0] - PACKET_BACKUP + 1..=nums[0] {
            let r = trap(port, true, &[CG_GETSNAPSHOT as isize, n as isize, b]);
            if r == 0 {
                l += "0\n";
                continue;
            }
            // what CL_GetSnapshot fills: all but the unused entities
            let sn = &*(b as *const snapshot_t);
            let ents = std::mem::offset_of!(snapshot_t, entities);
            let used = sn.numEntities.clamp(0, 256) as usize * std::mem::size_of::<entityState_t>();
            l += &format!(
                "{r} {:016x} {:016x} {} {}\n",
                hash(&buf[..ents]),
                hash(&buf[ents..ents + used]),
                sn.numServerCommands,
                sn.serverCommandSequence
            );
        }
        v.push(("snapshots".into(), l));
    }
    v.push(("log".into(), take_log()));
    v
}

/// client_view on both sides, the same.
pub unsafe fn same_view(what: &str, snaps: bool) {
    let p = client_view(true, snaps);
    let c = client_view(false, snaps);
    for (a, b) in p.iter().zip(&c) {
        assert_eq!(a.0, b.0, "{what}: view");
        assert_eq!(a.1, b.1, "{what}: {} (port left, C right)", a.0);
    }
    assert_eq!(p.len(), c.len(), "{what}: view length");
}

/// What the client's next packets carry and when it sends them: the
/// server address, the connect time and challenge, the checksum feed, the
/// reliable commands not yet acknowledged; and the server commands the
/// cgame can still fetch (CG_GETSERVERCOMMAND, which has side effects, so
/// they are read here).
pub unsafe fn net_view(clc: &clientConnection_t) -> String {
    let a = &clc.serverAddress;
    let mut s = format!(
        "server {} {:?} {} connect {} challenge {} feed {} reliable {} ack {} servercmd {}\n",
        a.type_ as c_int,
        a.ip,
        a.port,
        clc.connectTime,
        clc.challenge,
        clc.checksumFeed,
        clc.reliableSequence,
        clc.reliableAcknowledge,
        clc.serverCommandSequence
    );
    let n = clc.reliableSequence.wrapping_sub(clc.reliableAcknowledge).clamp(0, MAX_RELIABLE_COMMANDS);
    for i in 0..n {
        let k = clc.reliableSequence.wrapping_sub(i) & (MAX_RELIABLE_COMMANDS - 1);
        s += &format!("{}\n", cstr(clc.reliableCommands[k as usize].as_ptr()));
    }
    for i in 0..MAX_RELIABLE_COMMANDS {
        let k = clc.serverCommandSequence.wrapping_sub(i) & (MAX_RELIABLE_COMMANDS - 1);
        s += &format!("> {}\n", cstr(clc.serverCommands[k as usize].as_ptr()));
    }
    s
}

/// net_view on both sides, the same.
pub fn same_net(what: &str) {
    unsafe {
        assert_eq!(
            net_view(&*std::ptr::addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).clc)),
            net_view(&*std::ptr::addr_of!(ref_clc)),
            "{what}: net_view (port left, C right)"
        );
    }
}
