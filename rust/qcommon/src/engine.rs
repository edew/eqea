//! The parts of the engine that are still C and that the ports call.
//! Variadic ones are called with a "%s"-style format so no caller-supplied
//! string is ever used as a format.

use std::ffi::{c_char, c_double, c_int, c_void};

pub const ERR_FATAL: c_int = 0;
pub const ERR_DROP: c_int = 1;

pub type XCommand = Option<unsafe extern "C" fn()>;

extern "C" {
    pub fn Com_Printf(fmt: *const c_char, ...);
    pub fn Com_DPrintf(fmt: *const c_char, ...);
    pub fn Com_Error(level: c_int, fmt: *const c_char, ...) -> !;
    pub fn Com_sprintf(dest: *mut c_char, size: c_int, fmt: *const c_char, ...) -> c_int;
    pub fn Com_Filter(filter: *mut c_char, name: *mut c_char, casesensitive: c_int) -> c_int;
    pub fn va(fmt: *mut c_char, ...) -> *mut c_char;

    pub fn Q_stricmp(s1: *const c_char, s2: *const c_char) -> c_int;
    pub fn Q_strncpyz(dest: *mut c_char, src: *const c_char, destsize: c_int);
    pub fn Info_SetValueForKey(s: *mut c_char, key: *const c_char, value: *const c_char);
    pub fn Info_SetValueForKey_Big(s: *mut c_char, key: *const c_char, value: *const c_char);

    pub fn CopyString(s: *const c_char) -> *mut c_char;
    pub fn Z_Free(ptr: *mut c_void);

    pub fn Cmd_Argc() -> c_int;
    pub fn Cmd_Argv(arg: c_int) -> *mut c_char;
    pub fn Cmd_AddCommand(name: *const c_char, function: XCommand);

    pub fn FS_Printf(f: c_int, fmt: *const c_char, ...);

    // libc, for the exact C conversions
    pub fn atof(s: *const c_char) -> c_double;
    pub fn atoi(s: *const c_char) -> c_int;
    pub fn tolower(c: c_int) -> c_int;
    pub fn strlen(s: *const c_char) -> usize;
    pub fn strcmp(a: *const c_char, b: *const c_char) -> c_int;
    pub fn strchr(s: *const c_char, c: c_int) -> *mut c_char;
    pub fn strcat(dest: *mut c_char, src: *const c_char) -> *mut c_char;
}

/// A C string literal.
#[macro_export]
macro_rules! c {
    ($s:literal) => {
        concat!($s, "\0").as_ptr() as *const std::ffi::c_char
    };
}

/// (int)f as x86 does it: NaN and out-of-range values give INT_MIN.
pub fn c_ftoi(f: f32) -> c_int {
    if f.is_nan() || f >= 2_147_483_648.0 || f < -2_147_483_648.0 {
        c_int::MIN
    } else {
        f as c_int
    }
}
