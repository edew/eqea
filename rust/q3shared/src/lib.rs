//! q_shared.c and q_math.c, the stateless support routines that the engine
//! and every game module link, plus what all the ports need to stand in for
//! C: the printf-style call-site macros (`va!`, `com_printf!` ...), C's
//! float-to-int conversion and libc's string calls.
//!
//! One copy for the engine and the game modules linked into it. A function
//! or global keeps its C name (`#[no_mangle]`) only where another crate
//! links it by name; everything else is reached by Rust path.
//!
//! Part of the GPL Quake III Arena source port: GNU General Public License,
//! version 2 or later. The C it replaces is Copyright (C) 1999-2005 Id
//! Software, Inc.
#![allow(non_snake_case, non_upper_case_globals, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int};

/// A C format and its arguments, as the call-site macros (`va!`,
/// `com_printf!`, `com_error!` ...) hand them to the function that owns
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

/// `qvm_cfmt!(fmt, args...)`: [`cfmt!`] as 1.32's QVMs format, with
/// bg_lib.c's `%f` (qvm_fmt.rs), for the native modules that emulate them.
/// Each argument is a [`qvm_fmt::QvmArg`]: the C type it is passed as.
#[macro_export]
macro_rules! qvm_cfmt {
    ($fmt:expr $(, $a:expr)* $(,)?) => {
        &mut |__cfmt_buf: *mut ::std::ffi::c_char, __cfmt_size: usize| -> ::std::ffi::c_int {
            #[allow(unused_unsafe)]
            let n = unsafe {
                $crate::qvm_fmt::qvm_snprintf(
                    __cfmt_buf,
                    __cfmt_size,
                    $fmt,
                    &[$(&$a as &dyn $crate::qvm_fmt::QvmArg),*],
                )
            };
            n
        }
    };
}

/// q_shared.c's `va(fmt, ...)`: the formatted string in one of two
/// rotating 32000-byte buffers (so it can be nested once).
#[macro_export]
macro_rules! va {
    ($($t:tt)*) => {
        $crate::q_shared::va_fmt($crate::cfmt!($($t)*))
    };
}

/// q_shared.c's `Com_sprintf(dest, size, fmt, ...)`
#[macro_export]
macro_rules! com_sprintf {
    ($dest:expr, $size:expr, $($t:tt)*) => {
        $crate::q_shared::com_sprintf_fmt($dest, $size, $crate::cfmt!($($t)*))
    };
}

/// The engine's `Com_Printf(fmt, ...)` (common.c). A game module has its
/// own, which shadows this one inside the module's crate.
#[macro_export]
macro_rules! com_printf {
    ($($t:tt)*) => {
        $crate::q_shared::com_printf_fmt($crate::cfmt!($($t)*))
    };
}

/// The engine's `Com_DPrintf(fmt, ...)`: shown only with `developer` set
#[macro_export]
macro_rules! com_dprintf {
    ($($t:tt)*) => {
        $crate::q_shared::com_dprintf_fmt($crate::cfmt!($($t)*))
    };
}

/// The engine's `Com_Error(level, fmt, ...)`: does not return. A game
/// module has its own, which shadows this one inside the module's crate.
#[macro_export]
macro_rules! com_error {
    ($level:expr, $($t:tt)*) => {
        $crate::q_shared::com_error_fmt($level, $crate::cfmt!($($t)*))
    };
}

/// q_shared.c's `COM_ParseError(fmt, ...)`
#[macro_export]
macro_rules! com_parse_error {
    ($($t:tt)*) => {
        $crate::q_shared::com_parse_error_fmt($crate::cfmt!($($t)*))
    };
}

/// q_shared.c's `COM_ParseWarning(fmt, ...)`
#[macro_export]
macro_rules! com_parse_warning {
    ($($t:tt)*) => {
        $crate::q_shared::com_parse_warning_fmt($crate::cfmt!($($t)*))
    };
}

/// A game module's own q_shared.c statics, as each of id's module .so
/// files had (q_shared::SharedStatics): expanded where the module glob-imports
/// q3shared::q_shared, it defines functions of the same names on the
/// module's copy (COM_Parse, COM_ParseExt, COM_MatchToken,
/// SkipBracedSection, SkipRestOfLine, Parse1DMatrix, Parse2DMatrix,
/// Info_ValueForKey, va_fmt), which shadow the engine's. The module's `va!`
/// calls its va_fmt. The copy is the module crate's bss, so its reset
/// (q3platform's native_module!) clears it as dlclose/dlopen did.
#[macro_export]
macro_rules! module_statics {
    () => {
        static Q_SHARED_STATICS: $crate::global::Global<$crate::q_shared::SharedStatics> =
            $crate::global::Global::new($crate::q_shared::SharedStatics::new());
        #[allow(dead_code)]
        pub unsafe extern "C-unwind" fn COM_Parse(data_p: *mut *mut ::std::ffi::c_char) -> *mut ::std::ffi::c_char {
            $crate::q_shared::com_parse_in(Q_SHARED_STATICS.as_ptr(), data_p)
        }
        #[allow(dead_code)]
        pub unsafe extern "C-unwind" fn COM_ParseExt(
            data_p: *mut *mut ::std::ffi::c_char,
            allowLineBreaks: $crate::__q3types::qboolean,
        ) -> *mut ::std::ffi::c_char {
            $crate::q_shared::com_parse_ext_in(Q_SHARED_STATICS.as_ptr(), data_p, allowLineBreaks)
        }
        #[allow(dead_code)]
        pub unsafe extern "C-unwind" fn COM_MatchToken(
            buf_p: *mut *mut ::std::ffi::c_char,
            match_: *mut ::std::ffi::c_char,
        ) {
            $crate::q_shared::com_match_token_in(Q_SHARED_STATICS.as_ptr(), buf_p, match_)
        }
        #[allow(dead_code)]
        pub unsafe extern "C-unwind" fn SkipBracedSection(program: *mut *mut ::std::ffi::c_char) {
            $crate::q_shared::skip_braced_section_in(Q_SHARED_STATICS.as_ptr(), program)
        }
        #[allow(dead_code)]
        pub unsafe extern "C-unwind" fn SkipRestOfLine(data: *mut *mut ::std::ffi::c_char) {
            $crate::q_shared::skip_rest_of_line_in(Q_SHARED_STATICS.as_ptr(), data)
        }
        #[allow(dead_code)]
        pub unsafe extern "C-unwind" fn Parse1DMatrix(
            buf_p: *mut *mut ::std::ffi::c_char,
            x: ::std::ffi::c_int,
            m: *mut f32,
        ) {
            $crate::q_shared::parse_1d_matrix_in(Q_SHARED_STATICS.as_ptr(), buf_p, x, m)
        }
        #[allow(dead_code)]
        pub unsafe extern "C-unwind" fn Parse2DMatrix(
            buf_p: *mut *mut ::std::ffi::c_char,
            y: ::std::ffi::c_int,
            x: ::std::ffi::c_int,
            m: *mut f32,
        ) {
            $crate::q_shared::parse_2d_matrix_in(Q_SHARED_STATICS.as_ptr(), buf_p, y, x, m)
        }
        #[allow(dead_code)]
        pub unsafe extern "C-unwind" fn Info_ValueForKey(
            s: *const ::std::ffi::c_char,
            key: *const ::std::ffi::c_char,
        ) -> *mut ::std::ffi::c_char {
            $crate::q_shared::info_value_for_key_in(Q_SHARED_STATICS.as_ptr(), s, key)
        }
        #[allow(dead_code)]
        pub unsafe fn va_fmt(f: $crate::Fmt) -> *mut ::std::ffi::c_char {
            $crate::q_shared::va_fmt_in(Q_SHARED_STATICS.as_ptr(), f)
        }
    };
}

#[doc(hidden)]
pub use q3types as __q3types;

pub mod cvar;
pub mod error;
pub mod global;
pub mod index;
pub mod libc;
pub mod modules;
pub mod q_math;
pub mod q_shared;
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
