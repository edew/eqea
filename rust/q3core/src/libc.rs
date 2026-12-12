//! The C library calls the ports make, so conversions and formatting are
//! exactly the C's.
use std::ffi::{c_char, c_double, c_int, c_void};

extern "C" {
    pub fn atof(s: *const c_char) -> c_double;
    pub fn atoi(s: *const c_char) -> c_int;
    pub fn tolower(c: c_int) -> c_int;
    pub fn toupper(c: c_int) -> c_int;
    pub fn strlen(s: *const c_char) -> usize;
    pub fn strcmp(a: *const c_char, b: *const c_char) -> c_int;
    pub fn strncmp(a: *const c_char, b: *const c_char, n: usize) -> c_int;
    pub fn strchr(s: *const c_char, c: c_int) -> *mut c_char;
    pub fn strrchr(s: *const c_char, c: c_int) -> *mut c_char;
    pub fn strstr(s: *const c_char, n: *const c_char) -> *mut c_char;
    pub fn strcpy(d: *mut c_char, s: *const c_char) -> *mut c_char;
    pub fn strncpy(d: *mut c_char, s: *const c_char, n: usize) -> *mut c_char;
    pub fn strcat(d: *mut c_char, s: *const c_char) -> *mut c_char;
    pub fn memset(d: *mut c_void, c: c_int, n: usize) -> *mut c_void;
    pub fn memcpy(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void;
    pub fn memmove(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void;
    pub fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> c_int;
    pub fn malloc(n: usize) -> *mut c_void;
    pub fn calloc(n: usize, m: usize) -> *mut c_void;
    pub fn free(p: *mut c_void);
    pub fn sprintf(d: *mut c_char, fmt: *const c_char, ...) -> c_int;
    pub fn snprintf(d: *mut c_char, n: usize, fmt: *const c_char, ...) -> c_int;
    pub fn sscanf(s: *const c_char, fmt: *const c_char, ...) -> c_int;
    pub fn rand() -> c_int;
    pub fn srand(seed: u32);
}

// Safe wrappers for the forbid(unsafe_code) crates that keep the C
// library's exact results (glibc's rand sequence, strtod's rounding and
// syntax): the native botlib calls these.

/// libc's `rand()`
pub fn c_rand() -> c_int {
    // SAFETY: no arguments; the engine's thread only
    unsafe { rand() }
}

/// libc's `srand(seed)`
pub fn c_srand(seed: u32) {
    // SAFETY: no pointers; the engine's thread only
    unsafe { srand(seed) }
}

/// libc's `atof(s)`
pub fn c_atof(s: &std::ffi::CStr) -> c_double {
    // SAFETY: a NUL-terminated string
    unsafe { atof(s.as_ptr()) }
}

/// libc's `atoi(s)`
pub fn c_atoi(s: &std::ffi::CStr) -> c_int {
    // SAFETY: a NUL-terminated string
    unsafe { atoi(s.as_ptr()) }
}

extern "C" {
    fn clock() -> std::ffi::c_long;
    fn time(t: *mut std::ffi::c_long) -> std::ffi::c_long;
    fn ctime(t: *const std::ffi::c_long) -> *mut std::ffi::c_char;
}

/// libc's `clock()`
pub fn c_clock() -> std::ffi::c_long {
    // SAFETY: no arguments
    unsafe { clock() }
}

/// libc's `ctime(&t)` of `time(NULL)`, copied out of its static buffer
pub fn c_ctime_now() -> std::ffi::CString {
    // SAFETY: time(NULL) is allowed; ctime returns a NUL-terminated static
    // buffer (or NULL), copied before anything else can call it
    unsafe {
        let t = time(std::ptr::null_mut());
        let p = ctime(&t);
        if p.is_null() {
            return std::ffi::CString::default();
        }
        std::ffi::CStr::from_ptr(p).to_owned()
    }
}

extern "C" {
    fn localtime(t: *const std::ffi::c_long) -> *mut CTm;
    fn raise(sig: c_int) -> c_int;
}

/// glibc's struct tm
#[repr(C)]
struct CTm {
    tm_sec: c_int,
    tm_min: c_int,
    tm_hour: c_int,
    tm_mday: c_int,
    tm_mon: c_int,
    tm_year: c_int,
    tm_wday: c_int,
    tm_yday: c_int,
    tm_isdst: c_int,
    tm_gmtoff: std::ffi::c_long,
    tm_zone: *const c_char,
}

/// libc's `time(NULL)`
pub fn c_time() -> std::ffi::c_long {
    // SAFETY: time(NULL) is allowed
    unsafe { time(std::ptr::null_mut()) }
}

/// libc's `localtime(&t)`: `[tm_sec, tm_min, tm_hour, tm_mday, tm_mon,
/// tm_year, tm_wday, tm_yday, tm_isdst]`, copied out of its static buffer;
/// `None` if it returned NULL
pub fn c_localtime(t: std::ffi::c_long) -> Option<[c_int; 9]> {
    // SAFETY: localtime reads t and returns a static struct (or NULL),
    // copied before anything else can call it
    unsafe {
        let p = localtime(&t);
        if p.is_null() {
            return None;
        }
        let tm = &*p;
        Some([tm.tm_sec, tm.tm_min, tm.tm_hour, tm.tm_mday, tm.tm_mon, tm.tm_year, tm.tm_wday, tm.tm_yday, tm.tm_isdst])
    }
}

/// libc's `raise(sig)`
pub fn c_raise(sig: c_int) {
    // SAFETY: raising a signal in this process, as the C's crash command did
    unsafe {
        raise(sig);
    }
}
