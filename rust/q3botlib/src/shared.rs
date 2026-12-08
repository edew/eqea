//! What every botlib module shares: the import table and globals of
//! be_interface.c, the engine's q_shared.c routines (q3shared), libc, and
//! the q_shared.h macros the C uses inline.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(dead_code)]

use std::ffi::{c_char, c_int};

pub use crate::types::*;
pub use q3shared::libc::*;
pub use q3shared::q_math::{
    vec3_origin, vectoangles, AddPointToBounds, AngleDelta, AngleMod, AngleNormalize180, AngleNormalize360,
    AngleSubtract, AngleVectors, ClearBounds, PerpendicularVector, ProjectPointOnPlane, Q_fabs, Q_rsqrt,
    RadiusFromBounds, RotatePointAroundVector, VectorNormalize, VectorNormalize2,
};
pub use q3shared::q_shared::{
    COM_Compress, COM_StripExtension, Q_strcat, Q_stricmp, Q_stricmpn, Q_strncmp, Q_strncpyz, Q_strlwr, Q_strupr,
};
pub use std::ptr::{addr_of, addr_of_mut, null, null_mut};

pub const FS_READ: fsMode_t = 0;
pub const FS_WRITE: fsMode_t = 1;
pub const FS_APPEND: fsMode_t = 2;
pub const FS_APPEND_SYNC: fsMode_t = 3;
pub const FS_SEEK_CUR: c_int = 0;
pub const FS_SEEK_END: c_int = 1;
pub const FS_SEEK_SET: c_int = 2;
pub const MAX_QPATH: usize = 64;
pub const qtrue: c_int = 1;
pub const qfalse: c_int = 0;

// be_interface.c's globals
pub use crate::be_interface::{bot_developer, botimport, botlibglobals};

extern "C" {
    /// q_shared.c's (q3shared's, or the engine's C)
    pub fn Com_sprintf(dest: *mut c_char, size: c_int, fmt: *const c_char, ...);
    pub fn va(format: *const c_char, ...) -> *mut c_char;
    pub fn vsprintf(s: *mut c_char, fmt: *const c_char, ap: q3shared::VaList) -> c_int;
    pub fn fopen(path: *const c_char, mode: *const c_char) -> *mut FILE;
    pub fn fclose(f: *mut FILE) -> c_int;
    pub fn fflush(f: *mut FILE) -> c_int;
    pub fn fprintf(f: *mut FILE, fmt: *const c_char, ...) -> c_int;
    pub fn vfprintf(f: *mut FILE, fmt: *const c_char, ap: q3shared::VaList) -> c_int;
}

/// A C string literal as `*mut c_char`, for the C's `char *` parameters.
#[macro_export]
macro_rules! cs {
    ($s:literal) => {
        concat!($s, "\0").as_ptr() as *mut std::ffi::c_char
    };
}

/// `botimport.Print(type, fmt, ...)`
#[macro_export]
macro_rules! bprint {
    ($t:expr, $fmt:literal $(, $a:expr)* $(,)?) => {
        ($crate::shared::botimport.Print.unwrap())($t as std::ffi::c_int, $crate::cs!($fmt) $(, $a)*)
    };
}

/// `char` comparisons as the C does them (signed)
#[inline]
pub fn ch(c: u8) -> c_char {
    c as c_char
}

/// strcpy into a fixed buffer of `size` bytes: the C's strcpy where the
/// source can be longer than the buffer stops at the bound (cut, still
/// terminated).
pub unsafe fn strcpy_bounded(dest: *mut c_char, src: *const c_char, size: usize) {
    let n = strlen(src);
    if n < size {
        std::ptr::copy_nonoverlapping(src, dest, n + 1);
    } else {
        std::ptr::copy_nonoverlapping(src, dest, size - 1);
        *dest.add(size - 1) = 0;
    }
}

/// VectorCopy
#[inline]
pub unsafe fn vcopy(src: *const f32, dst: *mut f32) {
    *dst = *src;
    *dst.add(1) = *src.add(1);
    *dst.add(2) = *src.add(2);
}

/// Com_Memset
#[inline]
pub unsafe fn memzero<T>(p: *mut T) {
    std::ptr::write_bytes(p as *mut u8, 0, std::mem::size_of::<T>());
}

/// (long)d as x86-64 converts it (cvttsd2si): NaN and out of range give
/// LONG_MIN.
#[inline]
pub fn c_dtol(d: f64) -> i64 {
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
pub fn c_dtoul(d: f64) -> u64 {
    if d >= 9_223_372_036_854_775_808.0 {
        (c_dtol(d - 9_223_372_036_854_775_808.0) as u64) ^ (1 << 63)
    } else {
        c_dtol(d) as u64
    }
}

pub const ERR_FATAL: c_int = 0;
pub const ERR_DROP: c_int = 1;

extern "C" {
    /// common.c's (does not return)
    #[link_name = "Com_Error"]
    pub fn com_error(level: c_int, fmt: *const c_char, ...) -> !;
}

/// (long)f as x86-64 converts it (cvttss2si): NaN and out of range give
/// LONG_MIN.
#[inline]
pub fn c_ftol(f: f32) -> i64 {
    if f.is_nan() || f >= 9_223_372_036_854_775_808.0 || f < -9_223_372_036_854_775_808.0 {
        i64::MIN
    } else {
        f as i64
    }
}

// ---------------------------------------------------------------------------
// q_shared.h's vector macros and inline functions, on the C's `float *`.
// The C's arithmetic types matter: a macro given a `double` scale computes
// in double (VectorMA's sum rounds once), so those have `_d` forms; take
// the one the C's argument type gives.

#[inline]
pub unsafe fn DotProduct(x: *const f32, y: *const f32) -> f32 {
    *x * *y + *x.add(1) * *y.add(1) + *x.add(2) * *y.add(2)
}
#[inline]
pub unsafe fn VectorSubtract(a: *const f32, b: *const f32, c: *mut f32) {
    for i in 0..3 {
        *c.add(i) = *a.add(i) - *b.add(i);
    }
}
#[inline]
pub unsafe fn VectorAdd(a: *const f32, b: *const f32, c: *mut f32) {
    for i in 0..3 {
        *c.add(i) = *a.add(i) + *b.add(i);
    }
}
#[inline]
pub unsafe fn VectorCopy(a: *const f32, b: *mut f32) {
    for i in 0..3 {
        *b.add(i) = *a.add(i);
    }
}
#[inline]
pub unsafe fn VectorScale(v: *const f32, s: f32, o: *mut f32) {
    for i in 0..3 {
        *o.add(i) = *v.add(i) * s;
    }
}
/// VectorScale with a double scale
#[inline]
pub unsafe fn VectorScale_d(v: *const f32, s: f64, o: *mut f32) {
    for i in 0..3 {
        *o.add(i) = (*v.add(i) as f64 * s) as f32;
    }
}
#[inline]
pub unsafe fn VectorMA(v: *const f32, s: f32, b: *const f32, o: *mut f32) {
    for i in 0..3 {
        *o.add(i) = *v.add(i) + *b.add(i) * s;
    }
}
/// VectorMA with a double scale
#[inline]
pub unsafe fn VectorMA_d(v: *const f32, s: f64, b: *const f32, o: *mut f32) {
    for i in 0..3 {
        *o.add(i) = (*v.add(i) as f64 + *b.add(i) as f64 * s) as f32;
    }
}
#[inline]
pub unsafe fn VectorClear(a: *mut f32) {
    for i in 0..3 {
        *a.add(i) = 0.0;
    }
}
#[inline]
pub unsafe fn VectorNegate(a: *const f32, b: *mut f32) {
    for i in 0..3 {
        *b.add(i) = -*a.add(i);
    }
}
#[inline]
pub unsafe fn VectorSet(v: *mut f32, x: f32, y: f32, z: f32) {
    *v = x;
    *v.add(1) = y;
    *v.add(2) = z;
}
#[inline]
pub unsafe fn VectorCompare(v1: *const f32, v2: *const f32) -> c_int {
    if *v1 != *v2 || *v1.add(1) != *v2.add(1) || *v1.add(2) != *v2.add(2) {
        return 0;
    }
    1
}
/// `(vec_t)sqrt(float sum)`
#[inline]
pub unsafe fn VectorLength(v: *const f32) -> f32 {
    ((*v * *v + *v.add(1) * *v.add(1) + *v.add(2) * *v.add(2)) as f64).sqrt() as f32
}
#[inline]
pub unsafe fn VectorLengthSquared(v: *const f32) -> f32 {
    *v * *v + *v.add(1) * *v.add(1) + *v.add(2) * *v.add(2)
}
#[inline]
pub unsafe fn Distance(p1: *const f32, p2: *const f32) -> f32 {
    let mut v = [0f32; 3];
    VectorSubtract(p2, p1, v.as_mut_ptr());
    VectorLength(v.as_ptr())
}
#[inline]
pub unsafe fn DistanceSquared(p1: *const f32, p2: *const f32) -> f32 {
    let mut v = [0f32; 3];
    VectorSubtract(p2, p1, v.as_mut_ptr());
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}
#[inline]
pub unsafe fn VectorInverse(v: *mut f32) {
    for i in 0..3 {
        *v.add(i) = -*v.add(i);
    }
}
#[inline]
pub unsafe fn CrossProduct(v1: *const f32, v2: *const f32, cross: *mut f32) {
    *cross = *v1.add(1) * *v2.add(2) - *v1.add(2) * *v2.add(1);
    *cross.add(1) = *v1.add(2) * *v2 - *v1 * *v2.add(2);
    *cross.add(2) = *v1 * *v2.add(1) - *v1.add(1) * *v2;
}
