//! Shared by the *_units tests: the C reference module and the Rust module
//! of a game, loaded side by side, their functions called through their
//! symbol tables with the same inputs, against a stub engine that logs
//! every syscall (normalised: floats by bits, colours and vectors by
//! content, strings by text). A test compares the results, the logs, and
//! the module state the functions change.
//!
//! Each test binary includes this file, lockstep/native.rs and
//! lockstep/walk.rs (for the struct types and `walk::compare`).

#![allow(dead_code)]

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::{Mutex, MutexGuard, OnceLock};

use crate::native::{rust_module, Native};

pub use proptest::prelude::*;

// ---- the stub engine -------------------------------------------------------

/// What the engine was asked, in order.
static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Answers for syscalls that return something, by number.
static ANSWERS: Mutex<Vec<(c_int, isize)>> = Mutex::new(Vec::new());
/// Cvars for CG_CVAR_VARIABLESTRINGBUFFER.
static CVARS: Mutex<Vec<(String, Vec<u8>)>> = Mutex::new(Vec::new());
/// Names (substrings) the renderer and sound system do not find.
static MISSING: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// One test at a time: the modules' globals and the log are shared.
static SERIAL: Mutex<()> = Mutex::new(());

pub fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn take_log() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

/// The value syscall `num` returns from now on (default 0).
pub fn answer(num: c_int, value: isize) {
    let mut a = ANSWERS.lock().unwrap();
    a.retain(|&(n, _)| n != num);
    a.push((num, value));
}

pub fn set_cvar(name: &str, value: &[u8]) {
    let mut c = CVARS.lock().unwrap();
    c.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
    c.push((name.to_string(), value.to_vec()));
}

/// Registrations of names containing one of these fail (handle 0).
pub fn set_missing(names: &[&str]) {
    *MISSING.lock().unwrap() = names.iter().map(|s| s.to_string()).collect();
}

/// A handle for a registered name: a hash, or 0 when it is missing.
fn handle(name: &[u8]) -> isize {
    let n = String::from_utf8_lossy(name).to_lowercase();
    if MISSING.lock().unwrap().iter().any(|m| n.contains(m.as_str())) {
        return 0;
    }
    (n.bytes().fold(7u32, |h, c| h.wrapping_mul(31).wrapping_add(c as u32)) % 5000 + 1) as isize
}

/// Writes configstrings into a gameState_t (stringOffsets[1024],
/// stringData[16000], dataCount), as CL_ParseGamestate leaves it: offset
/// 0 is the empty string.
pub unsafe fn write_gamestate(gs: *mut u8, cs: &[(usize, Vec<u8>)]) {
    let offsets = gs as *mut c_int;
    let data = gs.add(4096);
    std::ptr::write_bytes(gs, 0, 4096 + 16000 + 4);
    let mut count = 1usize;
    for (i, s) in cs {
        let s: Vec<u8> = s.iter().copied().filter(|&c| c != 0).collect();
        if s.is_empty() || count + s.len() + 1 > 16000 {
            continue;
        }
        *offsets.add(*i) = count as c_int;
        std::ptr::copy_nonoverlapping(s.as_ptr(), data.add(count), s.len());
        count += s.len() + 1;
    }
    *(gs.add(4096 + 16000) as *mut c_int) = count as c_int;
}

pub unsafe fn cstr(p: isize) -> String {
    if p == 0 {
        return "NULL".into();
    }
    let b = CStr::from_ptr(p as *const c_char).to_bytes();
    format!("{:?}", String::from_utf8_lossy(b))
}

fn fl(v: isize) -> String {
    let f = f32::from_bits(v as u32);
    format!("{f}({:#x})", v as u32)
}

unsafe fn floats(p: isize, n: usize) -> String {
    if p == 0 {
        return "NULL".into();
    }
    let v = std::slice::from_raw_parts(p as *const u32, n);
    v.iter().map(|&b| format!("{}({b:#x})", f32::from_bits(b))).collect::<Vec<_>>().join(" ")
}

unsafe fn bytes(p: isize, n: usize) -> String {
    if p == 0 {
        return "NULL".into();
    }
    std::slice::from_raw_parts(p as *const u8, n).iter().map(|b| format!("{b:02x}")).collect()
}

unsafe extern "C" fn handler(args: *mut isize) -> isize {
    let a = std::slice::from_raw_parts(args, 16);
    let n = a[0] as c_int;
    let i = |k: usize| a[k] as c_int;
    let line = match n {
        0 => format!("print {}", cstr(a[1])),
        1 => {
            // the engine would longjmp out of the module; nothing to return to
            eprintln!("the module called CG_ERROR: {}", cstr(a[1]));
            std::process::abort();
        }
        6 => {
            let name = CStr::from_ptr(a[1] as *const c_char).to_string_lossy().into_owned();
            let v = CVARS.lock().unwrap().iter().find(|(n, _)| n.eq_ignore_ascii_case(&name)).map(|(_, v)| v.clone()).unwrap_or_default();
            let size = i(3) as usize;
            if size > 0 {
                let k = v.len().min(size - 1);
                std::ptr::copy_nonoverlapping(v.as_ptr(), a[2] as *mut u8, k);
                *(a[2] as *mut u8).add(k) = 0;
            }
            format!("cvar_variablestringbuffer {name:?} {size}")
        }
        16 => format!("clientcommand {}", cstr(a[1])),
        17 => "updatescreen".into(),
        40 => "clearscene".into(),
        41 => format!("refentity {}", bytes(a[1], std::mem::size_of::<crate::walk::base::refEntity_t>())),
        44 => format!("renderscene {}", bytes(a[1], std::mem::size_of::<crate::walk::base::refdef_t>())),
        47 => {
            // fixed bounds for every model
            let mins = a[2] as *mut f32;
            let maxs = a[3] as *mut f32;
            for k in 0..3 {
                *mins.add(k) = -10.0 - k as f32;
                *maxs.add(k) = 12.0 + 7.0 * k as f32;
            }
            format!("modelbounds {}", i(1))
        }
        34 | 37 | 38 | 39 | 57 => {
            let name = CStr::from_ptr(a[1] as *const c_char).to_bytes().to_vec();
            let h = handle(&name);
            LOG.lock().unwrap().push(format!("register({n}) {:?} {} = {h}", String::from_utf8_lossy(&name), if n == 34 { i(2) } else { 0 }));
            return h;
        }
        45 => format!("setcolor {}", floats(a[1], 4)),
        46 => format!(
            "stretchpic {} {} {} {} {} {} {} {} {}",
            fl(a[1]),
            fl(a[2]),
            fl(a[3]),
            fl(a[4]),
            fl(a[5]),
            fl(a[6]),
            fl(a[7]),
            fl(a[8]),
            i(9)
        ),
        _ => format!("syscall {n} {} {} {} {}", i(1), i(2), i(3), i(4)),
    };
    LOG.lock().unwrap().push(line);
    ANSWERS.lock().unwrap().iter().find(|&&(k, _)| k == n).map(|&(_, v)| v).unwrap_or(0)
}

// ---- the modules ------------------------------------------------------------

pub struct Pair {
    pub c: Native,
    pub r: Native,
    pub mp: bool,
}
unsafe impl Send for Pair {}
unsafe impl Sync for Pair {}

impl Pair {
    pub fn both(&self) -> [&Native; 2] {
        [&self.c, &self.r]
    }
}

fn load(mp: bool) -> Pair {
    unsafe { q3ref_cgame::q3rc_set_handler(handler) };
    let mut c = Native::load(if mp { "C mp" } else { "C" }, q3ref_cgame::c_module_path(mp));
    let mut r = rust_module(if mp { "Rust mp" } else { "Rust" }, mp);
    c.fresh();
    r.fresh();
    Pair { c, r, mp }
}

pub fn base() -> &'static Pair {
    static P: OnceLock<Pair> = OnceLock::new();
    P.get_or_init(|| load(false))
}

pub fn mp() -> &'static Pair {
    static P: OnceLock<Pair> = OnceLock::new();
    P.get_or_init(|| load(true))
}

pub fn games() -> [&'static Pair; 2] {
    [base(), mp()]
}

/// A symbol of the module (exported or in its symbol table) as a T.
pub unsafe fn sym<T>(m: &Native, name: &str) -> *mut T {
    let p = m.sym_addr(name);
    assert!(p != 0, "{}: no symbol {name}", m.label);
    p as *mut T
}

/// A scalar static of the module (at most 8 bytes) by value, read at the
/// size its symbol has: LLVM stores a Rust static that only holds 0 or 1
/// in one byte where the C has an int.
pub unsafe fn scalar(m: &Native, name: &str) -> u64 {
    let p = sym::<u8>(m, name);
    let size = m.syms.by_name.get(name).map(|&(_, s)| s).unwrap_or(4).clamp(1, 8);
    let mut v = 0u64;
    for i in 0..size {
        v |= (*p.add(i) as u64) << (8 * i);
    }
    v
}

/// A function of the module as a function pointer of type F.
pub unsafe fn func<F: Copy>(m: &Native, name: &str) -> F {
    assert_eq!(std::mem::size_of::<F>(), 8);
    let p: *mut c_void = sym(m, name);
    std::mem::transmute_copy(&p)
}

/// Leaked C strings: the same pointers are handed to both modules.
pub fn leak(s: &[u8]) -> *mut c_char {
    let v: Vec<u8> = s.iter().copied().filter(|&c| c != 0).collect();
    CString::new(v).unwrap().into_raw()
}

pub fn config(cases: u32) -> ProptestConfig {
    ProptestConfig { cases, failure_persistence: None, ..ProptestConfig::default() }
}

/// Text as the cgame sees it: printable characters, colour escapes,
/// newlines, and bytes with the high bit set.
pub fn text() -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(
        prop_oneof![
            6 => 32u8..127,
            2 => Just(b'^'),
            1 => b'0'..b'9',
            1 => Just(b'\n'),
            1 => 128u8..=255,
        ],
        0..60,
    )
}

/// Floats a cgame meets: small integers, fractions, and odd values.
pub fn float() -> impl Strategy<Value = f32> {
    prop_oneof![
        4 => (-700i32..700).prop_map(|i| i as f32),
        3 => -700.0f32..700.0,
        1 => prop::sample::select(vec![0.0f32, -0.0, 0.5, 1.6, 0.8, 1.0 / 3.0, 1e-7, 1e9]),
    ]
}

/// Runs f on both modules of the pair, logging each; panics with the two
/// logs when they differ. Returns both results.
pub fn on_both<R>(p: &Pair, mut f: impl FnMut(&Native) -> R) -> (R, R) {
    take_log();
    let a = f(&p.c);
    let la = take_log();
    let b = f(&p.r);
    let lb = take_log();
    if std::env::var_os("UNITS_VERBOSE").is_some() {
        eprintln!("{} syscalls: {}", la.len(), la.iter().take(3).cloned().collect::<Vec<_>>().join(" | "));
    }
    if la != lb {
        let i = la.iter().zip(lb.iter()).position(|(x, y)| x != y).unwrap_or(la.len().min(lb.len()));
        let from = i.saturating_sub(4);
        panic!(
            "{}: the syscalls differ at {i}:\n  before: {:?}\n  {}: {:?}\n  {}: {:?}",
            if p.mp { "missionpack" } else { "baseq3" },
            &la[from..i],
            p.c.label,
            la.get(i..(i + 4).min(la.len())),
            p.r.label,
            lb.get(i..(i + 4).min(lb.len()))
        );
    }
    (a, b)
}

/// q3shared (linked in with the Rust module) calls Com_Printf and Com_Error
/// by name: in quake3 the engine's (qcommon's; each module's own have no C
/// symbol), so this test, which does not link qcommon, defines these, doing
/// what the module's do: a CG_PRINT / CG_ERROR syscall of the text. (The
/// lockstep test links qcommon's, as the engine does.)
mod com {
    use std::ffi::{c_char, c_int};

    unsafe fn text(fmt: *const c_char, ap: q3shared::VaList) -> [c_char; 1024] {
        let mut t = [0 as c_char; 1024];
        q3shared::libc::vsnprintf(t.as_mut_ptr(), t.len(), fmt, ap);
        t
    }
    unsafe extern "C" fn com_printf(fmt: *const c_char, ap: q3shared::VaList) {
        q3ref_cgame::q3rc_syscall(0, text(fmt, ap).as_ptr());
    }
    unsafe extern "C" fn com_error(_level: c_int, fmt: *const c_char, ap: q3shared::VaList) {
        q3ref_cgame::q3rc_syscall(1, text(fmt, ap).as_ptr());
    }
    q3shared::variadic!(Com_Printf / 1 => com_printf);
    q3shared::variadic!(Com_Error / 2 => com_error);

    // what q3shared's com_printf! and com_error! call: the same, the
    // message formatted
    unsafe fn text_of(msg: *const c_char) -> [c_char; 1024] {
        let mut t = [0 as c_char; 1024];
        q3shared::libc::snprintf(t.as_mut_ptr(), t.len(), c"%s".as_ptr(), msg);
        t
    }
    #[no_mangle]
    unsafe extern "C" fn Com_PrintString(msg: *const c_char) {
        q3ref_cgame::q3rc_syscall(0, text_of(msg).as_ptr());
    }
    #[no_mangle]
    unsafe extern "C" fn Com_ErrorString(_level: c_int, msg: *const c_char) {
        q3ref_cgame::q3rc_syscall(1, text_of(msg).as_ptr());
    }
}
