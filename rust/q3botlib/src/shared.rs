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
pub use q3core::libc::{c_atof, c_atoi, c_clock, c_ctime_now, c_rand};
pub use q3shared::q_math::{vec3_origin, vectoangles, VectorNormalize, VectorNormalize2};
pub use q3shared::q_shared::{bytes, bytes_mut, chars, cstr, COM_Compress, Q_stricmp, Q_strncpyz};

pub const qtrue: c_int = 1;
pub const qfalse: c_int = 0;

// be_interface.c's globals and imports
pub(crate) use crate::be_interface::{bot_developer, botimport, botlibglobals};

/// A `&'static CStr` of a string literal (the C's `"..."`), for the
/// macros that take a plain literal
#[macro_export]
macro_rules! cs {
    ($s:literal) => {
        const {
            match std::ffi::CStr::from_bytes_with_nul(concat!($s, "\0").as_bytes()) {
                Ok(s) => s,
                Err(_) => panic!("cs!: a NUL in the literal"),
            }
        }
    };
}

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
/// `fmt` is a plain string literal.
macro_rules! bprint {
    ($t:expr, $fmt:literal $(, $a:expr)* $(,)?) => {{
        let text = cformat!(2048, $crate::cs!($fmt) $(, $a)*);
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

#[inline]
pub(crate) fn DotProduct(x: &vec3_t, y: &vec3_t) -> f32 {
    x[0] * y[0] + x[1] * y[1] + x[2] * y[2]
}
#[inline]
pub(crate) fn VectorSubtract(a: &vec3_t, b: &vec3_t, c: &mut vec3_t) {
    for i in 0..3 {
        c[i] = a[i] - b[i];
    }
}
#[inline]
pub(crate) fn VectorAdd(a: &vec3_t, b: &vec3_t, c: &mut vec3_t) {
    for i in 0..3 {
        c[i] = a[i] + b[i];
    }
}
#[inline]
pub(crate) fn VectorCopy(a: &vec3_t, b: &mut vec3_t) {
    *b = *a;
}
#[inline]
pub(crate) fn VectorScale(v: &vec3_t, s: f32, o: &mut vec3_t) {
    for i in 0..3 {
        o[i] = v[i] * s;
    }
}
/// VectorScale with a double scale
#[inline]
pub(crate) fn VectorScale_d(v: &vec3_t, s: f64, o: &mut vec3_t) {
    for i in 0..3 {
        o[i] = (v[i] as f64 * s) as f32;
    }
}
#[inline]
pub(crate) fn VectorMA(v: &vec3_t, s: f32, b: &vec3_t, o: &mut vec3_t) {
    for i in 0..3 {
        o[i] = v[i] + b[i] * s;
    }
}
/// VectorMA with a double scale
#[inline]
pub(crate) fn VectorMA_d(v: &vec3_t, s: f64, b: &vec3_t, o: &mut vec3_t) {
    for i in 0..3 {
        o[i] = (v[i] as f64 + b[i] as f64 * s) as f32;
    }
}
#[inline]
pub(crate) fn VectorClear(a: &mut vec3_t) {
    *a = [0.0; 3];
}
#[inline]
pub(crate) fn VectorSet(v: &mut vec3_t, x: f32, y: f32, z: f32) {
    *v = [x, y, z];
}
#[inline]
pub(crate) fn VectorCompare(v1: &vec3_t, v2: &vec3_t) -> c_int {
    if v1[0] != v2[0] || v1[1] != v2[1] || v1[2] != v2[2] {
        return 0;
    }
    1
}
/// `(vec_t)sqrt(float sum)`
#[inline]
pub(crate) fn VectorLength(v: &vec3_t) -> f32 {
    ((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]) as f64).sqrt() as f32
}
#[inline]
pub(crate) fn VectorLengthSquared(v: &vec3_t) -> f32 {
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}
#[inline]
pub(crate) fn CrossProduct(v1: &vec3_t, v2: &vec3_t, cross: &mut vec3_t) {
    cross[0] = v1[1] * v2[2] - v1[2] * v2[1];
    cross[1] = v1[2] * v2[0] - v1[0] * v2[2];
    cross[2] = v1[0] * v2[1] - v1[1] * v2[0];
}
