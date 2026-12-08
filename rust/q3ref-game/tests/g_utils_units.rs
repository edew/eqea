//! g_spawn.c, g_utils.c and g_team.c: the functions callable on their own,
//! called in the C reference module and in the Rust module with the same
//! inputs, through dlsym, with a stub engine (q3rg_syscall) that logs the
//! syscalls. Compares results, the module state they change (g_entities,
//! level, the remaps) and the syscall logs.
//!
//! While g_main.c is C the Rust module does not export its globals (level,
//! g_entities, the cvars) nor the C helpers (G_Alloc ...): `Pair::sym`
//! finds those in the module file's ELF symbol table.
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
    let n = a[0] as c_int;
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
    fn srand(seed: u32);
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
    fn new(path: std::path::PathBuf, name: &'static str) -> Mod {
        let m = Module::load(path.clone());
        unsafe {
            let entry: unsafe extern "C" fn(unsafe extern "C" fn(isize, ...) -> isize) = m.func("dllEntry");
            entry(q3rg_syscall);
            let mut info: DlInfo = std::mem::zeroed();
            assert!(dladdr(m.sym("vmMain"), &mut info) != 0);
            Mod { file: std::fs::read(&path).unwrap(), base: info.dli_fbase as usize, m, name }
        }
    }

    /// An exported symbol, or one of the module file's symbol table.
    fn sym<T>(&self, name: &str) -> *mut T {
        let p = self.m.sym_opt(name);
        if !p.is_null() {
            return p as *mut T;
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
    /// Makes this the module the engine logs entity numbers for.
    fn enter(&self) {
        let b = self.ents() as usize;
        with_engine(|e| e.base = b);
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
        Pair { c: Mod::new(c_module_path(false), "C"), r: Mod::new(rust_module_path(false), "Rust"), clients: [alloc(), alloc()] }
    })
}

/// missionpack: only for what does not depend on gentity_t's layout
fn mp() -> &'static Pair {
    static P: OnceLock<Pair> = OnceLock::new();
    P.get_or_init(|| {
        unsafe { q3rg_set_handler(handler) };
        Pair { c: Mod::new(c_module_path(true), "C mp"), r: Mod::new(rust_module_path(true), "Rust mp"), clients: [0, 0] }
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

fn spawn_vars() -> impl Strategy<Value = Vec<(String, String)>> {
    prop::collection::vec((prop::sample::select(KEYS).prop_map(String::from), value()), 0..10)
}

unsafe fn set_spawn_vars(m: &Mod, vars: &[(*mut c_char, *mut c_char)], spawning: c_int) {
    let l = m.level();
    (*l).numSpawnVars = vars.len() as c_int;
    for (i, &(k, v)) in vars.iter().enumerate() {
        (*l).spawnVars[i] = [k, v];
    }
    (*l).spawning = spawning;
}

#[derive(Debug, PartialEq)]
struct SpawnOut {
    rets: Vec<c_int>,
    strs: Vec<usize>,
    floats: Vec<u32>,
    ints: Vec<c_int>,
}

fn check_spawn_lookups(p: &Pair, vars: &[(String, String)], spawning: bool, queries: &[(String, String)]) {
    let vars: Vec<_> = vars.iter().map(|(k, v)| (leak(k), leak(v))).collect();
    let queries: Vec<_> = queries.iter().map(|(k, d)| (leak(k), leak(d))).collect();
    let outs: Vec<SpawnOut> = p
        .both()
        .iter()
        .map(|m| unsafe {
            set_spawn_vars(m, &vars, spawning as c_int);
            let ss: unsafe extern "C" fn(*const c_char, *const c_char, *mut *mut c_char) -> c_int = m.f("G_SpawnString");
            let sf: unsafe extern "C" fn(*const c_char, *const c_char, *mut f32) -> c_int = m.f("G_SpawnFloat");
            let si: unsafe extern "C" fn(*const c_char, *const c_char, *mut c_int) -> c_int = m.f("G_SpawnInt");
            let sv: unsafe extern "C" fn(*const c_char, *const c_char, *mut f32) -> c_int = m.f("G_SpawnVector");
            let mut o = SpawnOut { rets: vec![], strs: vec![], floats: vec![], ints: vec![] };
            for &(k, d) in &queries {
                let mut s = std::ptr::null_mut();
                o.rets.push(ss(k, d, &mut s));
                o.strs.push(s as usize);
                let mut f = 0f32;
                o.rets.push(sf(k, d, &mut f));
                o.floats.push(f.to_bits());
                let mut i = 0;
                o.rets.push(si(k, d, &mut i));
                o.ints.push(i);
                // only three-number strings: sscanf leaves the rest as it was
                let mut v = [7.5f32; 3];
                o.rets.push(sv(k, d, v.as_mut_ptr()));
                o.floats.extend(v.map(f32::to_bits));
            }
            o
        })
        .collect();
    assert_eq!(outs[0], outs[1]);
}

proptest! {
    #![proptest_config(config(256))]

    #[test]
    fn spawn_string_float_int_vector(vars in spawn_vars(), spawning: bool,
            queries in prop::collection::vec((prop::sample::select(KEYS).prop_map(String::from), value()), 1..8)) {
        let _s = serial();
        check_spawn_lookups(base(), &vars, spawning, &queries);
        check_spawn_lookups(mp(), &vars, spawning, &queries);
    }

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

    #[test]
    fn parse_spawn_vars(vars in prop::collection::vec(("[a-zA-Z_]{1,12}", "[a-z0-9 ]{0,20}"), 0..20)) {
        let _s = serial();
        let p = base();
        let mut toks = vec!["{".to_string()];
        for (k, v) in &vars {
            toks.push(k.clone());
            toks.push(v.clone());
        }
        // (no missing brace: G_Error returns here, and the C goes on
        // past the end of level.spawnVars)
        toks.push("}".into());
        let outs: Vec<_> = p.both().iter().map(|m| unsafe {
            with_engine(|e| e.tokens = toks.iter().map(|t| CString::new(t.as_str()).unwrap()).collect());
            let psv: unsafe extern "C" fn() -> c_int = m.f("G_ParseSpawnVars");
            let r = psv();
            let r2 = psv(); // end of the string
            let l = m.level();
            let kv: Vec<_> = (0..(*l).numSpawnVars as usize)
                .map(|i| (opt_str((*l).spawnVars[i][0]), opt_str((*l).spawnVars[i][1])))
                .collect();
            (r, r2, kv, (*l).numSpawnVarChars, take_log())
        }).collect();
        prop_assert_eq!(&outs[0], &outs[1]);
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
    fn vectoyaw_vtos_tv_movedir(v in prop::array::uniform3(any_float())) {
        let _s = serial();
        for p in [base(), mp()] {
            let outs: Vec<_> = p.both().iter().map(|m| unsafe {
                let yaw: unsafe extern "C" fn(*const f32) -> f32 = m.f("vectoyaw");
                let vtos: unsafe extern "C" fn(*const f32) -> *mut c_char = m.f("vtos");
                let tv: unsafe extern "C" fn(f32, f32, f32) -> *mut f32 = m.f("tv");
                let md: unsafe extern "C" fn(*mut f32, *mut f32) = m.f("G_SetMovedir");
                let t = tv(v[0], v[1], v[2]);
                let tvv = [*t, *t.add(1), *t.add(2)].map(f32::to_bits);
                let mut angles = v;
                let mut dir = [9f32; 3];
                md(angles.as_mut_ptr(), dir.as_mut_ptr());
                let mut ud = [0.0, -1.0, 0.0];
                md(ud.as_mut_ptr(), dir.as_mut_ptr());
                let up = dir;
                (yaw(v.as_ptr()).to_bits(), opt_str(vtos(v.as_ptr())), tvv, angles.map(f32::to_bits), dir.map(f32::to_bits), up)
            }).collect();
            prop_assert_eq!(&outs[0], &outs[1]);
        }
    }
}

#[derive(Debug, Clone)]
enum Op {
    Spawn,
    Free(u8),
    NeverFree(u8),
    Advance(u16),
    Temp([i16; 3], u8),
    Event(u8, u8, i8),
    Origin(u8, [i16; 3]),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => Just(Op::Spawn),
        3 => any::<u8>().prop_map(Op::Free),
        1 => any::<u8>().prop_map(Op::NeverFree),
        2 => prop_oneof![(0u16..2500), prop::sample::select(vec![1u16, 499, 500, 998, 999, 1000, 1001, 1999, 2000, 2001])].prop_map(Op::Advance),
        2 => (any::<[i16; 3]>(), 0u8..90).prop_map(|(o, e)| Op::Temp(o, e)),
        2 => (any::<u8>(), 0u8..90, any::<i8>()).prop_map(|(i, e, p)| Op::Event(i, e, p)),
        1 => (any::<u8>(), any::<[i16; 3]>()).prop_map(|(i, o)| Op::Origin(i, o)),
    ]
}

/// The n-th entity in use from MAX_CLIENTS on, or a client.
unsafe fn pick(m: &Mod, n: u8) -> *mut g::gentity_t {
    let l = m.level();
    let used: Vec<usize> = (64..(*l).num_entities as usize).filter(|&i| (*m.ents().add(i)).inuse != 0).collect();
    if used.is_empty() || n % 8 == 0 {
        return m.ents().add((n % 4) as usize);
    }
    m.ents().add(used[n as usize % used.len()])
}

proptest! {
    #![proptest_config(config(200))]

    #[test]
    fn spawn_free_temp_events(start in 0i32..3000, ops in prop::collection::vec(op(), 1..120)) {
        let _s = serial();
        let p = base();
        let outs: Vec<_> = p.both().iter().map(|m| unsafe {
            reset_world(p, m, start + 500, start);
            m.enter();
            take_log();
            let l = m.level();
            // two clients, for G_AddEvent's playerState path
            for i in 0..2 {
                (*m.ents().add(i)).client = (*l).clients.add(i);
                (*m.ents().add(i)).inuse = 1;
            }
            let spawn: unsafe extern "C" fn() -> *mut g::gentity_t = m.f("G_Spawn");
            let free: unsafe extern "C" fn(*mut g::gentity_t) = m.f("G_FreeEntity");
            let temp: unsafe extern "C" fn(*mut f32, c_int) -> *mut g::gentity_t = m.f("G_TempEntity");
            let event: unsafe extern "C" fn(*mut g::gentity_t, c_int, c_int) = m.f("G_AddEvent");
            let origin: unsafe extern "C" fn(*mut g::gentity_t, *mut f32) = m.f("G_SetOrigin");
            let efree: unsafe extern "C" fn() -> c_int = m.f("G_EntitiesFree");
            let mut res = vec![];
            for o in &ops {
                match o {
                    Op::Spawn => res.push(spawn().offset_from(m.ents()) as i64),
                    Op::Free(n) => {
                        let e = pick(m, *n);
                        if e.offset_from(m.ents()) >= 64 {
                            free(e);
                        }
                    }
                    Op::NeverFree(n) => (*pick(m, *n)).neverFree ^= 1,
                    Op::Advance(t) => (*l).time += *t as c_int,
                    Op::Temp(org, ev) => {
                        let mut v = org.map(|x| x as f32 / 7.0);
                        res.push(temp(v.as_mut_ptr(), *ev as c_int).offset_from(m.ents()) as i64);
                    }
                    Op::Event(n, ev, parm) => event(pick(m, *n), *ev as c_int, *parm as c_int),
                    Op::Origin(n, org) => {
                        let mut v = org.map(|x| x as f32 / 3.0);
                        origin(pick(m, *n), v.as_mut_ptr());
                    }
                }
                res.push(efree() as i64);
            }
            let views: Vec<_> = (0..(*l).num_entities as usize + 1).map(|i| ent_view(m.ents().add(i))).collect();
            let cls: Vec<_> = (0..2).map(|i| {
                let ps = &(*(*l).clients.add(i)).ps;
                (ps.externalEvent, ps.externalEventParm, ps.externalEventTime)
            }).collect();
            (res, (*l).num_entities, views, cls, take_log())
        }).collect();
        prop_assert_eq!(&outs[0], &outs[1]);
    }

    #[test]
    fn find_and_pick_target(names in prop::collection::vec((prop::option::of(0usize..6), prop::option::of(0usize..6), any::<bool>()), 0..150),
            query in 0usize..6, from in any::<u8>(), seed: u32, all: bool) {
        let _s = serial();
        let p = base();
        const N: &[&str] = &["info_null", "INFO_NULL", "t1", "T1", "target_relay", ""];
        let n: Vec<*mut c_char> = N.iter().map(|s| leak(s)).collect();
        let outs: Vec<_> = p.both().iter().map(|m| unsafe {
            reset_world(p, m, 1000, 0);
            m.enter();
            take_log();
            let l = m.level();
            for (i, (cls, tn, inuse)) in names.iter().enumerate() {
                let e = m.ents().add(64 + i);
                (*e).classname = cls.map_or(std::ptr::null_mut(), |c| n[c]);
                // all: more than G_PickTarget's 32 choices
                (*e).targetname = if all { n[query] } else { tn.map_or(std::ptr::null_mut(), |c| n[c]) };
                (*e).inuse = *inuse as c_int;
            }
            (*l).num_entities = 64 + names.len() as c_int;
            let find: unsafe extern "C" fn(*mut g::gentity_t, c_int, *const c_char) -> *mut g::gentity_t = m.f("G_Find");
            let pick: unsafe extern "C" fn(*mut c_char) -> *mut g::gentity_t = m.f("G_PickTarget");
            let idx = |e: *mut g::gentity_t| if e.is_null() { -1 } else { e.offset_from(m.ents()) as i64 };
            let mut res = vec![];
            for ofs in [core::mem::offset_of!(g::gentity_t, classname), core::mem::offset_of!(g::gentity_t, targetname)] {
                let mut e = std::ptr::null_mut();
                loop {
                    e = find(e, ofs as c_int, n[query]);
                    res.push(idx(e));
                    if e.is_null() {
                        break;
                    }
                }
                let start = m.ents().add(from as usize % (64 + names.len() + 1));
                res.push(idx(find(start, ofs as c_int, n[query])));
            }
            srand(seed);
            res.push(idx(pick(n[query])));
            res.push(idx(pick(std::ptr::null_mut())));
            (res, take_log())
        }).collect();
        prop_assert_eq!(&outs[0], &outs[1]);
    }

    #[test]
    fn remaps_and_use_targets(remaps in prop::collection::vec((0usize..5, "[a-z/_]{0,20}", -100.0f32..1000.0), 0..40),
            time in 0i32..1000000, target in prop::option::of(0usize..3), names in prop::collection::vec(prop::option::of(0usize..3), 0..10)) {
        let _s = serial();
        let p = base();
        const OLD: &[&str] = &["textures/a", "TEXTURES/A", "textures/b", "x", ""];
        const T: &[&str] = &["t1", "T1", "t2"];
        let outs: Vec<_> = p.both().iter().map(|m| unsafe {
            reset_world(p, m, time, 0);
            m.enter();
            take_log();
            *m.sym::<c_int>("remapCount") = 0;
            let add: unsafe extern "C" fn(*const c_char, *const c_char, f32) = m.f("AddRemap");
            let build: unsafe extern "C" fn() -> *const c_char = m.f("BuildShaderStateConfig");
            let use_targets: unsafe extern "C" fn(*mut g::gentity_t, *mut g::gentity_t) = m.f("G_UseTargets");
            let mut res = vec![];
            for (o, n, t) in &remaps {
                add(leak(OLD[*o]), leak(n), *t);
                res.push(opt_str(build()));
            }
            // G_UseTargets: no use functions (they would be the module's),
            // so the shader remap, the warnings and the walk
            let l = m.level();
            for (i, tn) in names.iter().enumerate() {
                let e = m.ents().add(64 + i);
                (*e).inuse = 1;
                (*e).targetname = tn.map_or(std::ptr::null_mut(), |c| leak(T[c]));
            }
            (*l).num_entities = 64 + names.len() as c_int + 1;
            let e = m.ents().add(64 + names.len());
            (*e).inuse = 1;
            (*e).targetname = leak("t1");
            (*e).target = target.map_or(std::ptr::null_mut(), |c| leak(T[c]));
            (*e).targetShaderName = leak("textures/c");
            (*e).targetShaderNewName = leak("textures/d");
            use_targets(e, std::ptr::null_mut());
            use_targets(std::ptr::null_mut(), std::ptr::null_mut());
            (res, *m.sym::<c_int>("remapCount"), take_log())
        }).collect();
        prop_assert_eq!(&outs[0], &outs[1]);
    }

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
                let names: Vec<unsafe extern "C" fn(c_int) -> *const c_char> =
                    ["TeamName", "OtherTeamName", "TeamColorString"].iter().map(|n| m.f(n)).collect();
                (-3..8)
                    .chain([c_int::MIN, c_int::MAX])
                    .map(|t| (other(t), names.iter().map(|f| opt_str(f(t))).collect::<Vec<_>>()))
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

    #[test]
    fn team_scores_same_team(scores in (-5i32..5, -5i32..5), adds in prop::collection::vec((1i32..3, -3i32..4), 1..10),
            teams in (0i32..4, 0i32..4), gametype in 0i32..6) {
        let _s = serial();
        let p = base();
        let outs: Vec<_> = p.both().iter().map(|m| unsafe {
            reset_world(p, m, 5000, 0);
            m.enter();
            take_log();
            let l = m.level();
            (*l).teamScores[1] = scores.0;
            (*l).teamScores[2] = scores.1;
            (*m.cvar("g_gametype")).integer = gametype;
            let add: unsafe extern "C" fn(*mut f32, c_int, c_int) = m.f("AddTeamScore");
            let same: unsafe extern "C" fn(*mut g::gentity_t, *mut g::gentity_t) -> c_int = m.f("OnSameTeam");
            let mut res = vec![];
            for &(t, s) in &adds {
                let mut o = [1.5f32, 2.5, -3.5];
                add(o.as_mut_ptr(), t, s);
                res.push((*l).teamScores);
            }
            let (a, b) = (m.ents(), m.ents().add(1));
            (*a).client = (*l).clients;
            (*b).client = (*l).clients.add(1);
            (*(*a).client).sess.sessionTeam = teams.0;
            (*(*b).client).sess.sessionTeam = teams.1;
            let st = [same(a, b), same(a, a), same(a, m.ents().add(70))];
            let views: Vec<_> = (64..(*l).num_entities as usize).map(|i| ent_view(m.ents().add(i))).collect();
            (res, st, views, take_log())
        }).collect();
        prop_assert_eq!(&outs[0], &outs[1]);
    }

    #[test]
    fn teamplay_info_and_locations(
        players in prop::collection::vec((any::<bool>(), 0i32..4, -20i32..250, -20i32..250, 0i32..10, any::<u16>(), any::<bool>(), any::<[i8; 3]>()), 8),
        order in Just((0..8).collect::<Vec<i32>>()).prop_shuffle(),
        locs in prop::collection::vec((any::<[i8; 3]>(), -3i32..10, 0usize..3, -5i32..50), 0..6),
        time in 0i32..5000, last in 0i32..5000,
    ) {
        let _s = serial();
        let p = base();
        const MSG: &[&str] = &["red base", "the \"bridge\"", "x"];
        let outs: Vec<_> = p.both().iter().map(|m| unsafe {
            reset_world(p, m, time, 0);
            m.enter();
            take_log();
            let l = m.level();
            (*m.cvar("g_maxclients")).integer = 8;
            (*l).lastTeamLocationTime = last;
            for (i, &v) in order.iter().enumerate() {
                (*l).sortedClients[i] = v;
            }
            for (i, &(inuse, team, h, a, w, pw, info, o)) in players.iter().enumerate() {
                let e = m.ents().add(i);
                let c = (*l).clients.add(i);
                (*e).client = c;
                (*e).inuse = inuse as c_int;
                (*e).s.powerups = pw as c_int;
                (*e).r.currentOrigin = o.map(|x| x as f32 * 40.0);
                (*c).pers.connected = if inuse { g::CON_CONNECTED } else { g::CON_CONNECTING };
                (*c).sess.sessionTeam = team;
                (*c).ps.stats[g::STAT_HEALTH as usize] = h;
                (*c).ps.stats[g::STAT_ARMOR as usize] = a;
                (*c).ps.weapon = w;
                (*c).pers.teamInfo = info as c_int;
            }
            // target_locations, linked through nextTrain
            let mut head: *mut g::gentity_t = std::ptr::null_mut();
            for (i, &(o, count, msg, health)) in locs.iter().enumerate() {
                let e = m.ents().add(64 + i);
                (*e).inuse = 1;
                (*e).r.currentOrigin = o.map(|x| x as f32 * 50.0);
                (*e).count = count;
                (*e).health = health;
                (*e).message = leak(MSG[msg]);
                (*e).nextTrain = head;
                head = e;
            }
            (*l).locationHead = head;
            let info: unsafe extern "C" fn(*mut g::gentity_t) = m.f("TeamplayInfoMessage");
            let status: unsafe extern "C" fn() = m.f("CheckTeamStatus");
            let msg: unsafe extern "C" fn(*mut g::gentity_t, *mut c_char, c_int) -> c_int = m.f("Team_GetLocationMsg");
            let mut res = vec![];
            for i in 0..8 {
                if (*m.ents().add(i)).inuse != 0 {
                    info(m.ents().add(i));
                }
                let mut buf = [0 as c_char; 64];
                let r = msg(m.ents().add(i), buf.as_mut_ptr(), if i == 3 { 6 } else { 64 });
                res.push((r, opt_str(buf.as_ptr())));
            }
            status();
            let where_: Vec<_> = (0..8).map(|i| (*(*l).clients.add(i)).pers.teamState.location).collect();
            let counts: Vec<_> = (0..locs.len()).map(|i| (*m.ents().add(64 + i)).count).collect();
            (res, where_, counts, (*l).lastTeamLocationTime, take_log())
        }).collect();
        prop_assert_eq!(&outs[0], &outs[1]);
    }
}
