//! What the q3sv comparison tests share: the one-time engine setup, the
//! lock that serialises the tests (both servers, qcommon and the oracle's
//! support code are global state), running one piece of work on the C
//! server and then on the port with the shared state put back in between,
//! catching Com_Error, and (in state mode, Rec::state) dumps of the server state with its pointers
//! made comparable.
//!
//! The C server's names are `ref_*` (q3ref-server/src/rename.h) and its
//! static functions are reached through `ref_w_*` (q3ref-server/src/wrap_*.c);
//! they are declared here with q3sv's types.
//!
//! Both servers run on one qcommon (rust/qcommon): what qcommon calls back
//! into "the server" (Com_Error's SV_Shutdown, Hunk_Clear's
//! SV_ShutdownGameProgs, the commands in the command table) is the port's,
//! so a test runs the C side first, with the port idle, and the commands are
//! re-registered with the side's functions before each side runs.
#![allow(dead_code, non_snake_case, non_upper_case_globals, static_mut_refs, clippy::missing_safety_doc)]

pub mod bspgen;

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::fmt::Write as _;
use std::mem::{offset_of, size_of};
use std::path::PathBuf;
use std::ptr::{addr_of, addr_of_mut, null_mut};
use std::sync::{Mutex, MutexGuard, Once};

pub use q3ref_server::*;
pub use q3types::*;

use qcommon::abortframe::{call_with_abortframe, longjmp_abortframe, JmpBuf};

// (not every test binary uses them)
#[allow(unused_imports)]
use qcommon::common::Com_InitMemoryForTests;
#[allow(unused_imports)]
pub use qcommon::common::Hunk_ClearForTests;

extern "C" {
    // the oracle (q3ref-server), with q3sv's types
    pub static mut ref_svs: serverStatic_t;
    pub static mut ref_sv: server_t;
    /// a vm_t * of qcommon's VM_Create (opaque to the C)
    #[allow(improper_ctypes)]
    pub static mut ref_gvm: *mut qcommon::vm::Vm;
    pub static mut ref_botlib_export: *mut botlib_export_t;
    pub static mut ref_sv_worldSectors: [u8; 0];
    pub static mut ref_sv_numworldSectors: c_int;
    pub static mut ref_bot_enable: c_int;
    pub static ref_w_worldSector_layout: [usize; 5];

    pub fn ref_SV_Init();
    pub fn ref_SV_Shutdown(finalmsg: *mut c_char);
    pub fn ref_SV_ShutdownGameProgs();
    pub fn ref_SV_Frame(msec: c_int);
    pub fn ref_SV_PacketEvent(from: netadr_t, msg: *mut msg_t);
    pub fn ref_SV_SpawnServer(server: *mut c_char, killBots: c_int);
    pub fn ref_SV_SetConfigstring(index: c_int, val: *const c_char);
    pub fn ref_SV_GetConfigstring(index: c_int, buffer: *mut c_char, size: c_int);
    pub fn ref_SV_SetUserinfo(index: c_int, val: *const c_char);
    pub fn ref_SV_GetUserinfo(index: c_int, buffer: *mut c_char, size: c_int);
    pub fn ref_SV_BoundMaxClients(minimum: c_int);
    pub fn ref_SV_ClearWorld();
    pub fn ref_SV_LinkEntity(ent: *mut sharedEntity_t);
    pub fn ref_SV_UnlinkEntity(ent: *mut sharedEntity_t);
    pub fn ref_SV_AreaEntities(mins: *const f32, maxs: *const f32, list: *mut c_int, max: c_int) -> c_int;
    pub fn ref_SV_Trace(
        results: *mut trace_t,
        start: *const f32,
        mins: *mut f32,
        maxs: *mut f32,
        end: *const f32,
        passEntityNum: c_int,
        contentmask: c_int,
        capsule: c_int,
    );
    pub fn ref_SV_PointContents(p: *const f32, passEntityNum: c_int) -> c_int;
    pub fn ref_SV_ClipHandleForEntity(ent: *const sharedEntity_t) -> clipHandle_t;
    pub fn ref_SV_LocateGameData(
        gEnts: *mut sharedEntity_t,
        numGEntities: c_int,
        sizeofGEntity_t: c_int,
        clients: *mut playerState_t,
        sizeofGameClient: c_int,
    );
    pub fn ref_SV_SectorList_f();
    pub fn ref_SV_GameSystemCalls(args: *mut isize) -> isize;
    pub fn ref_SV_ExpandNewlines(s: *mut c_char) -> *mut c_char;
    pub fn ref_SV_AddServerCommand(cl: *mut client_t, cmd: *const c_char);
    pub fn ref_SV_SendServerCommand(cl: *mut client_t, fmt: *const c_char, ...);
    pub fn ref_SV_CalcPings();
    pub fn ref_SV_CheckTimeouts();
    pub fn ref_SV_Netchan_Transmit(cl: *mut client_t, msg: *mut msg_t);
    pub fn ref_SV_Netchan_TransmitNextFragment(cl: *mut client_t);
    pub fn ref_SV_Netchan_Process(cl: *mut client_t, msg: *mut msg_t) -> c_int;
    pub fn ref_w_SV_Netchan_Encode(cl: *mut client_t, msg: *mut msg_t);
    pub fn ref_w_SV_Netchan_Decode(cl: *mut client_t, msg: *mut msg_t);
    pub fn ref_SV_SendClientMessages();
    pub fn ref_SV_SendClientSnapshot(cl: *mut client_t);
    pub fn ref_w_SV_BuildClientSnapshot(cl: *mut client_t);
    pub fn ref_w_SV_WriteSnapshotToClient(cl: *mut client_t, msg: *mut msg_t);
    pub fn ref_w_SV_RateMsec(cl: *mut client_t, size: c_int) -> c_int;
    pub fn ref_SV_ExecuteClientMessage(cl: *mut client_t, msg: *mut msg_t);
    pub fn ref_SV_ExecuteClientCommand(cl: *mut client_t, s: *const c_char, clientOK: c_int);
    pub fn ref_SV_DropClient(cl: *mut client_t, reason: *const c_char);
    pub fn ref_SV_UserinfoChanged(cl: *mut client_t);
    pub fn ref_SV_WriteDownloadToClient(cl: *mut client_t, msg: *mut msg_t);
    pub fn ref_w_SV_CloseDownload(cl: *mut client_t);
    pub fn ref_w_SV_IsDownloadablePak(name: *const c_char) -> c_int;
    pub fn ref_w_ccmd(name: *const c_char) -> Option<unsafe extern "C" fn()>;
    pub fn ref_w_SV_GetPlayerByName() -> *mut client_t;
    pub fn ref_w_SV_GetPlayerByNum() -> *mut client_t;
    pub fn ref_w_FloatAsInt(f: f32) -> c_int;
    pub fn ref_w_debugpolygons() -> *mut c_void;
    pub fn ref_SV_BotAllocateClient() -> c_int;
    pub fn ref_SV_BotFreeClient(n: c_int);
    pub fn ref_SV_BotFrame(time: c_int);
    pub fn ref_SV_BotLibSetup() -> c_int;
    pub fn ref_SV_BotLibShutdown() -> c_int;
    pub fn ref_SV_BotGetConsoleMessage(client: c_int, buf: *mut c_char, size: c_int) -> c_int;
    pub fn ref_SV_BotGetSnapshotEntity(client: c_int, sequence: c_int) -> c_int;
    pub fn ref_BotClientCommand(client: c_int, command: *mut c_char);
    pub fn ref_BotDrawDebugPolygons(
        drawPoly: Option<unsafe extern "C" fn(c_int, c_int, *mut f32)>,
        value: c_int,
    );
}

static LOCK: Mutex<()> = Mutex::new(());
static INIT: Once = Once::new();

/// What qcommon and the port's server call upward: support.c (as the
/// oracle server calls it), and q3sv's server
static HOST: qcommon::host::Host = q3ref_server::host::host_with(&q3sv::host::SERVER);

/// The test tree's root (fs_basepath and fs_homepath).
pub fn root() -> PathBuf {
    std::env::temp_dir().join(format!("q3sv-{}", std::process::id()))
}

/// Writes root/baseq3/rel.
pub fn put(rel: &str, data: &[u8]) {
    let p = root().join("baseq3").join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, data).unwrap();
}

/// productid.txt as the game ships it.
fn product_id() -> Vec<u8> {
    const SCRAMBLED: [u8; 152] = [
        220, 129, 255, 108, 244, 163, 171, 55, 133, 65, 199, 36, 140, 222, 53, 99, 65, 171, 175, 232, 236, 193, 210,
        250, 169, 104, 231, 231, 21, 201, 170, 208, 135, 175, 130, 136, 85, 215, 71, 23, 96, 32, 96, 83, 44, 240,
        219, 138, 184, 215, 73, 27, 196, 247, 55, 139, 148, 68, 78, 203, 213, 238, 139, 23, 45, 205, 118, 186, 236,
        230, 231, 107, 212, 1, 10, 98, 30, 20, 116, 180, 216, 248, 166, 35, 45, 22, 215, 229, 35, 116, 250, 167, 117,
        3, 57, 55, 201, 229, 218, 222, 128, 12, 141, 149, 32, 110, 168, 215, 184, 53, 31, 147, 62, 12, 138, 67, 132,
        54, 125, 6, 221, 148, 140, 4, 21, 44, 198, 3, 126, 12, 100, 236, 61, 42, 44, 251, 15, 135, 14, 134, 89, 92,
        177, 246, 152, 106, 124, 78, 118, 80, 28, 42,
    ];
    let mut seed: i32 = 5000;
    SCRAMBLED
        .iter()
        .map(|&b| {
            let c = b ^ (seed & 255) as u8;
            seed = seed.wrapping_mul(69069).wrapping_add(1);
            c
        })
        .collect()
}

pub fn cs(s: &str) -> CString {
    CString::new(s).unwrap()
}

pub unsafe fn get_cvar(name: &str, value: &str, flags: c_int) -> *mut cvar_t {
    let n = cs(name);
    let v = cs(value);
    qcommon::cvar::Cvar_Get(n.as_ptr(), v.as_ptr(), flags)
}

pub fn set_cvar(name: &str, value: &str) {
    let n = cs(name);
    let v = cs(value);
    unsafe {
        qcommon::cvar::Cvar_Get(n.as_ptr(), v.as_ptr(), 0);
        qcommon::cvar::Cvar_Set(n.as_ptr(), v.as_ptr());
    }
}

/// The test pk3 (baseq3/zztest.pk3), which a download may fetch.
pub const TEST_PK3: &str = "baseq3/zztest.pk3";
/// The file in it the scenarios read, so that it is referenced.
pub const TEST_PK3_FILE: &str = "dl/inpak.dat";

fn crc32(d: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in d {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xedb8_8320 } else { c >> 1 };
        }
    }
    !c
}

/// A zip holding one file, stored (not compressed).
fn stored_zip(name: &str, data: &[u8]) -> Vec<u8> {
    let crc = crc32(data);
    let (n, len) = (name.len() as u16, data.len() as u32);
    let mut z = Vec::new();
    // local header
    z.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
    for v in [20u16, 0, 0, 0, 0x21] {
        z.extend_from_slice(&v.to_le_bytes());
    }
    for v in [crc, len, len] {
        z.extend_from_slice(&v.to_le_bytes());
    }
    z.extend_from_slice(&n.to_le_bytes());
    z.extend_from_slice(&0u16.to_le_bytes());
    z.extend_from_slice(name.as_bytes());
    z.extend_from_slice(data);
    // central directory
    let cd = z.len() as u32;
    z.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
    for v in [20u16, 20, 0, 0, 0, 0x21] {
        z.extend_from_slice(&v.to_le_bytes());
    }
    for v in [crc, len, len] {
        z.extend_from_slice(&v.to_le_bytes());
    }
    for v in [n, 0, 0, 0, 0] {
        z.extend_from_slice(&v.to_le_bytes());
    }
    z.extend_from_slice(&0u32.to_le_bytes());
    z.extend_from_slice(&0u32.to_le_bytes());
    z.extend_from_slice(name.as_bytes());
    let cdlen = z.len() as u32 - cd;
    // end of central directory
    z.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    for v in [0u16, 0, 1, 1] {
        z.extend_from_slice(&v.to_le_bytes());
    }
    z.extend_from_slice(&cdlen.to_le_bytes());
    z.extend_from_slice(&cd.to_le_bytes());
    z.extend_from_slice(&0u16.to_le_bytes());
    z
}

/// Whether pak0.pk3 is in the test tree (the shipped maps).
pub static mut HAVE_PAK0: bool = false;

unsafe fn init() {
    use qcommon::common::*;
    Com_InitMemoryForTests(64 << 20, 4 << 20, 192 << 20);
    qcommon::cvar::Cvar_Init();
    qcommon::cmd::Cbuf_Init();
    qcommon::cmd::Cmd_Init();
    com_dedicated.set(q3shared::cvar::CvarRef::from_ptr(get_cvar("dedicated", "0", CVAR_LATCH as c_int)));
    com_developer.set(q3shared::cvar::CvarRef::from_ptr(get_cvar("developer", "1", CVAR_TEMP as c_int)));
    com_logfile.set(q3shared::cvar::CvarRef::from_ptr(get_cvar("logfile", "0", CVAR_TEMP as c_int)));
    com_timescale.set(q3shared::cvar::CvarRef::from_ptr(get_cvar("timescale", "1", (CVAR_CHEAT | CVAR_SYSTEMINFO) as c_int)));
    com_fixedtime.set(q3shared::cvar::CvarRef::from_ptr(get_cvar("fixedtime", "0", CVAR_CHEAT as c_int)));
    com_showtrace.set(q3shared::cvar::CvarRef::from_ptr(get_cvar("com_showtrace", "0", CVAR_CHEAT as c_int)));
    com_dropsim.set(q3shared::cvar::CvarRef::from_ptr(get_cvar("com_dropsim", "0", CVAR_CHEAT as c_int)));
    com_viewlog.set(q3shared::cvar::CvarRef::from_ptr(get_cvar("viewlog", "0", CVAR_CHEAT as c_int)));
    com_speeds.set(q3shared::cvar::CvarRef::from_ptr(get_cvar("com_speeds", "0", 0)));
    com_timedemo.set(q3shared::cvar::CvarRef::from_ptr(get_cvar("timedemo", "0", CVAR_CHEAT as c_int)));
    com_cameraMode.set(q3shared::cvar::CvarRef::from_ptr(get_cvar("com_cameraMode", "0", CVAR_CHEAT as c_int)));
    cl_paused.set(q3shared::cvar::CvarRef::from_ptr(get_cvar("cl_paused", "0", CVAR_ROM as c_int)));
    sv_paused.set(q3shared::cvar::CvarRef::from_ptr(get_cvar("sv_paused", "0", CVAR_ROM as c_int)));
    com_sv_running.set(q3shared::cvar::CvarRef::from_ptr(get_cvar("sv_running", "0", CVAR_ROM as c_int)));
    com_cl_running.set(q3shared::cvar::CvarRef::from_ptr(get_cvar("cl_running", "0", CVAR_ROM as c_int)));
    com_buildScript.set(q3shared::cvar::CvarRef::from_ptr(get_cvar("com_buildScript", "0", 0)));
    com_version.set(q3shared::cvar::CvarRef::from_ptr(get_cvar("version", "Q3 1.32b test", (CVAR_ROM | CVAR_SERVERINFO) as c_int)));
    qcommon::net_chan::Netchan_Init(27960);
    qcommon::vm::VM_Init();

    // the file system, on a tree with pak0 when there is one
    let r = root();
    let _ = std::fs::remove_dir_all(&r);
    put("default.cfg", b"// default\n");
    put("productid.txt", &product_id());
    if let Some(p) = bspgen::pak0() {
        std::os::unix::fs::symlink(p, r.join("baseq3/pak0.pk3")).unwrap();
        HAVE_PAK0 = true;
    }
    put("dl/file.txt", &(0..20000u32).map(|i| (i * 7 % 251) as u8).collect::<Vec<_>>());
    put("dl/small.txt", b"small file\n");
    put("dl/empty.txt", b"");
    // a pk3 that is not id's: a download the server allows once a file in
    // it has been read (it is then in FS_ReferencedPakNames)
    put("zztest.pk3", &stored_zip(TEST_PK3_FILE, &(0..12000u32).map(|i| (i * 13 % 241) as u8).collect::<Vec<_>>()));
    set_cvar("fs_basepath", &r.display().to_string());
    set_cvar("fs_homepath", &r.display().to_string());
    qcommon::files::FS_InitFilesystem();

    // the cvars the game's system calls name (CVARS in compare_server.rs)
    // that the server does not make: made here, so that neither side
    // makes them (a cvar cannot be taken out again, so one the C side
    // made would be there from the start for the port)
    for n in ["g_t0", "g_t1", "g_gametype"] {
        let n = cs(n);
        qcommon::cvar::Cvar_Get(n.as_ptr(), c"".as_ptr(), 0);
    }

    sup_on_error = Some(on_error);
    // the game: support.c's fake module, linked in as the native qagame
    qcommon::host::install_modules(&FAKE_GAME);
    set_cvar("vm_game", "0");
    // the C server first, then the port (its commands are then
    // registered twice: register_commands puts the side's in)
    ref_SV_Init();
    q3sv::sv_init::SV_Init();
    // the port's botlib: the C server's fake table (support.c), behind
    // q3botlib's Rust interface
    q3sv::sv_game::botlib_export =
        Some(Box::leak(Box::new(q3botlib::c_abi::CBotLib(sup_fake_export as *const botlib_export_t))));
    q3ref_server::take_output();
}

/// support.c's fake game module (fake_vmMain, which logs each call) as the
/// native qagame VM_Create runs for `vm_game 0`
static FAKE_GAME: [qcommon::host::NativeModule; 1] = [qcommon::host::NativeModule {
    name: "qagame",
    game: "baseq3",
    dll_entry: fake_dll_entry,
    vm_main: fake_vm_main,
    reset: fake_reset,
}];

/// The engine's system call function the fake module got (dllEntry)
static GAME_SYSCALL: std::sync::Mutex<Option<qcommon::host::SyscallFn>> = std::sync::Mutex::new(None);

fn fake_dll_entry(syscall: qcommon::host::SyscallFn) {
    *GAME_SYSCALL.lock().unwrap() = Some(syscall);
    unsafe { sup_set_game_syscall(game_syscall) };
}

/// support.c's fake module calls the engine through this (behind its C
/// variadic): the 16 arguments it collected
unsafe extern "C" fn game_syscall(args: *mut isize) -> isize {
    let f = GAME_SYSCALL.lock().unwrap().expect("a game system call before dllEntry");
    f(&*(args as *const [isize; qcommon::host::MAX_VMSYSCALL_ARGS]))
}

#[allow(clippy::too_many_arguments)]
unsafe extern "C" fn fake_vm_main(
    command: c_int,
    a0: c_int,
    a1: c_int,
    a2: c_int,
    a3: c_int,
    a4: c_int,
    a5: c_int,
    a6: c_int,
    a7: c_int,
    a8: c_int,
    a9: c_int,
    a10: c_int,
    a11: c_int,
) -> isize {
    let f: qcommon::host::ModuleMainFn = std::mem::transmute(sup_vmMain());
    f(command, a0, a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11)
}

/// (its state is the test's: nothing to put back)
unsafe fn fake_reset() {}

/// Takes the test lock (poison-tolerant) and does the one-time setup.
pub fn setup() -> MutexGuard<'static, ()> {
    let g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    INIT.call_once(|| unsafe {
        qcommon::host::install(&HOST);
        init()
    });
    q3ref_server::take_output();
    g
}

// ---- running one side, catching Com_Error ----

static mut FRAME: *const JmpBuf = std::ptr::null();

unsafe extern "C" fn on_error() {
    if FRAME.is_null() {
        eprintln!("Com_Error outside a test frame");
        std::process::abort();
    }
    longjmp_abortframe(FRAME);
}

unsafe extern "C" fn trampoline(arg: *mut c_void) {
    let f = &mut *(arg as *mut &mut dyn FnMut());
    f();
}

/// Runs f; true when it ended in Com_Error (ERR_DROP or ERR_FATAL), whose
/// longjmp skips f's remaining frames (and their destructors: f must not
/// hold anything that needs one across a call that can fail).
pub fn guarded(mut f: impl FnMut()) -> bool {
    unsafe {
        let mut jb = JmpBuf::new();
        let prev = FRAME;
        FRAME = &jb;
        let mut d: &mut dyn FnMut() = &mut f;
        let r = call_with_abortframe(&mut jb, trampoline, &mut d as *mut &mut dyn FnMut() as *mut c_void);
        FRAME = prev;
        r != 0
    }
}

/// The clock both sides start a comparison at: a second past the last, so
/// qcommon's Com_Error never counts the errors as a stream (more than three
/// within 100 msec make an ERR_FATAL) and the C's static rcon time never
/// throttles a new case.
static mut CLOCK: c_int = 100_000;

pub fn next_clock() -> c_int {
    unsafe {
        CLOCK += 10_000;
        CLOCK
    }
}

// ---- shared state, put back between the sides ----

/// A cvar's state, to put back.
struct CvarSave {
    name: CString,
    string: CString,
    reset: Option<CString>,
    latched: Option<CString>,
    flags: c_int,
    modified: qboolean,
    modification_count: c_int,
}

pub struct Shared {
    gents: Vec<u8>,
    gclients: Vec<u8>,
    cvars: Vec<CvarSave>,
    modified_flags: c_int,
    num_gentities: c_int,
    frame_time: c_int,
}

pub unsafe fn gents_ptr() -> *mut u8 {
    addr_of_mut!(sup_gentities) as *mut u8
}
pub unsafe fn gclients_ptr() -> *mut u8 {
    addr_of_mut!(sup_gameclients) as *mut u8
}
pub fn gents_len() -> usize {
    unsafe { MAX_GENTITIES as usize * sup_gent_size as usize }
}
pub fn gclients_len() -> usize {
    unsafe { MAX_CLIENTS as usize * sup_client_size as usize }
}
/// The game's entity n.
pub unsafe fn gent(n: usize) -> *mut sharedEntity_t {
    gents_ptr().add(n * sup_gent_size as usize) as *mut sharedEntity_t
}
/// The game's client n.
pub unsafe fn gclient(n: usize) -> *mut playerState_t {
    gclients_ptr().add(n * sup_client_size as usize) as *mut playerState_t
}

unsafe fn cstr_opt(p: *const c_char) -> Option<CString> {
    (!p.is_null()).then(|| CStr::from_ptr(p).to_owned())
}

pub fn save_shared() -> Shared {
    unsafe {
        let mut cvars = Vec::new();
        let mut v = qcommon::cvar::cvar_vars;
        while !v.is_null() {
            cvars.push(CvarSave {
                name: CStr::from_ptr((*v).name).to_owned(),
                string: CStr::from_ptr((*v).string).to_owned(),
                reset: cstr_opt((*v).resetString),
                latched: cstr_opt((*v).latchedString),
                flags: (*v).flags,
                modified: (*v).modified,
                modification_count: (*v).modificationCount,
            });
            v = (*v).next;
        }
        Shared {
            gents: std::slice::from_raw_parts(gents_ptr(), gents_len()).to_vec(),
            gclients: std::slice::from_raw_parts(gclients_ptr(), gclients_len()).to_vec(),
            cvars,
            modified_flags: qcommon::cvar::cvar_modifiedFlags,
            num_gentities: sup_num_gentities,
            frame_time: qcommon::common::com_frameTime,
        }
    }
}

/// Sets a cvar's latched value (none: no latch).
unsafe fn set_latched(v: *mut cvar_t, l: Option<&CStr>) {
    if !(*v).latchedString.is_null() {
        qcommon::common::Z_Free((*v).latchedString as *mut c_void);
        (*v).latchedString = std::ptr::null_mut();
    }
    if let Some(l) = l {
        (*v).latchedString = qcommon::common::CopyString(l.as_ptr());
    }
}

pub fn restore_shared(s: &Shared) {
    unsafe {
        std::ptr::copy_nonoverlapping(s.gents.as_ptr(), gents_ptr(), gents_len());
        std::ptr::copy_nonoverlapping(s.gclients.as_ptr(), gclients_ptr(), gclients_len());
        // cvars made since (they cannot be taken out): back to their reset
        // strings, with no flags (a later Cvar_Get ORs its flags in, as a
        // new cvar would get them; with its flags left, a serverinfo cvar
        // one side made would be in the other's serverinfo from the start)
        // and as just made
        let mut v = qcommon::cvar::cvar_vars;
        while !v.is_null() {
            let name = CStr::from_ptr((*v).name);
            if !s.cvars.iter().any(|c| c.name.as_c_str() == name) {
                qcommon::cvar::Cvar_Set2((*v).name, (*v).resetString, 1);
                set_latched(v, None);
                (*v).flags = 0;
                (*v).modified = 1;
                (*v).modificationCount = 1;
            }
            v = (*v).next;
        }
        for c in &s.cvars {
            let v = qcommon::cvar::Cvar_Set2(c.name.as_ptr(), c.string.as_ptr(), 1);
            if v.is_null() {
                continue;
            }
            // the latched value as saved: Cvar_Set2 (as id's) returns before
            // it drops a latched value when the string is unchanged, so a
            // value one side latched (sv_maxclients) would reach the other
            // side's next Cvar_Get
            set_latched(v, c.latched.as_deref());
            // (a Cvar_Get/Cvar_Register on an existing cvar takes its
            // default as the reset string)
            if let Some(r) = &c.reset {
                if cstr_opt((*v).resetString).as_ref() != Some(r) {
                    (*v).resetString = qcommon::common::CopyString(r.as_ptr());
                }
            }
            (*v).flags = c.flags;
            (*v).modified = c.modified;
            (*v).modificationCount = c.modification_count;
        }
        qcommon::cvar::cvar_modifiedFlags = s.modified_flags;
        sup_num_gentities = s.num_gentities;
        qcommon::common::com_frameTime = s.frame_time;
        // anything the side left in the command buffer
        qcommon::cmd::clear_text_for_tests();
    }
}

// ---- the operator commands, the side's in the command table ----

pub const CCMDS: [&str; 17] = [
    "heartbeat",
    "kick",
    "banUser",
    "banClient",
    "clientkick",
    "status",
    "serverinfo",
    "systeminfo",
    "dumpuser",
    "map_restart",
    "sectorlist",
    "map",
    "devmap",
    "spmap",
    "spdevmap",
    "killserver",
    "say",
];

pub fn port_ccmd(name: &str) -> unsafe extern "C" fn() {
    use q3sv::sv_ccmds::*;
    match name {
        "heartbeat" => SV_Heartbeat_f,
        "kick" => SV_Kick_f,
        "banUser" => SV_Ban_f,
        "banClient" => SV_BanNum_f,
        "clientkick" => SV_KickNum_f,
        "status" => SV_Status_f,
        "serverinfo" => SV_Serverinfo_f,
        "systeminfo" => SV_Systeminfo_f,
        "dumpuser" => SV_DumpUser_f,
        "map_restart" => SV_MapRestart_f,
        "sectorlist" => q3sv::sv_world::SV_SectorList_f,
        "map" | "devmap" | "spmap" | "spdevmap" => SV_Map_f,
        "killserver" => SV_KillServer_f,
        "say" => SV_ConSay_f,
        _ => unreachable!(),
    }
}

pub fn ccmd(c: bool, name: &str) -> unsafe extern "C" fn() {
    if c {
        let n = cs(name);
        unsafe { ref_w_ccmd(n.as_ptr()).unwrap() }
    } else {
        port_ccmd(name)
    }
}

/// Puts the side's operator commands in the command table ("say" only
/// when dedicated, as SV_AddOperatorCommands has it).
pub fn register_commands(c: bool) {
    unsafe {
        for name in CCMDS {
            let n = cs(name);
            qcommon::cmd::Cmd_RemoveCommand(n.as_ptr());
            if name == "say" && qcommon::common::com_dedicated.get().integer() == 0 {
                continue;
            }
            qcommon::cmd::Cmd_AddCommand(n.as_ptr(), Some(ccmd(c, name)));
        }
    }
}

// ---- the two runs ----

/// What one side gave: labelled pieces of output and state.
#[derive(Default)]
pub struct Rec {
    pub items: Vec<(String, String)>,
}

impl Rec {
    pub fn push(&mut self, label: impl Into<String>, text: impl Into<String>) {
        self.items.push((label.into(), text.into()));
    }
    /// Internal state (a dump of svs, sv, a client_t, the sectors ...):
    /// recorded only in state mode (`Q3H_STATE=1`, q3testkit::state).
    pub fn state(&mut self, label: impl Into<String>, text: impl FnOnce() -> String) {
        if q3testkit::state::enabled() {
            self.push(label, text());
        }
    }
    /// The output since the last take, under label.
    pub fn out(&mut self, label: impl Into<String>) {
        let o = norm_output(&take_output());
        self.push(label, o);
    }
    /// Runs f guarded; records its output (and whether it failed: then
    /// only up to Com_Error's banner, see cut_at_error).
    pub fn step(&mut self, label: &str, f: impl FnMut()) -> bool {
        let e = guarded(f);
        let o = norm_output(&take_output());
        self.push(label, if e { format!("{}<<Com_Error>>", cut_at_error(&o)) } else { o });
        e
    }
}

/// Up to where Com_Error starts calling into "the server": the end of its
/// banner (ERR_DROP), or its CL_Shutdown (ERR_FATAL, which has no banner:
/// CL_Shutdown, SV_Shutdown, then Sys_Error). Com_Error calls the port's
/// SV_Shutdown whichever side failed (qcommon is shared), so what follows
/// is not the failing side's: on the C side it was the port's shutdown,
/// with the port's own state (its master server address, resolved or not,
/// which made a C-side ERR_FATAL send no heartbeat packets where the port's
/// sent them).
pub fn cut_at_error(s: &str) -> String {
    if let Some(i) = s.find("ERROR: ") {
        if let Some(j) = s[i..].find("********************\n") {
            return s[..i + j].to_string();
        }
    }
    if let Some(i) = s.find("[Sys_Error ") {
        return s[..s[..i].rfind("[CL_Shutdown]\n").unwrap_or(i)].to_string();
    }
    s.to_string()
}

/// Memory the tests hand both sides at the same address (the game's
/// scratch buffer), as (base, length, tag).
pub static mut SHARED_RANGES: Vec<(usize, usize, &'static str)> = Vec::new();

fn name_pointer(v: usize) -> String {
    unsafe {
        let mut r: Vec<(usize, usize, &str)> = SHARED_RANGES.clone();
        r.push((gents_ptr() as usize, gents_len(), "G"));
        r.push((gclients_ptr() as usize, gclients_len(), "P"));
        for (b, n, t) in r {
            if v >= b && v < b + n {
                return format!("{t}+{:x}", v - b);
            }
        }
    }
    "PTR".into()
}

/// A packet's last byte left out: when a message's bits end on a byte
/// boundary, MSG_WriteBits' cursize (bit/8 + 1) takes one byte past them,
/// which the C never wrote (its buffers are uninitialised locals and
/// statics reused across messages).
fn norm_packets(s: &str) -> String {
    if !s.contains("[packet ") {
        return s.to_string();
    }
    s.split_inclusive('\n')
        .map(|l| {
            if l.starts_with("[packet ") && l.ends_with('\n') && l.len() > 4 {
                let t = &l[..l.len() - 1];
                match t.rfind(' ') {
                    Some(i) if t.len() - i == 3 && t[..i].contains(']') => format!("{} ??\n", &t[..i]),
                    _ => l.to_string(),
                }
            } else {
                l.to_string()
            }
        })
        .collect()
}

/// "N files in pk3 files": qcommon's count adds up over every FS_Startup
/// of the process (fs_packFiles), so it depends on what ran before.
fn norm_pk3_count(s: &str) -> String {
    if !s.contains(" files in pk3 files") {
        return s.to_string();
    }
    s.split_inclusive('\n')
        .map(|l| if l.ends_with(" files in pk3 files\n") { "N files in pk3 files\n" } else { l })
        .collect()
}

/// The fake botlib's log prints pointer arguments as bare hex: those into
/// memory both sides share are named by offset, the others (a side's own
/// strings and stack) are left out.
pub fn norm_output(s: &str) -> String {
    let s = &norm_packets(&norm_pk3_count(s));
    if !s.contains("[bot ") {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    for line in s.split_inclusive('\n') {
        if !line.starts_with("[bot ") {
            out.push_str(line);
            continue;
        }
        let mut first = true;
        for tok in line.split(' ') {
            if !first {
                out.push(' ');
            }
            first = false;
            let (t, tail) = match tok.find(|ch: char| ch == ']' || ch == '\n') {
                Some(i) => tok.split_at(i),
                None => (tok, ""),
            };
            if t.len() >= 9 && t.chars().all(|ch| ch.is_ascii_hexdigit()) {
                out.push_str(&name_pointer(usize::from_str_radix(t, 16).unwrap_or(0)));
                out.push_str(tail);
            } else {
                out.push_str(tok);
            }
        }
    }
    out
}

/// The first difference between two texts, with context.
pub fn first_diff(a: &str, b: &str) -> String {
    let i = a.bytes().zip(b.bytes()).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
    let mut lo = i.saturating_sub(300);
    while !a.is_char_boundary(lo) || !b.is_char_boundary(lo) {
        lo -= 1;
    }
    let mut ha = (i + 300).min(a.len());
    while !a.is_char_boundary(ha) {
        ha += 1;
    }
    let mut hb = (i + 300).min(b.len());
    while !b.is_char_boundary(hb) {
        hb += 1;
    }
    format!("at byte {i} (lengths {} and {}):\n--- C ---\n{}\n--- port ---\n{}", a.len(), b.len(), &a[lo..ha], &b[lo..hb])
}

/// Runs f on the C side and then on the port, with the shared state (the
/// game's entities and clients, the cvars, the command buffer, the clock)
/// put back to what it was before f, and compares what they recorded.
pub fn both(what: &str, mut f: impl FnMut(bool, &mut Rec)) {
    let r = both_recs(&mut f);
    compare_recs(what, &r[0], &r[1]);
}

pub fn both_recs(f: &mut dyn FnMut(bool, &mut Rec)) -> [Rec; 2] {
    let clock = next_clock();
    let shared = save_shared();
    let mut out: [Rec; 2] = Default::default();
    for (k, c) in [true, false].into_iter().enumerate() {
        restore_shared(&shared);
        unsafe {
            sup_msec = clock;
        }
        register_commands(c);
        take_output();
        f(c, &mut out[k]);
        out[k].out("trailing output");
        out[k].push("game entities", hex(unsafe { std::slice::from_raw_parts(gents_ptr(), gents_len()) }));
        out[k].push("game clients", hex(unsafe { std::slice::from_raw_parts(gclients_ptr(), gclients_len()) }));
    }
    restore_shared(&shared);
    out
}

pub fn compare_recs(what: &str, a: &Rec, b: &Rec) {
    for (x, y) in a.items.iter().zip(&b.items) {
        if x.0 != y.0 {
            panic!("{what}: the sides took different paths: C at {:?}, port at {:?}", x.0, y.0);
        }
        if x.1 != y.1 {
            // Q3SV_DIFFDIR=<dir>: both sides' text, for diff
            if let Some(d) = std::env::var_os("Q3SV_DIFFDIR") {
                let d = std::path::Path::new(&d);
                let _ = std::fs::write(d.join("c.txt"), &x.1);
                let _ = std::fs::write(d.join("port.txt"), &y.1);
            }
            panic!("{what}: {} differs {}", x.0, first_diff(&x.1, &y.1));
        }
    }
    if a.items.len() != b.items.len() {
        panic!(
            "{what}: C recorded {} items, port {} (C next {:?}, port next {:?})",
            a.items.len(),
            b.items.len(),
            a.items.get(b.items.len()).map(|x| &x.0),
            b.items.get(a.items.len()).map(|x| &x.0)
        );
    }
}

/// Bytes as hex, a run of 16 or more zero bytes as "[n zeros]".
pub fn hex(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len());
    let mut i = 0;
    let mut col = 0;
    while i < b.len() {
        let z = b[i..].iter().take_while(|&&x| x == 0).count();
        if z >= 16 {
            let _ = write!(s, "[{z} zeros]");
            i += z;
            col += 8;
        } else {
            let _ = write!(s, "{:02x}", b[i]);
            i += 1;
            col += 1;
        }
        if col >= 64 {
            s.push('\n');
            col = 0;
        }
    }
    s
}

pub fn bytes_of<T>(v: &T) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v as *const T as *const u8, size_of::<T>()) }
}

pub fn cstr(p: *const c_char) -> String {
    if p.is_null() {
        return "<null>".into();
    }
    unsafe { CStr::from_ptr(p).to_string_lossy().into_owned() }
}

pub fn cbuf(b: &[c_char]) -> String {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(b.as_ptr() as *const u8, n) }).into_owned()
}

// ---- the sides' state ----

pub unsafe fn svs_of(c: bool) -> *mut serverStatic_t {
    if c {
        addr_of_mut!(ref_svs)
    } else {
        addr_of_mut!(q3sv::sv_main::svs)
    }
}

pub unsafe fn sv_of(c: bool) -> *mut server_t {
    if c {
        addr_of_mut!(ref_sv)
    } else {
        addr_of_mut!(q3sv::sv_main::sv)
    }
}

pub unsafe fn gvm_of(c: bool) -> *mut *mut qcommon::vm::Vm {
    if c {
        addr_of_mut!(ref_gvm)
    } else {
        addr_of_mut!(q3sv::sv_main::gvm)
    }
}

pub unsafe fn sectors_of(c: bool) -> (*const u8, usize) {
    if c {
        (addr_of!(ref_sv_worldSectors) as *const u8, ref_w_worldSector_layout[0])
    } else {
        (addr_of!(q3sv::sv_world::sv_worldSectors) as *const u8, size_of::<q3sv::sv_world::worldSector_t>())
    }
}

/// A pointer as an index into an array (-1 for NULL, "out" past it).
pub fn index_in(p: *const u8, base: *const u8, size: usize, n: usize) -> String {
    if p.is_null() {
        return "-1".into();
    }
    let off = (p as isize).wrapping_sub(base as isize);
    if off < 0 || off as usize >= size * n || off as usize % size != 0 {
        return format!("out({off})");
    }
    format!("{}", off as usize / size)
}

pub fn sv_maxclients_of() -> usize {
    q3sv::sv_main::sv_maxclients.get().integer().max(0) as usize
}

/// The world sectors: each one's axis, dist, children and its entities.
pub unsafe fn dump_sectors(c: bool) -> String {
    let (base, size) = sectors_of(c);
    let n = if c { ref_sv_numworldSectors } else { q3sv::sv_world::sv_numworldSectors } as usize;
    let sv = sv_of(c);
    let svbase = addr_of!((*sv).svEntities) as *const u8;
    let mut s = format!("{n} sectors\n");
    for i in 0..n {
        let p = base.add(i * size);
        let axis = *(p as *const c_int);
        let dist = *(p.add(4) as *const f32);
        let ch0 = *(p.add(8) as *const *const u8);
        let ch1 = *(p.add(16) as *const *const u8);
        let ents = *(p.add(24) as *const *const u8);
        let _ = writeln!(
            s,
            "{i}: axis {axis} dist {:08x} children {} {} ents {}",
            dist.to_bits(),
            index_in(ch0, base, size, 64),
            index_in(ch1, base, size, 64),
            index_in(ents, svbase, size_of::<svEntity_t>(), MAX_GENTITIES as usize)
        );
    }
    s
}

/// One svEntity_t, its pointers as indexes.
pub unsafe fn dump_sventity(c: bool, i: usize) -> String {
    let sv = sv_of(c);
    let e = &(*sv).svEntities[i];
    let (base, size) = sectors_of(c);
    let svbase = addr_of!((*sv).svEntities) as *const u8;
    let mut copy = *e;
    copy.worldSector = null_mut();
    copy.nextEntityInWorldSector = null_mut();
    format!(
        "sector {} next {} {}",
        index_in(e.worldSector as *const u8, base, size, 64),
        index_in(e.nextEntityInWorldSector as *const u8, svbase, size_of::<svEntity_t>(), MAX_GENTITIES as usize),
        hex(bytes_of(&copy))
    )
}

/// server_t: its fields, the configstrings as strings, the svEntities
/// that are not all zero.
pub unsafe fn dump_sv(c: bool) -> String {
    let sv = &*sv_of(c);
    let mut s = format!(
        "state {} restarting {} serverId {} restartedServerId {} checksumFeed {} checksumFeedServerId {} snapshotCounter {} timeResidual {} nextFrameTime {} gentitySize {} num_entities {} gameClientSize {} restartTime {}\n",
        sv.state as c_int, sv.restarting, sv.serverId, sv.restartedServerId, sv.checksumFeed, sv.checksumFeedServerId,
        sv.snapshotCounter, sv.timeResidual, sv.nextFrameTime, sv.gentitySize, sv.num_entities, sv.gameClientSize,
        sv.restartTime
    );
    let _ = writeln!(
        s,
        "gentities {} gameClients {} entityParsePoint {}",
        index_in(sv.gentities as *const u8, gents_ptr(), 1, gents_len()),
        index_in(sv.gameClients as *const u8, gclients_ptr(), 1, gclients_len()),
        if sv.entityParsePoint.is_null() {
            "-1".to_string()
        } else {
            format!("{}", sv.entityParsePoint.offset_from(qcommon::cm::load::CM_EntityString()))
        }
    );
    for (i, m) in sv.models.iter().enumerate() {
        if !m.is_null() {
            let _ = writeln!(s, "model {i} set");
        }
    }
    for (i, p) in sv.configstrings.iter().enumerate() {
        if !p.is_null() {
            let t = cstr(*p);
            if !t.is_empty() {
                let _ = writeln!(s, "cs {i}: {t}");
            }
        } else {
            let _ = writeln!(s, "cs {i}: NULL");
        }
    }
    for i in 0..MAX_GENTITIES as usize {
        let e = &sv.svEntities[i];
        if bytes_of(e).iter().any(|&b| b != 0) {
            let _ = writeln!(s, "svEntity {i}: {}", dump_sventity(c, i));
        }
    }
    s
}

/// A client_t, its pointers as what they point to.
pub unsafe fn dump_client(cl: *const client_t) -> String {
    let cl = &*cl;
    let mut copy: Box<client_t> = Box::new(std::mem::zeroed());
    std::ptr::copy_nonoverlapping(cl, &mut *copy, 1);
    copy.gentity = null_mut();
    copy.netchan_start_queue = null_mut();
    copy.netchan_end_queue = null_mut();
    copy.downloadBlocks = [null_mut(); 8];
    copy.download = (cl.download != 0) as c_int;
    // the last byte of a fragmented message may be one the C never wrote
    // (see norm_packets)
    let ul = cl.netchan.unsentLength;
    if ul > 0 && (ul as usize) <= copy.netchan.unsentBuffer.len() {
        copy.netchan.unsentBuffer[ul as usize - 1] = 0;
    }
    let mut s = format!(
        "gentity {}\n",
        index_in(cl.gentity as *const u8, gents_ptr(), sup_gent_size as usize, MAX_GENTITIES as usize)
    );
    // the queue: each message's bytes; where the end pointer points
    let mut q = cl.netchan_start_queue;
    let mut k = 0;
    let mut end = if cl.netchan_end_queue == addr_of!(cl.netchan_start_queue) as *mut _ {
        "start".to_string()
    } else if cl.netchan_end_queue.is_null() {
        "NULL".to_string()
    } else {
        "?".to_string()
    };
    while !q.is_null() {
        if q as usize % align_of::<netchan_buffer_t>() != 0 {
            // a pointer out of freed zone memory (Z_Free fills it with 0xaa)
            let _ = writeln!(s, "queued {k}: bad pointer {q:p}");
            break;
        }
        let m = &(*q).msg;
        let _ = writeln!(
            s,
            "queued {k}: cursize {} readcount {} bit {} {}",
            m.cursize,
            m.readcount,
            m.bit,
            hex(std::slice::from_raw_parts(m.data, m.cursize.max(0) as usize))
        );
        if cl.netchan_end_queue == addr_of_mut!((*q).next) {
            end = format!("next of {k}");
        }
        q = (*q).next;
        k += 1;
    }
    let _ = writeln!(s, "queue end: {end}");
    for i in 0..8 {
        if !cl.downloadBlocks[i].is_null() {
            let _ = writeln!(
                s,
                "download block {i}: {}",
                hex(std::slice::from_raw_parts(cl.downloadBlocks[i], cl.downloadBlockSize[i].clamp(0, 2048) as usize))
            );
        }
    }
    // the big arrays as text, the rest as bytes
    let _ = writeln!(s, "userinfo {}", cbuf(&cl.userinfo));
    for i in 0..MAX_RELIABLE_COMMANDS as usize {
        let t = cbuf(&cl.reliableCommands[i]);
        if !t.is_empty() {
            let _ = writeln!(s, "reliable {i}: {t}");
        }
    }
    let _ = writeln!(s, "lastClientCommandString {}", cbuf(&cl.lastClientCommandString));
    copy.userinfo = [0; 1024];
    copy.reliableCommands = [[0; 1024]; 64];
    copy.lastClientCommandString = [0; 1024];
    let _ = writeln!(s, "netchan remote {:?}", bytes_of(&cl.netchan.remoteAddress));
    let _ = writeln!(s, "{}", hex(bytes_of(&*copy)));
    s
}

/// The snapshot entities the client's frames use.
pub unsafe fn dump_client_frames(c: bool, cl: *const client_t) -> String {
    let svs = &*svs_of(c);
    let mut s = String::new();
    if svs.snapshotEntities.is_null() || svs.numSnapshotEntities <= 0 {
        return s;
    }
    for f in 0..PACKET_BACKUP as usize {
        let fr = &(*cl).frames[f];
        for k in 0..fr.num_entities.clamp(0, 256) {
            let e = &*svs.snapshotEntities.add(((fr.first_entity + k) % svs.numSnapshotEntities) as usize);
            let _ = writeln!(s, "frame {f} ent {k}: {}", hex(bytes_of(e)));
        }
    }
    s
}

/// serverStatic_t, with its clients (sv_maxclients of them).
pub unsafe fn dump_svs(c: bool) -> String {
    let svs = &*svs_of(c);
    let mut s = format!(
        "initialized {} time {} snapFlagServerBit {} numSnapshotEntities {} nextSnapshotEntities {} nextHeartbeatTime {}\n",
        svs.initialized, svs.time, svs.snapFlagServerBit, svs.numSnapshotEntities, svs.nextSnapshotEntities,
        svs.nextHeartbeatTime
    );
    for (i, ch) in svs.challenges.iter().enumerate() {
        if bytes_of(ch).iter().any(|&b| b != 0) {
            let _ = writeln!(s, "challenge {i}: {}", hex(bytes_of(ch)));
        }
    }
    let _ = writeln!(s, "redirect {}", hex(bytes_of(&svs.redirectAddress)));
    let _ = writeln!(s, "authorize {}", hex(bytes_of(&svs.authorizeAddress)));
    if !svs.clients.is_null() {
        for i in 0..sv_maxclients_of() {
            let cl = svs.clients.add(i);
            let _ = writeln!(s, "client {i}:\n{}", dump_client(cl));
            let _ = writeln!(s, "{}", dump_client_frames(c, cl));
        }
    } else {
        s.push_str("no clients\n");
    }
    s
}

/// Field offsets the port must share with the C (struct, field, offset).
pub fn port_layout() -> Vec<(&'static str, usize)> {
    vec![
        ("client_t", size_of::<client_t>()),
        ("client_t.gentity", offset_of!(client_t, gentity)),
        ("client_t.frames", offset_of!(client_t, frames)),
        ("client_t.netchan", offset_of!(client_t, netchan)),
        ("client_t.netchan_end_queue", offset_of!(client_t, netchan_end_queue)),
        ("server_t", size_of::<server_t>()),
        ("server_t.svEntities", offset_of!(server_t, svEntities)),
        ("server_t.restartTime", offset_of!(server_t, restartTime)),
        ("serverStatic_t", size_of::<serverStatic_t>()),
        ("serverStatic_t.authorizeAddress", offset_of!(serverStatic_t, authorizeAddress)),
        ("svEntity_t", size_of::<svEntity_t>()),
        ("clientSnapshot_t", size_of::<clientSnapshot_t>()),
        ("sharedEntity_t", size_of::<sharedEntity_t>()),
        ("botlib_import_t", size_of::<botlib_import_t>()),
        ("netchan_buffer_t", size_of::<netchan_buffer_t>()),
    ]
}

/// A netadr_t for a.b.c.d:port.
pub fn ip(a: u8, b: u8, c: u8, d: u8, port: u16) -> netadr_t {
    let mut n: netadr_t = unsafe { std::mem::zeroed() };
    n.type_ = qcommon::net_chan::NA_IP;
    n.ip = [a, b, c, d];
    n.port = port.to_be();
    n
}

/// SV_GameSystemCalls on the port's side, as the C oracle's runs: its
/// pointers through the VM the last vm_call entered (qcommon's currentVM,
/// the native stand-in), or none (NULL pointers), as VM_ArgPtr.
pub unsafe fn port_game_syscalls(args: &[isize]) -> isize {
    let mut a = [0isize; 16];
    a[..args.len()].copy_from_slice(args);
    let empty = qcommon::vm::Vm::EMPTY;
    let vm = qcommon::vm::currentVM;
    q3sv::sv_game::SV_GameSystemCalls(if vm.is_null() { &empty } else { &*vm }, &a)
}
