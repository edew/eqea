//! What every renderer module shares, as tr_local.h gives it to every C
//! file: the types (`types`), the names reached by symbol (`platform`:
//! qgl*, GLimp_*), the q_shared.h macros and inline functions, and
//! shorthands for calling through `ri` and the qgl* pointers. What a module
//! calls in another module, q3shared or q3jpeg it imports by path.
//!
//! Porting notes for every module (see rust/PORTING.md):
//! - f32 stays f32. Where the C mixes in a double (`sin`, `sqrt`, `floor`,
//!   `atan2`, `M_PI`, a `0.5` literal without `f`, a double variable),
//!   widen to f64 at the same point and narrow (`as f32`) where the C
//!   stores to a float. The `_d` forms of VectorScale/VectorMA are for a
//!   double scale.
//! - `(int)f` is `myftol`/`c_ftoi` (f32) or `c_dtoi` (f64), never `as i32`.
//! - int arithmetic wraps (`wrapping_*`) where it can overflow.
//! - `ri.Error` does not return (it longjmps): `ri_error!` has type `!`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(dead_code)]

pub use std::ffi::{c_char, c_double, c_float, c_int, c_long, c_short, c_uchar, c_uint, c_ulong, c_ushort, c_void};
pub use std::mem::{size_of, transmute, zeroed};
pub use std::ptr::{addr_of, addr_of_mut, null, null_mut};

pub use crate::platform::*;
pub use crate::types::*;
pub use q3shared::{c_dtoi, c_ftoi};
use q3shared::q_math::{CPlane, Q_rsqrt};
use q3shared::q_shared::QBoolean;

// q3shared's q_math.c and q_shared.c functions whose parameters q3shared
// types with its own cplane_t (CPlane) and qboolean (QBoolean, an int; the
// renderer's, q3types', is unsigned): the same layouts and values, so these
// only convert the pointer or the int.

/// q_shared.c's COM_ParseExt
#[inline]
pub unsafe fn COM_ParseExt(data_p: *mut *mut c_char, allowLineBreaks: qboolean) -> *mut c_char {
    q3shared::q_shared::COM_ParseExt(data_p, allowLineBreaks as QBoolean)
}

/// q_math.c's SetPlaneSignbits
#[inline]
pub unsafe fn SetPlaneSignbits(out: *mut cplane_t) {
    q3shared::q_math::SetPlaneSignbits(out as *mut CPlane)
}

/// q_math.c's BoxOnPlaneSide
#[inline]
pub unsafe fn BoxOnPlaneSide(emins: *const vec_t, emaxs: *const vec_t, p: *const cplane_t) -> c_int {
    q3shared::q_math::BoxOnPlaneSide(emins, emaxs, p as *const CPlane)
}

/// linux_common.c's Com_Memcpy, as the x64 build compiles it: memcpy,
/// skipping a count of 0 (callers pass NULL for an empty array)
#[inline]
pub unsafe fn Com_Memcpy(dest: *mut c_void, src: *const c_void, count: usize) {
    if count != 0 {
        memcpy(dest, src, count);
    }
}

/// linux_common.c's Com_Memset: memset, skipping a count of 0
#[inline]
pub unsafe fn Com_Memset(dest: *mut c_void, val: c_int, count: usize) {
    if count != 0 {
        memset(dest, val, count);
    }
}

// the C's enums, as the ints ri.Printf/ri.Error take
pub const PRINT_ALL: c_int = 0;
pub const PRINT_DEVELOPER: c_int = 1;
pub const PRINT_WARNING: c_int = 2;
pub const PRINT_ERROR: c_int = 3;
pub const ERR_FATAL: c_int = 0;
pub const ERR_DROP: c_int = 1;
pub const ERR_SERVERDISCONNECT: c_int = 2;
pub const ERR_DISCONNECT: c_int = 3;

pub const RAND_MAX: c_int = 0x7fffffff;
pub const M_PI: f64 = std::f64::consts::PI;

// libc and libm calls the renderer makes
pub use q3shared::libc::*;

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

/// `ri.Printf(level, fmt, ...)`
#[macro_export]
macro_rules! ri_printf {
    ($lvl:expr, $fmt:literal $(, $a:expr)* $(,)?) => {
        ($crate::tr_main::ri.Printf.unwrap())($lvl as std::ffi::c_int, $crate::cs!($fmt) $(, $a)*)
    };
}

/// `ri.Error(level, fmt, ...)`: does not return (the engine's Com_Error
/// longjmps out); if it ever did, the process aborts.
#[macro_export]
macro_rules! ri_error {
    ($lvl:expr, $fmt:literal $(, $a:expr)* $(,)?) => {{
        ($crate::tr_main::ri.Error.unwrap())($lvl as std::ffi::c_int, $crate::cs!($fmt) $(, $a)*);
        #[allow(unreachable_code)]
        {
            ::std::process::abort()
        }
    }};
}

/// `ri.Func(args)` for the import table's other functions
#[macro_export]
macro_rules! ri {
    ($f:ident ( $($a:expr),* $(,)? )) => {
        ($crate::tr_main::ri.$f.unwrap())($($a),*)
    };
}

/// `qglFunc(args)`: a call through one of the qgl* pointers (a NULL one
/// is a NULL call in the C, a panic here)
#[macro_export]
macro_rules! qgl {
    ($f:ident ( $($a:expr),* $(,)? )) => {
        ($crate::platform::$f.unwrap())($($a),*)
    };
}

/// tr_local.h's RB_CHECKOVERFLOW(v, i)
#[macro_export]
macro_rules! RB_CHECKOVERFLOW {
    ($v:expr, $i:expr) => {
        if $crate::tr_shade::tess.numVertexes + ($v) >= $crate::types::SHADER_MAX_VERTEXES as std::ffi::c_int
            || $crate::tr_shade::tess.numIndexes + ($i) >= $crate::types::SHADER_MAX_INDEXES as std::ffi::c_int
        {
            $crate::tr_surface::RB_CheckOverflow($v, $i);
        }
    };
}

// ---------------------------------------------------------------------------
// q_shared.h's vector macros and inline functions. They take anything that
// gives a `float *` (`Fp`): `&v`, `&mut v`, raw pointers, `addr_of_mut!(v)`
// (use the raw forms when an argument aliases another, as in
// `VectorAdd(a, b, a)`). The C's arithmetic types matter: a macro given a
// `double` scale computes in double, so those have `_d` forms.

/// Anything the C would pass as a `float *` (a vec3_t, vec4_t, ...)
pub trait Fp {
    fn fp(self) -> *mut f32;
}
impl Fp for *mut f32 {
    #[inline]
    fn fp(self) -> *mut f32 {
        self
    }
}
impl Fp for *const f32 {
    #[inline]
    fn fp(self) -> *mut f32 {
        self as *mut f32
    }
}
impl<const N: usize> Fp for &[f32; N] {
    #[inline]
    fn fp(self) -> *mut f32 {
        self.as_ptr() as *mut f32
    }
}
impl<const N: usize> Fp for &mut [f32; N] {
    #[inline]
    fn fp(self) -> *mut f32 {
        self.as_mut_ptr()
    }
}
impl<const N: usize> Fp for *mut [f32; N] {
    #[inline]
    fn fp(self) -> *mut f32 {
        self as *mut f32
    }
}
impl<const N: usize> Fp for *const [f32; N] {
    #[inline]
    fn fp(self) -> *mut f32 {
        self as *mut f32
    }
}
impl Fp for &[f32] {
    #[inline]
    fn fp(self) -> *mut f32 {
        self.as_ptr() as *mut f32
    }
}
impl Fp for &mut [f32] {
    #[inline]
    fn fp(self) -> *mut f32 {
        self.as_mut_ptr()
    }
}

#[inline]
pub unsafe fn DotProduct(x: impl Fp, y: impl Fp) -> f32 {
    let (x, y) = (x.fp(), y.fp());
    *x * *y + *x.add(1) * *y.add(1) + *x.add(2) * *y.add(2)
}
#[inline]
pub unsafe fn VectorSubtract(a: impl Fp, b: impl Fp, c: impl Fp) {
    let (a, b, c) = (a.fp(), b.fp(), c.fp());
    *c = *a - *b;
    *c.add(1) = *a.add(1) - *b.add(1);
    *c.add(2) = *a.add(2) - *b.add(2);
}
#[inline]
pub unsafe fn VectorAdd(a: impl Fp, b: impl Fp, c: impl Fp) {
    let (a, b, c) = (a.fp(), b.fp(), c.fp());
    *c = *a + *b;
    *c.add(1) = *a.add(1) + *b.add(1);
    *c.add(2) = *a.add(2) + *b.add(2);
}
#[inline]
pub unsafe fn VectorCopy(a: impl Fp, b: impl Fp) {
    let (a, b) = (a.fp(), b.fp());
    *b = *a;
    *b.add(1) = *a.add(1);
    *b.add(2) = *a.add(2);
}
#[inline]
pub unsafe fn VectorScale(v: impl Fp, s: f32, o: impl Fp) {
    let (v, o) = (v.fp(), o.fp());
    *o = *v * s;
    *o.add(1) = *v.add(1) * s;
    *o.add(2) = *v.add(2) * s;
}
/// VectorScale with a double scale
#[inline]
pub unsafe fn VectorScale_d(v: impl Fp, s: f64, o: impl Fp) {
    let (v, o) = (v.fp(), o.fp());
    *o = (*v as f64 * s) as f32;
    *o.add(1) = (*v.add(1) as f64 * s) as f32;
    *o.add(2) = (*v.add(2) as f64 * s) as f32;
}
#[inline]
pub unsafe fn VectorMA(v: impl Fp, s: f32, b: impl Fp, o: impl Fp) {
    let (v, b, o) = (v.fp(), b.fp(), o.fp());
    *o = *v + *b * s;
    *o.add(1) = *v.add(1) + *b.add(1) * s;
    *o.add(2) = *v.add(2) + *b.add(2) * s;
}
/// VectorMA with a double scale
#[inline]
pub unsafe fn VectorMA_d(v: impl Fp, s: f64, b: impl Fp, o: impl Fp) {
    let (v, b, o) = (v.fp(), b.fp(), o.fp());
    *o = (*v as f64 + *b as f64 * s) as f32;
    *o.add(1) = (*v.add(1) as f64 + *b.add(1) as f64 * s) as f32;
    *o.add(2) = (*v.add(2) as f64 + *b.add(2) as f64 * s) as f32;
}
#[inline]
pub unsafe fn VectorClear(a: impl Fp) {
    let a = a.fp();
    *a = 0.0;
    *a.add(1) = 0.0;
    *a.add(2) = 0.0;
}
#[inline]
pub unsafe fn VectorNegate(a: impl Fp, b: impl Fp) {
    let (a, b) = (a.fp(), b.fp());
    *b = -*a;
    *b.add(1) = -*a.add(1);
    *b.add(2) = -*a.add(2);
}
#[inline]
pub unsafe fn VectorSet(v: impl Fp, x: f32, y: f32, z: f32) {
    let v = v.fp();
    *v = x;
    *v.add(1) = y;
    *v.add(2) = z;
}
#[inline]
pub unsafe fn Vector4Copy(a: impl Fp, b: impl Fp) {
    let (a, b) = (a.fp(), b.fp());
    for i in 0..4 {
        *b.add(i) = *a.add(i);
    }
}
#[inline]
pub unsafe fn VectorCompare(v1: impl Fp, v2: impl Fp) -> c_int {
    let (v1, v2) = (v1.fp(), v2.fp());
    if *v1 != *v2 || *v1.add(1) != *v2.add(1) || *v1.add(2) != *v2.add(2) {
        return 0;
    }
    1
}
/// `(vec_t)sqrt(v[0]*v[0] + v[1]*v[1] + v[2]*v[2])`: the sum in float,
/// the root in double
#[inline]
pub unsafe fn VectorLength(v: impl Fp) -> f32 {
    let v = v.fp();
    ((*v * *v + *v.add(1) * *v.add(1) + *v.add(2) * *v.add(2)) as f64).sqrt() as f32
}
#[inline]
pub unsafe fn VectorLengthSquared(v: impl Fp) -> f32 {
    let v = v.fp();
    *v * *v + *v.add(1) * *v.add(1) + *v.add(2) * *v.add(2)
}
#[inline]
pub unsafe fn Distance(p1: impl Fp, p2: impl Fp) -> f32 {
    let mut v = [0f32; 3];
    VectorSubtract(p2, p1, &mut v);
    VectorLength(&v)
}
#[inline]
pub unsafe fn DistanceSquared(p1: impl Fp, p2: impl Fp) -> f32 {
    let mut v = [0f32; 3];
    VectorSubtract(p2, p1, &mut v);
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}
#[inline]
pub unsafe fn VectorNormalizeFast(v: impl Fp) {
    let v = v.fp();
    let ilength = Q_rsqrt(DotProduct(v, v));
    *v *= ilength;
    *v.add(1) *= ilength;
    *v.add(2) *= ilength;
}
#[inline]
pub unsafe fn VectorInverse(v: impl Fp) {
    let v = v.fp();
    *v = -*v;
    *v.add(1) = -*v.add(1);
    *v.add(2) = -*v.add(2);
}
#[inline]
pub unsafe fn CrossProduct(v1: impl Fp, v2: impl Fp, cross: impl Fp) {
    let (v1, v2, cross) = (v1.fp(), v2.fp(), cross.fp());
    *cross = *v1.add(1) * *v2.add(2) - *v1.add(2) * *v2.add(1);
    *cross.add(1) = *v1.add(2) * *v2 - *v1 * *v2.add(2);
    *cross.add(2) = *v1 * *v2.add(1) - *v1.add(1) * *v2;
}

// q_shared.h's byte order (x86-64 is little-endian: the C's macros are
// empty)
#[inline]
pub fn LittleLong(l: c_int) -> c_int {
    l
}
#[inline]
pub fn LittleShort(l: c_short) -> c_short {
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

/// `Com_Memset(p, 0, sizeof(*p))`
#[inline]
pub unsafe fn memzero<T>(p: *mut T) {
    std::ptr::write_bytes(p as *mut u8, 0, size_of::<T>());
}

/// tolower as the C calls it on a (signed) char
#[inline]
pub unsafe fn c_tolower(c: c_char) -> c_char {
    tolower(c as c_int) as c_char
}
