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

}

struct Pair {
    c: Mod,
    r: Mod,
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
        Pair { c: Mod::new(Module::load(c_module_path(false)), "C"), r: Mod::new(rust_module::module(false), "Rust") }
    })
}

/// missionpack: only for what does not depend on gentity_t's layout
fn mp() -> &'static Pair {
    static P: OnceLock<Pair> = OnceLock::new();
    P.get_or_init(|| {
        unsafe { q3rg_set_handler(handler) };
        Pair { c: Mod::new(Module::load(c_module_path(true)), "C mp"), r: Mod::new(rust_module::module(true), "Rust mp") }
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

// ---- g_spawn.c ------------------------------------------------------------

proptest! {
    #![proptest_config(config(256))]
}

// ---- g_utils.c ------------------------------------------------------------

proptest! {
    #![proptest_config(config(512))]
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
}
