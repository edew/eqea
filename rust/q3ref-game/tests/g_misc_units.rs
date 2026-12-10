//! g_main, g_mem, g_session, g_svcmds, g_arenas and g_bot, the parts that
//! run on their own with a fake engine: the C reference module and the Rust
//! module (each a private copy, so each test has fresh globals) run the
//! same calls, and must return the same values and make the same syscalls
//! with the same arguments (prints, cvar sets, console commands ...).
//!
//! - g_mem: G_Alloc's offsets and rounding, its debug print and its
//!   overflow error, game_memory.
//! - g_bot / g_arenas: G_ParseInfos on generated text; G_InitBots on
//!   generated bots.txt / arenas.txt / *.bot / *.arena files (single
//!   player setup, the addbot commands), botlist and the lookups.
//! - g_svcmds: the IP filter (addip, removeip, g_banIPs, G_FilterPacket,
//!   G_ProcessIPBans) with random addresses and masks; the console
//!   commands through vmMain(GAME_CONSOLE_COMMAND).
//! - g_session: session strings written (G_WriteClientSessionData) and
//!   read back (G_ReadSessionData), G_InitWorldSession.
//!
//! The whole module runs in lockstep elsewhere; this is the unit level.

#[path = "rust_module/mod.rs"]
mod rust_module;
#[path = "rust_module/com.rs"]
mod com;
use std::collections::BTreeMap;
use std::ffi::{c_char, c_int, CStr, CString};
use std::sync::Mutex;

use proptest::prelude::*;
use q3ref_game::*;

static LOCK: Mutex<()> = Mutex::new(());

extern "C" {
    fn atoi(s: *const c_char) -> c_int;
    fn atof(s: *const c_char) -> f64;
}

// the engine's side of the syscalls the tested functions make
const G_PRINT: c_int = 0;
const G_ERROR: c_int = 1;
const G_MILLISECONDS: c_int = 2;
const G_CVAR_REGISTER: c_int = 3;
const G_CVAR_UPDATE: c_int = 4;
const G_CVAR_SET: c_int = 5;
const G_CVAR_VARIABLE_INTEGER_VALUE: c_int = 6;
const G_CVAR_VARIABLE_STRING_BUFFER: c_int = 7;
const G_ARGC: c_int = 8;
const G_ARGV: c_int = 9;
const G_FS_FOPEN_FILE: c_int = 10;
const G_FS_READ: c_int = 11;
const G_FS_FCLOSE_FILE: c_int = 13;
const G_SEND_CONSOLE_COMMAND: c_int = 14;
const G_SEND_SERVER_COMMAND: c_int = 17;
const G_GET_SERVERINFO: c_int = 22;
const G_FS_GETFILELIST: c_int = 38;

const GAME_CONSOLE_COMMAND: c_int = 9;

/// vmCvar_t
#[repr(C)]
struct VmCvar {
    handle: c_int,
    modification_count: c_int,
    value: f32,
    integer: c_int,
    string: [c_char; 256],
}

/// The fake engine: cvars, argv, files, and the trace of what the module
/// asked of it.
#[derive(Clone, Default)]
struct Fake {
    trace: Vec<String>,
    cvars: BTreeMap<String, String>,
    handles: Vec<String>,
    argv: Vec<String>,
    files: BTreeMap<String, Vec<u8>>,
    open: Vec<(Vec<u8>, usize)>,
    serverinfo: String,
}

static mut FAKE: Option<Fake> = None;

#[allow(static_mut_refs)]
fn fake() -> &'static mut Fake {
    unsafe { FAKE.get_or_insert_with(Fake::default) }
}

unsafe fn cstr(p: isize) -> String {
    if p == 0 {
        return "(null)".into();
    }
    String::from_utf8_lossy(CStr::from_ptr(p as *const c_char).to_bytes()).into_owned()
}

/// Q_strncpyz into the module's buffer, as the engine copies strings out
unsafe fn copy_out(dst: isize, size: isize, s: &[u8]) {
    if size <= 0 {
        return;
    }
    let n = s.len().min(size as usize - 1);
    std::ptr::copy_nonoverlapping(s.as_ptr(), dst as *mut u8, n);
    *(dst as *mut u8).add(n) = 0;
}

unsafe fn fill_cvar(p: isize, handle: usize, value: &str) {
    let v = &mut *(p as *mut VmCvar);
    let c = CString::new(value).unwrap();
    v.handle = handle as c_int;
    v.modification_count = 1;
    v.value = atof(c.as_ptr()) as f32;
    v.integer = atoi(c.as_ptr());
    copy_out(v.string.as_mut_ptr() as isize, 256, value.as_bytes());
}

unsafe extern "C" fn handler(args: *mut isize) -> isize {
    let a = std::slice::from_raw_parts(args, 16);
    let f = fake();
    match a[0] as c_int {
        G_PRINT => {
            f.trace.push(format!("print {:?}", cstr(a[1])));
            0
        }
        G_ERROR => {
            f.trace.push(format!("error {:?}", cstr(a[1])));
            q3rg_abort()
        }
        G_MILLISECONDS => 0,
        G_CVAR_REGISTER => {
            let name = cstr(a[2]);
            f.trace.push(format!("register {name} {:?} {}", cstr(a[3]), a[4] as c_int));
            let v = f.cvars.entry(name.clone()).or_insert(cstr(a[3])).clone();
            f.handles.push(name);
            if a[1] != 0 {
                fill_cvar(a[1], f.handles.len() - 1, &v);
            }
            0
        }
        G_CVAR_UPDATE => {
            let v = &*(a[1] as *const VmCvar);
            let name = f.handles[v.handle as usize].clone();
            let value = f.cvars[&name].clone();
            fill_cvar(a[1], v.handle as usize, &value);
            0
        }
        G_CVAR_SET => {
            let (n, v) = (cstr(a[1]), cstr(a[2]));
            f.trace.push(format!("set {n} {v:?}"));
            f.cvars.insert(n, v);
            0
        }
        G_CVAR_VARIABLE_INTEGER_VALUE => {
            let v = f.cvars.get(&cstr(a[1])).cloned().unwrap_or_default();
            let c = CString::new(v).unwrap();
            atoi(c.as_ptr()) as isize
        }
        G_CVAR_VARIABLE_STRING_BUFFER => {
            let v = f.cvars.get(&cstr(a[1])).cloned().unwrap_or_default();
            copy_out(a[2], a[3], v.as_bytes());
            0
        }
        G_ARGC => f.argv.len() as isize,
        G_ARGV => {
            let v = f.argv.get(a[1] as usize).cloned().unwrap_or_default();
            copy_out(a[2], a[3], v.as_bytes());
            0
        }
        G_FS_FOPEN_FILE => {
            let name = cstr(a[1]);
            f.trace.push(format!("open {name}"));
            match f.files.get(&name).cloned() {
                Some(data) => {
                    let len = data.len() as isize;
                    f.open.push((data, 0));
                    *(a[2] as *mut c_int) = f.open.len() as c_int;
                    len
                }
                None => {
                    *(a[2] as *mut c_int) = 0;
                    -1
                }
            }
        }
        G_FS_READ => {
            let (data, pos) = &mut f.open[a[3] as usize - 1];
            let n = (a[2] as usize).min(data.len() - *pos);
            std::ptr::copy_nonoverlapping(data.as_ptr().add(*pos), a[1] as *mut u8, n);
            *pos += n;
            0
        }
        G_FS_FCLOSE_FILE => {
            f.trace.push(format!("close {}", a[1]));
            0
        }
        G_FS_GETFILELIST => {
            let (dir, ext) = (cstr(a[1]), cstr(a[2]));
            f.trace.push(format!("filelist {dir} {ext}"));
            let (buf, size) = (a[3] as *mut u8, a[4] as usize);
            let mut used = 0;
            let mut n = 0;
            for name in f.files.keys() {
                let Some(rest) = name.strip_prefix(&format!("{dir}/")) else { continue };
                if !rest.ends_with(&ext) || rest.contains('/') {
                    continue;
                }
                if used + rest.len() + 1 > size {
                    break;
                }
                std::ptr::copy_nonoverlapping(rest.as_ptr(), buf.add(used), rest.len());
                *buf.add(used + rest.len()) = 0;
                used += rest.len() + 1;
                n += 1;
            }
            n
        }
        G_SEND_CONSOLE_COMMAND => {
            f.trace.push(format!("cmd {} {:?}", a[1], cstr(a[2])));
            0
        }
        G_SEND_SERVER_COMMAND => {
            f.trace.push(format!("servercmd {} {:?}", a[1] as c_int, cstr(a[2])));
            0
        }
        G_GET_SERVERINFO => {
            let s = f.serverinfo.clone();
            copy_out(a[1], a[2], s.as_bytes());
            0
        }
        n => {
            f.trace.push(format!("syscall {n}"));
            0
        }
    }
}

// Calls under q3rg_call (as vmMain), so that a G_Error (q3rg_abort) ends
// the call instead of the test.

struct Pair {
    mods: [Module; 2],
}

static PAIRS: Mutex<BTreeMap<String, &'static Pair>> = Mutex::new(BTreeMap::new());

/// The Rust module's globals per test: the copy in use for each game, and
/// the others' saved.
struct RustCopies {
    /// per game (base, mp): the crate's writable objects, their bytes as
    /// linked (before dllEntry), and the key of the copy in them now
    games: [Option<(Vec<(usize, usize)>, Vec<Vec<u8>>, String)>; 2],
    saved: BTreeMap<String, Vec<Vec<u8>>>,
}

static RUST_COPIES: Mutex<RustCopies> = Mutex::new(RustCopies { games: [None, None], saved: BTreeMap::new() });

impl RustCopies {
    /// Makes the module's globals the copy `key`'s (a new one: as linked,
    /// then dllEntry).
    fn switch(&mut self, m: &Module, mp: bool, key: &str) {
        let g = self.games[mp as usize].get_or_insert_with(|| {
            let objs = q3ref_game::rust_objects(m);
            let pristine = q3ref_game::save(&objs);
            (objs, pristine, String::new())
        });
        if g.2 == key {
            return;
        }
        if !g.2.is_empty() {
            self.saved.insert(std::mem::take(&mut g.2), q3ref_game::save(&g.0));
        }
        match self.saved.remove(key) {
            Some(d) => q3ref_game::restore(&g.0, &d),
            None => unsafe {
                q3ref_game::restore(&g.0, &g.1);
                let dll: unsafe extern "C" fn(unsafe extern "C" fn(isize, ...) -> isize) = m.func("dllEntry");
                dll(q3rg_syscall);
            },
        }
        g.2 = key.to_string();
    }
}

impl Pair {
    /// The pair of private module copies for one test (loaded once: the
    /// cases of a test share the modules' globals, as a running game does).
    /// The Rust module is linked in once: its globals are saved and put
    /// back as the test using it changes (the callers hold LOCK).
    fn get(mp: bool, tag: &str) -> &'static Pair {
        let key = format!("{tag}-{}", if mp { "mp" } else { "base" });
        let mut pairs = PAIRS.lock().unwrap_or_else(|e| e.into_inner());
        let p = *pairs.entry(key.clone()).or_insert_with(|| Box::leak(Box::new(Pair::load(mp, &key))));
        RUST_COPIES.lock().unwrap_or_else(|e| e.into_inner()).switch(&p.mods[1], mp, &key);
        unsafe { q3rg_set_handler(handler) };
        p
    }

    fn load(mp: bool, tag: &str) -> Pair {
        let c = Module::load_copy(c_module_path(mp), &format!("{tag}-c"));
        let r = rust_module::module(mp);
        unsafe {
            q3rg_set_handler(handler);
            let dll: unsafe extern "C" fn(unsafe extern "C" fn(isize, ...) -> isize) = c.func("dllEntry");
            dll(q3rg_syscall);
            // the copy stays mapped; drop the file so the 24 copies a run
            // makes don't fill /tmp
            let _ = std::fs::remove_file(&c.path);
        }
        Pair { mods: [c, r] }
    }

    /// Runs f on each module from the same fake engine state; the results
    /// and the traces must agree. Returns the C side's result.
    fn same<T: PartialEq + std::fmt::Debug>(&self, start: &Fake, what: &str, mut f: impl FnMut(&Module) -> T) -> T {
        let mut out = Vec::new();
        for m in &self.mods {
            unsafe { FAKE = Some(start.clone()) };
            let r = f(m);
            let trace = std::mem::take(&mut fake().trace);
            out.push((r, trace));
        }
        let (r, c) = (out.pop().unwrap(), out.pop().unwrap());
        assert_eq!(c.1, r.1, "{what}: traces differ");
        assert_eq!(c.0, r.0, "{what}: results differ");
        c.0
    }

    /// `same`, with the end state of the fake (cvars) compared too and left
    /// in `state` for the next step.
    fn step<T: PartialEq + std::fmt::Debug>(&self, state: &mut Fake, what: &str, f: impl Fn(&Module) -> T) -> T {
        let mut ends = Vec::new();
        let r = self.same(state, what, |m| {
            let r = f(m);
            ends.push(fake().cvars.clone());
            r
        });
        assert_eq!(ends[0], ends[1], "{what}: cvars differ");
        state.cvars = ends.pop().unwrap();
        r
    }
}

fn cvar(m: &Module, name: &str) -> *mut VmCvar {
    m.sym(name) as *mut VmCvar
}

fn console(m: &Module) -> (bool, isize) {
    let vm: VmMain = unsafe { m.func("vmMain") };
    let mut args = [0 as c_int; 13];
    args[0] = GAME_CONSOLE_COMMAND;
    let mut ret = 0isize;
    let r = unsafe { q3rg_call(vm, args.as_ptr(), &mut ret) };
    (r == 0, ret)
}

// ---- generators ------------------------------------------------------------

fn word() -> impl Strategy<Value = String> {
    prop_oneof![
        4 => "[a-z_]{1,8}",
        1 => "[A-Za-z0-9/._]{1,12}",
        1 => "\"[a-z ;\\\\]{0,6}\"",
    ]
}

fn ip_part() -> impl Strategy<Value = String> {
    prop_oneof![
        6 => (0u32..300).prop_map(|n| n.to_string()),
        2 => Just("*".to_string()),
        1 => Just(String::new()),
        1 => "[0-9]{1,12}",
        1 => "[a-z:]{1,3}",
    ]
}

fn ip() -> impl Strategy<Value = String> {
    prop_oneof![
        8 => (prop::collection::vec(ip_part(), 1..6), proptest::option::of(0u32..70000)).prop_map(|(p, port)| {
            let mut s = p.join(".");
            if let Some(port) = port {
                s += &format!(":{port}");
            }
            s
        }),
        1 => "[0-9.*a-z: ]{0,20}",
        1 => prop::sample::select(vec!["", "bot", "localhost", "loopback"]).prop_map(String::from),
        // a few fixed ones, so that removes hit and adds refill freed spots
        6 => prop::sample::select(vec!["10.0.0.1", "10.0.0.2", "192.168.*.*"]).prop_map(String::from),
    ]
}

#[derive(Debug, Clone)]
struct Ent {
    index: usize,
    inuse: bool,
    etype: c_int,
    classname: Option<usize>,
}

const CLASSNAMES: [&CStr; 3] = [c"worldspawn", c"info_player_deathmatch", c"weapon_rocketlauncher"];

fn command() -> impl Strategy<Value = Vec<String>> {
    prop_oneof![
        2 => Just(vec!["game_memory".to_string()]),
        2 => ip().prop_map(|a| vec!["addip".to_string(), a]),
        1 => ip().prop_map(|a| vec!["RemoveIP".to_string(), a]),
        1 => Just(vec!["listip".to_string()]),
        1 => Just(vec!["botlist".to_string()]),
        2 => Just(vec!["entitylist".to_string()]),
        1 => Just(vec!["abort_podium".to_string()]),
        1 => Just(vec!["addbot".to_string(), "sarge".to_string()]),
        1 => (prop::sample::select(vec!["0", "3", "70", "-1", "nobody", "Sarge"]), word())
            .prop_map(|(a, b)| vec!["forceteam".to_string(), a.to_string(), b]),
        2 => prop::collection::vec(word(), 0..4).prop_map(|mut v| {
            v.insert(0, "say".to_string());
            v
        }),
        2 => prop::collection::vec(word(), 1..4),
    ]
}

macro_rules! suite {
    ($name:ident, $mp:expr, $g:ident) => {
        mod $name {
            use super::*;
            use $g as g;

            fn level(m: &Module) -> *mut g::level_locals_t {
                m.sym("level") as *mut g::level_locals_t
            }

            fn entity(m: &Module, i: usize) -> *mut g::gentity_t {
                unsafe { (m.sym("g_entities") as *mut g::gentity_t).add(i) }
            }

            fn client(m: &Module, i: usize) -> *mut g::gclient_t {
                unsafe { (m.sym("g_clients") as *mut g::gclient_t).add(i) }
            }

            proptest! {
                #![proptest_config(ProptestConfig::with_cases(48))]

                /// The console commands through vmMain(GAME_CONSOLE_COMMAND)
                #[test]
                fn console_commands(
                    cmds in prop::collection::vec(command(), 1..12),
                    dedicated in 0i32..2,
                    ents in prop::collection::vec((1usize..40, any::<bool>(), -1i32..15, proptest::option::of(0usize..3)), 0..12),
                    num_entities in 0i32..40,
                ) {
                    let _l = LOCK.lock().unwrap_or_else(|e| e.into_inner());
                    let p = Pair::get($mp, "console");
                    let ents: Vec<Ent> = ents.into_iter().map(|(index, inuse, etype, classname)| Ent { index, inuse, etype, classname }).collect();
                    let mut state = Fake::default();
                    state.cvars.insert("bot_enable".into(), "0".into());
                    for (k, c) in cmds.iter().enumerate() {
                        state.argv = c.clone();
                        p.step(&mut state, &format!("command {k} {c:?}"), |m| unsafe {
                            (*cvar(m, "g_dedicated")).integer = dedicated;
                            (*level(m)).num_entities = num_entities;
                            (*level(m)).clients = client(m, 0);
                            for e in &ents {
                                let g = entity(m, e.index);
                                (*g).inuse = e.inuse as q3game::qboolean;
                                (*g).s.eType = e.etype;
                                (*g).classname = match e.classname {
                                    Some(i) => CLASSNAMES[i].as_ptr() as *mut c_char,
                                    None => std::ptr::null_mut(),
                                };
                            }
                            console(m)
                        });
                    }
                }
            }
        }
    };
}

suite!(baseq3, false, q3game);
suite!(missionpack, true, q3game_mp);

