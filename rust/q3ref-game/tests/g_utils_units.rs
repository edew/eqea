//! g_spawn.c, g_utils.c and g_team.c: the functions callable on their own,
//! called in the C reference module and in the Rust module with the same
//! inputs, through dlsym, with a stub engine (q3rg_syscall) that logs the
//! syscalls. Compares results, the module state they change (g_entities,
//! level, the remaps) and the syscall logs.
//!
//! `Pair::sym` finds the globals (level, g_entities, the cvars) and the
//! helpers (G_Alloc ...) in the module file's ELF symbol table, by their
//! C names.
#[path = "rust_module/mod.rs"]
mod rust_module;
#[path = "rust_module/com.rs"]
mod com;
use proptest::prelude::*;
use q3game as g;
use q3ref_game::*;
use std::collections::{HashMap, VecDeque};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::{Mutex, OnceLock};

// ---- the stub engine ------------------------------------------------------

#[derive(Default)]
struct Engine {
    log: Vec<String>,
    cs: HashMap<isize, String>,
    /// g_entities of the module being called, to log entity numbers
    base: usize,
    tokens: VecDeque<CString>,
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);
/// One test at a time: the modules' globals are shared.
static SERIAL: Mutex<()> = Mutex::new(());

fn with_engine<R>(f: impl FnOnce(&mut Engine) -> R) -> R {
    let mut e = ENGINE.lock().unwrap();
    f(e.get_or_insert_with(Engine::default))
}

unsafe fn cstr(p: isize) -> String {
    if p == 0 {
        return "(null)".into();
    }
    CStr::from_ptr(p as *const c_char).to_string_lossy().into_owned()
}

unsafe fn vec3(p: isize) -> [f32; 3] {
    *(p as *const [f32; 3])
}

/// A deterministic stand-in for the PVS.
fn pvs(a: [f32; 3], b: [f32; 3]) -> bool {
    let h = a.iter().chain(b.iter()).fold(0u32, |h, x| h.wrapping_mul(31).wrapping_add(x.to_bits()));
    h % 3 != 0
}

unsafe extern "C" fn handler(args: *mut isize) -> isize {
    let a = std::slice::from_raw_parts(args, 16);
    let n = a[0] as g::gameImport_t;
    with_engine(|e| {
        let base = e.base;
        let ent = |p: isize| (p as usize).wrapping_sub(base) / std::mem::size_of::<g::gentity_t>();
        match n {
            g::G_PRINT => e.log.push(format!("print {}", cstr(a[1]))),
            g::G_ERROR => e.log.push(format!("error {}", cstr(a[1]))),
            g::G_CVAR_SET => e.log.push(format!("cvar_set {} {}", cstr(a[1]), cstr(a[2]))),
            g::G_SET_CONFIGSTRING => {
                let s = cstr(a[2]);
                e.log.push(format!("cs {} {s:?}", a[1]));
                e.cs.insert(a[1], s);
            }
            g::G_GET_CONFIGSTRING => {
                let s = e.cs.get(&a[1]).cloned().unwrap_or_default();
                let size = a[3] as usize;
                let buf = a[2] as *mut u8;
                let n = s.len().min(size - 1);
                std::ptr::copy_nonoverlapping(s.as_ptr(), buf, n);
                *buf.add(n) = 0;
            }
            g::G_SEND_SERVER_COMMAND => e.log.push(format!("cmd {} {}", a[1] as c_int, cstr(a[2]))),
            g::G_LOCATE_GAME_DATA => e.log.push(format!("locate {} {} {}", a[2] as c_int, a[3] as c_int, a[5] as c_int)),
            g::G_LINKENTITY => e.log.push(format!("link {}", ent(a[1]))),
            g::G_UNLINKENTITY => e.log.push(format!("unlink {}", ent(a[1]))),
            g::G_IN_PVS => {
                let r = pvs(vec3(a[1]), vec3(a[2]));
                e.log.push(format!("pvs {r}"));
                return r as isize;
            }
            g::G_GET_ENTITY_TOKEN => {
                let Some(t) = e.tokens.pop_front() else {
                    return 0;
                };
                let size = a[2] as usize;
                let b = t.as_bytes_with_nul();
                let n = b.len().min(size);
                std::ptr::copy_nonoverlapping(b.as_ptr(), a[1] as *mut u8, n);
                *(a[1] as *mut u8).add(size - 1) = 0;
                return 1;
            }
            _ => e.log.push(format!("syscall {n}")),
        }
        0
    })
}

fn take_log() -> Vec<String> {
    with_engine(|e| std::mem::take(&mut e.log))
}

// ---- the two modules ------------------------------------------------------

extern "C" {
    fn dladdr(addr: *const c_void, info: *mut DlInfo) -> c_int;
}
#[repr(C)]
struct DlInfo {
    dli_fname: *const c_char,
    dli_fbase: *mut c_void,
    dli_sname: *const c_char,
    dli_saddr: *mut c_void,
}

/// st_value of a symbol in the ELF64 .symtab of the file
fn elf_symbol(file: &[u8], name: &str) -> Option<u64> {
    let u16_ = |o: usize| u16::from_le_bytes(file[o..o + 2].try_into().unwrap()) as usize;
    let u32_ = |o: usize| u32::from_le_bytes(file[o..o + 4].try_into().unwrap()) as usize;
    let u64_ = |o: usize| u64::from_le_bytes(file[o..o + 8].try_into().unwrap());
    let shoff = u64_(0x28) as usize;
    let shentsize = u16_(0x3a);
    let shnum = u16_(0x3c);
    let sh = |i: usize| shoff + i * shentsize;
    for i in 0..shnum {
        if u32_(sh(i) + 4) != 2 {
            continue; // SHT_SYMTAB
        }
        let off = u64_(sh(i) + 0x18) as usize;
        let size = u64_(sh(i) + 0x20) as usize;
        let strtab = u64_(sh(u32_(sh(i) + 0x28)) + 0x18) as usize;
        for s in (off..off + size).step_by(24) {
            let n = strtab + u32_(s);
            let end = n + file[n..].iter().position(|&c| c == 0).unwrap();
            if &file[n..end] == name.as_bytes() && u16_(s + 6) != 0 {
                return Some(u64_(s + 8));
            }
        }
    }
    None
}

struct Mod {
    m: Module,
    file: Vec<u8>,
    base: usize,
    name: &'static str,
}

impl Mod {
    fn new(m: Module, name: &'static str) -> Mod {
        unsafe {
            let entry: unsafe extern "C" fn(unsafe extern "C" fn(isize, ...) -> isize) = m.func("dllEntry");
            entry(q3rg_syscall);
            let mut info: DlInfo = std::mem::zeroed();
            assert!(dladdr(m.sym("vmMain"), &mut info) != 0);
            Mod { file: std::fs::read(&m.path).unwrap(), base: info.dli_fbase as usize, m, name }
        }
    }

    /// An exported symbol, or one of the module file's symbol table.
    fn sym<T>(&self, name: &str) -> *mut T {
        let p = self.m.sym_opt(name);
        if !p.is_null() {
            return p as *mut T;
        }
        if self.m.krate.is_some() {
            // the Rust module: not in the table, a symbol of its crate's
            return q3ref_game::rust_sym(&self.m, name).unwrap_or_else(|| panic!("{}: no symbol {name}", self.name)) as *mut T;
        }
        let v = elf_symbol(&self.file, name).unwrap_or_else(|| panic!("{}: no symbol {name}", self.name));
        (self.base + v as usize) as *mut T
    }

    unsafe fn f<F: Copy>(&self, name: &str) -> F {
        assert_eq!(std::mem::size_of::<F>(), 8);
        let p: *mut c_void = self.sym(name);
        std::mem::transmute_copy(&p)
    }

    fn level(&self) -> *mut g::level_locals_t {
        self.sym("level")
    }
    fn ents(&self) -> *mut g::gentity_t {
        self.sym("g_entities")
    }
    fn cvar(&self, name: &str) -> *mut g::vmCvar_t {
        self.sym(name)
    }
}

struct Pair {
    c: Mod,
    r: Mod,
    /// clients for level.clients, one array per module
    clients: [usize; 2],
}
unsafe impl Send for Pair {}
unsafe impl Sync for Pair {}

impl Pair {
    fn both(&self) -> [&Mod; 2] {
        [&self.c, &self.r]
    }
}

fn base() -> &'static Pair {
    static P: OnceLock<Pair> = OnceLock::new();
    P.get_or_init(|| {
        unsafe { q3rg_set_handler(handler) };
        let alloc = || Box::leak(vec![unsafe { std::mem::zeroed::<g::gclient_t>() }; 64].into_boxed_slice()).as_mut_ptr() as usize;
        Pair { c: Mod::new(Module::load(c_module_path(false)), "C"), r: Mod::new(rust_module::module(false), "Rust"), clients: [alloc(), alloc()] }
    })
}

/// missionpack: only for what does not depend on gentity_t's layout
fn mp() -> &'static Pair {
    static P: OnceLock<Pair> = OnceLock::new();
    P.get_or_init(|| {
        unsafe { q3rg_set_handler(handler) };
        Pair { c: Mod::new(Module::load(c_module_path(true)), "C mp"), r: Mod::new(rust_module::module(true), "Rust mp"), clients: [0, 0] }
    })
}

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

fn config(cases: u32) -> ProptestConfig {
    ProptestConfig { cases, failure_persistence: None, ..ProptestConfig::default() }
}

/// Leaked C strings: the same pointers are handed to both modules.
fn leak(s: &str) -> *mut c_char {
    CString::new(s).unwrap().into_raw()
}

unsafe fn opt_str(p: *const c_char) -> Option<String> {
    (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned())
}

/// An entity with its pointers replaced by what they point to: strings by
/// their text, the rest by null or not.
#[derive(Debug, PartialEq)]
struct EntView {
    bytes: Vec<u8>,
    strings: Vec<Option<String>>,
    ptrs: Vec<bool>,
}

unsafe fn ent_view(e: *const g::gentity_t) -> EntView {
    let mut c = *e;
    let strings = vec![
        opt_str(c.classname),
        opt_str(c.model),
        opt_str(c.model2),
        opt_str(c.message),
        opt_str(c.target),
        opt_str(c.targetname),
        opt_str(c.team),
        opt_str(c.targetShaderName),
        opt_str(c.targetShaderNewName),
    ];
    let ptrs = vec![
        !c.client.is_null(),
        !c.parent.is_null(),
        !c.nextTrain.is_null(),
        !c.prevTrain.is_null(),
        !c.target_ent.is_null(),
        !c.chain.is_null(),
        !c.enemy.is_null(),
        !c.activator.is_null(),
        !c.teamchain.is_null(),
        !c.teammaster.is_null(),
        !c.item.is_null(),
        c.think.is_some(),
        c.reached.is_some(),
        c.blocked.is_some(),
        c.touch.is_some(),
        c.use_.is_some(),
        c.pain.is_some(),
        c.die.is_some(),
    ];
    let z = std::ptr::null_mut();
    (c.classname, c.model, c.model2, c.message, c.target, c.targetname, c.team) = (z, z, z, z, z, z, z);
    (c.targetShaderName, c.targetShaderNewName) = (z, z);
    c.client = std::ptr::null_mut();
    (c.parent, c.nextTrain, c.prevTrain, c.target_ent, c.chain) = (z as _, z as _, z as _, z as _, z as _);
    (c.enemy, c.activator, c.teamchain, c.teammaster) = (z as _, z as _, z as _, z as _);
    c.item = std::ptr::null_mut();
    (c.think, c.reached, c.blocked, c.touch, c.use_, c.pain, c.die) = (None, None, None, None, None, None, None);
    let bytes = std::slice::from_raw_parts(&c as *const _ as *const u8, std::mem::size_of::<g::gentity_t>()).to_vec();
    EntView { bytes, strings, ptrs }
}

/// Clears g_entities and the level fields the entity functions use.
unsafe fn reset_world(p: &Pair, m: &Mod, time: c_int, start: c_int) {
    std::ptr::write_bytes(m.ents(), 0, 1024);
    let l = m.level();
    (*l).num_entities = 64;
    (*l).time = time;
    (*l).startTime = start;
    (*l).maxclients = 8;
    (*l).clients = p.clients[if std::ptr::eq(m, &p.c) { 0 } else { 1 }] as *mut g::gclient_t;
    (*l).gentities = m.ents();
    std::ptr::write_bytes((*l).clients, 0, 64);
    (*l).locationHead = std::ptr::null_mut();
    let init_mem: unsafe extern "C" fn() = m.f("G_InitMemory");
    init_mem();
}

// ---- g_spawn.c ------------------------------------------------------------

const KEYS: &[&str] = &[
    "classname", "Origin", "origin", "model", "model2", "spawnflags", "speed", "target", "targetname", "message",
    "team", "wait", "random", "count", "health", "light", "dmg", "angles", "ANGLE", "angle", "targetShaderName",
    "targetshadernewname", "gravity", "notsingle", "foo", "",
];

fn value() -> impl Strategy<Value = String> {
    prop_oneof![
        "-?[0-9]{1,5}(\\.[0-9]{1,4})?",
        "-?[0-9]{1,4} -?[0-9]{1,4}(\\.[0-9])? -?[0-9]{1,4}",
        "[a-z \\\\n0-9.\\-]{0,16}",
        Just(String::new()),
    ]
}

proptest! {
    #![proptest_config(config(256))]

    #[test]
    fn parse_field(kv in prop::collection::vec((prop::sample::select(KEYS).prop_map(String::from), value(),
            ("-?[0-9]{1,4}(\\.[0-9]{1,2})?", "-?[0-9]{1,4}", "-?[0-9]{1,4}(\\.[0-9])?")), 1..12)) {
        let _s = serial();
        let p = base();
        // the C reads uninitialised stack for vectors of fewer than three
        // numbers: the vector keys get three
        let kv: Vec<_> = kv
            .into_iter()
            .map(|(k, v, (x, y, z))| {
                let v = if ["origin", "angles"].contains(&k.to_lowercase().as_str()) { format!("{x} {y} {z}") } else { v };
                (leak(&k), leak(&v))
            })
            .collect();
        let views: Vec<_> = p.both().iter().map(|m| unsafe {
            reset_world(p, m, 1000, 0);
            let pf: unsafe extern "C" fn(*const c_char, *const c_char, *mut g::gentity_t) = m.f("G_ParseField");
            let e = m.ents().add(100);
            for &(k, v) in &kv {
                pf(k, v, e);
            }
            ent_view(e)
        }).collect();
        prop_assert_eq!(&views[0], &views[1]);
    }

    #[test]
    fn new_string(s in "([a-z ]|\\\\|\\\\n|n|\\\\\\\\){0,20}") {
        let _s = serial();
        let s = leak(&s);
        for p in [base(), mp()] {
            let outs: Vec<Vec<u8>> = p.both().iter().map(|m| unsafe {
                let init_mem: unsafe extern "C" fn() = m.f("G_InitMemory");
                init_mem();
                let ns: unsafe extern "C" fn(*const c_char) -> *mut c_char = m.f("G_NewString");
                let r = ns(s);
                // all l bytes: a string ending in a backslash is not
                // terminated (both pools hold the same bytes after it)
                let l = CStr::from_ptr(s).to_bytes().len() + 1;
                std::slice::from_raw_parts(r as *const u8, l).to_vec()
            }).collect();
            prop_assert_eq!(&outs[0], &outs[1]);
        }
    }
}

// ---- g_utils.c ------------------------------------------------------------

fn any_float() -> impl Strategy<Value = f32> {
    prop_oneof![
        Just(0.0f32),
        Just(-0.0f32),
        Just(1.0f32),
        Just(-1.0f32),
        Just(-2.0f32),
        -1e4f32..1e4f32,
        any::<f32>(),
    ]
}

proptest! {
    #![proptest_config(config(512))]

    #[test]
    fn vectoyaw_vtos_movedir(v in prop::array::uniform3(any_float())) {
        let _s = serial();
        for p in [base(), mp()] {
            let outs: Vec<_> = p.both().iter().map(|m| unsafe {
                let yaw: unsafe extern "C" fn(*const f32) -> f32 = m.f("vectoyaw");
                let vtos: unsafe extern "C" fn(*const f32) -> *mut c_char = m.f("vtos");
                let md: unsafe extern "C" fn(*mut f32, *mut f32) = m.f("G_SetMovedir");
                let mut angles = v;
                let mut dir = [9f32; 3];
                md(angles.as_mut_ptr(), dir.as_mut_ptr());
                let mut ud = [0.0, -1.0, 0.0];
                md(ud.as_mut_ptr(), dir.as_mut_ptr());
                let up = dir;
                (yaw(v.as_ptr()).to_bits(), opt_str(vtos(v.as_ptr())), angles.map(f32::to_bits), dir.map(f32::to_bits), up)
            }).collect();
            prop_assert_eq!(&outs[0], &outs[1]);
        }
    }
}

proptest! {
    #![proptest_config(config(200))]

    #[test]
    fn configstring_indexes(names in prop::collection::vec((0usize..6, 0u8..3), 0..40), full in any::<bool>()) {
        let _s = serial();
        let p = base();
        const N: &[&str] = &["models/a.md3", "models/b.md3", "sound/x.wav", "MODELS/A.MD3", "", "*1"];
        let outs: Vec<_> = p.both().iter().map(|m| unsafe {
            with_engine(|e| {
                e.cs.clear();
                if full {
                    // a nearly full model table
                    for i in 1..255 {
                        e.cs.insert(g::CS_MODELS as isize + i, format!("m{i}"));
                    }
                }
            });
            take_log();
            let mi: unsafe extern "C" fn(*mut c_char) -> c_int = m.f("G_ModelIndex");
            let si: unsafe extern "C" fn(*mut c_char) -> c_int = m.f("G_SoundIndex");
            let fi: unsafe extern "C" fn(*mut c_char, c_int, c_int, c_int) -> c_int = m.f("G_FindConfigstringIndex");
            let res: Vec<_> = names.iter().map(|&(n, f)| {
                let s = leak(N[n]);
                match f {
                    0 => mi(s),
                    1 => si(s),
                    _ => fi(s, g::CS_MODELS, 256, 0),
                }
            }).collect();
            let mut cs: Vec<_> = with_engine(|e| e.cs.clone()).into_iter().collect();
            cs.sort();
            (res, cs, take_log())
        }).collect();
        prop_assert_eq!(&outs[0], &outs[1]);
    }
}

// ---- g_team.c -------------------------------------------------------------

#[test]
fn team_names() {
    let _s = serial();
    for p in [base(), mp()] {
        let outs: Vec<_> = p
            .both()
            .iter()
            .map(|m| unsafe {
                let other: unsafe extern "C" fn(c_int) -> c_int = m.f("OtherTeam");
                let name: unsafe extern "C" fn(c_int) -> *const c_char = m.f("TeamName");
                (-3..8)
                    .chain([c_int::MIN, c_int::MAX])
                    .map(|t| (other(t), opt_str(name(t))))
                    .collect::<Vec<_>>()
            })
            .collect();
        assert_eq!(outs[0], outs[1]);
    }
}

proptest! {
    #![proptest_config(config(256))]

    /// Team_InitGame and the flag status configstring, baseq3 and
    /// missionpack (One Flag CTF). In CTF the C's Team_InitGame crashes
    /// (see g_team.rs): there both start from a cleared teamgame instead,
    /// and the Rust's Team_InitGame is checked on its own.
    #[test]
    fn flag_status(gametype in prop::sample::select(vec![0, 3, 4, 5, 6, 7]),
            sets in prop::collection::vec((0 .. 4, 0 .. 5), 0..12)) {
        let _s = serial();
        for p in [base(), mp()] {
            let outs: Vec<_> = p.both().iter().map(|m| unsafe {
                take_log();
                (*m.cvar("g_gametype")).integer = gametype;
                let init: unsafe extern "C" fn() = m.f("Team_InitGame");
                let set: unsafe extern "C" fn(c_int, c_int) = m.f("Team_SetFlagStatus");
                let tg = m.sym::<c_int>("teamgame");
                if gametype == g::GT_CTF {
                    if std::ptr::eq(*m, &p.r) {
                        init();
                        assert_eq!(take_log(), ["cs 23 \"0\"", "cs 23 \"00\""]);
                    }
                    std::ptr::write_bytes(tg, 0, 9);
                } else {
                    init();
                }
                for &(t, s) in &sets {
                    set(t, s);
                }
                (std::slice::from_raw_parts(tg, 9).to_vec(), take_log())
            }).collect();
            prop_assert_eq!(&outs[0], &outs[1]);
        }
    }
}
