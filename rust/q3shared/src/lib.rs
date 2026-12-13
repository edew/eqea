//! q_shared.c and q_math.c, the stateless support routines that the engine
//! and every game module share, with safe signatures ([`q_shared`] and
//! [`q_math`]), plus what all the ports need to stand in for C: the
//! printf-style call-site macros ([`qvm_format!`], `va!`, `com_sprintf!`),
//! and C's float-to-int conversion.
//!
//! One copy for the engine and the game modules linked into it, reached by
//! Rust path.
//!
//! Part of the GPL Quake III Arena source port: GNU General Public License,
//! version 2 or later. The C it replaces is Copyright (C) 1999-2005 Id
//! Software, Inc.
#![forbid(unsafe_code)]
#![allow(non_snake_case, non_upper_case_globals)]

use std::ffi::{c_char, c_int};

/// A C format and its arguments, as the call-site macros (`com_printf!`,
/// `com_error!` ...) hand them to the function that owns
/// the buffer: called once with that buffer (its length is the C's size),
/// it formats as glibc's `snprintf` does ([`qvm_fmt::c_snprintf`]: the
/// output cut to fit with a terminator) and returns snprintf's result, the
/// length the whole output has. The arguments are evaluated when it is
/// called, which each such function does first, before anything else it
/// does, as the C evaluated them before the call.
pub type Fmt<'a> = &'a mut dyn FnMut(&mut [c_char]) -> c_int;

/// `cfmt!(fmt, args...)`: the [`Fmt`] of a C format and its arguments.
/// The arguments are as C's `...` takes them: integers as
/// `c_int`/`c_long`, floats as `f64`, strings as `&CStr` (`Option<&CStr>`
/// if the C may pass NULL) or a `&[c_char]` buffer; each is a [`qvm_fmt::QvmArg`].
#[macro_export]
macro_rules! cfmt {
    ($fmt:expr $(, $a:expr)* $(,)?) => {
        &mut |__cfmt_buf: &mut [::std::ffi::c_char]| -> ::std::ffi::c_int {
            $crate::qvm_fmt::c_snprintf(__cfmt_buf, $fmt, &[$(&$a as &dyn $crate::qvm_fmt::QvmArg),*])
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
        $crate::q_shared::Com_sprintf($dest, &__com_sprintf_text)
    }};
}

/// The engine's `Com_Printf(fmt, ...)` with a C `Fmt` (for callers that format
/// with libc); the safe modules call [`q_shared::com_printf`]
#[macro_export]
macro_rules! com_printf {
    ($($t:tt)*) => {
        $crate::q_shared::com_printf_fmt($crate::cfmt!($($t)*))
    };
}

/// `Com_DPrintf(fmt, ...)`, as [`com_printf!`]
#[macro_export]
macro_rules! com_dprintf {
    ($($t:tt)*) => {
        $crate::q_shared::com_dprintf_fmt($crate::cfmt!($($t)*))
    };
}

/// `Com_Error(level, fmt, ...)`, as [`com_printf!`]
#[macro_export]
macro_rules! com_error {
    ($level:expr, $($t:tt)*) => {
        $crate::q_shared::com_error_fmt($level, $crate::cfmt!($($t)*))
    };
}

#[doc(hidden)]
pub use q3types as __q3types;

/// A journal replay is catching up to a time it will go live at (set each
/// frame by `Com_Frame`): nothing the machine shows or plays is made until
/// then, and every other state is what it would be: the renderer's back end
/// draws nothing and presents nothing, the mixer submits nothing.
pub static CATCHING_UP: local::LocalBool = local_bool!(false);

pub mod cfloat;
pub mod error;
pub use q3core::cvar;
pub use q3core::global;
pub use q3core::local;
pub use q3core::{local_bool, local_i32, platform_global};
pub use q3core::reentrant;
pub use q3core::shared::Shared;
pub mod cgame_table;
pub mod game_table;
pub mod ui_table;
pub mod imports;
pub mod index;
pub mod lent;
pub use q3core::libc;
pub mod modules;
pub mod q_math;
pub mod q_shared;
pub mod qvm_fmt;

/// A C string literal: a `&'static CStr` (as `c"..."`, for macro-built text).
#[macro_export]
macro_rules! c {
    ($s:literal) => {
        match ::std::ffi::CStr::from_bytes_with_nul(concat!($s, "\0").as_bytes()) {
            Ok(s) => s,
            Err(_) => panic!("c!: interior NUL"),
        }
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
