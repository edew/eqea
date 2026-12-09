//! The parts of g_active.c, g_client.c and g_cmds.c that can be called on
//! their own (no `level`, no g_entities), against id's C: SanitizeString and ConcatArgs
//! (with trap_Argc/trap_Argv answered by the test). The rest of these files
//! is covered by the whole-module lockstep comparison.
#[path = "rust_module/mod.rs"]
mod rust_module;
#[path = "rust_module/com.rs"]
mod com;
use proptest::prelude::*;
use q3ref_game::{c_module_path, q3rg_set_handler, q3rg_syscall, Module};
use std::ffi::{c_char, c_int, CStr};
use std::sync::{Mutex, MutexGuard, OnceLock};

type DllEntry = unsafe extern "C" fn(unsafe extern "C" fn(isize, ...) -> isize);
type SanitizeFn = unsafe extern "C" fn(*mut c_char, *mut c_char);
type ConcatFn = unsafe extern "C" fn(c_int) -> *mut c_char;

struct Pair {
    c: Module,
    r: Module,
}

/// The C and Rust modules (baseq3 or missionpack), loaded once, with
/// dllEntry pointed at the test's syscall handler.
fn modules(mp: bool) -> &'static Pair {
    static B: OnceLock<Pair> = OnceLock::new();
    static M: OnceLock<Pair> = OnceLock::new();
    let cell = if mp { &M } else { &B };
    cell.get_or_init(|| {
        let p = Pair { c: Module::load(c_module_path(mp)), r: rust_module::module(mp) };
        unsafe {
            q3rg_set_handler(handler);
            p.c.func::<DllEntry>("dllEntry")(q3rg_syscall);
            p.r.func::<DllEntry>("dllEntry")(q3rg_syscall);
        }
        p
    })
}

/// The command line trap_Argc / trap_Argv see.
static ARGV: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());
/// Serialises the tests: the handler and ConcatArgs's buffer are shared.
static LOCK: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

unsafe extern "C" fn handler(args: *mut isize) -> isize {
    let a = std::slice::from_raw_parts(args, 16);
    match a[0] as q3game::gameImport_t {
        q3game::G_PRINT => 0,
        q3game::G_ARGC => ARGV.lock().unwrap().len() as isize,
        q3game::G_ARGV => {
            // Cmd_ArgvBuffer: Q_strncpyz( buffer, Cmd_Argv( arg ), bufferLength )
            let n = a[1] as c_int;
            let buf = a[2] as *mut u8;
            let len = a[3] as c_int;
            assert!(len >= 1, "trap_Argv with bufferLength {len}");
            let argv = ARGV.lock().unwrap();
            let s: &[u8] = if n >= 0 && (n as usize) < argv.len() { &argv[n as usize] } else { b"" };
            let k = s.len().min(len as usize - 1);
            std::ptr::copy_nonoverlapping(s.as_ptr(), buf, k);
            *buf.add(k) = 0;
            0
        }
        n => panic!("unexpected syscall {n}"),
    }
}

fn sanitize(m: &Module, s: &[u8]) -> Vec<u8> {
    let mut input = s.to_vec();
    input.push(0);
    let mut out = vec![0x55u8; input.len() + 1];
    unsafe {
        m.func::<SanitizeFn>("SanitizeString")(input.as_mut_ptr() as *mut c_char, out.as_mut_ptr() as *mut c_char);
    }
    CStr::from_bytes_until_nul(&out).unwrap().to_bytes().to_vec()
}

fn concat(m: &Module, argv: &[Vec<u8>], start: c_int) -> Vec<u8> {
    *ARGV.lock().unwrap() = argv.to_vec();
    unsafe { CStr::from_ptr(m.func::<ConcatFn>("ConcatArgs")(start)).to_bytes().to_vec() }
}

/// Names as they come from userinfo: any non-zero byte, with escapes (27),
/// color codes and high bytes common. The last byte is never 27 (the C
/// reads past the string there; see sanitize_trailing_escape).
fn name() -> impl Strategy<Value = Vec<u8>> {
    let byte = prop_oneof![
        3 => 0x20u8..0x7f,
        1 => Just(27u8),
        1 => Just(b'^'),
        1 => 1u8..0x20,
        1 => 0x80u8..=0xff,
    ];
    proptest::collection::vec(byte, 0..48).prop_map(|mut v| {
        while v.last() == Some(&27) {
            v.pop();
        }
        v
    })
}

fn arg() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        3 => proptest::collection::vec(1u8..=0xff, 0..12),
        1 => proptest::collection::vec(1u8..=0xff, 100..400),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]

    #[test]
    fn sanitize_string(s in name(), mp in any::<bool>()) {
        let _g = lock();
        let p = modules(mp);
        prop_assert_eq!(sanitize(&p.r, &s), sanitize(&p.c, &s));
    }

    #[test]
    fn concat_args(argv in proptest::collection::vec(arg(), 0..10), start in 0..4, mp in any::<bool>()) {
        let _g = lock();
        let p = modules(mp);
        let c = concat(&p.c, &argv, start);
        let r = concat(&p.r, &argv, start);
        prop_assert_eq!(r, c);
    }
}

#[test]
fn sanitize_examples() {
    let _g = lock();
    let p = modules(false);
    for (s, want) in [
        (&b"Player"[..], &b"player"[..]),
        (b"^1Red^7Neck", b"^1red^7neck"),
        (b"a\x1b1b\tc", b"abc"),
        (b"\x1b\x1b", b""),
        (b"x\xe9y", b"xy"),
    ] {
        assert_eq!(sanitize(&p.c, s), want, "C {s:?}");
        assert_eq!(sanitize(&p.r, s), want, "Rust {s:?}");
    }
}

/// A string ending in an escape: the C skips its terminator (undefined);
/// the port stops there.
#[test]
fn sanitize_trailing_escape() {
    let _g = lock();
    let p = modules(false);
    assert_eq!(sanitize(&p.r, b"AbC\x1b"), b"abc");
    assert_eq!(sanitize(&p.r, b"\x1b"), b"");
}

#[test]
fn concat_examples() {
    let _g = lock();
    let p = modules(true);
    let argv: Vec<Vec<u8>> = vec![b"say".to_vec(), b"hello".to_vec(), b"".to_vec(), b"world".to_vec()];
    for start in 0..6 {
        assert_eq!(concat(&p.r, &argv, start), concat(&p.c, &argv, start), "start {start}");
    }
    assert_eq!(concat(&p.r, &argv, 1), b"hello  world");
    // the line stops before MAX_STRING_CHARS - 1
    let long: Vec<Vec<u8>> = vec![vec![b'a'; 1000], vec![b'b'; 20], vec![b'c'; 3]];
    assert_eq!(concat(&p.r, &long, 0), concat(&p.c, &long, 0));
}
