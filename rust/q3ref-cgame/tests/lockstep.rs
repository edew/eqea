//! The whole cgame module against id's C, in lockstep: the Rust module
//! (libq3cgame.so / libq3cgame_mp.so) and the C reference (cgame_*.so,
//! id's code/cgame) are loaded into one process, each with a client of its
//! own (`Host`: cvars, commands, configstrings, server commands, snapshots,
//! usercmds, key catcher, the renderer's registrations, rand() state ...),
//! and are fed identical inputs: the recorded demo demos/four.dm_68 (from
//! the paks), played as the client plays it (CL_SetCGameTime's timing: the
//! first snapshot, then reading messages until the latest snapshot is
//! ahead of the client's time), either as a demo or as a live game (no
//! demoPlayback: generated usercmds, so the cgame predicts), with seeded
//! changes on top: the game type, cvars the player sets, console commands
//! (every command the module added, with arguments, and unknown ones),
//! server commands (cs, cp, print, chat, scores, tinfo, map_restart,
//! remapShader, voice chats ...), edits to the snapshots (the player's
//! stats, ammo, powerups, rewards, pm_type, follow mode, events; entity
//! events, entity types: movers, beams, portals, speakers, grapples, team
//! bases, event entities), team play (the player on a team throughout),
//! network stalls, stereo views, key and mouse events, CG_CROSSHAIR_PLAYER /
//! CG_LAST_ATTACKER, and vid_restart (CG_SHUTDOWN, a fresh module, CG_INIT). After every call
//! into a module the two are compared: every syscall it made, normalised
//! (strings, vectors and the structs it hands the renderer by content,
//! floats by bits, pointers by the module object they point into), with
//! the results; then the module state: cg, cgs, cg_entities, cg_weapons,
//! cg_items, the mark polys, the local entities, cg_pmove, the cvars of
//! cvarTable, and other file-scope globals, field by field (pointers
//! normalised to the object they point into). The first difference stops
//! the case with the seed, the frame, the call, and a readable diff.
//!
//! Run (from the checkout, through harness/heavy.sh):
//!
//! ```text
//! harness/heavy.sh sh -c 'cd rust && cargo test --release -j 6 -p q3ref-cgame --test lockstep -- --nocapture'
//! ```
//!
//! Environment: LOCKSTEP_SEED (base seed, default 1), LOCKSTEP_CASES (cases
//! per game, default 4; 2 in a debug build), LOCKSTEP_FRAMES (client frames
//! per case, default 2000; 600 in a debug build), LOCKSTEP_GAME (baseq3,
//! missionpack, both: default both), LOCKSTEP_CASE (run only that case
//! index), LOCKSTEP_STATE (call: compare the state after every module
//! call, the default; frame: after every frame only; off), LOCKSTEP_VERBOSE=1 (each action; 2: with all
//! syscalls). The paks: Q3H_PAKS (baseq3, default the Steam install) and
//! Q3H_MP_PAKS (missionpack, default build/reference/game/missionpack).
//!
//! Approximations of the engine (the same for both modules, so they cannot
//! hide a difference between them): see tests/lockstep/host.rs (the
//! renderer and sound system are recorded, not run; handles are numbered
//! in registration order). The snapshot ping is the client's realtime, as
//! in demo playback. CG_MILLISECONDS counts calls.

#![allow(dead_code, static_mut_refs, clippy::missing_safety_doc, clippy::too_many_arguments)]

// the shims (Com_Printf, Hunk_Alloc ...) and q_shared.c / q_math.c the
// host and qcommon use
extern crate q3ref;

#[path = "lockstep/demo.rs"]
mod demo;
#[path = "lockstep/host.rs"]
mod host;
#[path = "lockstep/native.rs"]
mod native;
#[path = "lockstep/walk.rs"]
mod walk;

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CString};
use std::path::{Path, PathBuf};
use std::time::Instant;

use host::*;
use walk::{base, mp, Bases, Ctx, Walk, V};

// ------------------------------------------------------------------ RNG

/// xorshift64*: the script's own generator.
#[derive(Clone)]
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        let mut z = seed.wrapping_add(0x9e3779b97f4a7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        Rng((z ^ (z >> 31)) | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545f4914f6cdd1d)
    }
    fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.next() % n
        }
    }
    fn range(&mut self, a: i64, b: i64) -> i64 {
        a + self.below((b - a + 1) as u64) as i64
    }
    fn chance(&mut self, p: f64) -> bool {
        ((self.next() >> 11) as f64 / (1u64 << 53) as f64) < p
    }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.below(v.len() as u64) as usize]
    }
}

fn env_u64(name: &str, d: u64) -> u64 {
    std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(d)
}

// -------------------------------------------------------------- paks

fn paks_dir() -> Option<PathBuf> {
    let p = std::env::var("Q3H_PAKS").map(PathBuf::from).unwrap_or_else(|_| {
        PathBuf::from(format!(
            "{}/snap/steam/common/.local/share/Steam/steamapps/common/Quake 3 Arena/baseq3",
            std::env::var("HOME").unwrap_or_default()
        ))
    });
    p.join("pak0.pk3").exists().then_some(p)
}

fn mp_paks_dir() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("Q3H_MP_PAKS") {
        let p = PathBuf::from(p);
        return p.join("pak0.pk3").exists().then_some(p);
    }
    let mut d = Some(Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf());
    while let Some(x) = d {
        let c = x.join("build/reference/game/missionpack");
        if c.join("pak0.pk3").exists() {
            return Some(c);
        }
        d = x.parent().map(|p| p.to_path_buf());
    }
    None
}

/// The game tree: baseq3 and missionpack with links to the paks, and a
/// home directory for anything the cgame writes.
fn tree() -> PathBuf {
    let r = std::env::temp_dir().join(format!("q3cg-lockstep-{}", std::process::id()));
    if r.exists() {
        return r;
    }
    std::fs::create_dir_all(r.join("baseq3")).unwrap();
    std::fs::create_dir_all(r.join("missionpack")).unwrap();
    std::fs::create_dir_all(r.join("home")).unwrap();
    for (dir, sub) in [(paks_dir(), "baseq3"), (mp_paks_dir(), "missionpack")] {
        if let Some(p) = dir {
            for i in 0..9 {
                let f = p.join(format!("pak{i}.pk3"));
                if f.exists() {
                    std::os::unix::fs::symlink(&f, r.join(format!("{sub}/pak{i}.pk3"))).unwrap();
                }
            }
        }
    }
    r
}

unsafe fn qset(name: &str, value: &str) {
    let n = CString::new(name).unwrap();
    let v = CString::new(value).unwrap();
    qcommon::cvar::Cvar_Set(n.as_ptr(), v.as_ptr());
}

static mut ENGINE_UP: bool = false;
static mut FS_GAME: Option<bool> = None;

/// qcommon's cvars, commands and file system, for the game mp or not.
unsafe fn fs_for(mp: bool) {
    if !ENGINE_UP {
        qcommon::cvar::reset_for_tests();
        qcommon::cmd::reset_for_tests();
        qcommon::cmd::Cbuf_Init();
        qcommon::cmd::Cmd_Init();
        qcommon::cvar::Cvar_Init();
        ENGINE_UP = true;
    }
    if FS_GAME == Some(mp) {
        return;
    }
    qcommon::files::reset_for_tests();
    let r = tree();
    qset("fs_basepath", r.to_str().unwrap());
    qset("fs_homepath", r.join("home").to_str().unwrap());
    qset("fs_game", if mp { "missionpack" } else { "" });
    qcommon::files::FS_InitFilesystem();
    FS_GAME = Some(mp);
    drain_shim_output();
}

unsafe fn load_map(name: &[u8]) -> bool {
    qcommon::cm::load::CM_ClearMap();
    extern "C" {
        fn ref_shim_hunk_clear();
    }
    ref_shim_hunk_clear();
    let path = CString::new([b"maps/".as_slice(), name, b".bsp"].concat()).unwrap();
    let mut buf: *mut c_void = std::ptr::null_mut();
    let len = qcommon::files::FS_ReadFile(path.as_ptr(), &mut buf);
    if len <= 0 {
        return false;
    }
    qcommon::files::FS_FreeFile(buf);
    let mut checksum = 0;
    qcommon::cm::load::CM_LoadMap(path.as_ptr(), 1, &mut checksum);
    drain_shim_output();
    true
}

// ------------------------------------------------------------ botlib

unsafe extern "C" fn bi_fopen(qpath: *const c_char, f: *mut c_int, mode: c_int) -> c_int {
    qcommon::files::FS_FOpenFileByMode(qpath, f, mode)
}
unsafe extern "C" fn bi_read(buf: *mut c_void, len: c_int, f: c_int) -> c_int {
    qcommon::files::FS_Read2(buf, len, f)
}
unsafe extern "C" fn bi_close(f: c_int) {
    qcommon::files::FS_FCloseFile(f)
}
unsafe extern "C" fn bi_alloc(size: c_int) -> *mut c_void {
    extern "C" {
        fn calloc(n: usize, s: usize) -> *mut c_void;
    }
    calloc(1, size.max(1) as usize)
}
unsafe extern "C" fn bi_free(p: *mut c_void) {
    extern "C" {
        fn free(p: *mut c_void);
    }
    free(p)
}
unsafe extern "C" fn bi_avail() -> c_int {
    64 << 20
}
extern "C" {
    fn q3rc_botlib_print(t: c_int, fmt: *mut c_char, ...);
}

/// q3botlib's imports for the precompiler (PC_* syscalls).
unsafe fn botlib_setup() {
    let b = &mut q3botlib::be_interface::botimport;
    b.Print = Some(q3rc_botlib_print);
    b.FS_FOpenFile = Some(std::mem::transmute(bi_fopen as unsafe extern "C" fn(*const c_char, *mut c_int, c_int) -> c_int));
    b.FS_Read = Some(std::mem::transmute(bi_read as unsafe extern "C" fn(*mut c_void, c_int, c_int) -> c_int));
    b.FS_FCloseFile = Some(std::mem::transmute(bi_close as unsafe extern "C" fn(c_int)));
    b.GetMemory = Some(bi_alloc);
    b.HunkAlloc = Some(bi_alloc);
    b.FreeMemory = Some(bi_free);
    b.AvailableMemory = Some(bi_avail);
}

// ------------------------------------------------------------ modules

struct Modules {
    c: Option<native::Native>,
    r: Option<native::Native>,
}

static mut MODULES: [Option<Modules>; 2] = [None, None];

unsafe fn take_modules(mp: bool) -> (native::Native, native::Native) {
    let m = MODULES[mp as usize].get_or_insert_with(|| Modules {
        c: Some(native::Native::load("C", q3ref_cgame::c_module_path(mp))),
        r: Some(native::Native::load("Rust", q3ref_cgame::rust_module_path(mp))),
    });
    (m.c.take().unwrap(), m.r.take().unwrap())
}

unsafe fn give_back(mp: bool, c: native::Native, r: native::Native) {
    let m = MODULES[mp as usize].as_mut().unwrap();
    m.c = Some(c);
    m.r = Some(r);
}

// ------------------------------------------------------- state compare

/// One object of a module's state: how to walk it and diff two walks.
struct Obj {
    name: &'static str,
    walk: unsafe fn(usize, &mut Ctx),
    diff: fn(&str, &[V], &[V], &str, &str, usize) -> Vec<String>,
    size: usize,
    /// a module may lack it (the linker drops unreferenced statics)
    optional: bool,
}

fn obj<T: Walk + 'static>(name: &'static str) -> Obj {
    Obj {
        name,
        walk: walk::walk_one::<T>,
        diff: walk::diff_lines::<T>,
        size: std::mem::size_of::<T>(),
        optional: std::any::type_name::<T>().contains("Raw<"),
    }
}

/// Bytes, for objects of types the headers do not declare (no pointers).
#[derive(Clone, Copy)]
struct Raw<const N: usize>([u8; N]);
impl<const N: usize> Walk for Raw<N> {
    unsafe fn walk(p: *const Self, c: &mut Ctx) {
        for i in 0..N {
            c.enter_idx(i);
            c.push(V::B(*(p as *const u8).add(i)));
            c.leave();
        }
    }
}

/// An array of N pointers into the module's data.
#[derive(Clone, Copy)]
struct Ptrs<const N: usize>([usize; N]);
impl<const N: usize> Walk for Ptrs<N> {
    unsafe fn walk(p: *const Self, c: &mut Ctx) {
        for i in 0..N {
            c.enter_idx(i);
            let v = c.data_ptr(*(p as *const usize).add(i));
            c.push(v);
            c.leave();
        }
    }
}

/// cg_main.c's cvarTable_t (not in a header)
#[repr(C)]
#[derive(Clone, Copy)]
struct CvarTableEntry<C: Copy> {
    vm_cvar: *mut C,
    name: *mut c_char,
    default: *mut c_char,
    flags: c_int,
}

/// The cvars cvarTable names, each walked through its pointer.
struct CvarTable<C: Copy, const N: usize>([CvarTableEntry<C>; N]);
impl<C: Copy + Walk, const N: usize> Walk for CvarTable<C, N> {
    unsafe fn walk(p: *const Self, c: &mut Ctx) {
        let e = p as *const CvarTableEntry<C>;
        for i in 0..N {
            let x = *e.add(i);
            c.enter_idx(i);
            c.enter("name");
            let v = c.str_ptr(x.name as usize);
            c.push(v);
            c.leave();
            c.enter("vmCvar");
            let v = c.data_ptr(x.vm_cvar as usize);
            c.push(v);
            if !x.vm_cvar.is_null() {
                C::walk(x.vm_cvar, c);
            }
            c.leave();
            c.leave();
        }
    }
}

macro_rules! objects {
    ($m:ident, $extra:expr) => {{
        let mut v = vec![
            obj::<$m::cg_t>("cg"),
            obj::<$m::cgs_t>("cgs"),
            obj::<[$m::centity_s; 1024]>("cg_entities"),
            obj::<[$m::weaponInfo_s; 16]>("cg_weapons"),
            obj::<[$m::itemInfo_t; 256]>("cg_items"),
            obj::<[$m::markPoly_s; 256]>("cg_markPolys"),
            obj::<$m::markPoly_s>("cg_activeMarkPolys"),
            obj::<Ptrs<1>>("cg_freeMarkPolys"),
            obj::<[$m::localEntity_s; 512]>("cg_localEntities"),
            obj::<$m::localEntity_s>("cg_activeLocalEntities"),
            obj::<Ptrs<1>>("cg_freeLocalEntities"),
            obj::<$m::pmove_t>("cg_pmove"),
            obj::<Ptrs<256>>("cg_solidEntities"),
            obj::<Ptrs<256>>("cg_triggerEntities"),
            obj::<Raw<4>>("cg_numSolidEntities"),
            obj::<Raw<4>>("cg_numTriggerEntities"),
            obj::<Raw<1544>>("lagometer"),
            obj::<Raw<256>>("teamChat1"),
            obj::<Raw<256>>("teamChat2"),
            obj::<Raw<256>>("systemChat"),
            obj::<Raw<128>>("sortedTeamPlayers"),
            obj::<Raw<4>>("numSortedTeamPlayers"),
            obj::<Raw<104>>("loadingItemIcons"),
            obj::<Raw<64>>("loadingPlayerIcons"),
            obj::<Raw<4>>("loadingItemIconCount"),
            obj::<Raw<4>>("loadingPlayerIconCount"),
            obj::<Raw<4>>("forceModelModificationCount"),
            obj::<Raw<4>>("localClient"),
            obj::<Raw<4>>("markTotal"),
            obj::<Raw<4>>("proxTime"),
            obj::<Raw<4>>("proxTick"),
            obj::<Raw<4>>("proxCounter"),
            obj::<Raw<16>>("previousTimes"),
            obj::<Raw<4>>("previous"),
            // bg_lib.c's rand() seed, as the QVM links it (ub-patches/12)
            obj::<Raw<4>>("randSeed"),
        ];
        v.extend($extra);
        v
    }};
}

fn objects_for(mp: bool) -> Vec<Obj> {
    if mp {
        objects!(mp, [
            obj::<mp::displayContextDef_t>("cgDC"),
            obj::<Raw<4>>("drawTeamOverlayModificationCount"),
            obj::<Raw<4>>("firstTime"),
            obj::<Ptrs<1>>("menuScoreboard"),
            obj::<Raw<4352>>("headModelVoiceChat"),
            obj::<Raw<9984>>("voiceChatBuffer"),
            // ui_shared.c (rust/q3uishared): the parsed menus
            obj::<[mp::menuDef_t; 64]>("Menus"),
            obj::<Raw<4>>("menuCount"),
            obj::<Ptrs<16>>("menuStack"),
            obj::<Raw<4>>("openMenuCount"),
        ])
    } else {
        objects!(base, [])
    }
}

/// The C's cvarTable size decides the Rust one's (both are walked as the
/// C's count).
fn cvar_table_obj(mp: bool, count: usize) -> Option<Obj> {
    macro_rules! ct {
        ($m:ident, $($n:literal),*) => {
            match count {
                $($n => Some(obj::<CvarTable<$m::vmCvar_t, $n>>("cvarTable")),)*
                _ => None,
            }
        };
    }
    if mp {
        ct!(mp, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110)
    } else {
        ct!(base, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110)
    }
}

/// A little-endian integer of `size` bytes (at most 8) at p.
unsafe fn read_le(p: usize, size: usize) -> u64 {
    let mut v = 0u64;
    for i in 0..size {
        v |= (*(p as *const u8).add(i) as u64) << (8 * i);
    }
    v
}

/// The first state difference between the two modules, as diff lines.
fn compare_state(objs: &[Obj], a: &Host, b: &Host) -> Option<Vec<String>> {
    let mut ca_cache = HashMap::new();
    let mut cb_cache = HashMap::new();
    for o in objs {
        let (pa, sa) = a.part.syms.by_name.get(o.name).map(|&(v, s)| (a.part.bias + v, s)).unwrap_or((0, 0));
        let (pb, sb) = b.part.syms.by_name.get(o.name).map(|&(v, s)| (b.part.bias + v, s)).unwrap_or((0, 0));
        if pa == 0 && pb == 0 {
            continue;
        }
        if pa == 0 || pb == 0 {
            if o.optional {
                continue;
            }
            return Some(vec![format!("{}: only in {}", o.name, if pa != 0 { a.label() } else { b.label() })]);
        }
        // LLVM stores a Rust static that only ever holds 0 or 1 (a
        // qboolean) as one byte: small scalars compare by value
        if o.optional && (sa != sb) && sa <= 8 && sb <= 8 && o.size <= 8 {
            let (va, vb) = unsafe { (read_le(pa, sa), read_le(pb, sb)) };
            if va != vb {
                return Some(vec![format!("{}: {} {va} | {} {vb}", o.name, a.label(), b.label())]);
            }
            continue;
        }
        if o.name != "cvarTable" && (sa != o.size || sb != o.size) && sa != 0 && sb != 0 {
            return Some(vec![format!("{}: size {} in {}, {} in {}, {} here", o.name, sa, a.label(), sb, b.label(), o.size)]);
        }
        let mut ca = Ctx::new(Bases::default(), Some(&a.part), &mut ca_cache, false);
        let mut cb = Ctx::new(Bases::default(), Some(&b.part), &mut cb_cache, false);
        unsafe {
            (o.walk)(pa, &mut ca);
            (o.walk)(pb, &mut cb);
        }
        if ca.out != cb.out {
            return Some((o.diff)(&format!("{}.", o.name), &ca.out, &cb.out, &a.label(), &b.label(), 40));
        }
    }
    None
}

// ------------------------------------------------------- event compare

fn show_ev(e: &Ev) -> String {
    match e {
        Ev::Call(c, a) => format!("vmMain({}, {a:?})", cg_cmd_name(*c)),
        Ev::Sys(r) => format!(
            "{}({}) = {}",
            syscall_name(r.num),
            r.args.iter().map(|x| x.show()).collect::<Vec<_>>().join(", "),
            r.ret
        ),
        Ev::Ret(r) => format!("returned {r}"),
        Ev::Aborted => "abandoned".into(),
        Ev::Engine(s) => format!("engine: {}", s.trim_end()),
    }
}

/// The fields of a struct argument that differ.
fn bytes_diff(t: &str, a: &[u8], b: &[u8]) -> Vec<String> {
    macro_rules! by {
        ($ty:ty) => {{
            let sz = std::mem::size_of::<$ty>();
            let mut out = Vec::new();
            for k in 0..a.len().min(b.len()) / sz {
                let va = walk::values_of::<$ty>(&a[k * sz..(k + 1) * sz]);
                let vb = walk::values_of::<$ty>(&b[k * sz..(k + 1) * sz]);
                out.extend(walk::diff_lines::<$ty>(&format!("[{k}]."), &va, &vb, "C", "Rust", 20));
            }
            out
        }};
    }
    match t {
        "refEntity_t" => by!(base::refEntity_t),
        "refdef_t" => by!(base::refdef_t),
        "polyVert_t" => by!(base::polyVert_t),
        _ => vec![format!("{} bytes | {} bytes", a.len(), b.len())],
    }
}

fn ev_diff(a: &Ev, b: &Ev) -> Vec<String> {
    let mut out = vec![format!("  C:    {}", show_ev(a)), format!("  Rust: {}", show_ev(b))];
    if let (Ev::Sys(ra), Ev::Sys(rb)) = (a, b) {
        for (x, y) in ra.args.iter().zip(rb.args.iter()) {
            if let (A::Bytes(t, xa), A::Bytes(_, xb)) = (x, y) {
                if xa != xb {
                    out.extend(bytes_diff(t, xa, xb).into_iter().map(|l| format!("    {l}")));
                }
            }
        }
    }
    out
}

// ------------------------------------------------------------- the case

#[derive(Clone, Copy, PartialEq)]
enum StateMode {
    Call,
    Frame,
    Off,
}

struct Case {
    mp: bool,
    seed: u64,
    frames: u64,
    state: StateMode,
    verbose: u64,
}

struct Pair {
    c: Box<Host>,
    r: Box<Host>,
    objs: Vec<Obj>,
    state: StateMode,
    verbose: u64,
    frame: u64,
    action: String,
    /// events of both already compared
    seen: (usize, usize),
}

impl Pair {
    /// Runs f on both hosts, then compares what happened.
    unsafe fn both(&mut self, what: &str, mut f: impl FnMut(&mut Host)) -> Result<(), String> {
        self.action = what.to_string();
        if self.verbose >= 1 {
            eprintln!("  frame {} {}", self.frame, what);
        }
        if self.c.ended.is_none() {
            f(&mut self.c);
        }
        if self.r.ended.is_none() {
            f(&mut self.r);
        }
        self.check(true)
    }

    unsafe fn check(&mut self, call_done: bool) -> Result<(), String> {
        let ea = &self.c.events[self.seen.0..];
        let eb = &self.r.events[self.seen.1..];
        if self.verbose >= 2 {
            for e in ea {
                eprintln!("    {}", show_ev(e));
            }
        }
        for i in 0..ea.len().max(eb.len()) {
            match (ea.get(i), eb.get(i)) {
                (Some(x), Some(y)) if x == y => {}
                (x, y) => {
                    let mut msg = vec![format!(
                        "frame {}, {}: the modules' calls differ at event {} of the action",
                        self.frame, self.action, i
                    )];
                    let from = i.saturating_sub(6);
                    msg.push("  before (both):".into());
                    for e in &ea[from..i] {
                        msg.push(format!("    {}", show_ev(e)));
                    }
                    match (x, y) {
                        (Some(x), Some(y)) => msg.extend(ev_diff(x, y)),
                        (Some(x), None) => msg.push(format!("  C:    {}\n  Rust: (nothing)", show_ev(x))),
                        (None, Some(y)) => msg.push(format!("  C:    (nothing)\n  Rust: {}", show_ev(y))),
                        _ => {}
                    }
                    return Err(msg.join("\n"));
                }
            }
        }
        self.seen = (self.c.events.len(), self.r.events.len());
        // the event logs are only needed back to the last comparison
        if self.c.events.len() > 100_000 {
            self.c.events.clear();
            self.r.events.clear();
            self.seen = (0, 0);
        }
        if call_done && self.state == StateMode::Call {
            self.compare_state()?;
        }
        Ok(())
    }

    fn compare_state(&self) -> Result<(), String> {
        if let Some(d) = compare_state(&self.objs, &self.c, &self.r) {
            return Err(format!(
                "frame {}, after {}: the modules' state differs:\n  {}",
                self.frame,
                self.action,
                d.join("\n  ")
            ));
        }
        Ok(())
    }
}

/// The cvars a player might set, and values to try.
const CVARS: &[(&str, &[&str])] = &[
    ("cg_draw2D", &["0", "1"]),
    ("cg_drawFPS", &["0", "1"]),
    ("cg_drawTimer", &["0", "1"]),
    ("cg_drawSnapshot", &["0", "1"]),
    ("cg_lagometer", &["0", "1"]),
    ("cg_drawStatus", &["0", "1"]),
    ("cg_drawAmmoWarning", &["0", "1"]),
    ("cg_drawCrosshair", &["0", "1", "4", "11"]),
    ("cg_drawCrosshairNames", &["0", "1"]),
    ("cg_drawRewards", &["0", "1"]),
    ("cg_drawTeamOverlay", &["0", "1", "2", "3"]),
    ("cg_drawAttacker", &["0", "1"]),
    ("cg_drawIcons", &["0", "1"]),
    ("cg_draw3dIcons", &["0", "1"]),
    ("cg_crosshairHealth", &["0", "1"]),
    ("cg_crosshairSize", &["24", "48", "8"]),
    ("cg_crosshairX", &["0", "10"]),
    ("cg_thirdPerson", &["0", "1"]),
    ("cg_thirdPersonRange", &["40", "120"]),
    ("cg_thirdPersonAngle", &["0", "90"]),
    ("cg_drawGun", &["0", "1"]),
    ("cg_viewsize", &["100", "60", "30"]),
    ("cg_fov", &["90", "110", "1"]),
    ("cg_zoomfov", &["22.5", "60"]),
    ("cg_gun_x", &["0", "3"]),
    ("cg_shadows", &["0", "1", "2", "3"]),
    ("cg_gibs", &["0", "1"]),
    ("cg_errorDecay", &["100", "0"]),
    ("cg_nopredict", &["0", "1"]),
    ("cg_showmiss", &["0", "1", "2"]),
    ("pmove_fixed", &["0", "1"]),
    ("pmove_msec", &["8", "15", "50", "3", "0"]),
    ("cg_footsteps", &["0", "1"]),
    ("cg_marks", &["0", "1"]),
    ("cg_brassTime", &["0", "2500"]),
    ("cg_simpleItems", &["0", "1"]),
    ("cg_forceModel", &["0", "1"]),
    ("cg_deferPlayers", &["0", "1"]),
    ("cg_predictItems", &["0", "1"]),
    ("cg_drawFriend", &["0", "1"]),
    ("cg_teamChatsOnly", &["0", "1"]),
    ("cg_teamChatTime", &["3000", "0"]),
    ("cg_teamChatHeight", &["0", "4", "8"]),
    ("cg_stats", &["0", "1"]),
    ("cg_scorePlums", &["0", "1"]),
    ("cg_smoothClients", &["0", "1"]),
    ("cg_noTaunt", &["0", "1"]),
    ("cg_noProjectileTrail", &["0", "1"]),
    ("cg_oldRail", &["0", "1"]),
    ("cg_oldRocket", &["0", "1"]),
    ("cg_oldPlasma", &["0", "1"]),
    ("cg_trueLightning", &["0", "0.5", "1"]),
    ("cg_railTrailTime", &["400", "100"]),
    ("cg_tracerChance", &["0.4", "1"]),
    ("cg_bobup", &["0.005", "0"]),
    ("cg_runpitch", &["0.002", "0.01"]),
    ("cg_debugAnim", &["0", "1"]),
    ("cg_debugPosition", &["0", "1"]),
    ("cg_debugEvents", &["0", "1"]),
    ("cg_animSpeed", &["1", "0"]),
    ("cg_noPlayerAnims", &["0", "1"]),
    ("cg_synchronousClients", &["0", "1"]),
    ("cg_timescale", &["1", "0.5"]),
    ("cg_cameraOrbit", &["0", "5"]),
    ("cg_paused", &["0", "1"]),
    ("cg_ignore", &["0", "1"]),
    ("cg_centertime", &["3", "0.5"]),
    ("cg_swingSpeed", &["0.3", "0.9"]),
    ("cg_hudFiles", &["ui/hud.txt", "ui/hud2.txt"]),
    ("g_enableDust", &["0", "1"]),
    ("g_enableBreath", &["0", "1"]),
    ("cg_currentSelectedPlayer", &["0", "1", "3", "-1", "40"]),
    ("cg_drawTeamOverlay", &["0", "1"]),
    ("teamoverlay", &["0", "1"]),
    ("cg_singlePlayerActive", &["0", "1"]),
    ("cg_obeliskRespawnDelay", &["10"]),
    ("cg_blood", &["0", "1"]),
    ("cg_autoswitch", &["0", "1"]),
];

/// Console commands the cgame does not add (CG_ConsoleCommand says no).
const OTHER_COMMANDS: &[&str] = &["say hello", "kill", "connect localhost", "unknowncmd 1 2", "+attack", "-attack"];

fn quoted(s: &str) -> String {
    format!("\"{s}\"")
}

/// A server command to inject: something the server sends.
fn gen_server_command(rng: &mut Rng, mp: bool, frame_time: i32, players: &[i32]) -> String {
    let cl = |rng: &mut Rng| -> i32 { if players.is_empty() { 0 } else { *rng.pick(players) } };
    let models = ["sarge", "visor/blue", "keel", "grunt/red", "doom", "ranger", "major", "nobody/none", "james", "janet/default"];
    match rng.below(29) {
        0 => format!("cp {}", quoted(rng.pick(&["Fight!", "^1Red^7 wins", "You fragged someone\nplace 2nd with 3", "", "caf\u{e9} \u{ff}\u{80} high bytes"]))),
        1 => format!("print {}", quoted(rng.pick(&["hello\n", "Server: timelimit hit\n", "^3x^7 entered the game\n", ""]))),
        2 => format!("chat {}", quoted(rng.pick(&["\u{19}player: hi", "someone^7: gg", "x"]))),
        3 => format!("tchat {}", quoted(rng.pick(&["\u{19}(player): incoming", "y"]))),
        4 => {
            let n = rng.range(0, 6);
            let mut s = format!("scores {n} {} {}", rng.range(-5, 30), rng.range(-5, 30));
            for _ in 0..n {
                s.push_str(&format!(
                    " {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
                    cl(rng),
                    rng.range(-3, 40),
                    rng.range(0, 999),
                    rng.range(0, 30),
                    rng.range(0, 3),
                    rng.range(0, 255),
                    rng.range(0, 100),
                    rng.range(0, 5),
                    rng.range(0, 5),
                    rng.range(0, 5),
                    rng.range(0, 5),
                    rng.range(0, 5),
                    rng.range(0, 1),
                    rng.range(0, 5)
                ));
            }
            s
        }
        5 => {
            let n = rng.range(0, 4);
            let mut s = format!("tinfo {n}");
            for _ in 0..n {
                s.push_str(&format!(
                    " {} {} {} {} {} {}",
                    cl(rng),
                    rng.range(0, 3),
                    rng.range(-10, 200),
                    rng.range(0, 200),
                    rng.range(0, 9),
                    rng.range(0, 1 << 14)
                ));
            }
            s
        }
        6 => format!("cs 5 {}", quoted(&if rng.chance(0.5) { (frame_time + 3000).to_string() } else { "-1".into() })),
        7 => format!("cs {} {}", 6 + rng.below(2), quoted(&rng.range(-999, 999).to_string())),
        8 => format!("cs 8 {}", quoted(&if rng.chance(0.6) { frame_time.to_string() } else { "0".into() })),
        9 => format!("cs 9 {}", quoted(rng.pick(&["map q3dm1", "kick someone", "g_gametype 3"]))),
        10 => format!("cs {} {}", 10 + rng.below(2), quoted(&rng.range(0, 8).to_string())),
        11 => format!("cs {} {}", 12 + rng.below(2) + 2 * rng.below(4), quoted(&rng.range(0, 8).to_string())),
        12 => format!("cs 21 {}", quoted(&(frame_time - rng.range(0, 60000) as i32).to_string())),
        13 => format!("cs 22 {}", quoted(rng.pick(&["0", "1"]))),
        14 => format!("cs 23 {}", quoted(rng.pick(&["00", "12", "21", "0", "1", "2", "4"]))),
        15 => format!("cs 27 {}", quoted(rng.pick(&["", "0101", "1111111111111111111111111111111111111111"]))),
        16 => {
            let c = cl(rng);
            let team = rng.range(0, 3);
            let m = rng.pick(&models);
            let h = rng.pick(&models);
            let name = rng.pick(&["Visor", "^1Red^7Guy", "Sarge", "a very long name for a player"]);
            format!(
                "cs {} {}",
                544 + c,
                quoted(&format!(
                    "n\\{name}\\t\\{team}\\model\\{m}\\hmodel\\{h}\\g_redteam\\Stroggs\\g_blueteam\\Pagans\\c1\\{}\\hc\\{}\\w\\{}\\l\\{}\\skill\\{}\\tt\\{}\\tl\\{}",
                    rng.range(1, 7),
                    rng.range(50, 100),
                    rng.range(0, 5),
                    rng.range(0, 5),
                    rng.range(0, 5),
                    rng.range(0, 3),
                    rng.range(0, 1)
                ))
            )
        }
        17 => format!("cs {} \"\"", 544 + cl(rng)),
        18 => "map_restart".into(),
        19 => format!("remapShader {} {} {}", rng.pick(&["textures/base_wall/metalfloor_wall_14_specular", "flareShader"]), rng.pick(&["textures/sfx/flame1", "white"]), rng.range(0, 5)),
        20 => "loaddefered".into(),
        21 => "clientLevelShot".into(),
        22 => {
            if mp {
                format!(
                    "{} {} {} {} {}",
                    rng.pick(&["vchat", "vtchat", "vtell"]),
                    rng.range(0, 1),
                    cl(rng),
                    rng.range(0, 7),
                    rng.pick(&["taunt", "getflag", "onoffense", "yes", "nope_not_a_chat"])
                )
            } else {
                format!("cs 2 {}", quoted(rng.pick(&["music/sonic1.wav", ""])))
            }
        }
        23 => format!("cs 3 {}", quoted(rng.pick(&["A map message", ""]))),
        24 => format!("{}", rng.pick(&["unknowncmd", "tell 1 2", "disconnect_not"])),
        25 => format!(
            "cs 24 {}",
            quoted(rng.pick(&[
                "textures/base_wall/metalfloor_wall_14_specular=textures/sfx/flame1:0.5@",
                "flareShader=white:1@textures/a=textures/b:2@",
                "a=b:c",
                "a=b",
                "noequals",
                "",
                "textures/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa=white:12345678901234567890@",
                "x=textures/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb:0@",
            ]))
        ),
        26 => {
            // more than TEAM_MAXOVERLAY, and clients out of range
            let n = rng.range(28, 40);
            let mut s = format!("tinfo {n}");
            for _ in 0..n {
                s.push_str(&format!(" {} 1 {} 50 {} 0", rng.range(-2, 70), rng.range(-10, 200), rng.range(-3, 20)));
            }
            s
        }
        27 => format!(
            "cs {} {}",
            14 + rng.below(2),
            quoted(rng.pick(&["callteamvote leader 2", "", "a vote that is a good deal longer than most of the votes are"]))
        ),
        _ => {
            let gt = rng.range(0, if mp { 7 } else { 4 });
            format!("cs 0 {}", quoted(&format!("\\g_gametype\\{gt}\\mapname\\q3dm7\\sv_hostname\\noname\\timelimit\\{}\\fraglimit\\{}\\capturelimit\\8\\sv_maxclients\\8\\g_maxGameClients\\0", rng.range(0, 20), rng.range(0, 30))))
        }
    }
}

/// An entity event number the cgame handles without a Com_Error that
/// would end the case: not EV_USE_ITEM15 or EV_BULLET (no case for them),
/// not EV_USE_ITEM0 + an item the game does not have, and in baseq3 not
/// the missionpack events (EV_PROXIMITY_MINE_STICK .. EV_LIGHTNINGBOLT,
/// EV_TAUNT_YES ..).
fn gen_event(rng: &mut Rng, mp: bool) -> i32 {
    loop {
        let e = rng.range(1, 82) as i32;
        let item = e - 24;
        if e == 39 || e == 55 || item == 6 || (!mp && ((3..=5).contains(&item) || (66..=73).contains(&e) || e >= 77)) {
            continue;
        }
        return e;
    }
}

/// An event's parameter: for EV_GENERAL_SOUND and EV_GLOBAL_SOUND a sound
/// the configstrings name (CS_SOUNDS + 0 is always empty, and an empty
/// name is fatal in the sound system); for EV_GLOBAL_TEAM_SOUND any GTS_
/// and for EV_OBITUARY any MOD_ (and one past them); else a small number
/// (EV_FOOTSTEP's indexes footsteps[FOOTSTEP_TOTAL]).
fn gen_parm(rng: &mut Rng, event: i32, sounds: &[i32]) -> i32 {
    if (event == 45 || event == 46) && !sounds.is_empty() {
        *rng.pick(sounds)
    } else if event == 47 {
        rng.range(0, 14) as i32
    } else if event == 60 {
        rng.range(0, 29) as i32
    } else if event == 19 || event == 20 {
        // EV_ITEM_PICKUP, EV_GLOBAL_ITEM_PICKUP: any item (powerups too),
        // and past the list (the handler checks the index)
        rng.range(0, 60) as i32
    } else {
        rng.range(0, 7) as i32
    }
}

/// Edits the player's state of a snapshot (and entity events), so that the
/// cgame's reactions to them run.
/// Half the time, an event entity's weapon is any weapon: the demo's
/// events carry few (no grenade, BFG or, in baseq3, nailgun impacts).
fn gen_weapon(rng: &mut Rng, mp: bool, e: &mut base::entityState_s) {
    if rng.chance(0.5) {
        e.weapon = rng.range(0, if mp { 13 } else { 10 }) as i32;
    }
}

fn perturb(rng: &mut Rng, mp: bool, s: &mut demo::Snap, sounds: &[i32]) {
    let (health, holdable, weapons, armor) = if mp { (0, 1, 3, 4) } else { (0, 1, 2, 3) };
    let ps = &mut s.ps;
    match rng.below(22) {
        0 => ps.stats[health] = rng.range(-40, 200) as i32,
        1 => ps.stats[armor] = rng.range(0, 200) as i32,
        2 => ps.stats[weapons] = rng.below(1 << 11) as i32 | 2,
        3 => ps.ammo[rng.range(1, 9) as usize] = rng.range(0, 10) as i32,
        4 => ps.powerups[rng.range(1, 9) as usize] = s.server_time + rng.range(-1000, 30000) as i32,
        5 => ps.persistant[rng.range(0, 14) as usize] += rng.range(1, 3) as i32,
        6 => ps.persistant[1] += rng.range(-1, 2) as i32,
        7 => ps.pm_type = rng.range(0, 6) as i32,
        8 => ps.pm_flags ^= 4096,
        9 => ps.eFlags ^= 1 << rng.below(20),
        10 => {
            ps.externalEvent = gen_event(rng, mp);
            ps.externalEventParm = gen_parm(rng, ps.externalEvent, sounds);
            ps.externalEventTime = s.server_time;
        }
        11 => {
            let k = (ps.eventSequence & 1) as usize;
            ps.events[k] = gen_event(rng, mp);
            ps.eventParms[k] = gen_parm(rng, ps.events[k], sounds);
            ps.eventSequence += 1;
        }
        12 => {
            ps.damageEvent += 1;
            ps.damageCount = rng.range(0, 100) as i32;
            ps.damageYaw = rng.range(0, 255) as i32;
            ps.damagePitch = rng.range(0, 255) as i32;
        }
        13 => ps.stats[holdable] = rng.range(0, 6) as i32,
        14 => ps.weapon = rng.range(0, 10) as i32,
        15 => ps.persistant[3] = rng.range(0, 3) as i32,
        16 => {
            if !s.ents.is_empty() {
                let i = rng.below(s.ents.len() as u64) as usize;
                let e = &mut s.ents[i];
                let ev = gen_event(rng, mp);
                e.event = ((e.event & 0x300) + 0x100) & 0x300 | ev;
                e.eventParm = gen_parm(rng, ev, sounds);
                gen_weapon(rng, mp, e);
            }
        }
        17 => {
            // an entity turned into another type for a snapshot: those
            // four.dm_68 never has (movers, beams, portals, speakers,
            // grapples, team bases; triggers and invisible ones), or an
            // event entity (ET_EVENTS + the event). Not ET_PLAYER, ET_ITEM
            // or ET_MISSILE: they index clientinfo, bg_itemlist and
            // cg_weapons by fields another type does not keep in range.
            if !s.ents.is_empty() {
                let i = rng.below(s.ents.len() as u64) as usize;
                let e = &mut s.ents[i];
                if rng.chance(0.3) {
                    let ev = gen_event(rng, mp);
                    e.eType = 13 + ev;
                    e.eventParm = gen_parm(rng, ev, sounds);
                    gen_weapon(rng, mp, e);
                } else {
                    e.eType = *rng.pick(&[0, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
                    if rng.chance(0.5) {
                        e.modelindex = rng.range(0, 3) as i32;
                    }
                    if rng.chance(0.5) {
                        e.clientNum = rng.range(0, 3) as i32;
                    }
                    // obelisk and harvester states, colours, lights, sounds
                    if rng.chance(0.4) {
                        e.frame = rng.range(0, 2) as i32;
                    }
                    if rng.chance(0.3) {
                        e.modelindex2 = rng.range(0, 255) as i32;
                    }
                    if rng.chance(0.2) {
                        e.constantLight = rng.next() as u32 as i32;
                    }
                    if rng.chance(0.2) && !sounds.is_empty() {
                        e.loopSound = *rng.pick(sounds);
                    }
                    // something riding it
                    let n = e.number;
                    if e.eType == 4 && rng.chance(0.5) {
                        let j = rng.below(s.ents.len() as u64) as usize;
                        s.ents[j].groundEntityNum = n;
                    }
                }
            }
        }
        18 => {
            // the player's own events through EF_PLAYER_EVENT entities
            if !s.ents.is_empty() {
                let i = rng.below(s.ents.len() as u64) as usize;
                let e = &mut s.ents[i];
                let ev = gen_event(rng, mp);
                e.eType = 13 + ev;
                e.eFlags |= 0x10;
                e.otherEntityNum = s.ps.clientNum;
                e.eventParm = gen_parm(rng, ev, sounds);
                gen_weapon(rng, mp, e);
            }
        }
        20 => {
            // a spectator shown the (tournament) scoreboard: PMF_SCOREBOARD
            ps.persistant[3] = 3;
            ps.pm_flags |= 8192;
        }
        21 => ps.persistant[rng.range(8, 13) as usize] = rng.range(8, 14) as i32,
        _ => ps.weaponstate = rng.range(0, 3) as i32,
    }
}

/// Edits of the player entities (and the player's powerups and eFlags)
/// that last for a run of snapshots, so that cg_players.c and
/// cg_weapons.c draw what the demo does not show: powerups, flags, award
/// and talk sprites, skull tokens, kamikaze skulls, the animations, other
/// weapons, movement and dead bodies.
struct Overlay {
    left: i32,
    powerups: i32,
    eflags: i32,
    generic1: Option<i32>,
    anims: Option<(i32, i32)>,
    dir: Option<f32>,
    vel: Option<[f32; 3]>,
    weapon: Option<i32>,
}

impl Overlay {
    fn new(rng: &mut Rng, mp: bool) -> Overlay {
        let mut powerups = 0;
        for i in 1..15 {
            if rng.chance(0.2) {
                powerups |= 1 << i;
            }
        }
        // EF_DEAD, EF_AWARD_EXCELLENT, EF_AWARD_GAUNTLET, EF_FIRING,
        // EF_KAMIKAZE, EF_AWARD_CAP, EF_TALK, EF_CONNECTION,
        // EF_AWARD_IMPRESSIVE, EF_AWARD_DEFEND, EF_AWARD_ASSIST
        const EFLAGS: [i32; 11] = [0x1, 0x8, 0x40, 0x100, 0x200, 0x800, 0x1000, 0x2000, 0x8000, 0x10000, 0x20000];
        let mut eflags = 0;
        for f in EFLAGS {
            if rng.chance(0.12) {
                eflags |= f;
            }
        }
        let toggle = |rng: &mut Rng| if rng.chance(0.5) { 128 } else { 0 };
        Overlay {
            left: rng.range(5, 80) as i32,
            powerups,
            eflags,
            generic1: rng.chance(0.4).then(|| rng.range(0, 12) as i32),
            anims: rng.chance(0.5).then(|| (rng.range(0, 30) as i32 | toggle(rng), rng.range(0, 30) as i32 | toggle(rng))),
            dir: rng.chance(0.5).then(|| rng.range(0, 7) as f32),
            vel: rng.chance(0.5).then(|| [rng.range(-400, 400) as f32, rng.range(-400, 400) as f32, rng.range(-300, 300) as f32]),
            weapon: rng.chance(0.5).then(|| rng.range(0, if mp { 13 } else { 10 }) as i32),
        }
    }

    fn apply(&self, s: &mut demo::Snap) {
        if let Some(w) = self.weapon {
            for e in s.ents.iter_mut().filter(|e| e.eType == 3) {
                e.weapon = w;
            }
            s.ps.weapon = w;
        }
        for e in s.ents.iter_mut().filter(|e| e.eType == 1) {
            e.powerups |= self.powerups;
            e.eFlags |= self.eflags;
            if let Some(g) = self.generic1 {
                e.generic1 = g;
            }
            if let Some((l, t)) = self.anims {
                e.legsAnim = l;
                e.torsoAnim = t;
            }
            if let Some(d) = self.dir {
                e.angles2[1] = d;
            }
            if let Some(v) = self.vel {
                e.pos.trDelta = v;
            }
            if let Some(w) = self.weapon {
                e.weapon = w;
            }
        }
        for i in 1..15 {
            if self.powerups & (1 << i) != 0 {
                s.ps.powerups[i] = s.server_time + 5000;
            }
        }
        s.ps.eFlags |= self.eflags & !1;
    }
}

/// `info` with `key` set to `value` (an info string: \\key\\value...)
fn set_info_key(info: &[u8], key: &str, value: &str) -> Vec<u8> {
    let text = String::from_utf8_lossy(info).into_owned();
    let lead = text.starts_with('\\');
    let parts: Vec<&str> = text.trim_start_matches('\\').split('\\').collect();
    let mut out = String::new();
    let mut found = false;
    for kv in parts.chunks(2) {
        let v = if kv[0] == key {
            found = true;
            value
        } else {
            kv.get(1).copied().unwrap_or("")
        };
        if lead || !out.is_empty() {
            out.push('\\');
        }
        out.push_str(kv[0]);
        out.push('\\');
        out.push_str(v);
    }
    if !found {
        out.push_str(&format!("\\{key}\\{value}"));
    }
    out.into_bytes()
}

/// Plays one case; Err is the first difference.
unsafe fn run_case(case: &Case, dm: &demo::Demo, gs: &demo::GameState, gs_msg: usize, world: *mut World) -> Result<String, String> {
    let mp = case.mp;
    let mut rng = Rng::new(case.seed);
    let (cm, rm) = take_modules(mp);
    let mut pair = Pair {
        c: Host::new(cm, mp, world),
        r: Host::new(rm, mp, world),
        objs: objects_for(mp),
        state: case.state,
        verbose: case.verbose,
        frame: 0,
        action: String::new(),
        seen: (0, 0),
    };
    if let Some(&(_, size)) = pair.c.part.syms.by_name.get("cvarTable") {
        if let Some(o) = cvar_table_obj(mp, size / 32) {
            pair.objs.push(o);
        }
    }
    if case.verbose >= 1 || case.seed % 1000 == 0 {
        let miss: Vec<String> = pair
            .objs
            .iter()
            .filter(|o| !pair.c.part.syms.by_name.contains_key(o.name) || !pair.r.part.syms.by_name.contains_key(o.name))
            .map(|o| o.name.to_string())
            .collect();
        if !miss.is_empty() {
            eprintln!("  not compared (not in both modules): {}", miss.join(", "));
        }
    }
    let result = play(case, &mut rng, &mut pair, dm, gs, gs_msg);
    let summary = format!(
        "{} module calls, {} syscalls, {} refents, {} polys, {} pics, {} sounds, {} traces, {} server commands, {} snapshots, frame {}",
        pair.r.counts.module_calls,
        pair.r.counts.syscalls,
        pair.r.counts.refents,
        pair.r.counts.polys,
        pair.r.counts.pics,
        pair.r.counts.sounds,
        pair.r.counts.traces,
        pair.r.counts.server_cmds,
        pair.r.counts.snapshots,
        pair.frame
    );
    let Pair { c, r, .. } = pair;
    give_back(mp, c.part, r.part);
    match result {
        Ok(end) => Ok(format!("{summary}{end}")),
        Err(e) => Err(format!("{e}\n  ({summary})")),
    }
}

unsafe fn play(case: &Case, rng: &mut Rng, pair: &mut Pair, dm: &demo::Demo, gs0: &demo::GameState, gs_msg: usize) -> Result<String, String> {
    let mp = case.mp;
    let demoplaying = rng.chance(0.5);
    // the gamestate, maybe with another game type
    let mut cs = gs0.cs.clone();
    let gametype = if rng.chance(0.5) { 0 } else { rng.range(0, if mp { 7 } else { 4 }) };
    if gametype != 0 {
        let info = String::from_utf8_lossy(&cs[0]).into_owned();
        let info = if info.contains("\\g_gametype\\") {
            let mut parts: Vec<String> = info.split('\\').map(|s| s.to_string()).collect();
            for i in 0..parts.len() {
                if parts[i] == "g_gametype" && i + 1 < parts.len() {
                    parts[i + 1] = gametype.to_string();
                }
            }
            parts.join("\\")
        } else {
            format!("{info}\\g_gametype\\{gametype}")
        };
        cs[0] = info.into_bytes();
    }
    // the player's cvars
    let mut preset = Vec::new();
    for _ in 0..rng.range(0, 12) {
        let (n, vals) = rng.pick(CVARS);
        preset.push((n.as_bytes().to_vec(), rng.pick(vals).as_bytes().to_vec()));
    }
    // the rail rings and true lightning: a pick above seldom sets them
    // before a rail shot or the player's own lightning
    if rng.chance(0.4) {
        preset.push((b"cg_oldRail".to_vec(), b"0".to_vec()));
    }
    if rng.chance(0.4) {
        preset.push((b"cg_trueLightning".to_vec(), rng.pick(&["0.5", "1"]).as_bytes().to_vec()));
    }
    // in a team game, usually: the player on a team in every snapshot
    // (PERS_TEAM), every player on a team, the team overlay and team chat
    // shown (the demo is a free for all)
    let my_team: i32 = if gametype >= 3 && rng.chance(0.8) { rng.range(1, 2) as i32 } else { -1 };
    if my_team > 0 {
        for i in 0..64usize {
            let Some(p) = cs.get(544 + i) else { continue };
            if p.is_empty() {
                continue;
            }
            let t = if i as i32 == gs0.client_num || rng.chance(0.5) { my_team } else { 3 - my_team };
            cs[544 + i] = set_info_key(p, "t", &t.to_string());
        }
        let overlay = if mp { "1" } else { *rng.pick(&["1", "2", "3"]) };
        preset.push((b"cg_drawTeamOverlay".to_vec(), overlay.as_bytes().to_vec()));
        preset.push((b"cg_teamChatHeight".to_vec(), rng.pick(&["4", "8", "2"]).as_bytes().to_vec()));
    }
    // CG_DRAW_ACTIVE_FRAME's stereoView: sometimes an eye
    let stereo: i32 = if rng.chance(0.2) { rng.range(1, 2) as i32 } else { 0 };
    let sv_running: &[u8] = if rng.chance(0.3) { b"1" } else { b"0" };
    let client_num = gs0.client_num;
    let cmd_start = 1000;
    for h in [&mut pair.c, &mut pair.r] {
        h.demoplaying = demoplaying;
        h.command_seq = gs0.command_seq;
        // a live client has executed the commands before the gamestate
        // (clc lives across map changes); demo playback starts from 0
        h.last_executed = if demoplaying { 0 } else { gs0.command_seq };
        h.cmd_number = cmd_start;
        for (n, v) in &preset {
            h.cvar_set(n, v);
        }
        h.cvar_set(b"sv_running", sv_running);
        h.cvar_set(b"developer", b"0");
        h.cvar_set(b"model", b"sarge");
        h.cvar_set(b"headmodel", b"sarge");
        h.cvar_set(b"timescale", b"1");
    }
    let mut cmd_seq = gs0.command_seq;
    let sounds: Vec<i32> = (1..256).filter(|&i| cs.get(288 + i as usize).is_some_and(|s| !s.is_empty())).collect();
    pair.action = "CG_INIT".into();
    let seq = dm.messages[gs_msg].seq;
    pair.both("CG_INIT", |h| {
        h.init(&cs, seq, client_num);
    })?;

    // the client's time (cl_cgame.c's CL_SetCGameTime, cl_main.c)
    let mut realtime: i32 = 1000 + rng.range(0, 5000) as i32;
    let mut active = false;
    let mut skipped = false;
    let mut delta: i32 = 0;
    let mut old_server_time: i32 = 0;
    let mut server_time: i32 = 0;
    let mut snap_time: i32 = 0;
    let mut next = gs_msg + 1;
    let mut players: Vec<i32> = Vec::new();
    let mut viewangles = [0f32; 3];
    let mut ended = String::new();
    // frames left of a network stall (no messages: the cgame extrapolates,
    // the lagometer and the phone jack show it)
    let mut stall: i64 = 0;

    let mut overlay: Option<Overlay> = None;
    // delivers the next demo message to both clients; false at the end
    let mut read_message = |pair: &mut Pair, rng: &mut Rng, cmd_seq: &mut i32, snap_time: &mut i32, realtime: i32, new_snap: &mut bool| -> Result<bool, String> {
        let Some(m) = dm.messages.get(next) else { return Ok(false) };
        next += 1;
        for it in &m.items {
            match it {
                demo::Item::Command(_, text) => {
                    *cmd_seq += 1;
                    let s = *cmd_seq;
                    pair.c.add_server_command(s, text);
                    pair.r.add_server_command(s, text);
                }
                demo::Item::Snap(s) => {
                    let mut s = (**s).clone();
                    s.command_seq = *cmd_seq;
                    if mp {
                        // a baseq3 server recorded the demo: missionpack's
                        // stats have STAT_PERSISTANT_POWERUP at 2, the rest
                        // one further on
                        for i in (2..7).rev() {
                            s.ps.stats[i + 1] = s.ps.stats[i];
                        }
                        s.ps.stats[2] = 0;
                    }
                    if my_team > 0 {
                        s.ps.persistant[3] = my_team;
                    }
                    if rng.chance(0.05) {
                        s.snap_flags |= 1; // SNAPFLAG_RATE_DELAYED
                    }
                    if rng.chance(0.15) {
                        for _ in 0..rng.range(1, 3) {
                            perturb(rng, mp, &mut s, &sounds);
                        }
                    }
                    if overlay.is_none() && rng.chance(0.01) {
                        overlay = Some(Overlay::new(rng, mp));
                    }
                    if let Some(o) = &mut overlay {
                        o.apply(&mut s);
                        o.left -= 1;
                        if o.left <= 0 {
                            overlay = None;
                        }
                    }
                    *snap_time = s.server_time;
                    *new_snap = true;
                    let ping = if demoplaying { realtime } else { 30 + rng.range(0, 70) as i32 };
                    pair.c.add_snapshot(s.clone(), ping);
                    pair.r.add_snapshot(s, ping);
                }
                demo::Item::GameState(_) => return Ok(false),
            }
        }
        Ok(true)
    };

    for frame in 0..case.frames {
        pair.frame = frame;
        if pair.c.ended.is_some() || pair.r.ended.is_some() {
            break;
        }
        let msec = rng.range(4, 30) as i32;
        realtime += msec;
        let mut new_snap = false;
        if !active {
            if demoplaying && !skipped {
                skipped = true;
            } else {
                if !read_message(pair, rng, &mut cmd_seq, &mut snap_time, realtime, &mut new_snap)? {
                    ended = ", end of the demo".into();
                    break;
                }
                if new_snap {
                    active = true;
                    delta = snap_time - realtime;
                    old_server_time = snap_time;
                }
            }
        }
        if active {
            server_time = realtime + delta;
            if server_time < old_server_time {
                server_time = old_server_time;
            }
            old_server_time = server_time;
            let mut eod = false;
            if stall == 0 && rng.chance(0.002) {
                stall = rng.range(40, 150);
            }
            if stall > 0 {
                stall -= 1;
            }
            while stall == 0 && server_time >= snap_time {
                if !read_message(pair, rng, &mut cmd_seq, &mut snap_time, realtime, &mut new_snap)? {
                    eod = true;
                    break;
                }
            }
            if eod {
                ended = ", end of the demo".into();
                break;
            }
        }
        if players.is_empty() || frame % 200 == 0 {
            players = (0..64).filter(|&i| !pair.c.cs.get(544 + i as usize).map(|s| s.is_empty()).unwrap_or(true)).collect();
        }
        // things that happen between frames
        if rng.chance(0.02) {
            let (n, vals) = rng.pick(CVARS);
            let v = rng.pick(vals);
            pair.c.cvar_set(n.as_bytes(), v.as_bytes());
            pair.r.cvar_set(n.as_bytes(), v.as_bytes());
        }
        // (nothing reaches the client during a stall)
        if active && stall == 0 && rng.chance(0.03) {
            let text = gen_server_command(rng, mp, server_time, &players);
            cmd_seq += 1;
            let s = cmd_seq;
            pair.c.add_server_command(s, text.as_bytes());
            pair.r.add_server_command(s, text.as_bytes());
            // it reaches the cgame with the next snapshot
            if let Some(sn) = pair.c.snaps.get_mut(&pair.c.snap_num) {
                if rng.chance(0.5) {
                    sn.command_seq = s;
                    pair.r.snaps.get_mut(&pair.r.snap_num).unwrap().command_seq = s;
                }
            }
        }
        if active && stall == 0 && mp && rng.chance(0.002) {
            // a burst of voice chats: more than the ring of 32 holds
            for _ in 0..rng.range(30, 40) {
                let text = format!(
                    "{} {} {} {} {}",
                    rng.pick(&["vchat", "vtchat", "vtell"]),
                    rng.range(0, 1),
                    if players.is_empty() { 0 } else { *rng.pick(&players) },
                    rng.range(0, 7),
                    rng.pick(&["taunt", "getflag", "onoffense", "yes", "defend", "followme"])
                );
                cmd_seq += 1;
                pair.c.add_server_command(cmd_seq, text.as_bytes());
                pair.r.add_server_command(cmd_seq, text.as_bytes());
            }
            if let Some(sn) = pair.c.snaps.get_mut(&pair.c.snap_num) {
                sn.command_seq = cmd_seq;
                pair.r.snaps.get_mut(&pair.r.snap_num).unwrap().command_seq = cmd_seq;
            }
        }
        if rng.chance(0.015) {
            let text = if !pair.c.commands.is_empty() && rng.chance(0.85) {
                let c = String::from_utf8_lossy(rng.pick(&pair.c.commands)).into_owned();
                match c.as_str() {
                    "weapon" => format!("weapon {}", rng.range(0, 10)),
                    "testmodel" => format!("testmodel {}", rng.pick(&["models/weapons2/rocketl/rocketl.md3", "models/powerups/health/large_cross.md3", "nothere.md3"])),
                    "testgun" => format!("testgun {}", rng.pick(&["models/weapons2/shotgun/shotgun.md3", ""])),
                    "tcmd" | "tell_target" | "tell_attacker" | "vtell_target" | "vtell_attacker" => format!("{c} {}", rng.pick(&["hello", "taunt", ""])),
                    _ => c,
                }
            } else {
                rng.pick(OTHER_COMMANDS).to_string()
            };
            pair.both(&format!("CG_CONSOLE_COMMAND \"{text}\""), |h| {
                h.console_command(text.as_bytes());
            })?;
        }
        if rng.chance(0.01) {
            pair.both("CG_CROSSHAIR_PLAYER", |h| {
                h.vm_call(CG_CROSSHAIR_PLAYER, &[]);
            })?;
            pair.both("CG_LAST_ATTACKER", |h| {
                h.vm_call(CG_LAST_ATTACKER, &[]);
            })?;
        }
        if mp && (pair.c.catcher & KEYCATCH_CGAME != 0 || rng.chance(0.005)) && rng.chance(0.2) {
            if rng.chance(0.5) {
                let key = *rng.pick(&[13, 27, 178, 179, 132, 133, 9, 32, 97, 186, 187]);
                let down = rng.chance(0.6) as i32;
                pair.both(&format!("CG_KEY_EVENT {key} {down}"), |h| {
                    if down != 0 {
                        h.keys_down.insert(key);
                    } else {
                        h.keys_down.remove(&key);
                    }
                    h.vm_call(CG_KEY_EVENT, &[key, down]);
                })?;
            } else {
                let (dx, dy) = (rng.range(-40, 40) as i32, rng.range(-40, 40) as i32);
                pair.both(&format!("CG_MOUSE_EVENT {dx} {dy}"), |h| {
                    h.vm_call(CG_MOUSE_EVENT, &[dx, dy]);
                })?;
            }
        }
        if mp && rng.chance(0.004) {
            let t = rng.range(0, 3) as i32;
            pair.both(&format!("CG_EVENT_HANDLING {t}"), |h| {
                h.vm_call(CG_EVENT_HANDLING, &[t]);
            })?;
        }
        if rng.chance(0.0015) {
            // vid_restart
            pair.both("CG_SHUTDOWN (vid_restart)", |h| {
                h.shutdown();
            })?;
            let (sn, _) = (pair.c.snap_num, 0);
            pair.both("CG_INIT (vid_restart)", |h| {
                let cs = h.cs.clone();
                h.init(&cs, sn, client_num);
            })?;
        }
        // this frame's usercmd (CL_CreateNewCommands), when not a demo
        if !demoplaying && active {
            let mut c: base::usercmd_s = std::mem::zeroed();
            c.serverTime = server_time;
            viewangles[0] = (viewangles[0] + rng.range(-3, 3) as f32).clamp(-80.0, 80.0);
            viewangles[1] += rng.range(-10, 10) as f32;
            for i in 0..3 {
                c.angles[i] = ((viewangles[i] * 65536.0 / 360.0) as i32) & 65535;
            }
            c.buttons = if rng.chance(0.3) { 1 } else { 0 } | if rng.chance(0.05) { 2 } else { 0 };
            c.forwardmove = *rng.pick(&[0i8, 127, -127, 64]) as c_char;
            c.rightmove = *rng.pick(&[0i8, 127, -127]) as c_char;
            c.upmove = *rng.pick(&[0i8, 0, 0, 127, -127]) as c_char;
            pair.c.add_usercmd(c);
            pair.r.add_usercmd(c);
        }
        let t = server_time;
        pair.both(&format!("CG_DRAW_ACTIVE_FRAME {t}"), |h| {
            h.draw_frame(t, stereo, demoplaying);
        })?;
        if pair.state == StateMode::Frame {
            pair.compare_state()?;
        }
    }
    // both stopped the same way?
    if pair.c.ended != pair.r.ended {
        return Err(format!(
            "frame {}: the modules ended differently: C {:?}, Rust {:?}",
            pair.frame, pair.c.ended, pair.r.ended
        ));
    }
    if let Some(e) = &pair.c.ended {
        ended = format!(", both ended: {e}");
    } else {
        pair.both("CG_SHUTDOWN", |h| {
            h.shutdown();
        })?;
    }
    Ok(format!(
        "{}{}, {}, gametype {}{}{}",
        ended,
        if demoplaying { "" } else { ", live" },
        if mp { "missionpack" } else { "baseq3" },
        gametype,
        if my_team > 0 { format!(", team {my_team}") } else { String::new() },
        if stereo != 0 { format!(", stereo {stereo}") } else { String::new() }
    ))
}

#[test]
fn lockstep() {
    if paks_dir().is_none() {
        eprintln!("pak0.pk3 not found (Q3H_PAKS): lockstep skipped");
        return;
    }
    let seed = env_u64("LOCKSTEP_SEED", 1);
    // a debug build (land.sh's cargo test) is ~10x slower: fewer by default
    let cases = env_u64("LOCKSTEP_CASES", if cfg!(debug_assertions) { 2 } else { 4 });
    let frames = env_u64("LOCKSTEP_FRAMES", if cfg!(debug_assertions) { 600 } else { 2000 });
    let only = std::env::var("LOCKSTEP_CASE").ok().and_then(|s| s.parse::<u64>().ok());
    let verbose = env_u64("LOCKSTEP_VERBOSE", 0);
    let state = match std::env::var("LOCKSTEP_STATE").as_deref() {
        Ok("frame") => StateMode::Frame,
        Ok("off") => StateMode::Off,
        _ => StateMode::Call,
    };
    let games: Vec<bool> = match std::env::var("LOCKSTEP_GAME").as_deref() {
        Ok("baseq3") => vec![false],
        Ok("missionpack") => vec![true],
        _ => {
            if mp_paks_dir().is_some() {
                vec![false, true]
            } else {
                vec![false]
            }
        }
    };
    unsafe {
        q3ref_cgame::q3rc_set_handler(handler);
        q3ref_cgame::q3rc_catch_crashes(crash_handler);
        botlib_setup();
    }
    let mut failures = Vec::new();
    for &mp in &games {
        unsafe { fs_for(mp) };
        let bytes = unsafe {
            let mut buf: *mut c_void = std::ptr::null_mut();
            let len = qcommon::files::FS_ReadFile(c"demos/four.dm_68".as_ptr(), &mut buf);
            assert!(len > 0, "demos/four.dm_68 not in the paks");
            let v = std::slice::from_raw_parts(buf as *const u8, len as usize).to_vec();
            qcommon::files::FS_FreeFile(buf);
            v
        };
        let dm = demo::parse(&bytes).expect("four.dm_68");
        let (gs_msg, gs) = dm
            .messages
            .iter()
            .enumerate()
            .find_map(|(i, m)| {
                m.items.iter().find_map(|it| if let demo::Item::GameState(g) = it { Some((i, (**g).clone())) } else { None })
            })
            .expect("a gamestate");
        let info = String::from_utf8_lossy(&gs.cs[0]).into_owned();
        let mapname = info.split('\\').skip_while(|s| *s != "mapname").nth(1).unwrap_or("").to_string();
        let snaps = dm.messages.iter().flat_map(|m| &m.items).filter(|i| matches!(i, demo::Item::Snap(_))).count();
        eprintln!(
            "{}: four.dm_68: {} messages, {} snapshots, map {mapname}",
            if mp { "missionpack" } else { "baseq3" },
            dm.messages.len(),
            snaps
        );
        assert!(unsafe { load_map(mapname.as_bytes()) }, "maps/{mapname}.bsp");
        let mut world = Box::new(unsafe { World::new(mapname.as_bytes()) });
        let wp: *mut World = &mut *world;
        for k in 0..cases {
            if only.is_some_and(|o| o != k) {
                continue;
            }
            let case = Case { mp, seed: seed.wrapping_mul(1000).wrapping_add(k + if mp { 500 } else { 0 }), frames, state, verbose };
            let t = Instant::now();
            let r = unsafe { run_case(&case, &dm, &gs, gs_msg, wp) };
            let game = if mp { "missionpack" } else { "baseq3" };
            match r {
                Ok(s) => eprintln!("{game} case {k} (seed {}): ok in {:.1}s: {s}", case.seed, t.elapsed().as_secs_f64()),
                Err(e) => {
                    eprintln!("{game} case {k} (seed {}): DIFFERS\n{e}", case.seed);
                    failures.push(format!("{game} case {k}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "the modules differ in: {failures:?}");
}

#[test]
fn layout_of_the_walked_types() {
    walk::check_layout(false);
    walk::check_layout(true);
}
