//! What every botlib module shares: the imports and globals of
//! be_interface.c, the engine's q_shared.c routines (q3shared), the C
//! library calls (q3core's safe wrappers), and the q_shared.h macros the C
//! uses inline.
//!
//! Formatting: the message macros below format with q3shared's
//! `qvm_format` (as `va!`): `%s`, `%d`, `%i`, `%c`, `%x` come out as glibc's;
//! a float printed in a message is formatted as a QVM's `%f` (f32), which
//! can differ from glibc's in the last digits (message text only). Text the
//! botlib keeps as data (the precompiler's `#eval`, `%1.2f`) is formatted
//! with Rust's `format!`, which matches glibc for those conversions.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::c_int;

pub use crate::types::*;
pub use q3core::libc::{c_atof, c_atoi, c_ctime_now, c_rand};
pub use q3shared::q_math::{
    vec3_origin, vectoangles, CrossProduct, DotProduct, VectorAdd, VectorClear, VectorCompare, VectorCopy, VectorLength,
    VectorLengthSquared, VectorMA, VectorMA_d, VectorNormalize, VectorNormalize2, VectorScale, VectorScale_d, VectorSet,
    VectorSubtract,
};
pub use q3shared::q_shared::{bytes, with_bytes_mut, chars, cstr, COM_Compress, Q_stricmp, Q_strncpyz};

/// q_shared.h's `qtrue`/`qfalse` as the `int`s the botlib's API (and the C's
/// int-returning functions) use; q3types has the `qboolean` ones
pub const qtrue: c_int = q3types::qtrue as c_int;
pub const qfalse: c_int = q3types::qfalse as c_int;


// be_interface.c's globals and imports
pub(crate) use crate::be_interface::{bot_developer, botimport, botlibglobals};

/// The C's `char text[N]; vsnprintf(text, N, fmt, ap)`: the message as a
/// CString, cut at `N - 1` bytes. `fmt` is a `&CStr`; each argument a
/// `q3shared::qvm_fmt::QvmArg` (c_int, f32, &CStr, &[c_char], ...).
macro_rules! cformat {
    ($n:expr, $fmt:expr $(, $a:expr)* $(,)?) => {{
        let mut v = q3shared::qvm_fmt::qvm_format($fmt, &[$(&$a as &dyn q3shared::qvm_fmt::QvmArg),*]);
        v.truncate($n - 1);
        q3shared::qvm_fmt::to_cstring(v)
    }};
}

/// be_aas_main.c's `AAS_Error(fmt, ...)`
macro_rules! AAS_Error {
    ($fmt:expr $(, $a:expr)* $(,)?) => {
        $crate::be_aas_main::aas_error(&cformat!(1024, $fmt $(, $a)*))
    };
}

/// l_script.c's `ScriptError(script, fmt, ...)`; `script: &script_t`
macro_rules! ScriptError {
    ($script:expr, $fmt:expr $(, $a:expr)* $(,)?) => {
        $crate::l_script::script_error($script, &cformat!(1024, $fmt $(, $a)*))
    };
}

/// l_script.c's `ScriptWarning(script, fmt, ...)`; `script: &script_t`
macro_rules! ScriptWarning {
    ($script:expr, $fmt:expr $(, $a:expr)* $(,)?) => {
        $crate::l_script::script_warning($script, &cformat!(1024, $fmt $(, $a)*))
    };
}

/// l_precomp.c's `SourceError(source, fmt, ...)`; `source: &source_t`
macro_rules! SourceError {
    ($source:expr, $fmt:expr $(, $a:expr)* $(,)?) => {
        $crate::l_precomp::source_error($source, &cformat!(1024, $fmt $(, $a)*))
    };
}

/// l_precomp.c's `SourceWarning(source, fmt, ...)`; `source: &source_t`
macro_rules! SourceWarning {
    ($source:expr, $fmt:expr $(, $a:expr)* $(,)?) => {
        $crate::l_precomp::source_warning($source, &cformat!(1024, $fmt $(, $a)*))
    };
}

/// l_log.c's `Log_Write(fmt, ...)`: the text to the open log, then a flush.
/// `fmt` is a `&CStr`.
#[macro_export]
macro_rules! Log_Write {
    ($fmt:expr $(, $a:expr)* $(,)?) => {{
        $crate::l_log::log_write(&q3shared::qvm_fmt::qvm_format($fmt, &[$(&$a as &dyn q3shared::qvm_fmt::QvmArg),*]))
    }};
}

/// `botimport.Print(type, fmt, ...)`: formatted here, into the 2048 bytes
/// sv_bot.c's BotImport_Print formats into (cut at 2047), and printed.
/// `fmt` is a `&CStr`.
macro_rules! bprint {
    ($t:expr, $fmt:expr $(, $a:expr)* $(,)?) => {{
        let text = cformat!(2048, $fmt $(, $a)*);
        $crate::shared::botimport().Print($t as std::ffi::c_int, &text)
    }};
}

/// `char` comparisons as the C does them (signed)
#[inline]
pub(crate) fn ch(c: u8) -> std::ffi::c_char {
    c as std::ffi::c_char
}

/// strcpy into a fixed buffer: the C's strcpy where the source can be
/// longer than the buffer stops at the bound (cut, still terminated).
pub(crate) fn strcpy_bounded(dest: &mut [std::ffi::c_char], src: &[std::ffi::c_char]) {
    let n = src.iter().position(|&c| c == 0).unwrap_or(src.len());
    let m = n.min(dest.len() - 1);
    dest[..m].copy_from_slice(&src[..m]);
    dest[m] = 0;
}

/// (long)d as x86-64 converts it (cvttsd2si): NaN and out of range give
/// LONG_MIN.
#[inline]
pub(crate) fn c_dtol(d: f64) -> i64 {
    if d.is_nan() || d >= 9_223_372_036_854_775_808.0 || d < -9_223_372_036_854_775_808.0 {
        i64::MIN
    } else {
        d as i64
    }
}

/// (unsigned long)d as gcc converts it on x86-64: from 2^63 up through
/// d - 2^63; below (negative values included, which the C leaves
/// undefined) as a signed long.
#[inline]
pub(crate) fn c_dtoul(d: f64) -> u64 {
    if d >= 9_223_372_036_854_775_808.0 {
        (c_dtol(d - 9_223_372_036_854_775_808.0) as u64) ^ (1 << 63)
    } else {
        c_dtol(d) as u64
    }
}

/// (long)f as x86-64 converts it (cvttss2si): NaN and out of range give
/// LONG_MIN.
#[inline]
pub(crate) fn c_ftol(f: f32) -> i64 {
    if f.is_nan() || f >= 9_223_372_036_854_775_808.0 || f < -9_223_372_036_854_775_808.0 {
        i64::MIN
    } else {
        f as i64
    }
}

// ---------------------------------------------------------------------------
// q_shared.h's vector macros and inline functions. The C's arithmetic types
// matter: a macro given a `double` scale computes in double (VectorMA's sum
// rounds once), so those have `_d` forms; take the one the C's argument
// type gives. An output that aliased an input in the C: copy the input
// first (`let a = *v;`), the arithmetic is per component in the same order.

