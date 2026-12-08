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

use crate::native::Native;

pub use proptest::prelude::*;

// ---- the stub engine -------------------------------------------------------

/// What the engine was asked, in order.
static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Answers for syscalls that return something, by number.
static ANSWERS: Mutex<Vec<(c_int, isize)>> = Mutex::new(Vec::new());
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

unsafe extern "C" fn handler(args: *mut isize) -> isize {
    let a = std::slice::from_raw_parts(args, 16);
    let n = a[0] as c_int;
    let i = |k: usize| a[k] as c_int;
    let line = match n {
        0 => format!("print {}", cstr(a[1])),
        1 => format!("error {}", cstr(a[1])),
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
    let mut r = Native::load(if mp { "Rust mp" } else { "Rust" }, q3ref_cgame::rust_module_path(mp));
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
