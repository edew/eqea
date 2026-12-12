//! What every renderer module shares, as tr_local.h gives it to every C
//! file: the types (`types`), the names reached by symbol (`platform`:
//! GLimp_*), the q_shared.h macros and inline functions, and
//! shorthands for calling through `ri`. What a module
//! calls in another module, q3shared or q3jpeg it imports by path.
//!
//! Porting notes for every module:
//! - f32 stays f32. Where the C mixes in a double (`sin`, `sqrt`, `floor`,
//!   `atan2`, `M_PI`, a `0.5` literal without `f`, a double variable),
//!   widen to f64 at the same point and narrow (`as f32`) where the C
//!   stores to a float. VectorMA_d is VectorMA with a double scale.
//! - `(int)f` is `myftol`/`c_ftoi` (f32) or `c_dtoi` (f64), never `as i32`.
//! - int arithmetic wraps (`wrapping_*`) where it can overflow.
//! - `ri.Error` does not return (it raises, q3shared::error): `ri_error!`
//!   has type `!`.
//! - No raw pointers or pointer tricks anywhere in the crate (the crate forbids them): vectors are slices, strings
//!   `&CStr`/`CString`, what the C pointed at an index (see types.rs).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

pub use std::ffi::{c_char, c_int, c_long, c_short, c_uchar, c_uint, c_ulong, c_void, CStr, CString};
pub use std::mem::size_of;

pub use crate::platform::*;
pub use crate::state::{ri, Renderer};
pub use crate::types::*;
use q3shared::q_math::Q_rsqrt;
pub use q3shared::{c_dtoi, c_ftoi};

/// The text of a C string in `buf` (up to its first 0, or all of it), as a
/// CString: a formatted buffer given to a function that takes `&CStr`
pub fn c_str(buf: &[c_char]) -> CString {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    CString::new(buf[..n].iter().map(|&c| c as u8).collect::<Vec<u8>>()).unwrap_or_default()
}

// the C's enums, as the ints ri.Printf/ri.Error take
pub const PRINT_ALL: c_int = 0;
pub const PRINT_DEVELOPER: c_int = 1;
pub const PRINT_WARNING: c_int = 2;
pub const ERR_FATAL: c_int = 0;
pub const ERR_DROP: c_int = 1;

pub const RAND_MAX: c_int = 0x7fffffff;
pub const M_PI: f64 = std::f64::consts::PI;

/// tr_local.h's myftol: `(int)(x)`, as x86-64 converts a float
#[inline]
pub fn myftol(f: f32) -> c_int {
    c_ftoi(f)
}

/// A C string literal as `*const c_char`.
#[macro_export]
macro_rules! cs {
    ($s:literal) => {
        concat!($s, "\0").as_ptr() as *const std::ffi::c_char
    };
}

/// `ri.Printf(level, fmt, ...)`: formatted here into the engine's
/// MAXPRINTMSG buffer (CL_RefPrintf's), then handed to ri.Printf
#[macro_export]
macro_rules! ri_printf {
    ($lvl:expr, $fmt:literal $(, $a:expr)* $(,)?) => {
        $crate::shared::ri_printf_fmt($lvl as std::ffi::c_int, q3shared::cfmt!($crate::cs!($fmt) $(, $a)*))
    };
}

/// `ri.Error(level, fmt, ...)`: does not return (the engine's Com_Error
/// raises); if it ever did, the process aborts.
#[macro_export]
macro_rules! ri_error {
    ($lvl:expr, $fmt:literal $(, $a:expr)* $(,)?) => {
        $crate::shared::ri_error_fmt($lvl as std::ffi::c_int, q3shared::cfmt!($crate::cs!($fmt) $(, $a)*))
    };
}

/// ri_printf!'s formatting: into a MAXPRINTMSG (4096) buffer, as the
/// engine's CL_RefPrintf formats
pub fn ri_printf_fmt(level: c_int, f: q3shared::Fmt) {
    let mut msg = [0 as c_char; 4096];
    f(msg.as_mut_ptr(), msg.len());
    ri().Printf(level, &c_str(&msg));
}

/// ri_error!'s formatting: into a MAXPRINTMSG (4096) buffer, as the
/// engine's Com_Error formats
pub fn ri_error_fmt(level: c_int, f: q3shared::Fmt) -> ! {
    let mut msg = [0 as c_char; 4096];
    f(msg.as_mut_ptr(), msg.len());
    ri().Error(level, &c_str(&msg));
    std::process::abort()
}

/// `ri.Func(args)` for the import table's other functions
#[macro_export]
macro_rules! ri {
    ($f:ident ( $($a:expr),* $(,)? )) => {
        $crate::state::ri().$f($($a),*)
    };
}

/// tr_local.h's RB_CHECKOVERFLOW(v, i), on the renderer `r`
#[macro_export]
macro_rules! RB_CHECKOVERFLOW {
    ($r:expr, $v:expr, $i:expr) => {
        if $r.tess.numVertexes + ($v) >= $crate::types::SHADER_MAX_VERTEXES as std::ffi::c_int
            || $r.tess.numIndexes + ($i) >= $crate::types::SHADER_MAX_INDEXES as std::ffi::c_int
        {
            $crate::tr_surface::RB_CheckOverflow($r, $v, $i);
        }
    };
}

// ---------------------------------------------------------------------------
// q_shared.h's vector macros and inline functions, on slices (a vec3_t, a
// vec4_t whose first three are the vector, ...: `&v` coerces). They read
// and write elements 0..3 only. An output that is also an input (`VectorAdd(a, b, a)`
// in the C) is not expressible: copy the input first (vectors are Copy). The C's arithmetic types
// matter: a macro given a `double` scale computes in double (VectorMA_d).

#[inline]
pub fn DotProduct(x: &[f32], y: &[f32]) -> f32 {
    x[0] * y[0] + x[1] * y[1] + x[2] * y[2]
}
#[inline]
pub fn VectorSubtract(a: &[f32], b: &[f32], c: &mut [f32]) {
    c[0] = a[0] - b[0];
    c[1] = a[1] - b[1];
    c[2] = a[2] - b[2];
}
#[inline]
pub fn VectorAdd(a: &[f32], b: &[f32], c: &mut [f32]) {
    c[0] = a[0] + b[0];
    c[1] = a[1] + b[1];
    c[2] = a[2] + b[2];
}
#[inline]
pub fn VectorCopy(a: &[f32], b: &mut [f32]) {
    b[0] = a[0];
    b[1] = a[1];
    b[2] = a[2];
}
#[inline]
pub fn VectorScale(v: &[f32], s: f32, o: &mut [f32]) {
    o[0] = v[0] * s;
    o[1] = v[1] * s;
    o[2] = v[2] * s;
}
#[inline]
pub fn VectorMA(v: &[f32], s: f32, b: &[f32], o: &mut [f32]) {
    o[0] = v[0] + b[0] * s;
    o[1] = v[1] + b[1] * s;
    o[2] = v[2] + b[2] * s;
}
/// VectorMA with a double scale
#[inline]
pub fn VectorMA_d(v: &[f32], s: f64, b: &[f32], o: &mut [f32]) {
    o[0] = (v[0] as f64 + b[0] as f64 * s) as f32;
    o[1] = (v[1] as f64 + b[1] as f64 * s) as f32;
    o[2] = (v[2] as f64 + b[2] as f64 * s) as f32;
}
#[inline]
pub fn VectorClear(a: &mut [f32]) {
    a[0] = 0.0;
    a[1] = 0.0;
    a[2] = 0.0;
}
/// `(vec_t)sqrt(v[0]*v[0] + v[1]*v[1] + v[2]*v[2])`: the sum in float,
/// the root in double
#[inline]
pub fn VectorLength(v: &[f32]) -> f32 {
    ((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]) as f64).sqrt() as f32
}
#[inline]
pub fn VectorLengthSquared(v: &[f32]) -> f32 {
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}
#[inline]
pub fn VectorNormalizeFast(v: &mut [f32]) {
    let ilength = Q_rsqrt(DotProduct(v, v));
    v[0] *= ilength;
    v[1] *= ilength;
    v[2] *= ilength;
}
#[inline]
pub fn VectorInverse(v: &mut [f32]) {
    v[0] = -v[0];
    v[1] = -v[1];
    v[2] = -v[2];
}
#[inline]
pub fn CrossProduct(v1: &[f32], v2: &[f32], cross: &mut [f32]) {
    cross[0] = v1[1] * v2[2] - v1[2] * v2[1];
    cross[1] = v1[2] * v2[0] - v1[0] * v2[2];
    cross[2] = v1[0] * v2[1] - v1[1] * v2[0];
}

// q_shared.h's byte order (x86-64 is little-endian: the C's macros are
// empty)
#[inline]
pub fn LittleLong(l: c_int) -> c_int {
    l
}
#[inline]
pub fn LittleFloat(l: f32) -> f32 {
    l
}

/// q_shared.h's PAD(base, alignment)
#[inline]
pub fn PAD(base: usize, alignment: usize) -> usize {
    (base + alignment - 1) & !(alignment - 1)
}

/// tolower as the C calls it on a (signed) char, in the C locale
#[inline]
pub fn c_tolower(c: c_char) -> c_char {
    if (b'A' as c_char..=b'Z' as c_char).contains(&c) {
        c + 32
    } else {
        c
    }
}
