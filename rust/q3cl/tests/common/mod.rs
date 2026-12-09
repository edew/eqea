//! What every q3cl comparison test shares: one-time engine setup, the lock
//! that serialises tests (the port, the C oracle and qcommon are all global
//! state), the shim's log, and the logging renderer put into `re` on both
//! sides.
//!
//! The oracle's names are `ref_*`: each test file declares the ones it
//! calls (and the accessors in q3ref-client/src/<file>_ref.c) in its own
//! `extern "C"` block. q3cl's are reached as `q3cl::<module>::<name>`.
//!
//! Com_Error longjmps to common.c's abortframe, which only Com_Init and
//! Com_Frame set: a test must not reach Com_Error.
#![allow(dead_code)]

extern crate q3ref_client;

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::{Mutex, MutexGuard, Once};

pub use q3cl::types::*;
pub use q3ref_client::take_log;

static LOCK: Mutex<()> = Mutex::new(());

/// What qcommon and the port's client call upward: shim.c (as the oracle
/// client calls it), and q3cl's client
static HOST: qcommon::host::Host = q3ref_client::host::host_with(&q3cl::host::CLIENT);
static INIT: Once = Once::new();

extern "C" {
    fn Com_InitMemoryForTests(zone: c_int, small_zone: c_int, hunk: c_int);
    fn Hunk_ClearForTests();
    pub fn Cvar_Get(name: *const c_char, value: *const c_char, flags: c_int) -> *mut cvar_t;
    pub fn Cvar_Set(name: *const c_char, value: *const c_char);
    pub static mut com_developer: *mut cvar_t;
    pub static mut ref_re: refexport_t;
}

/// Takes the test lock (poison-tolerant) and does the one-time setup: the
/// zones and the hunk, developer 1 (so Com_DPrintf prints on both sides),
/// the logging renderer in both sides' `re`, the botlib stand-in, and the
/// host (HOST).
pub fn setup() -> MutexGuard<'static, ()> {
    let g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    INIT.call_once(|| unsafe {
        qcommon::host::install(&HOST);
        Com_InitMemoryForTests(64 << 20, 4 << 20, 256 << 20);
        com_developer = Cvar_Get(c"developer".as_ptr(), c"1".as_ptr(), 0);
        q3ref_client::shim_init_botlib();
        q3ref_client::shim_get_re(std::ptr::addr_of_mut!(ref_re) as *mut c_void);
        set_port_re();
    });
    take_log();
    g
}

/// The logging renderer in the port's `re` (cl_main.rs).
pub fn set_port_re() {
    unsafe { q3ref_client::shim_get_re(std::ptr::addr_of_mut!(q3cl::cl_main::re) as *mut c_void) }
}

/// Clears the hunk (both sides allocate from rust/qcommon's).
pub fn hunk_clear() {
    unsafe { Hunk_ClearForTests() }
}

pub fn set_cvar(name: &str, value: &str) {
    let n = CString::new(name).unwrap();
    let v = CString::new(value).unwrap();
    unsafe {
        Cvar_Get(n.as_ptr(), v.as_ptr(), 0);
        Cvar_Set(n.as_ptr(), v.as_ptr());
    }
}

pub fn set_msec(ms: c_int) {
    unsafe { q3ref_client::shim_msec = ms }
}

/// A C string's bytes (empty for NULL).
pub fn cstr(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(p).to_string_lossy().into_owned() }
}

/// The bytes of a value, for comparing C structs.
pub fn bytes_of<T>(v: &T) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v as *const T as *const u8, std::mem::size_of::<T>()) }
}

/// Asserts two structs are byte-identical, naming the first differing
/// offset.
pub fn assert_same<T>(what: &str, port: &T, oracle: &T) {
    let a = bytes_of(port);
    let b = bytes_of(oracle);
    if let Some(i) = (0..a.len()).find(|&i| a[i] != b[i]) {
        panic!("{what}: differs at byte {i} of {} (port {:#04x}, C {:#04x})", a.len(), a[i], b[i]);
    }
}
