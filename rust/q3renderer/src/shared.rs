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
/// The draw state is wgpu's, through q3vk
pub use q3vk::{BlendFactor, CompareFunction, Face, StencilOperation, TexEnv};
pub use q3shared::q_math::{
    CrossProduct, DotProduct, VectorAdd, VectorClear, VectorCopy, VectorInverse, VectorLength, VectorLengthSquared, VectorMA,
    VectorMA_d, VectorNormalizeFast, VectorScale, VectorSubtract,
};
pub use q3shared::{c_dtoi, c_ftoi};

/// The first three components of a vec4_t / slice, as a vec3_t
#[inline]
pub fn first3(a: &[f32]) -> vec3_t {
    [a[0], a[1], a[2]]
}

/// Store a vec3_t into the first three components of a vec4_t / slice
#[inline]
pub fn set3(d: &mut [f32], v: &vec3_t) {
    d[..3].copy_from_slice(v);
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

/// `ri.Printf(level, fmt, ...)`: formatted here into the engine's
/// MAXPRINTMSG buffer (CL_RefPrintf's), then handed to ri.Printf
#[macro_export]
macro_rules! ri_printf {
    ($lvl:expr, $fmt:literal $(, $a:expr)* $(,)?) => {
        $crate::shared::ri_printf_fmt($lvl as std::ffi::c_int, q3shared::cfmt!(q3shared::c!($fmt) $(, $a)*))
    };
}

/// `ri.Error(level, fmt, ...)`: does not return (the engine's Com_Error
/// raises); if it ever did, the process aborts.
#[macro_export]
macro_rules! ri_error {
    ($lvl:expr, $fmt:literal $(, $a:expr)* $(,)?) => {
        $crate::shared::ri_error_fmt($lvl as std::ffi::c_int, q3shared::cfmt!(q3shared::c!($fmt) $(, $a)*))
    };
}

/// ri_printf!'s formatting: into a MAXPRINTMSG (4096) buffer, as the
/// engine's CL_RefPrintf formats
pub fn ri_printf_fmt(level: c_int, f: q3shared::Fmt) {
    let mut msg = [0 as c_char; 4096];
    f(&mut msg);
    ri().Printf(level, &q3core::cstr_raw::cstr(&msg));
}

/// ri_error!'s formatting: into a MAXPRINTMSG (4096) buffer, as the
/// engine's Com_Error formats
pub fn ri_error_fmt(level: c_int, f: q3shared::Fmt) -> ! {
    let mut msg = [0 as c_char; 4096];
    f(&mut msg);
    ri().Error(level, &q3core::cstr_raw::cstr(&msg));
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


// q_shared.h's byte order (x86-64 is little-endian: the C's macros are
// empty)


/// tolower as the C calls it on a (signed) char, in the C locale
#[inline]
pub fn c_tolower(c: c_char) -> c_char {
    if (b'A' as c_char..=b'Z' as c_char).contains(&c) {
        c + 32
    } else {
        c
    }
}
