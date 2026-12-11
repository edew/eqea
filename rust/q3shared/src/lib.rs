//! q_shared.c and q_math.c, the stateless support routines that the engine
//! and every game module share, with safe signatures ([`q_str`] and
//! [`q_math`]), plus what all the ports need to stand in for C: the
//! printf-style call-site macros ([`qvm_format!`], `va!`, `com_sprintf!`),
//! and C's float-to-int conversion.
//!
//! One copy for the engine and the game modules linked into it, reached by
//! Rust path. The crates not yet converted to safe Rust use q3raw's
//! pointer-signature copy instead.
//!
//! Part of the GPL Quake III Arena source port: GNU General Public License,
//! version 2 or later. The C it replaces is Copyright (C) 1999-2005 Id
//! Software, Inc.
#![forbid(unsafe_code)]
#![allow(non_snake_case, non_upper_case_globals)]

use std::ffi::{c_char, c_int};

/// A C format and its arguments, as the call-site macros of the crates on
/// raw pointers (q3raw's `com_printf!`, `com_error!` ...) and `com_err!` hand them to the function that owns
/// the buffer: called once with that buffer and its size, it formats with
/// libc's `snprintf` (so glibc's formatting and the C's truncation stay
/// exactly the C's) and returns snprintf's result. The arguments are
/// evaluated when it is called, which each such function does first,
/// before anything else it does, as the C evaluated them before the call.
pub type Fmt<'a> = &'a mut dyn FnMut(*mut c_char, usize) -> c_int;

/// `cfmt!(fmt, args...)`: the [`Fmt`] of a C format and its arguments.
/// The arguments are passed to C's `...` as they are: integers as
/// `c_int`/`c_long`, floats as `f64`, strings as pointers.
#[macro_export]
macro_rules! cfmt {
    ($fmt:expr $(, $a:expr)* $(,)?) => {
        &mut |__cfmt_buf: *mut ::std::ffi::c_char, __cfmt_size: usize| -> ::std::ffi::c_int {
            #[allow(unused_unsafe)]
            let n = unsafe { $crate::libc::snprintf(__cfmt_buf, __cfmt_size, $fmt $(, $a)*) };
            n
        }
    };
}

/// `qvm_format!(c"fmt", args...)`: the CString of a C format and its
/// arguments, formatted as 1.32's QVMs do (bg_lib.c's `%f`; see
/// [`qvm_fmt`]). Each argument is a [`qvm_fmt::QvmArg`]: the C type it is
/// passed as.
#[macro_export]
macro_rules! qvm_format {
    ($fmt:expr $(, $a:expr)* $(,)?) => {
        $crate::qvm_fmt::qvm_format_cstring($fmt, &[$(&$a as &dyn $crate::qvm_fmt::QvmArg),*])
    };
}

/// q_shared.c's `va(fmt, ...)`: the formatted string, a CString
#[macro_export]
macro_rules! va {
    ($($t:tt)*) => {
        $crate::qvm_format!($($t)*)
    };
}

/// q_shared.c's `Com_sprintf(dest, fmt, ...)`: `dest` is a `&mut [c_char]`
/// whose length is the C's size; the result is cut to fit
#[macro_export]
macro_rules! com_sprintf {
    ($dest:expr, $($t:tt)*) => {{
        let __com_sprintf_text = $crate::qvm_format!($($t)*);
        $crate::q_str::Com_sprintf($dest, &__com_sprintf_text)
    }};
}

/// The engine's `Com_Printf(fmt, ...)` with a C `Fmt` (for q3sdl, which still
/// formats with libc); the safe modules call [`q_str::com_printf`]
#[macro_export]
macro_rules! com_printf {
    ($($t:tt)*) => {
        $crate::q_str::com_printf_fmt($crate::cfmt!($($t)*))
    };
}

/// `Com_DPrintf(fmt, ...)`, as [`com_printf!`]
#[macro_export]
macro_rules! com_dprintf {
    ($($t:tt)*) => {
        $crate::q_str::com_dprintf_fmt($crate::cfmt!($($t)*))
    };
}

/// `Com_Error(level, fmt, ...)`, as [`com_printf!`]
#[macro_export]
macro_rules! com_error {
    ($level:expr, $($t:tt)*) => {
        $crate::q_str::com_error_fmt($level, $crate::cfmt!($($t)*))
    };
}

#[doc(hidden)]
pub use q3types as __q3types;

pub mod error;
pub use q3core::cvar;
pub use q3core::global;
pub mod index;
pub use q3core::libc;
pub mod modules;
pub mod q_math;
pub mod q_shared;
pub mod q_str;
pub mod qvm_fmt;

/// A C string literal.
#[macro_export]
macro_rules! c {
    ($s:literal) => {
        concat!($s, "\0").as_ptr() as *const std::ffi::c_char
    };
}

/// (int)f as x86 does it: NaN and out-of-range values give INT_MIN.
#[inline]
pub fn c_ftoi(f: f32) -> i32 {
    if f.is_nan() || f >= 2_147_483_648.0 || f < -2_147_483_648.0 {
        i32::MIN
    } else {
        f as i32
    }
}

/// The system call dispatchers' FloatAsInt (cl_cgame.c, cl_ui.c,
/// sv_game.c): `*(float *)&temp = f`, a float returned to a module as its
/// bits in an int.
#[inline]
pub fn FloatAsInt(f: f32) -> i32 {
    f.to_bits() as i32
}

/// (int)d as x86 does it: NaN and out-of-range values give INT_MIN.
#[inline]
pub fn c_dtoi(d: f64) -> i32 {
    if d.is_nan() || d >= 2_147_483_648.0 || d <= -2_147_483_649.0 {
        i32::MIN
    } else {
        d as i32
    }
}
