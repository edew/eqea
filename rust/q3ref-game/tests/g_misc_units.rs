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
use std::ffi::{c_char, c_int, c_void, CStr, CString};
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
static mut CUR: Option<*mut (dyn FnMut() + 'static)> = None;

unsafe extern "C" fn tramp(
    _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int,
    _: c_int, _: c_int,
) -> isize {
    let f = CUR.unwrap();
    (*f)();
    0
}

/// Runs f; false if the module called G_Error.
fn guarded(f: &mut dyn FnMut()) -> bool {
    unsafe {
        let p: *mut (dyn FnMut() + '_) = f;
        CUR = Some(std::mem::transmute::<*mut (dyn FnMut() + '_), *mut (dyn FnMut() + 'static)>(p));
        let args = [0 as c_int; 13];
        let mut ret = 0isize;
        let r = q3rg_call(tramp, args.as_ptr(), &mut ret);
        CUR = None;
        r == 0
    }
}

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

unsafe fn set_cvar(m: &Module, name: &str, value: &str) {
    fill_cvar(cvar(m, name) as isize, 0, value);
}

fn call0(m: &Module, name: &str) -> bool {
    let f: unsafe extern "C" fn() = unsafe { m.func(name) };
    guarded(&mut || unsafe { f() })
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

/// Makes a generated word unique (a `#n` suffix, inside the quotes of a
/// quoted word; the empty quoted word stays empty).
fn uniq(w: &str, n: usize) -> String {
    match w.strip_suffix('"') {
        Some(inner) if inner.len() > 1 => format!("{inner}#{n}\""),
        Some(_) => w.to_string(),
        None => format!("{w}#{n}"),
    }
}

/// Info file text: mostly well formed blocks, some broken.
///
/// No key repeats within one info: Info_SetValueForKey then calls
/// Info_RemoveKey, whose overlapping strcpy (q_shared.c, undefined) gives
/// glibc-dependent garbage in the C module. So every word is made unique,
/// at most one block is left unclosed (an unclosed block makes the next
/// `{` a key), the soup has at most two `{` (one opens, one is at most one
/// key), and braces and comments in the soup stand apart from the words
/// (a `/* c */` glued to a word would leave `c` and `*/` tokens).
fn info_text() -> impl Strategy<Value = String> {
    let pair = (word(), proptest::option::weighted(0.85, word()));
    let block = (prop::bool::weighted(0.95), prop::collection::vec(pair, 0..6), prop::bool::weighted(0.92));
    let structured = prop::collection::vec(block, 0..6).prop_map(|blocks| {
        let mut s = String::new();
        let mut n = 0;
        let mut unclosed = false;
        for (open, pairs, close) in blocks {
            if open {
                s += "{\n";
            }
            for (k, v) in pairs {
                s += &uniq(&k, n);
                n += 1;
                if let Some(v) = v {
                    s += " ";
                    s += &uniq(&v, n);
                    n += 1;
                }
                s += "\n";
            }
            if close || unclosed {
                s += "}\n";
            } else {
                unclosed = true;
            }
        }
        s
    });
    let soup = prop::collection::vec(
        prop_oneof![
            Just("{ ".to_string()),
            Just("} ".to_string()),
            Just("\n".to_string()),
            Just(" ".to_string()),
            Just(" // c\n".to_string()),
            Just(" /* c */ ".to_string()),
            word(),
        ],
        0..40,
    )
    .prop_map(|v| {
        let mut s = String::new();
        let mut opens = 0;
        for (n, e) in v.iter().enumerate() {
            match e.as_str() {
                "{ " if opens == 2 => s += "} ",
                "{ " => {
                    opens += 1;
                    s += e;
                }
                "} " | "\n" | " " | " // c\n" | " /* c */ " => s += e,
                w => s += &uniq(w, n),
            }
        }
        s
    });
    prop_oneof![4 => structured, 1 => soup]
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
    ]
}

#[derive(Debug, Clone)]
enum IpOp {
    Add(String),
    Remove(String),
    Filter(String, c_int),
    Process(String),
    NoArg(bool),
}

fn ip_op() -> impl Strategy<Value = IpOp> {
    prop_oneof![
        4 => ip().prop_map(IpOp::Add),
        2 => ip().prop_map(IpOp::Remove),
        5 => (ip(), 0..2).prop_map(|(a, b)| IpOp::Filter(a, b)),
        1 => prop::collection::vec(ip(), 0..6).prop_map(|v| {
            let mut s = v.join(" ");
            s.push(' ');
            IpOp::Process(s.chars().take(255).collect())
        }),
        1 => any::<bool>().prop_map(IpOp::NoArg),
    ]
}

/// One number of a session string, as sscanf's %i reads it
fn sess_num() -> impl Strategy<Value = String> {
    prop_oneof![
        4 => (-5i32..70).prop_map(|n| n.to_string()),
        1 => any::<i32>().prop_map(|n| n.to_string()),
        1 => (0u32..300).prop_map(|n| format!("0x{n:x}")),
        1 => (0u32..300).prop_map(|n| format!("0{n:o}")),
        1 => (0u32..300).prop_map(|n| format!("+{n}")),
    ]
}

fn bot_block() -> impl Strategy<Value = String> {
    let field = |k: &'static str| proptest::option::weighted(0.7, "[a-z]{1,8}(/[a-z]{1,6})?").prop_map(move |v| {
        v.map(|v| format!("{k} \"{v}\"\n")).unwrap_or_default()
    });
    (
        prop::sample::select(vec!["sarge", "doom", "xaero", "Anarki", "major", "visor", "Sarge"]),
        field("funname"),
        field("model"),
        field("headmodel"),
        field("aifile"),
        field("gender"),
        field("color1"),
    )
        .prop_map(|(n, a, b, c, d, e, f)| format!("{{\nname {n}\n{a}{b}{c}{d}{e}{f}}}\n"))
}

fn arena_block() -> impl Strategy<Value = String> {
    (
        prop::sample::select(vec!["q3dm1", "q3dm17", "q3tourney2", "Q3DM1", "q3ctf1"]),
        proptest::option::of(prop::collection::vec(prop::sample::select(vec!["sarge", "doom", "xaero", " ", "  "]), 0..5)),
        proptest::option::of(prop::sample::select(vec!["0", "10", "15", "x"])),
        proptest::option::of(prop::sample::select(vec!["0", "5", "20"])),
        proptest::option::of(prop::sample::select(vec!["training", "TRAINING", "final"])),
    )
        .prop_map(|(map, bots, frag, time, special)| {
            let mut s = format!("{{\nmap \"{map}\"\n");
            if let Some(b) = bots {
                s += &format!("bots \"{}\"\n", b.join(" "));
            }
            if let Some(f) = frag {
                s += &format!("fraglimit {f}\n");
            }
            if let Some(t) = time {
                s += &format!("timelimit {t}\n");
            }
            if let Some(sp) = special {
                s += &format!("special \"{sp}\"\n");
            }
            s + "}\n"
        })
}

#[derive(Debug, Clone)]
struct BotSetup {
    bots_txt: Option<String>,
    bot_files: Vec<String>,
    arenas_txt: Option<String>,
    arena_files: Vec<String>,
    too_large: bool,
    gametype: c_int,
    map: &'static str,
    skill: &'static str,
    restart: c_int,
    bots_file: Option<&'static str>,
}

fn bot_setup() -> impl Strategy<Value = BotSetup> {
    (
        proptest::option::weighted(0.9, prop::collection::vec(bot_block(), 0..6).prop_map(|v| v.concat())),
        prop::collection::vec(prop::collection::vec(bot_block(), 0..3).prop_map(|v| v.concat()), 0..3),
        proptest::option::weighted(0.9, prop::collection::vec(arena_block(), 0..5).prop_map(|v| v.concat())),
        prop::collection::vec(prop::collection::vec(arena_block(), 0..3).prop_map(|v| v.concat()), 0..3),
        prop::bool::weighted(0.1),
        prop::sample::select(vec![0, 2, 2, 3]),
        prop::sample::select(vec!["q3dm1", "q3dm17", "q3tourney2", "nomap"]),
        prop::sample::select(vec!["", "0.5", "1", "3", "5", "7"]),
        0..2,
        proptest::option::weighted(0.15, prop::sample::select(vec!["scripts/other.txt", "scripts/missing.txt"])),
    )
        .prop_map(|(bt, bf, at, af, tl, gametype, map, skill, restart, bots_file)| BotSetup {
            bots_txt: bt,
            bot_files: bf,
            arenas_txt: at,
            arena_files: af,
            too_large: tl,
            gametype,
            map,
            skill,
            restart,
            bots_file,
        })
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

                /// G_Alloc: block offsets, the 32-byte rounding, the debug
                /// print, the overflow error; game_memory.
                #[test]
                fn alloc(sizes in prop::collection::vec(prop_oneof![
                    8 => 0..3000i32, 2 => 0..70000i32, 1 => -100..0i32, 1 => Just(262144i32),
                ], 1..40), debug in any::<bool>()) {
                    let _l = LOCK.lock().unwrap_or_else(|e| e.into_inner());
                    let p = Pair::get($mp, "alloc");
                    p.same(&Fake::default(), "alloc", |m| unsafe {
                        (*cvar(m, "g_debugAlloc")).integer = debug as c_int;
                        let alloc: unsafe extern "C" fn(c_int) -> *mut c_void = m.func("G_Alloc");
                        assert!(call0(m, "G_InitMemory"));
                        let mut base = 0isize;
                        let mut offsets = Vec::new();
                        for (k, &s) in sizes.iter().enumerate() {
                            let mut r = std::ptr::null_mut();
                            let ok = guarded(&mut || r = alloc(s));
                            if !ok {
                                offsets.push(None);
                                break;
                            }
                            if k == 0 {
                                base = r as isize;
                                // the Rust pool is 32-byte aligned
                                if m.path.to_str().unwrap().ends_with(".so") && m.path.to_str().unwrap().contains("-r-") {
                                    assert_eq!(base % 32, 0, "pool alignment");
                                }
                            }
                            offsets.push(Some(r as isize - base));
                            assert!(call0(m, "Svcmd_GameMem_f"));
                        }
                        offsets
                    });
                }

                /// G_ParseInfos on generated info text
                #[test]
                fn parse_infos(text in info_text(), max in 0..6i32) {
                    let _l = LOCK.lock().unwrap_or_else(|e| e.into_inner());
                    let p = Pair::get($mp, "infos");
                    p.same(&Fake::default(), "G_ParseInfos", |m| unsafe {
                        assert!(call0(m, "G_InitMemory"));
                        let parse: unsafe extern "C" fn(*mut c_char, c_int, *mut *mut c_char) -> c_int =
                            m.func("G_ParseInfos");
                        let mut buf = CString::new(text.clone()).unwrap().into_bytes_with_nul();
                        let mut infos = [std::ptr::null_mut::<c_char>(); 8];
                        let mut n = -1;
                        let ok = guarded(&mut || n = parse(buf.as_mut_ptr() as *mut c_char, max, infos.as_mut_ptr()));
                        let got: Vec<String> = infos.iter().take(n.max(0) as usize).map(|&s| cstr(s as isize)).collect();
                        assert!(call0(m, "Svcmd_GameMem_f"));
                        (ok, n, got)
                    });
                }

                /// The IP filter: addip / removeip / g_banIPs / G_FilterPacket
                /// / G_ProcessIPBans, a sequence of operations on one list.
                #[test]
                fn ip_filter(ops in prop::collection::vec(ip_op(), 1..40)) {
                    let _l = LOCK.lock().unwrap_or_else(|e| e.into_inner());
                    let p = Pair::get($mp, "ipfilter");
                    let mut state = Fake::default();
                    for (k, op) in ops.iter().enumerate() {
                        let what = format!("op {k} {op:?}");
                        match op {
                            IpOp::Add(a) | IpOp::Remove(a) => {
                                state.argv = vec!["x".into(), a.clone()];
                                let f = if matches!(op, IpOp::Add(_)) { "Svcmd_AddIP_f" } else { "Svcmd_RemoveIP_f" };
                                p.step(&mut state, &what, |m| call0(m, f));
                            }
                            IpOp::NoArg(add) => {
                                state.argv = vec!["x".into()];
                                let f = if *add { "Svcmd_AddIP_f" } else { "Svcmd_RemoveIP_f" };
                                p.step(&mut state, &what, |m| call0(m, f));
                            }
                            IpOp::Filter(a, ban) => {
                                p.step(&mut state, &what, |m| unsafe {
                                    // the C's m[4] was read uninitialised for a short
                                    // address (ub-patches/15): leave garbage where its
                                    // frame will be, so that shows every time
                                    dirty_stack();
                                    (*cvar(m, "g_filterBan")).integer = *ban;
                                    let filter: unsafe extern "C" fn(*mut c_char) -> c_int = m.func("G_FilterPacket");
                                    let mut s = CString::new(a.clone()).unwrap().into_bytes_with_nul();
                                    filter(s.as_mut_ptr() as *mut c_char)
                                });
                            }
                            IpOp::Process(list) => {
                                p.step(&mut state, &what, |m| unsafe {
                                    set_cvar(m, "g_banIPs", list);
                                    call0(m, "G_ProcessIPBans")
                                });
                            }
                        }
                    }
                }

                /// Session strings: written by G_WriteClientSessionData, read
                /// back by G_ReadSessionData; G_InitWorldSession. The
                /// strings always hold 7 numbers: with fewer (or a tail
                /// glued to the last one, "0x"), the C stores uninitialised
                /// locals (the Rust stores 0).
                #[test]
                fn session(
                    fields in prop::collection::vec(prop_oneof![4 => -2i32..70, 1 => any::<i32>()], 7),
                    slot in 0usize..64,
                    text in (prop::collection::vec(sess_num(), 7), prop::collection::vec(" |  |\t| \t ", 7),
                        prop::sample::select(vec!["", " ", "\n", " 9 9", " x"])),
                    gt in 0i32..5,
                    session_gt in prop::sample::select(vec!["", "0", "2", "3", "x"]),
                ) {
                    let _l = LOCK.lock().unwrap_or_else(|e| e.into_inner());
                    let p = Pair::get($mp, "session");
                    let mut state = Fake::default();
                    let setup = |m: &Module| unsafe {
                        (*level(m)).clients = client(m, 0);
                        (*level(m)).maxclients = 64;
                    };
                    // write
                    p.step(&mut state, "G_WriteClientSessionData", |m| unsafe {
                        setup(m);
                        let cl = client(m, slot);
                        let s = &mut (*cl).sess;
                        s.sessionTeam = fields[0];
                        s.spectatorTime = fields[1];
                        s.spectatorState = fields[2];
                        s.spectatorClient = fields[3];
                        s.wins = fields[4];
                        s.losses = fields[5];
                        s.teamLeader = fields[6] as q3game::qboolean;
                        let w: unsafe extern "C" fn(*mut g::gclient_t) = m.func("G_WriteClientSessionData");
                        w(cl);
                    });
                    // read back what was written, then a generated string
                    let (nums, seps, tail) = &text;
                    let mut s = String::new();
                    for (n, sep) in nums.iter().zip(seps) {
                        s += sep;
                        s += n;
                    }
                    s += tail;
                    for (k, value) in [None, Some(s)].into_iter().enumerate() {
                        if let Some(v) = value {
                            state.cvars.insert(format!("session{slot}"), v);
                        }
                        p.step(&mut state, &format!("G_ReadSessionData {k}"), |m| unsafe {
                            setup(m);
                            let cl = client(m, slot);
                            (*cl).sess = std::mem::zeroed();
                            let r: unsafe extern "C" fn(*mut g::gclient_t) = m.func("G_ReadSessionData");
                            r(cl);
                            let s = &(*cl).sess;
                            if k == 0 {
                                assert_eq!(
                                    [s.sessionTeam, s.spectatorTime, s.spectatorState, s.spectatorClient, s.wins, s.losses, s.teamLeader as c_int],
                                    fields.as_slice(),
                                    "round trip"
                                );
                            }
                            [s.sessionTeam, s.spectatorTime, s.spectatorState, s.spectatorClient, s.wins, s.losses, s.teamLeader as c_int]
                        });
                    }
                    // the world session
                    state.cvars.insert("session".into(), session_gt.to_string());
                    p.step(&mut state, "G_InitWorldSession", |m| unsafe {
                        (*cvar(m, "g_gametype")).integer = gt;
                        (*level(m)).newSession = 0;
                        call0(m, "G_InitWorldSession");
                        (*level(m)).newSession
                    });
                }

                /// G_InitBots on generated bot and arena files, then botlist
                /// and the lookups.
                #[test]
                fn bots(setup in bot_setup(), names in prop::collection::vec(
                    prop::sample::select(vec!["sarge", "Sarge", "doom", "xaero", "nobody", ""]), 0..4)) {
                    let _l = LOCK.lock().unwrap_or_else(|e| e.into_inner());
                    let p = Pair::get($mp, "bots");
                    let mut state = Fake::default();
                    state.cvars.insert("bot_enable".into(), "1".into());
                    state.cvars.insert("g_spSkill".into(), setup.skill.into());
                    if let Some(f) = setup.bots_file {
                        state.cvars.insert("g_botsFile".into(), f.into());
                    }
                    if let Some(t) = &setup.bots_txt {
                        state.files.insert("scripts/bots.txt".into(), t.clone().into_bytes());
                        state.files.insert("scripts/other.txt".into(), t.clone().into_bytes());
                    }
                    for (k, t) in setup.bot_files.iter().enumerate() {
                        state.files.insert(format!("scripts/b{k}.bot"), t.clone().into_bytes());
                    }
                    if let Some(t) = &setup.arenas_txt {
                        state.files.insert("scripts/arenas.txt".into(), t.clone().into_bytes());
                    }
                    for (k, t) in setup.arena_files.iter().enumerate() {
                        state.files.insert(format!("scripts/a{k}.arena"), t.clone().into_bytes());
                    }
                    if setup.too_large {
                        state.files.insert("scripts/big.bot".into(), vec![b' '; 8192]);
                    }
                    state.serverinfo = format!("\\mapname\\{}\\sv_hostname\\x", setup.map);
                    p.step(&mut state, "G_InitBots", |m| unsafe {
                        (*cvar(m, "g_gametype")).integer = setup.gametype;
                        assert!(call0(m, "G_InitMemory"));
                        let init: unsafe extern "C" fn(c_int) = m.func("G_InitBots");
                        let ok = guarded(&mut || init(setup.restart));
                        assert!(call0(m, "Svcmd_GameMem_f"));
                        let podiums: Vec<bool> = ["podium1", "podium2", "podium3"]
                            .iter()
                            .map(|n| (*(m.sym(n) as *mut *mut c_void)).is_null())
                            .collect();
                        (ok, podiums, *(m.sym("g_numArenas") as *const c_int))
                    });
                    p.step(&mut state, "Svcmd_BotList_f", |m| call0(m, "Svcmd_BotList_f"));
                    for n in &names {
                        p.step(&mut state, &format!("lookup {n}"), |m| unsafe {
                            let by_name: unsafe extern "C" fn(*const c_char) -> *mut c_char = m.func("G_GetBotInfoByName");
                            let by_map: unsafe extern "C" fn(*const c_char) -> *const c_char = m.func("G_GetArenaInfoByMap");
                            let c = CString::new(*n).unwrap();
                            let m2 = CString::new(n.replace("sarge", "q3dm1").replace("doom", "q3dm17")).unwrap();
                            (cstr(by_name(c.as_ptr()) as isize), cstr(by_map(m2.as_ptr()) as isize))
                        });
                    }
                }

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

/// Fills the stack below the caller with non-zero bytes, so a C local read
/// before it is written sees them rather than a lucky zero.
#[inline(never)]
fn dirty_stack() {
    let junk = [0xa5u8; 16384];
    std::hint::black_box(&junk);
}
