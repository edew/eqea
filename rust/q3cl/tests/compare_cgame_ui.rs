//! cl_cgame.c and cl_ui.c, port against the C (q3ref-client, `ref_*`):
//! the cgame and ui system call tables trap by trap (returns, the buffers
//! they fill, the log of prints and of the renderer and botlib stand-ins),
//! the snapshot/usercmd/gamestate queries on generated client state, the
//! server browser lists (LAN_*) on generated operation sequences, the cd
//! key, server commands and configstrings, and the client's view of server
//! time (CL_SetCGameTime, CL_AdjustTimeDelta).
//!
//! A fake native Vm is put in currentVM (the C's VM_ArgPtr reads it),
//! so VM_ArgPtr hands the tests' own pointers through unchanged.
//!
//! What the traps reach outside these two files is each side's own (keys,
//! sound, console, cl_main) or shared (qcommon: cvars, the tokenizer, the
//! hunk). Traps into shared state that a run changes (cvars, the cd key)
//! are run with the state put back between the sides. Not exercised here
//! (they need a file system, a VM, a demo or the server): the FS traps,
//! LAN_LoadCachedServers/LAN_SaveServersToCache, CL_InitCGame/CL_InitUI,
//! the CM traps, S_RegisterSound of an unknown name and the background
//! track (files), the cinematic traps on a real handle, the server status
//! trap, CG_SENDCONSOLECOMMAND/UI_CMD_EXECUTETEXT, CG_REAL_TIME (the
//! clock), and cl_activeAction in CL_FirstSnapshot (the command buffer).
//! The sound traps run on both sides' own snd_dma set up as
//! compare_sound.rs does; the ping traps on generated cl_pinglists.
#![allow(static_mut_refs, non_snake_case, clippy::missing_safety_doc)]

mod common;

use q3shared::cvar::CvarRef;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::mem::size_of;
use std::ptr::{addr_of, addr_of_mut, null_mut};

use common::*;
use proptest::prelude::*;
use q3cl::{cl_cgame as pcg, cl_main as pmain, cl_ui as pui};

extern "C" {
    fn ref_CL_CgameSystemCalls(args: *mut isize) -> isize;
    fn ref_CL_UISystemCalls(args: *mut isize) -> isize;
    fn ref_CL_SetCGameTime();
    fn ref_CL_AdjustTimeDelta();
    fn ref_CL_GetServerCommand(n: c_int) -> c_int;
    fn ref_CL_GetParseEntityState(n: c_int, state: *mut entityState_t) -> c_int;
    fn ref_CL_ShutdownCGame();
    fn ref_CL_ShutdownUI();
    fn ref_CL_GameCommand() -> c_int;
    fn ref_UI_GameCommand() -> c_int;
    fn ref_UI_usesUniqueCDKey() -> c_int;
    fn ref_cl_ui_CLUI_GetCDKey(buf: *mut c_char, buflen: c_int);
    fn ref_cl_ui_LAN_CompareServers(source: c_int, sortKey: c_int, sortDir: c_int, s1: c_int, s2: c_int) -> c_int;
    fn ref_cl_ui_FloatAsInt(f: f32) -> c_int;
    fn ref_cl_cgame_FloatAsInt(f: f32) -> c_int;

    static mut ref_cl: clientActive_t;
    static mut ref_clc: clientConnection_t;
    static mut ref_cls: clientStatic_t;
    static mut ref_cgvm: *mut c_void;
    static mut ref_uivm: *mut c_void;
    static mut ref_cl_timeNudge: *mut cvar_t;
    static mut ref_cl_showTimeDelta: *mut cvar_t;
    static mut ref_cl_freezeDemo: *mut cvar_t;
    static mut ref_cl_timedemo: *mut cvar_t;
    static mut ref_cl_activeAction: *mut cvar_t;

    // qcommon's (shared by both sides)
    fn Cmd_TokenizeString(text: *const c_char);
    fn Cmd_Argc() -> c_int;
    fn Cmd_Argv(arg: c_int) -> *mut c_char;
    fn Cvar_VariableString(name: *const c_char) -> *mut c_char;
    static mut com_sv_running: *mut cvar_t;
    static mut com_timescale: *mut cvar_t;
    static mut sv_paused: *mut cvar_t;
    static mut cl_paused: *mut cvar_t;
    static mut cvar_modifiedFlags: c_int;
    // the shim's
    static mut cl_cdkey: [c_char; 34];
}

fn cfg(cases: u32) -> ProptestConfig {
    ProptestConfig { cases, failure_persistence: None, ..ProptestConfig::default() }
}

// ---------------------------------------------------------------------------
// helpers

/// A trap's argument array (the C's syscall callers hand 16)
fn args(v: &[isize]) -> [isize; 16] {
    let mut a = [0isize; 16];
    a[..v.len()].copy_from_slice(v);
    a
}

/// A float argument as a QVM passes it: its bits, sign-extended
fn fa(f: f32) -> isize {
    f.to_bits() as i32 as isize
}

/// A C string as bytes with its NUL
fn cz(s: &str) -> Vec<u8> {
    let mut v = s.as_bytes().to_vec();
    v.push(0);
    v
}

/// One side's copies of a trap's buffers, 8-byte aligned.
struct Bufs(Vec<Vec<u64>>, Vec<usize>);

impl Bufs {
    fn new(src: &[Vec<u8>]) -> Bufs {
        let mut v = Vec::new();
        let mut l = Vec::new();
        for b in src {
            let mut w = vec![0u64; b.len().div_ceil(8).max(1)];
            unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), w.as_mut_ptr() as *mut u8, b.len()) };
            v.push(w);
            l.push(b.len());
        }
        Bufs(v, l)
    }
    fn ptrs(&mut self) -> Vec<isize> {
        self.0.iter_mut().map(|w| w.as_mut_ptr() as isize).collect()
    }
    fn bytes(&self, i: usize) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.0[i].as_ptr() as *const u8, self.1[i]) }
    }
}

/// Runs a trap on the port and then on the C, each with its own copy of
/// `bufs` (`mk` builds the arguments from that side's buffer addresses),
/// and compares the return (a buffer's address counts as that buffer), the
/// log and the buffers. Returns the port's return and its buffers.
fn same_trap(what: &str, cg: bool, bufs: &[Vec<u8>], mk: impl Fn(&[isize]) -> Vec<isize>) -> (isize, Bufs) {
    fake_vm();
    let mut pb = Bufs::new(bufs);
    let mut cb = Bufs::new(bufs);
    let pp = pb.ptrs();
    let cp = cb.ptrs();
    let pa = args(&mk(&pp));
    let mut ca = args(&mk(&cp));
    unsafe {
        take_log();
        q3ref_client::shim_register_next = 1;
        let rp = if cg {
            pcg::CL_CgameSystemCalls(&*qcommon::vm::currentVM, &pa)
        } else {
            pui::CL_UISystemCalls(&*qcommon::vm::currentVM, &pa)
        };
        let lp = take_log();
        q3ref_client::shim_register_next = 1;
        let rc = if cg { ref_CL_CgameSystemCalls(ca.as_mut_ptr()) } else { ref_CL_UISystemCalls(ca.as_mut_ptr()) };
        let lc = take_log();
        let norm = |r: isize, p: &[isize]| p.iter().position(|&q| r != 0 && q == r).map_or(r, |i| -1_000_000 - i as isize);
        assert_eq!(norm(rp, &pp), norm(rc, &cp), "{what}: return (port left, C right)");
        assert_eq!(lp, lc, "{what}: log (port left, C right)");
        for i in 0..bufs.len() {
            let (a, b) = (pb.bytes(i), cb.bytes(i));
            if let Some(k) = (0..a.len()).find(|&k| a[k] != b[k]) {
                panic!("{what}: buffer {i} differs at byte {k} (port {:#04x}, C {:#04x})", a[k], b[k]);
            }
        }
        (rp, pb)
    }
}

/// assert_same, with a fast path for the big structs
fn same_bytes<T>(what: &str, port: &T, c: &T) {
    if bytes_of(port) != bytes_of(c) {
        assert_same(what, port, c);
    }
}

unsafe fn zero<T>(p: *mut T) {
    std::ptr::write_bytes(p, 0, 1);
}

/// Both sides' cl, clc and cls zeroed
unsafe fn reset_client() {
    zero(addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).cl));
    zero(addr_of_mut!(ref_cl));
    zero(addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).clc));
    zero(addr_of_mut!(ref_clc));
    zero(addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).cls));
    zero(addr_of_mut!(ref_cls));
}

/// The port's cl, clc and cls copied to the C's
unsafe fn copy_client() {
    std::ptr::copy_nonoverlapping(addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).cl), addr_of_mut!(ref_cl), 1);
    std::ptr::copy_nonoverlapping(addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).clc), addr_of_mut!(ref_clc), 1);
    std::ptr::copy_nonoverlapping(addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).cls), addr_of_mut!(ref_cls), 1);
}

/// What the ui and cgame see of both sides' client (common::client_view);
/// in state mode cl, clc and cls byte for byte too.
unsafe fn same_client(what: &str) {
    same_view(what, true);
    if state() {
        same_bytes(&format!("{what}: cl"), &*addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).cl), &*addr_of!(ref_cl));
        same_bytes(&format!("{what}: clc"), &*addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).clc), &*addr_of!(ref_clc));
        same_bytes(&format!("{what}: cls"), &*addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).cls), &*addr_of!(ref_cls));
    }
}

/// Pseudo-random bytes over a value
unsafe fn fill<T>(p: *mut T, seed: u64) {
    let b = p as *mut u8;
    let mut s = seed | 1;
    for i in 0..size_of::<T>() {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        *b.add(i) = s as u8;
    }
}

/// A string into a C char array (cut, terminated)
fn put_str(dst: &mut [c_char], s: &str) {
    let n = s.len().min(dst.len() - 1);
    for (i, b) in s.as_bytes()[..n].iter().enumerate() {
        dst[i] = *b as c_char;
    }
    dst[n] = 0;
}

fn cvar(name: &CStr, value: &CStr) -> *mut cvar_t {
    unsafe { Cvar_Get(name.as_ptr(), value.as_ptr(), 0) }
}

/// The cvars cl_cgame.c reads, the same cvar_t on both sides
unsafe fn client_cvars() {
    pmain::cl_timeNudge.set(CvarRef::from_ptr(cvar(c"cl_timeNudge", c"0")));
    ref_cl_timeNudge = pmain::cl_timeNudge.as_ptr();
    pmain::cl_showTimeDelta.set(CvarRef::from_ptr(cvar(c"cl_showTimeDelta", c"0")));
    ref_cl_showTimeDelta = pmain::cl_showTimeDelta.as_ptr();
    pmain::cl_freezeDemo.set(CvarRef::from_ptr(cvar(c"cl_freezeDemo", c"0")));
    ref_cl_freezeDemo = pmain::cl_freezeDemo.as_ptr();
    pmain::cl_timedemo.set(CvarRef::from_ptr(cvar(c"timedemo", c"0")));
    ref_cl_timedemo = pmain::cl_timedemo.as_ptr();
    pmain::cl_activeAction.set(CvarRef::from_ptr(cvar(c"activeAction", c"")));
    ref_cl_activeAction = pmain::cl_activeAction.as_ptr();
    com_sv_running = cvar(c"sv_running", c"0");
    com_timescale = cvar(c"timescale", c"1");
    sv_paused = cvar(c"sv_paused", c"0");
    cl_paused = cvar(c"cl_paused", c"0");
    set_cvar("activeAction", "");
    set_cvar("timedemo", "0");
}

fn argv_now() -> Vec<String> {
    unsafe { (0..Cmd_Argc()).map(|i| cstr(Cmd_Argv(i))).collect() }
}

// ---------------------------------------------------------------------------
// FloatAsInt and the math traps

proptest! {
    #![proptest_config(cfg(3000))]
    #[test]
    fn math_traps(x in any::<u32>(), y in any::<u32>(), which in 0usize..7, ui in any::<bool>()) {
        let _g = setup();
        let (fx, fy) = (f32::from_bits(x), f32::from_bits(y));
        let cgt = [CG_SIN, CG_COS, CG_ATAN2, CG_SQRT, CG_FLOOR, CG_CEIL, CG_ACOS];
        let uit = [UI_SIN, UI_COS, UI_ATAN2, UI_SQRT, UI_FLOOR, UI_CEIL];
        let cg = !ui || which == 6;
        let t = (if cg { cgt[which] } else { uit[which] }) as isize;
        same_trap(&format!("math trap {t} on {x:#x} {y:#x}"), cg, &[], |_| vec![t, fa(fx), fa(fy)]);
        unsafe {
            prop_assert_eq!(q3shared::FloatAsInt(fx), ref_cl_cgame_FloatAsInt(fx));
            prop_assert_eq!(q3shared::FloatAsInt(fx), ref_cl_ui_FloatAsInt(fx));
        }
    }
}

// ---------------------------------------------------------------------------
// memset, memcpy, strncpy

proptest! {
    #![proptest_config(cfg(1000))]
    #[test]
    fn mem_traps(dst in prop::collection::vec(any::<u8>(), 64), src in prop::collection::vec(any::<u8>(), 64),
                 nul in 0usize..64, len in 0usize..=64, val in any::<i32>(), which in 0usize..3, ui in any::<bool>()) {
        let _g = setup();
        let mut src = src;
        src[nul] = 0;
        let t = (if ui { [UI_MEMSET, UI_MEMCPY, UI_STRNCPY][which] } else { [CG_MEMSET, CG_MEMCPY, CG_STRNCPY][which] }) as isize;
        same_trap(&format!("mem trap {t}"), !ui, &[dst, src], |p| match which {
            0 => vec![t, p[0], val as isize, len as isize],
            _ => vec![t, p[0], p[1], len as isize],
        });
    }
}

// ---------------------------------------------------------------------------
// the renderer traps (the shim logs every call)

proptest! {
    #![proptest_config(cfg(1000))]
    #[test]
    fn renderer_traps(which in 0usize..22, ui in any::<bool>(), ints in prop::collection::vec(any::<i32>(), 8),
                      floats in prop::collection::vec(any::<u32>(), 9), name in "[a-z/_.]{0,16}",
                      name2 in "[a-z/_.]{0,16}", blob in prop::collection::vec(any::<u8>(), 2048)) {
        let _g = setup();
        let f = |i: usize| fa(f32::from_bits(floats[i]));
        let small = |i: usize, m: i32| (ints[i].rem_euclid(m)) as isize;
        let font = vec![0u8; size_of::<fontInfo_t>()];
        let refent = blob[..size_of::<refEntity_t>().min(blob.len())].to_vec();
        let refdef = blob[..size_of::<refdef_t>().min(blob.len())].to_vec();
        let vecs = blob[..48].to_vec();
        let what = format!("renderer trap {which} ui {ui}");
        // (cgame trap, ui trap or none, buffers, args)
        let (cgt, uit): (cgameImport_t, Option<uiImport_t>) = match which {
            0 => (CG_R_REGISTERMODEL, Some(UI_R_REGISTERMODEL)),
            1 => (CG_R_REGISTERSKIN, Some(UI_R_REGISTERSKIN)),
            2 => (CG_R_REGISTERSHADER, None),
            3 => (CG_R_REGISTERSHADERNOMIP, Some(UI_R_REGISTERSHADERNOMIP)),
            4 => (CG_R_LOADWORLDMAP, None),
            5 => (CG_R_CLEARSCENE, Some(UI_R_CLEARSCENE)),
            6 => (CG_R_REGISTERFONT, Some(UI_R_REGISTERFONT)),
            7 => (CG_R_ADDREFENTITYTOSCENE, Some(UI_R_ADDREFENTITYTOSCENE)),
            8 => (CG_R_ADDPOLYTOSCENE, Some(UI_R_ADDPOLYTOSCENE)),
            9 => (CG_R_ADDPOLYSTOSCENE, None),
            10 => (CG_R_LIGHTFORPOINT, None),
            11 => (CG_R_ADDLIGHTTOSCENE, Some(UI_R_ADDLIGHTTOSCENE)),
            12 => (CG_R_ADDADDITIVELIGHTTOSCENE, None),
            13 => (CG_R_RENDERSCENE, Some(UI_R_RENDERSCENE)),
            14 => (CG_R_SETCOLOR, Some(UI_R_SETCOLOR)),
            15 => (CG_R_DRAWSTRETCHPIC, Some(UI_R_DRAWSTRETCHPIC)),
            16 => (CG_R_MODELBOUNDS, Some(UI_R_MODELBOUNDS)),
            17 => (CG_R_LERPTAG, Some(UI_CM_LERPTAG)),
            18 => (CG_R_REMAP_SHADER, Some(UI_R_REMAP_SHADER)),
            19 => (CG_GET_ENTITY_TOKEN, None),
            20 => (CG_R_INPVS, None),
            _ => (CG_CM_MARKFRAGMENTS, None),
        };
        let cg = !ui || uit.is_none();
        let t = if cg { cgt as isize } else { uit.unwrap() as isize };
        let bufs: Vec<Vec<u8>> = match which {
            0..=5 | 18 => vec![cz(&name), cz(&name2), cz("0.5")],
            6 => vec![cz(&name), font],
            7 => vec![refent],
            13 => vec![refdef],
            8 | 9 | 10 | 11 | 12 | 14 | 16 | 20 => vec![blob.clone(), vecs.clone(), vecs.clone(), vecs],
            17 => vec![vec![0u8; size_of::<orientation_t>()], cz(&name)],
            19 => vec![vec![0u8; 64]],
            _ => vec![],
        };
        same_trap(&what, cg, &bufs, |p| match which {
            0..=5 => vec![t, p[0]],
            6 => vec![t, p[0], small(0, 64), p[1]],
            7 | 13 => vec![t, p[0]],
            8 => vec![t, ints[0] as isize, small(1, 5), p[0]],
            9 => vec![t, ints[0] as isize, small(1, 5), p[0], small(2, 4)],
            10 => vec![t, p[0], p[1], p[2], p[3]],
            11 | 12 => vec![t, p[1], f(0), f(1), f(2), f(3)],
            14 => vec![t, if ints[0] & 1 == 0 { 0 } else { p[1] }],
            15 => vec![t, f(0), f(1), f(2), f(3), f(4), f(5), f(6), f(7), ints[0] as isize],
            16 => vec![t, ints[0] as isize, p[1], p[2]],
            17 => vec![t, p[0], ints[0] as isize, ints[1] as isize, ints[2] as isize, f(0), p[1]],
            18 => vec![t, p[0], p[1], p[2]],
            19 => vec![t, p[0], 1 + small(0, 64)],
            20 => vec![t, p[1], p[2]],
            _ => vec![t, small(0, 10), 0, 0, small(1, 100), 0, small(2, 100), 0],
        });
    }
}

// ---------------------------------------------------------------------------
// prints, cvars, the command arguments, the time, the hunk, PC_*, the snap

proptest! {
    #![proptest_config(cfg(1000))]
    #[test]
    fn engine_traps(which in 0usize..21, ui in any::<bool>(), text in "[ -~]{0,40}", line in "[a-z0-9 \"]{0,40}",
                    value in "[ -~]{0,20}", n in -2i32..8, len in 1i32..48, ms in any::<i32>(),
                    fl in any::<u32>(), bit in 0usize..3, v3 in prop::collection::vec(-1e6f32..1e6, 3)) {
        let _g = setup();
        let name = c"cg_test_cvar";
        let what = format!("engine trap {which} ui {ui}");
        let cg = !ui;
        let restore = || {
            set_cvar("cg_test_cvar", "start");
            unsafe { cvar_modifiedFlags = 0 };
        };
        restore();
        let after = || unsafe { (cstr(Cvar_VariableString(name.as_ptr())), cvar_modifiedFlags) };
        let vec3: Vec<u8> = v3.iter().flat_map(|f| f.to_ne_bytes()).collect();
        let tw = |c: cgameImport_t, u: uiImport_t| if cg { c as isize } else { u as isize };
        match which {
            0 => { same_trap(&what, cg, &[cz(&text)], |p| vec![tw(CG_PRINT, UI_PRINT), p[0]]); }
            1 => { set_msec(ms); same_trap(&what, cg, &[], |_| vec![tw(CG_MILLISECONDS, UI_MILLISECONDS)]); }
            2 => {
                let c = CString::new(line.clone()).unwrap();
                unsafe { Cmd_TokenizeString(c.as_ptr()) };
                same_trap(&what, cg, &[], |_| vec![tw(CG_ARGC, UI_ARGC)]);
                same_trap(&what, cg, &[vec![0x55; 48]], |p| vec![tw(CG_ARGV, UI_ARGV), n as isize, p[0], len as isize]);
                same_trap(&what, true, &[vec![0x55; 48]], |p| vec![CG_ARGS as isize, p[0], len as isize]);
            }
            3 => {
                set_cvar("cg_test_cvar", &value);
                same_trap(&what, cg, &[cz("cg_test_cvar"), vec![0x55; 48]], |p| {
                    vec![tw(CG_CVAR_VARIABLESTRINGBUFFER, UI_CVAR_VARIABLESTRINGBUFFER), p[0], p[1], len as isize]
                });
            }
            4 | 5 | 6 | 7 => {
                // traps that change the cvar: each side from the same start
                let bufs = [cz("cg_test_cvar"), cz(&value)];
                let mk = |p: &[isize]| match which {
                    4 => vec![tw(CG_CVAR_SET, UI_CVAR_SET), p[0], p[1]],
                    5 => vec![UI_CVAR_SETVALUE as isize, p[0], fa(f32::from_bits(fl))],
                    6 => vec![UI_CVAR_RESET as isize, p[0]],
                    _ => vec![UI_CVAR_CREATE as isize, p[0], p[1], 0],
                };
                let cgw = cg && which == 4;
                let mut pb = Bufs::new(&bufs);
                let pp = pb.ptrs();
                let mut cb = Bufs::new(&bufs);
                let cp = cb.ptrs();
                fake_vm();
                unsafe {
                    take_log();
                    let a = args(&mk(&pp));
                    let rp = if cgw { pcg::CL_CgameSystemCalls(&*qcommon::vm::currentVM, &a) } else { pui::CL_UISystemCalls(&*qcommon::vm::currentVM, &a) };
                    let (sp, lp) = (after(), take_log());
                    restore();
                    take_log();
                    let mut a = args(&mk(&cp));
                    let rc = if cgw { ref_CL_CgameSystemCalls(a.as_mut_ptr()) } else { ref_CL_UISystemCalls(a.as_mut_ptr()) };
                    let (sc, lc) = (after(), take_log());
                    prop_assert_eq!(rp, rc, "{}", what);
                    prop_assert_eq!(sp, sc, "{}", what);
                    prop_assert_eq!(lp, lc, "{}", what);
                }
            }
            8 => {
                set_cvar("cg_test_cvar", &value);
                same_trap(&what, false, &[cz("cg_test_cvar")], |p| vec![UI_CVAR_VARIABLEVALUE as isize, p[0]]);
            }
            9 => {
                set_cvar("cg_test_cvar", &value);
                let vmc = vec![0x55u8; size_of::<vmCvar_t>()];
                let (_, b) = same_trap(&what, cg, &[vmc, cz("cg_test_cvar"), cz("dflt")], |p| {
                    vec![tw(CG_CVAR_REGISTER, UI_CVAR_REGISTER), p[0], p[1], p[2], 0]
                });
                let vmc = b.bytes(0).to_vec();
                same_trap(&what, cg, &[vmc], |p| vec![tw(CG_CVAR_UPDATE, UI_CVAR_UPDATE), p[0]]);
            }
            10 => {
                let bits = [CVAR_USERINFO, CVAR_SERVERINFO, CVAR_SYSTEMINFO][bit];
                same_trap(&what, false, &[vec![0x55; 1100]], |p| {
                    vec![UI_CVAR_INFOSTRINGBUFFER as isize, bits as isize, p[0], (len * 20) as isize]
                });
            }
            11 => { same_trap(&what, cg, &[], |_| vec![tw(CG_MEMORY_REMAINING, UI_MEMORY_REMAINING)]); }
            12 => { same_trap(&what, cg, &[cz(&value)], |p| vec![tw(CG_PC_ADD_GLOBAL_DEFINE, UI_PC_ADD_GLOBAL_DEFINE), p[0]]); }
            13 => { same_trap(&what, cg, &[cz(&value)], |p| vec![tw(CG_PC_LOAD_SOURCE, UI_PC_LOAD_SOURCE), p[0]]); }
            14 => { same_trap(&what, cg, &[], |_| vec![tw(CG_PC_FREE_SOURCE, UI_PC_FREE_SOURCE), n as isize]); }
            15 => {
                same_trap(&what, cg, &[vec![0x55; size_of::<pc_token_t>()]], |p| {
                    vec![tw(CG_PC_READ_TOKEN, UI_PC_READ_TOKEN), n as isize, p[0]]
                });
            }
            16 => {
                same_trap(&what, cg, &[vec![0x55; 128], vec![0x55; 4]], |p| {
                    vec![tw(CG_PC_SOURCE_FILE_AND_LINE, UI_PC_SOURCE_FILE_AND_LINE), n as isize, p[0], p[1]]
                });
            }
            17 => { same_trap(&what, true, &[vec3], |p| vec![CG_SNAPVECTOR as isize, p[0]]); }
            18 => { same_trap(&what, false, &[], |_| vec![UI_SET_PBCLSTATUS as isize, n as isize]); }
            19 => { same_trap(&what, true, &[], |_| vec![CG_S_STOPBACKGROUNDTRACK as isize]); }
            _ => { same_trap(&what, false, &[], |_| vec![UI_S_STOPBACKGROUNDTRACK as isize]); }
        }
    }
}

// ---------------------------------------------------------------------------
// the key traps

proptest! {
    #![proptest_config(cfg(500))]
    #[test]
    fn key_traps(ops in prop::collection::vec((0usize..9, any::<bool>(), -1i32..256, any::<i32>(), 1i32..40, "[a-z +]{0,12}"), 1..20)) {
        let _g = setup();
        unsafe { reset_client() };
        for (i, (op, ui, key, v, len, bind)) in ops.into_iter().enumerate() {
            let what = format!("key op {i}: {op}");
            let cg = !ui;
            let tw = |c: cgameImport_t, u: uiImport_t| if cg { c as isize } else { u as isize };
            match op {
                0 => { same_trap(&what, cg, &[], |_| vec![tw(CG_KEY_SETCATCHER, UI_KEY_SETCATCHER), v as isize]); }
                1 => { same_trap(&what, cg, &[], |_| vec![tw(CG_KEY_GETCATCHER, UI_KEY_GETCATCHER)]); }
                2 => { same_trap(&what, cg, &[], |_| vec![tw(CG_KEY_ISDOWN, UI_KEY_ISDOWN), key as isize]); }
                3 => {
                    same_trap(&what, false, &[vec![0x55; 40]], |p| {
                        vec![UI_KEY_KEYNUMTOSTRINGBUF as isize, (key + (v & 63) - 20) as isize, p[0], len as isize]
                    });
                }
                4 if key >= 0 => {
                    let b = cz(&bind);
                    same_trap(&what, false, &[b], |p| vec![UI_KEY_SETBINDING as isize, key as isize, p[0]]);
                }
                5 => {
                    same_trap(&what, false, &[vec![0x55; 40]], |p| {
                        vec![UI_KEY_GETBINDINGBUF as isize, key as isize, p[0], len as isize]
                    });
                }
                6 => { same_trap(&what, false, &[], |_| vec![UI_KEY_SETOVERSTRIKEMODE as isize, (v & 1) as isize]); }
                7 => { same_trap(&what, false, &[], |_| vec![UI_KEY_GETOVERSTRIKEMODE as isize]); }
                8 => {
                    let b = cz(&bind);
                    same_trap(&what, true, &[b], |p| vec![CG_KEY_GETKEY as isize, p[0]]);
                }
                _ => {}
            }
            unsafe { same_client(&what) };
        }
    }
}

// ---------------------------------------------------------------------------
// snapshots, usercmds, the gamestate and the glconfig on generated cl

proptest! {
    #![proptest_config(cfg(48))]
    #[test]
    fn snapshot_traps(seed in any::<u64>(), cmdNumber in -100i32..100_000, messageNum in -100i32..100_000,
                      pen in -100i32..100_000,
                      ops in prop::collection::vec((0usize..8, 0i32..80, any::<i32>()), 1..24)) {
        let _g = setup();
        unsafe {
            fill(addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).cl), seed);
            fill(addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).cls), seed ^ 0x5555);
            zero(addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).clc));
            (*q3cl::cl_main::CLIENT.as_ptr()).cl.cmdNumber = cmdNumber;
            (*q3cl::cl_main::CLIENT.as_ptr()).cl.snap.messageNum = messageNum;
            (*q3cl::cl_main::CLIENT.as_ptr()).cl.parseEntitiesNum = pen;
            for i in 0..PACKET_BACKUP as usize {
                let s = &mut (*q3cl::cl_main::CLIENT.as_ptr()).cl.snapshots[i];
                s.valid = (i % 3 != 0) as qboolean;
                s.parseEntitiesNum = pen.wrapping_sub((i as i32 * 97) % 3000);
                s.numEntities = ((s.numEntities as u32) % 300) as i32 - 5;
            }
            copy_client();
        }
        for (i, (op, k, v)) in ops.into_iter().enumerate() {
            let what = format!("snapshot op {i}: {op} {k}");
            match op {
                0 => {
                    let n = cmdNumber - k;
                    same_trap(&what, true, &[vec![0x55; size_of::<usercmd_t>()]], |p| vec![CG_GETUSERCMD as isize, n as isize, p[0]]);
                }
                1 => {
                    let n = messageNum - k;
                    same_trap(&what, true, &[vec![0x55; size_of::<snapshot_t>()]], |p| vec![CG_GETSNAPSHOT as isize, n as isize, p[0]]);
                }
                2 => { same_trap(&what, true, &[vec![0x55; 4], vec![0x55; 4]], |p| vec![CG_GETCURRENTSNAPSHOTNUMBER as isize, p[0], p[1]]); }
                3 => { same_trap(&what, true, &[], |_| vec![CG_GETCURRENTCMDNUMBER as isize]); }
                4 => { same_trap(&what, true, &[vec![0x55; size_of::<gameState_t>()]], |p| vec![CG_GETGAMESTATE as isize, p[0]]); }
                5 => { same_trap(&what, true, &[], |_| vec![CG_SETUSERCMDVALUE as isize, v as isize, fa(f32::from_bits(v as u32))]); }
                6 => {
                    let cg = k & 1 == 0;
                    same_trap(&what, cg, &[vec![0x55; size_of::<glconfig_t>()]], |p| {
                        vec![if cg { CG_GETGLCONFIG as isize } else { UI_GETGLCONFIG as isize }, p[0]]
                    });
                }
                _ => unsafe {
                    let n = pen - k - 1;
                    let mut a: entityState_t = std::mem::zeroed();
                    let mut b: entityState_t = std::mem::zeroed();
                    let ra = pcg::CL_GetParseEntityState(n, &mut a);
                    let rb = ref_CL_GetParseEntityState(n, &mut b);
                    prop_assert_eq!(ra, rb, "{}", what);
                    assert_same(&what, &a, &b);
                },
            }
            unsafe { same_client(&what) };
        }
    }
}

// ---------------------------------------------------------------------------
// the server browser lists

#[derive(Debug, Clone)]
enum Lan {
    Add(i32, String, u8, u8),
    Remove(i32, u8, u8),
    Count(i32),
    Addr(i32, i32, i32),
    Info(i32, i32, i32),
    Ping(i32, i32),
    Mark(i32, i32, i32),
    Visible(i32, i32),
    Reset(i32),
    Compare(i32, i32, i32, i32, i32),
    Set(i32, i32, i32, i32, i32, String),
}

fn lan_n() -> impl Strategy<Value = i32> {
    prop_oneof![8 => -2i32..12, 1 => 120i32..132, 1 => 4090i32..4100]
}

fn lan_op() -> impl Strategy<Value = Lan> {
    let src = -1i32..5;
    prop_oneof![
        4 => (src.clone(), "[a-zA-Z0-9 ]{0,40}", 0u8..3, 0u8..4).prop_map(|(s, n, a, b)| Lan::Add(s, n, a, b)),
        1 => (src.clone(), 0u8..3, 0u8..4).prop_map(|(s, a, b)| Lan::Remove(s, a, b)),
        1 => src.clone().prop_map(Lan::Count),
        1 => (src.clone(), lan_n(), 1i32..40).prop_map(|(s, n, l)| Lan::Addr(s, n, l)),
        1 => (src.clone(), lan_n(), 1i32..1100).prop_map(|(s, n, l)| Lan::Info(s, n, l)),
        1 => (src.clone(), lan_n()).prop_map(|(s, n)| Lan::Ping(s, n)),
        1 => (src.clone(), prop_oneof![Just(-1i32), lan_n()], 0i32..3).prop_map(|(s, n, v)| Lan::Mark(s, n, v)),
        1 => (src.clone(), lan_n()).prop_map(|(s, n)| Lan::Visible(s, n)),
        1 => src.clone().prop_map(Lan::Reset),
        2 => (src.clone(), -1i32..7, 0i32..3, -1i32..6, -1i32..6).prop_map(|(s, k, d, a, b)| Lan::Compare(s, k, d, a, b)),
        2 => (src, 0i32..6, any::<(i32, i32, i32)>(), "[a-zA-Z0-9]{0,12}")
            .prop_map(|(s, n, (c, p, g), m)| Lan::Set(s, n, c % 5, p % 5, g % 5, m)),
    ]
}

/// The list of a source in one side's cls (the tests' own switch)
unsafe fn lan_arr(cls: *mut clientStatic_t, source: i32) -> Option<&'static mut [serverInfo_t]> {
    let c = &mut *cls;
    match source {
        0 => Some(&mut c.localServers[..]),
        1 => Some(&mut c.mplayerServers[..]),
        2 => Some(&mut c.globalServers[..]),
        3 => Some(&mut c.favoriteServers[..]),
        _ => None,
    }
}

proptest! {
    #![proptest_config(cfg(128))]
    #[test]
    fn lan_traps(ops in prop::collection::vec(lan_op(), 1..40)) {
        let _g = setup();
        unsafe { reset_client() };
        for (i, op) in ops.into_iter().enumerate() {
            let what = format!("lan op {i}: {op:?}");
            let addr = |a: u8, b: u8| cz(&format!("10.0.{a}.{b}:{}", 27960 + a as u32));
            match &op {
                Lan::Add(s, name, a, b) => {
                    same_trap(&what, false, &[cz(name), addr(*a, *b)], |p| vec![UI_LAN_ADDSERVER as isize, *s as isize, p[0], p[1]]);
                }
                Lan::Remove(s, a, b) => {
                    same_trap(&what, false, &[addr(*a, *b)], |p| vec![UI_LAN_REMOVESERVER as isize, *s as isize, p[0]]);
                }
                Lan::Count(s) => { same_trap(&what, false, &[], |_| vec![UI_LAN_GETSERVERCOUNT as isize, *s as isize]); }
                Lan::Addr(s, n, l) => {
                    same_trap(&what, false, &[vec![0x55; 40]], |p| {
                        vec![UI_LAN_GETSERVERADDRESSSTRING as isize, *s as isize, *n as isize, p[0], *l as isize]
                    });
                }
                Lan::Info(s, n, l) => {
                    same_trap(&what, false, &[vec![0x55; 1100]], |p| {
                        vec![UI_LAN_GETSERVERINFO as isize, *s as isize, *n as isize, p[0], *l as isize]
                    });
                }
                Lan::Ping(s, n) => { same_trap(&what, false, &[], |_| vec![UI_LAN_GETSERVERPING as isize, *s as isize, *n as isize]); }
                Lan::Mark(s, n, v) => {
                    same_trap(&what, false, &[], |_| vec![UI_LAN_MARKSERVERVISIBLE as isize, *s as isize, *n as isize, *v as isize]);
                }
                Lan::Visible(s, n) => { same_trap(&what, false, &[], |_| vec![UI_LAN_SERVERISVISIBLE as isize, *s as isize, *n as isize]); }
                Lan::Reset(s) => { same_trap(&what, false, &[], |_| vec![UI_LAN_RESETPINGS as isize, *s as isize]); }
                Lan::Compare(s, k, d, a, b) => {
                    same_trap(&what, false, &[], |_| {
                        vec![UI_LAN_COMPARESERVERS as isize, *s as isize, *k as isize, *d as isize, *a as isize, *b as isize]
                    });
                    unsafe {
                        prop_assert_eq!(
                            pui::LAN_CompareServers(*s, *k, *d, *a, *b),
                            ref_cl_ui_LAN_CompareServers(*s, *k, *d, *a, *b),
                            "{}", what
                        );
                    }
                }
                Lan::Set(s, n, c, p, g, m) => unsafe {
                    for cls in [addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).cls), addr_of_mut!(ref_cls)] {
                        if let Some(arr) = lan_arr(cls, *s) {
                            let e = &mut arr[*n as usize];
                            e.clients = *c;
                            e.ping = *p;
                            e.gameType = *g;
                            put_str(&mut e.mapName, m);
                            put_str(&mut e.game, &m.to_lowercase());
                        }
                    }
                },
            }
            unsafe {
                prop_assert_eq!(
                    ((*q3cl::cl_main::CLIENT.as_ptr()).cls.numlocalservers, (*q3cl::cl_main::CLIENT.as_ptr()).cls.nummplayerservers, (*q3cl::cl_main::CLIENT.as_ptr()).cls.numglobalservers, (*q3cl::cl_main::CLIENT.as_ptr()).cls.numfavoriteservers),
                    (ref_cls.numlocalservers, ref_cls.nummplayerservers, ref_cls.numglobalservers, ref_cls.numfavoriteservers),
                    "{}", what
                );
            }
        }
        unsafe {
            same_client("lan_traps end");
            // every key, direction and pair of the first entries: the random
            // Compare ops rarely meet two filled entries
            for s in -1..5 {
                for k in -1..7 {
                    for d in 0..3 {
                        for a in -1..7 {
                            for b in -1..7 {
                                prop_assert_eq!(
                                    pui::LAN_CompareServers(s, k, d, a, b),
                                    ref_cl_ui_LAN_CompareServers(s, k, d, a, b),
                                    "LAN_CompareServers {} {} {} {} {}", s, k, d, a, b
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// the ui's client state, configstrings, clipboard

proptest! {
    #![proptest_config(cfg(256))]
    #[test]
    fn client_state_traps(servername in "[ -~]{0,40}", upd in "[ -~]{0,40}", msg in "[ -~]{0,40}",
                          cpc in any::<i32>(), state in 0u32..10, clientNum in any::<i32>(),
                          cs in prop::collection::vec((0i32..1024, "[a-z ]{0,20}"), 0..30),
                          queries in prop::collection::vec((prop_oneof![-3i32..1030, 0i32..40], 1i32..40), 1..20),
                          clip in "[ -~]{0,40}", cliplen in 1i32..60) {
        let _g = setup();
        unsafe {
            reset_client();
            put_str(&mut (*q3cl::cl_main::CLIENT.as_ptr()).cls.servername, &servername);
            put_str(&mut (*q3cl::cl_main::CLIENT.as_ptr()).cls.updateInfoString, &upd);
            put_str(&mut (*q3cl::cl_main::CLIENT.as_ptr()).clc.serverMessage, &msg);
            (*q3cl::cl_main::CLIENT.as_ptr()).clc.connectPacketCount = cpc;
            (*q3cl::cl_main::CLIENT.as_ptr()).cls.state = state;
            (*q3cl::cl_main::CLIENT.as_ptr()).cl.snap.ps.clientNum = clientNum;
            let gs = &mut (*q3cl::cl_main::CLIENT.as_ptr()).cl.gameState;
            gs.dataCount = 1;
            for (idx, s) in &cs {
                if s.is_empty() {
                    continue;
                }
                gs.stringOffsets[*idx as usize] = gs.dataCount;
                put_str(&mut gs.stringData[gs.dataCount as usize..], s);
                gs.dataCount += s.len() as i32 + 1;
            }
            copy_client();
        }
        same_trap("GETCLIENTSTATE", false, &[vec![0x55; size_of::<uiClientState_t>()]], |p| vec![UI_GETCLIENTSTATE as isize, p[0]]);
        for (idx, size) in queries {
            same_trap(&format!("GETCONFIGSTRING {idx} {size}"), false, &[vec![0x55; 40]], |p| {
                vec![UI_GETCONFIGSTRING as isize, idx as isize, p[0], size as isize]
            });
        }
        unsafe { put_str(&mut q3ref_client::shim_clipboard, &clip) };
        same_trap("GETCLIPBOARDDATA", false, &[vec![0x55; 60]], |p| vec![UI_GETCLIPBOARDDATA as isize, p[0], cliplen as isize]);
        unsafe { same_client("client_state_traps") };
    }
}

// ---------------------------------------------------------------------------
// the cd key (cl_cdkey and cvar_modifiedFlags are shared: put back between
// the sides)

proptest! {
    #![proptest_config(cfg(256))]
    #[test]
    fn cdkey_traps(key in prop::collection::vec(0x21u8..0x7f, 32), newkey in prop::collection::vec(0x21u8..0x7f, 16),
                   buflen in 17i32..64, flags in any::<i32>()) {
        let _g = setup();
        unsafe {
            for (i, b) in key.iter().enumerate() {
                cl_cdkey[i] = *b as c_char;
            }
            cl_cdkey[32] = 0;
            cl_cdkey[33] = 0;
        }
        same_trap("GET_CDKEY", false, &[vec![0x55; 64]], |p| vec![UI_GET_CDKEY as isize, p[0], buflen as isize]);
        let saved = unsafe { cl_cdkey };
        let state = || unsafe { (cl_cdkey, cvar_modifiedFlags) };
        let mut nk = newkey.clone();
        nk.push(0);
        unsafe {
            fake_vm();
            cvar_modifiedFlags = flags;
            let a = args(&[UI_SET_CDKEY as isize, nk.as_ptr() as isize]);
            pui::CL_UISystemCalls(&*qcommon::vm::currentVM, &a);
            let sp = state();
            cl_cdkey = saved;
            cvar_modifiedFlags = flags;
            let mut a = args(&[UI_SET_CDKEY as isize, nk.as_ptr() as isize]);
            ref_CL_UISystemCalls(a.as_mut_ptr());
            let sc = state();
            prop_assert_eq!(sp, sc);
            prop_assert_eq!(pui::UI_usesUniqueCDKey(), ref_UI_usesUniqueCDKey());
        }
    }
}

/// The port stops at buflen where the C writes 17 bytes whatever buflen is
/// (see cl_ui.rs): a port-only check.
#[test]
fn cdkey_short_buffer_port_bound() {
    let _g = setup();
    unsafe {
        for i in 0..32 {
            cl_cdkey[i] = b'A' as c_char + i as c_char;
        }
        let mut buf = [0x55u8; 32];
        pui::CLUI_GetCDKey(buf.as_mut_ptr() as *mut c_char, 5);
        assert_eq!(&buf[..6], b"ABCD\0\x55");
        let mut c = [0x55u8; 32];
        ref_cl_ui_CLUI_GetCDKey(c.as_mut_ptr() as *mut c_char, 17);
        let mut p = [0x55u8; 32];
        pui::CLUI_GetCDKey(p.as_mut_ptr() as *mut c_char, 17);
        assert_eq!(p, c);
    }
}

// ---------------------------------------------------------------------------
// the client's view of server time

proptest! {
    #![proptest_config(cfg(2000))]
    #[test]
    fn cgame_time(st in 0usize..3, demo in any::<bool>(), skipped in any::<bool>(), newSnaps in any::<bool>(),
                  flags in 0i32..4, realtime in -1000i32..1_000_000, snapTime in -1000i32..1_000_000, back in 0i32..2000,
                  delta in -2_000_000i32..2_000_000, oldServerTime in -1000i32..1_000_000, extrap in any::<bool>(),
                  nudge in -50i32..50, show in any::<bool>(), timescale in 0usize..3, svr in any::<bool>(),
                  svp in any::<bool>(), clp in any::<bool>(), direct in any::<bool>()) {
        let _g = setup();
        let state = [CA_PRIMED, CA_ACTIVE, CA_LOADING][st];
        // no CL_ReadDemoMessage (it needs a demo file): a demo only where
        // the C returns first, or frozen with the snapshot still ahead
        let demo_ok = demo && ((state == CA_PRIMED && !skipped) || state == CA_ACTIVE);
        unsafe {
            client_cvars();
            set_cvar("cl_timeNudge", &nudge.to_string());
            set_cvar("cl_showTimeDelta", if show { "1" } else { "0" });
            set_cvar("cl_freezeDemo", if demo_ok && state == CA_ACTIVE { "1" } else { "0" });
            set_cvar("timescale", ["0", "1", "0.5"][timescale]);
            set_cvar("sv_running", if svr { "1" } else { "0" });
            set_cvar("sv_paused", if svp { "1" } else { "0" });
            set_cvar("cl_paused", if clp { "1" } else { "0" });
            reset_client();
            (*q3cl::cl_main::CLIENT.as_ptr()).cls.state = state;
            (*q3cl::cl_main::CLIENT.as_ptr()).cls.realtime = realtime;
            (*q3cl::cl_main::CLIENT.as_ptr()).clc.demoplaying = demo_ok as qboolean;
            (*q3cl::cl_main::CLIENT.as_ptr()).clc.firstDemoFrameSkipped = skipped as qboolean;
            (*q3cl::cl_main::CLIENT.as_ptr()).cl.newSnapshots = newSnaps as qboolean;
            (*q3cl::cl_main::CLIENT.as_ptr()).cl.snap.valid = qtrue;
            (*q3cl::cl_main::CLIENT.as_ptr()).cl.snap.snapFlags = flags;
            (*q3cl::cl_main::CLIENT.as_ptr()).cl.snap.serverTime = snapTime;
            (*q3cl::cl_main::CLIENT.as_ptr()).cl.oldFrameServerTime = snapTime - back;
            (*q3cl::cl_main::CLIENT.as_ptr()).cl.serverTimeDelta = delta;
            (*q3cl::cl_main::CLIENT.as_ptr()).cl.oldServerTime = oldServerTime;
            (*q3cl::cl_main::CLIENT.as_ptr()).cl.serverTime = if demo_ok { snapTime - 1 - back } else { oldServerTime };
            (*q3cl::cl_main::CLIENT.as_ptr()).cl.extrapolatedSnapshot = extrap as qboolean;
            copy_client();
            take_log();
            if direct { pcg::CL_AdjustTimeDelta() } else { pcg::CL_SetCGameTime() }
            let lp = take_log();
            if direct { ref_CL_AdjustTimeDelta() } else { ref_CL_SetCGameTime() }
            let lc = take_log();
            prop_assert_eq!(lp, lc);
            same_client("cgame_time");
            set_cvar("sv_running", "0");
            set_cvar("sv_paused", "0");
            set_cvar("cl_paused", "0");
        }
    }
}

// ---------------------------------------------------------------------------
// server commands and configstrings

#[derive(Debug, Clone)]
enum Cmd {
    Cs(i32, String),
    Bcs(u8, i32, String),
    MapRestart,
    Other(String),
    LevelShot,
    Again(i32),
    /// in a demo, MAX_RELIABLE_COMMANDS + 2 - k commands back: k = 2 is the
    /// first one cycled out, k = 3 and 4 are still there
    OldInDemo(i32),
}

/// configstring indexes: not CS_SYSTEMINFO (CL_SystemInfoChanged is cl_parse's)
fn cs_index() -> impl Strategy<Value = i32> {
    prop_oneof![Just(0i32), 2i32..40, 1000i32..1024]
}

fn cmd_op() -> impl Strategy<Value = Cmd> {
    prop_oneof![
        4 => (cs_index(), "[a-zA-Z0-9 _.]{0,16}").prop_map(|(i, s)| Cmd::Cs(i, s)),
        4 => (0u8..3, cs_index(), "[a-zA-Z0-9_.]{0,16}").prop_map(|(k, i, s)| Cmd::Bcs(k, i, s)),
        1 => Just(Cmd::MapRestart),
        2 => "(print|cp|chat|scores) [a-z ]{0,16}".prop_map(Cmd::Other),
        1 => Just(Cmd::LevelShot),
        1 => (0i32..64).prop_map(Cmd::Again),
        1 => (0i32..5).prop_map(Cmd::OldInDemo),
    ]
}

proptest! {
    #![proptest_config(cfg(256))]
    #[test]
    fn server_commands(base in 0i32..100_000, seed in any::<u64>(), ops in prop::collection::vec(cmd_op(), 1..30)) {
        let _g = setup();
        unsafe {
            client_cvars();
            set_cvar("sv_running", "0");
            reset_client();
            fill(addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).cl.cmds), seed);
            copy_client();
        }
        let mut seq = base;
        // bcs0 first: bigConfigString is each side's static, kept across cases
        let mut all = vec![Cmd::Bcs(0, 0, "x".into())];
        all.extend(ops);
        for (i, op) in all.into_iter().enumerate() {
            let what = format!("server command {i}: {op:?}");
            let text = match &op {
                Cmd::Cs(i, s) => format!("cs {i} \"{s}\""),
                Cmd::Bcs(k, i, s) => format!("bcs{k} {i} {s}"),
                Cmd::MapRestart => "map_restart".into(),
                Cmd::Other(s) => s.clone(),
                Cmd::LevelShot => "clientLevelShot".into(),
                Cmd::Again(_) | Cmd::OldInDemo(_) => String::new(),
            };
            let n = match &op {
                Cmd::Again(k) => seq - k,
                Cmd::OldInDemo(k) => seq - MAX_RELIABLE_COMMANDS - 2 + k,
                _ => {
                    seq += 1;
                    seq
                }
            };
            unsafe {
                let demo = matches!(op, Cmd::OldInDemo(_)) as qboolean;
                for clc in [addr_of_mut!((*q3cl::cl_main::CLIENT.as_ptr()).clc), addr_of_mut!(ref_clc)] {
                    let clc = &mut *clc;
                    clc.demoplaying = demo;
                    clc.serverCommandSequence = seq;
                    if !text.is_empty() {
                        put_str(&mut clc.serverCommands[(seq & (MAX_RELIABLE_COMMANDS - 1)) as usize], &text);
                    }
                }
                take_log();
                let rp = pcg::CL_GetServerCommand(n);
                let (ap, lp) = (argv_now(), take_log());
                let rc = ref_CL_GetServerCommand(n);
                let (ac, lc) = (argv_now(), take_log());
                prop_assert_eq!(rp, rc, "{}", what);
                prop_assert_eq!(ap, ac, "{}", what);
                prop_assert_eq!(lp, lc, "{}", what);
                same_client(&what);
            }
        }
        // the gamestate through the trap too
        same_trap("GETGAMESTATE", true, &[vec![0x55; size_of::<gameState_t>()]], |p| vec![CG_GETGAMESTATE as isize, p[0]]);
        same_trap("GETSERVERCOMMAND", true, &[], |_| vec![CG_GETSERVERCOMMAND as isize, seq as isize]);
    }
}

// ---------------------------------------------------------------------------
// with no module loaded

#[test]
fn no_vm() {
    let _g = setup();
    unsafe {
        reset_client();
        (*q3cl::cl_main::CLIENT.as_ptr()).cgvm = null_mut();
        ref_cgvm = null_mut();
        (*q3cl::cl_main::CLIENT.as_ptr()).uivm = null_mut();
        ref_uivm = null_mut();
        for kc in [0, KEYCATCH_CGAME | KEYCATCH_UI | KEYCATCH_CONSOLE, -1] {
            (*q3cl::cl_main::CLIENT.as_ptr()).cls.keyCatchers = kc;
            (*q3cl::cl_main::CLIENT.as_ptr()).cls.cgameStarted = qtrue;
            (*q3cl::cl_main::CLIENT.as_ptr()).cls.uiStarted = qtrue;
            copy_client();
            pcg::CL_ShutdownCGame();
            ref_CL_ShutdownCGame();
            same_client("CL_ShutdownCGame");
            pui::CL_ShutdownUI();
            ref_CL_ShutdownUI();
            same_client("CL_ShutdownUI");
        }
        assert_eq!(pcg::CL_GameCommand(), ref_CL_GameCommand());
        assert_eq!(pui::UI_GameCommand(), ref_UI_GameCommand());
        assert_eq!(pui::UI_usesUniqueCDKey(), ref_UI_usesUniqueCDKey());
    }
}

// ---------------------------------------------------------------------------
// the sound traps: each side's own snd_dma, set up as compare_sound.rs's
// start_both does (sound started, channels set up, a few in-memory sounds)

extern "C" {
    fn ref_snd_started() -> *mut c_int;
    fn ref_snd_muted() -> *mut c_int;
    fn ref_snd_listener_number() -> *mut c_int;
    fn ref_snd_listener_origin() -> *mut f32;
    fn ref_snd_listener_axis() -> *mut f32;
    fn ref_snd_loopSounds() -> *mut loopSound_t;
    fn ref_snd_channel_freelist() -> *mut *mut channel_t;
    fn ref_snd_FindName(name: *const c_char) -> *mut sfx_t;
    fn ref_S_ChannelSetup();
    fn ref_S_Update();
    static mut ref_s_soundtime: c_int;
    static mut ref_dma: dma_t;
    static mut ref_s_channels: [channel_t; 96];
    static mut ref_loop_channels: [channel_t; 96];
    static mut ref_numLoopChannels: c_int;
    static mut ref_s_knownSfx: [sfx_t; 4096];
    static mut ref_s_paintedtime: c_int;
    static mut ref_s_show: *mut cvar_t;
    static mut ref_s_doppler: *mut cvar_t;
    static mut ref_s_volume: *mut cvar_t;
    static mut ref_s_testsound: *mut cvar_t;
    static mut ref_s_mixahead: *mut cvar_t;
    static mut ref_s_mixPreStep: *mut cvar_t;
    static mut ref_s_musicVolume: *mut cvar_t;
    static mut ref_cl_pinglist: [ping_t; 32];
}

use q3cl::snd_dma as pd;

const SND_NAMES: usize = 6;
/// The sounds' data (two chunks, the longest sound's), shared by both
/// sides
static mut SND_DUMMY: [sndBuffer; 2] = unsafe { std::mem::zeroed() };

/// Both sides' sound system started, channels set up, the sounds
/// sound/cgui{k}.wav registered (S_FindName) as in memory, with a
/// non-NULL soundData (never read: nothing is painted). Returns the
/// sounds' handles (the same on both sides, checked).
unsafe fn snd_start(show: &str) -> Vec<c_int> {
    set_cvar("s_show", show);
    set_cvar("s_doppler", "1");
    set_cvar("s_mixahead", "0.2");
    set_cvar("s_mixPreStep", "0.05");
    set_cvar("s_musicvolume", "0.25");
    pd::s_show.set(CvarRef::from_ptr(cvar(c"s_show", c"0")));
    ref_s_show = pd::s_show.as_ptr();
    pd::s_doppler.set(CvarRef::from_ptr(cvar(c"s_doppler", c"0")));
    ref_s_doppler = pd::s_doppler.as_ptr();
    pd::s_mixahead.set(CvarRef::from_ptr(cvar(c"s_mixahead", c"0")));
    ref_s_mixahead = pd::s_mixahead.as_ptr();
    pd::s_mixPreStep.set(CvarRef::from_ptr(cvar(c"s_mixPreStep", c"0")));
    ref_s_mixPreStep = pd::s_mixPreStep.as_ptr();
    pd::s_musicVolume.set(CvarRef::from_ptr(cvar(c"s_musicvolume", c"0")));
    ref_s_musicVolume = pd::s_musicVolume.as_ptr();
    pd::s_volume.set(CvarRef::from_ptr(cvar(c"s_volume", c"0.8")));
    ref_s_volume = pd::s_volume.as_ptr();
    pd::s_testsound.set(CvarRef::from_ptr(cvar(c"s_testsound", c"0")));
    ref_s_testsound = pd::s_testsound.as_ptr();
    (*pd::SOUND.as_ptr()).s_soundStarted = 1;
    *ref_snd_started() = 1;
    (*pd::SOUND.as_ptr()).s_soundMuted = 0;
    *ref_snd_muted() = 0;
    pd::dma = dma_t { channels: 2, samples: 16384, submission_chunk: 1, samplebits: 16, speed: 22050, buffer: null_mut() };
    ref_dma = pd::dma;
    (*pd::SOUND.as_ptr()).s_paintedtime = 0;
    ref_s_paintedtime = 0;
    (*pd::SOUND.as_ptr()).s_soundtime = 0;
    ref_s_soundtime = 0;
    for (k, b) in SND_DUMMY.iter_mut().enumerate() {
        for (i, v) in b.sndChunk.iter_mut().enumerate() {
            *v = ((i * 37 + k * 11) % 4000) as i16 - 2000;
        }
    }
    SND_DUMMY[0].next = addr_of_mut!(SND_DUMMY[1]);
    SND_DUMMY[1].next = null_mut();
    pd::S_ChannelSetup(pd::SOUND.get());
    ref_S_ChannelSetup();
    for i in 0..1024 {
        (*pd::SOUND.as_ptr()).loopSounds[i] = std::mem::zeroed();
        *ref_snd_loopSounds().add(i) = std::mem::zeroed();
    }
    (*pd::SOUND.as_ptr()).numLoopChannels = 0;
    ref_numLoopChannels = 0;
    let mut handles = vec![];
    for k in 0..SND_NAMES {
        let name = CString::new(format!("sound/cgui{k}.wav")).unwrap();
        let p = pd::S_FindName(pd::SOUND.get(), name.as_ptr());
        let c = ref_snd_FindName(name.as_ptr());
        let hp = p.offset_from(addr_of!((*pd::SOUND.as_ptr()).s_knownSfx) as *const sfx_t) as c_int;
        let hc = c.offset_from(addr_of!(ref_s_knownSfx) as *const sfx_t) as c_int;
        assert_eq!(hp, hc, "sound handle of {k}");
        for s in [p, c] {
            (*s).inMemory = qtrue;
            (*s).soundLength = 1000 + 37 * k as c_int;
            (*s).soundData = addr_of_mut!(SND_DUMMY[0]);
            (*s).lastTimeUsed = 0;
        }
        handles.push(hp);
    }
    take_log();
    handles
}

/// The channels with thesfx made an index into each side's s_knownSfx,
/// and for a free channel the free list's next pointer (its first 8
/// bytes) an index into its side's array (compare_sound.rs's channels_of).
unsafe fn channels_of(chs: &[channel_t], known: *const sfx_t, base: *const channel_t) -> Vec<Vec<u8>> {
    chs.iter()
        .map(|c| {
            let mut c = *c;
            if !c.thesfx.is_null() {
                c.thesfx = c.thesfx.offset_from(known) as usize as *mut sfx_t;
            } else {
                let p = *(&c as *const channel_t as *const *const channel_t);
                let i: i64 = if p.is_null() { -1 } else { p.offset_from(base) as i64 };
                *(&mut c as *mut channel_t as *mut i64) = i;
            }
            bytes_of(&c).to_vec()
        })
        .collect()
}

/// Both sides' sound state, as compare_sound.rs's compare_system (less the
/// mixing): state mode only (sound_traps hears the result instead, mix)
unsafe fn same_sound(what: &str, handles: &[c_int]) -> Result<(), TestCaseError> {
    if !state() {
        return Ok(());
    }
    let (pk, ck) = (addr_of!((*pd::SOUND.as_ptr()).s_knownSfx) as *const sfx_t, addr_of!(ref_s_knownSfx) as *const sfx_t);
    let (pb, cb) = (addr_of!((*pd::SOUND.as_ptr()).s_channels) as *const channel_t, addr_of!(ref_s_channels) as *const channel_t);
    prop_assert_eq!(channels_of(&(*pd::SOUND.as_ptr()).s_channels, pk, pb), channels_of(&ref_s_channels, ck, cb), "{}: s_channels", what);
    let fl = |p: *const channel_t, b: *const channel_t| if p.is_null() { -1 } else { p.offset_from(b) };
    prop_assert_eq!(fl((*pd::SOUND.as_ptr()).freelist, pb), fl(*ref_snd_channel_freelist(), cb), "{}: freelist", what);
    prop_assert_eq!((*pd::SOUND.as_ptr()).numLoopChannels, ref_numLoopChannels, "{}: numLoopChannels", what);
    let (pl, cl) = (addr_of!((*pd::SOUND.as_ptr()).loop_channels) as *const channel_t, addr_of!(ref_loop_channels) as *const channel_t);
    prop_assert_eq!(
        channels_of(&(&(*pd::SOUND.as_ptr()).loop_channels)[..(*pd::SOUND.as_ptr()).numLoopChannels as usize], pk, pl),
        channels_of(&ref_loop_channels[..ref_numLoopChannels as usize], ck, cl),
        "{}: loop_channels", what
    );
    for i in 0..1024 {
        let mut a = (*pd::SOUND.as_ptr()).loopSounds[i];
        let mut b = *ref_snd_loopSounds().add(i);
        if !a.sfx.is_null() {
            a.sfx = a.sfx.offset_from(pk) as usize as *mut sfx_t;
        }
        if !b.sfx.is_null() {
            b.sfx = b.sfx.offset_from(ck) as usize as *mut sfx_t;
        }
        prop_assert_eq!(bytes_of(&a), bytes_of(&b), "{}: loopSounds[{}]", what, i);
    }
    prop_assert_eq!((*pd::SOUND.as_ptr()).listener_number, *ref_snd_listener_number(), "{}: listener_number", what);
    let lo = std::slice::from_raw_parts(ref_snd_listener_origin(), 3);
    prop_assert_eq!(bytes_of(&(*pd::SOUND.as_ptr()).listener_origin), bytes_of(&*(lo.as_ptr() as *const [f32; 3])), "{}: listener_origin", what);
    let la = std::slice::from_raw_parts(ref_snd_listener_axis(), 9);
    prop_assert_eq!(bytes_of(&(*pd::SOUND.as_ptr()).listener_axis), bytes_of(&*(la.as_ptr() as *const [f32; 9])), "{}: listener_axis", what);
    for &h in handles {
        prop_assert_eq!((*pd::SOUND.as_ptr()).s_knownSfx[h as usize].lastTimeUsed, ref_s_knownSfx[h as usize].lastTimeUsed, "{}: lastTimeUsed", what);
    }
    Ok(())
}

/// What the sound traps left, heard: two S_Updates mixing into each
/// side's DMA buffer, the buffers and the logs compared.
unsafe fn mix(mut msec: c_int) -> Result<(), TestCaseError> {
    let mut bp = vec![0u8; 16384 * 2];
    let mut bc = vec![0u8; 16384 * 2];
    pd::dma.buffer = bp.as_mut_ptr();
    ref_dma.buffer = bc.as_mut_ptr();
    for pos in [4000, 9000] {
        msec += 60;
        set_msec(msec);
        q3ref_client::shim_dma_pos = pos;
        take_log();
        pd::S_Update();
        let lp = take_log();
        ref_S_Update();
        prop_assert_eq!(lp, take_log(), "S_Update log");
        prop_assert!(bp == bc, "S_Update to {}: the DMA buffers differ", pos);
    }
    pd::dma.buffer = null_mut();
    ref_dma.buffer = null_mut();
    Ok(())
}

#[derive(Debug, Clone)]
enum Snd {
    Start(bool, [f32; 3], i32, i32, i32),
    Local(bool, i32, i32),
    Clear(i32),
    Loop(bool, i32, [f32; 3], [f32; 3], i32),
    StopLoop(i32),
    EntPos(i32, [f32; 3]),
    Resp(i32, [f32; 3], [f32; 9], i32),
    Register(bool, usize, i32),
}

fn v3() -> impl Strategy<Value = [f32; 3]> {
    prop::array::uniform3(-3000.0f32..3000.0)
}

fn snd_op() -> impl Strategy<Value = Snd> {
    let ent = 0i32..20;
    let sfx = -1i32..(SND_NAMES as i32 + 1);
    prop_oneof![
        4 => (any::<bool>(), v3(), ent.clone(), 0i32..8, sfx.clone()).prop_map(|(o, v, e, c, s)| Snd::Start(o, v, e, c, s)),
        2 => (any::<bool>(), sfx.clone(), 0i32..8).prop_map(|(u, s, c)| Snd::Local(u, s, c)),
        1 => (0i32..3).prop_map(Snd::Clear),
        3 => (any::<bool>(), ent.clone(), v3(), v3(), sfx).prop_map(|(r, e, o, v, s)| Snd::Loop(r, e, o, v, s)),
        1 => ent.clone().prop_map(Snd::StopLoop),
        1 => (ent.clone(), v3()).prop_map(|(e, o)| Snd::EntPos(e, o)),
        2 => (ent, v3(), prop::array::uniform9(-1.0f32..1.0), 0i32..2).prop_map(|(e, h, a, w)| Snd::Resp(e, h, a, w)),
        1 => (any::<bool>(), 0usize..SND_NAMES, 0i32..2).prop_map(|(u, k, c)| Snd::Register(u, k, c)),
    ]
}

fn fbytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_ne_bytes()).collect()
}

proptest! {
    #![proptest_config(cfg(160))]
    #[test]
    fn sound_traps(ops in prop::collection::vec(snd_op(), 1..30), show in prop_oneof![Just("0"), Just("1")]) {
        let _g = setup();
        let handles = unsafe { snd_start(show) };
        // a handle out of range (-1, numSfx) stays one
        let h = |s: i32| if s >= 0 && (s as usize) < SND_NAMES { handles[s as usize] as isize } else if s < 0 { -1 } else { 4096 };
        let mut msec = 1000;
        for (i, op) in ops.into_iter().enumerate() {
            msec += 7;
            set_msec(msec);
            let what = format!("sound op {i}: {op:?}");
            match &op {
                Snd::Start(o, v, e, c, s) => {
                    same_trap(&what, true, &[fbytes(v)], |p| {
                        vec![CG_S_STARTSOUND as isize, if *o { p[0] } else { 0 }, *e as isize, *c as isize, h(*s)]
                    });
                }
                Snd::Local(u, s, c) => {
                    same_trap(&what, !*u, &[], |_| {
                        vec![if *u { UI_S_STARTLOCALSOUND as isize } else { CG_S_STARTLOCALSOUND as isize }, h(*s), *c as isize]
                    });
                }
                Snd::Clear(k) => { same_trap(&what, true, &[], |_| vec![CG_S_CLEARLOOPINGSOUNDS as isize, *k as isize]); }
                Snd::Loop(r, e, o, v, s) => {
                    let t = (if *r { CG_S_ADDREALLOOPINGSOUND } else { CG_S_ADDLOOPINGSOUND }) as isize;
                    same_trap(&what, true, &[fbytes(o), fbytes(v)], |p| vec![t, *e as isize, p[0], p[1], h(*s)]);
                }
                Snd::StopLoop(e) => { same_trap(&what, true, &[], |_| vec![CG_S_STOPLOOPINGSOUND as isize, *e as isize]); }
                Snd::EntPos(e, o) => {
                    same_trap(&what, true, &[fbytes(o)], |p| vec![CG_S_UPDATEENTITYPOSITION as isize, *e as isize, p[0]]);
                }
                Snd::Resp(e, hd, a, w) => {
                    same_trap(&what, true, &[fbytes(hd), fbytes(a)], |p| {
                        vec![CG_S_RESPATIALIZE as isize, *e as isize, p[0], p[1], *w as isize]
                    });
                }
                Snd::Register(u, k, c) => {
                    let name = cz(&format!("sound/cgui{k}.wav"));
                    let (r, _) = same_trap(&what, !*u, &[name], |p| {
                        vec![if *u { UI_S_REGISTERSOUND as isize } else { CG_S_REGISTERSOUND as isize }, p[0], *c as isize]
                    });
                    prop_assert_eq!(r, handles[*k] as isize);
                }
            }
            unsafe { same_sound(&what, &handles)? };
        }
        unsafe {
            mix(msec)?;
            (*pd::SOUND.as_ptr()).s_soundStarted = 0;
            *ref_snd_started() = 0;
        }
    }
}

// ---------------------------------------------------------------------------
// the ping traps on generated ping lists

proptest! {
    #![proptest_config(cfg(256))]
    #[test]
    fn ping_traps(entries in prop::collection::vec((any::<bool>(), any::<[u8; 4]>(), 1u16..u16::MAX, -1000i32..5000,
                                                    prop_oneof![Just(0i32), 1i32..999], "[a-z0-9\\\\]{0,30}"), 32),
                  realtime in 0i32..5000, maxping in 0i32..1000,
                  ops in prop::collection::vec((0usize..4, -2i32..34, 1i32..60), 1..24)) {
        let _g = setup();
        set_cvar("cl_maxPing", &maxping.to_string());
        unsafe {
            reset_client();
            (*q3cl::cl_main::CLIENT.as_ptr()).cls.realtime = realtime;
            for (i, (used, ip, port, start, time, info)) in entries.iter().enumerate() {
                let p = &mut (*q3cl::cl_main::CLIENT.as_ptr()).cl_pinglist[i];
                *p = std::mem::zeroed();
                if *used {
                    p.adr.type_ = NA_IP;
                    p.adr.ip = *ip;
                    p.adr.port = *port;
                }
                p.start = *start;
                p.time = *time;
                put_str(&mut p.info, info);
            }
            std::ptr::copy_nonoverlapping(addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).cl_pinglist), addr_of_mut!(ref_cl_pinglist), 1);
            copy_client();
        }
        for (i, (op, n, len)) in ops.into_iter().enumerate() {
            let what = format!("ping op {i}: {op} {n} {len}");
            // GETPING/GETPINGINFO index cl_pinglist unchecked in the C
            let m = n.clamp(0, 31) as isize;
            match op {
                0 => { same_trap(&what, false, &[], |_| vec![UI_LAN_GETPINGQUEUECOUNT as isize]); }
                1 => { same_trap(&what, false, &[], |_| vec![UI_LAN_CLEARPING as isize, n as isize]); }
                2 => {
                    same_trap(&what, false, &[vec![0x55; 60], vec![0x55; 4]], |p| {
                        vec![UI_LAN_GETPING as isize, m, p[0], len as isize, p[1]]
                    });
                }
                _ => {
                    same_trap(&what, false, &[vec![0x55; 60]], |p| vec![UI_LAN_GETPINGINFO as isize, m, p[0], len as isize]);
                }
            }
            unsafe {
                if state() {
                    same_bytes(&what, &*addr_of!((*q3cl::cl_main::CLIENT.as_ptr()).cl_pinglist), &*addr_of!(ref_cl_pinglist));
                }
                same_client(&what);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// the cinematic traps that need no file: handles outside the table

#[test]
fn cin_traps_bad_handles() {
    let _g = setup();
    for &hd in &[-1isize, 16, 100, i32::MIN as isize, -16] {
        for cg in [true, false] {
            let t = |c: cgameImport_t, u: uiImport_t| if cg { c as isize } else { u as isize };
            same_trap("CIN_STOPCINEMATIC", cg, &[], |_| vec![t(CG_CIN_STOPCINEMATIC, UI_CIN_STOPCINEMATIC), hd]);
            same_trap("CIN_RUNCINEMATIC", cg, &[], |_| vec![t(CG_CIN_RUNCINEMATIC, UI_CIN_RUNCINEMATIC), hd]);
            same_trap("CIN_DRAWCINEMATIC", cg, &[], |_| vec![t(CG_CIN_DRAWCINEMATIC, UI_CIN_DRAWCINEMATIC), hd]);
            same_trap("CIN_SETEXTENTS", cg, &[], |_| vec![t(CG_CIN_SETEXTENTS, UI_CIN_SETEXTENTS), hd, 1, 2, 3, 4]);
        }
    }
}
