//! q_shared.h: the types, constants and macros every module shares with
//! the engine (playerState_t, entityState_t, usercmd_t, trace_t, ...).
//! The types and constants are q3types' (one copy for every crate; its
//! layout test checks them against the C). The functions it declares are
//! q_shared.c and q_math.c, which are in the q3shared crate.
//!
//! C enums are q3types' `c_uint`, as GCC lays out an enum with no negative
//! enumerator (qboolean, trType_t, connstate_t ...); the module code casts
//! where C's int arithmetic needs an int. The function-like macros and
//! static inline functions are at the end, written by hand.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub use q3types::q_shared_h::*;
// names the including module also has from q3shared: the header's here
pub use q3types::q_shared_h::{Q_COLOR_ESCAPE, PITCH, ROLL, YAW};
pub use q3types::q_shared_h::_flag_status as flagStatus_t;

// ---- the function-like macros and static inline functions ----------------

/// `random()`: rand() & 0x7fff over 0x7fff, in float. `rand` is the
/// including module's: libc's, or bg_lib.c's where the module emulates
/// the QVM (q3cgame)
#[inline]
pub unsafe fn random() -> f32 {
    (super::rand() & 0x7fff) as f32 / (0x7fff as f32)
}

/// `crandom()`: `2.0 * (random() - 0.5)`, in double
#[inline]
pub unsafe fn crandom() -> f64 {
    2.0 * (random() as f64 - 0.5)
}

#[inline(always)]
pub unsafe fn DotProduct(x: *const vec_t, y: *const vec_t) -> vec_t {
    *x * *y + *x.add(1) * *y.add(1) + *x.add(2) * *y.add(2)
}
#[inline(always)]
pub unsafe fn VectorSubtract(a: *const vec_t, b: *const vec_t, c: *mut vec_t) {
    *c = *a - *b;
    *c.add(1) = *a.add(1) - *b.add(1);
    *c.add(2) = *a.add(2) - *b.add(2);
}
#[inline(always)]
pub unsafe fn VectorAdd(a: *const vec_t, b: *const vec_t, c: *mut vec_t) {
    *c = *a + *b;
    *c.add(1) = *a.add(1) + *b.add(1);
    *c.add(2) = *a.add(2) + *b.add(2);
}
#[inline(always)]
pub unsafe fn VectorCopy(a: *const vec_t, b: *mut vec_t) {
    *b = *a;
    *b.add(1) = *a.add(1);
    *b.add(2) = *a.add(2);
}
/// `VectorScale(v, s, o)`: s is whatever type the caller passes; a float
/// here. Callers that pass a double must widen themselves.
#[inline(always)]
pub unsafe fn VectorScale(v: *const vec_t, s: vec_t, o: *mut vec_t) {
    *o = *v * s;
    *o.add(1) = *v.add(1) * s;
    *o.add(2) = *v.add(2) * s;
}
#[inline(always)]
pub unsafe fn VectorMA(v: *const vec_t, s: vec_t, b: *const vec_t, o: *mut vec_t) {
    *o = *v + *b * s;
    *o.add(1) = *v.add(1) + *b.add(1) * s;
    *o.add(2) = *v.add(2) + *b.add(2) * s;
}
#[inline(always)]
pub unsafe fn VectorClear(a: *mut vec_t) {
    *a.add(2) = 0.0;
    *a.add(1) = 0.0;
    *a = 0.0;
}
#[inline(always)]
pub unsafe fn VectorNegate(a: *const vec_t, b: *mut vec_t) {
    *b = -*a;
    *b.add(1) = -*a.add(1);
    *b.add(2) = -*a.add(2);
}
#[inline(always)]
pub unsafe fn VectorSet(v: *mut vec_t, x: vec_t, y: vec_t, z: vec_t) {
    *v = x;
    *v.add(1) = y;
    *v.add(2) = z;
}
/// `SnapVector(v)`: each component through (int), as x86 converts
#[inline(always)]
pub unsafe fn SnapVector(v: *mut vec_t) {
    *v = q3shared::c_ftoi(*v) as vec_t;
    *v.add(1) = q3shared::c_ftoi(*v.add(1)) as vec_t;
    *v.add(2) = q3shared::c_ftoi(*v.add(2)) as vec_t;
}
#[inline(always)]
pub unsafe fn VectorCompare(v1: *const vec_t, v2: *const vec_t) -> c_int {
    if *v1 != *v2 || *v1.add(1) != *v2.add(1) || *v1.add(2) != *v2.add(2) {
        return 0;
    }
    1
}
/// `(vec_t)sqrt(v[0]*v[0] + v[1]*v[1] + v[2]*v[2])`: the sum in float, the
/// root in double
#[inline(always)]
pub unsafe fn VectorLength(v: *const vec_t) -> vec_t {
    ((*v * *v + *v.add(1) * *v.add(1) + *v.add(2) * *v.add(2)) as f64).sqrt() as vec_t
}
#[inline(always)]
pub unsafe fn VectorLengthSquared(v: *const vec_t) -> vec_t {
    *v * *v + *v.add(1) * *v.add(1) + *v.add(2) * *v.add(2)
}
#[inline(always)]
pub unsafe fn Distance(p1: *const vec_t, p2: *const vec_t) -> vec_t {
    let mut v: vec3_t = [0.0; 3];
    VectorSubtract(p2, p1, v.as_mut_ptr());
    VectorLength(v.as_ptr())
}
#[inline(always)]
pub unsafe fn VectorInverse(v: *mut vec_t) {
    *v = -*v;
    *v.add(1) = -*v.add(1);
    *v.add(2) = -*v.add(2);
}
#[inline(always)]
pub unsafe fn CrossProduct(v1: *const vec_t, v2: *const vec_t, cross: *mut vec_t) {
    *cross = *v1.add(1) * *v2.add(2) - *v1.add(2) * *v2.add(1);
    *cross.add(1) = *v1.add(2) * *v2 - *v1 * *v2.add(2);
    *cross.add(2) = *v1 * *v2.add(1) - *v1.add(1) * *v2;
}
/// `ANGLE2SHORT(x)`: `((int)((x)*65536/360) & 65535)`, in float
#[inline(always)]
pub fn ANGLE2SHORT(x: f32) -> c_int {
    q3shared::c_ftoi(x * 65536.0 / 360.0) & 65535
}
/// `SHORT2ANGLE(x)`: `((x)*(360.0/65536))`, in double
#[inline(always)]
pub fn SHORT2ANGLE(x: c_int) -> f64 {
    x as f64 * (360.0 / 65536.0)
}
/// `DEG2RAD(a)`: `(((a) * M_PI) / 180.0F)`, in double
#[inline(always)]
pub fn DEG2RAD(a: f64) -> f64 {
    (a * q3shared::q_math::M_PI) / 180.0
}
/// `RAD2DEG(a)`: `(((a) * 180.0f) / M_PI)`, in double
#[inline(always)]
pub fn RAD2DEG(a: f64) -> f64 {
    (a * 180.0) / q3shared::q_math::M_PI
}
/// `ColorIndex(c)`: `(((c) - '0') & 7)`
#[inline(always)]
pub fn ColorIndex(c: c_int) -> c_int {
    (c - b'0' as c_int) & 7
}

// ---- functions q_shared.h declares that the module including it defines ----

// q3shared calls these by name too: in the module's .so they are its own
// (Com_Printf ...); with feature test-api (the module linked into a test,
// then the engine) the crate's are "<crate>_Com_Printf", and q3shared gets
// whoever else defines Com_Printf (qcommon's).
unsafe extern "C" {
    /// Never returns (the engine longjmps out of the module).
    #[cfg_attr(all(feature = "test-api", module = "q3game"), link_name = "q3game_Com_Error")]
    #[cfg_attr(all(feature = "test-api", module = "q3game_mp"), link_name = "q3game_mp_Com_Error")]
    #[cfg_attr(all(feature = "test-api", module = "q3cgame"), link_name = "q3cgame_Com_Error")]
    #[cfg_attr(all(feature = "test-api", module = "q3cgame_mp"), link_name = "q3cgame_mp_Com_Error")]
    #[cfg_attr(all(feature = "test-api", module = "q3ui"), link_name = "q3ui_Com_Error")]
    #[cfg_attr(all(feature = "test-api", module = "q3ui_mp"), link_name = "q3ui_mp_Com_Error")]
    pub fn Com_Error(level: c_int, error: *const c_char, ...) -> !;
    #[cfg_attr(all(feature = "test-api", module = "q3game"), link_name = "q3game_Com_Printf")]
    #[cfg_attr(all(feature = "test-api", module = "q3game_mp"), link_name = "q3game_mp_Com_Printf")]
    #[cfg_attr(all(feature = "test-api", module = "q3cgame"), link_name = "q3cgame_Com_Printf")]
    #[cfg_attr(all(feature = "test-api", module = "q3cgame_mp"), link_name = "q3cgame_mp_Com_Printf")]
    #[cfg_attr(all(feature = "test-api", module = "q3ui"), link_name = "q3ui_Com_Printf")]
    #[cfg_attr(all(feature = "test-api", module = "q3ui_mp"), link_name = "q3ui_mp_Com_Printf")]
    pub fn Com_Printf(msg: *const c_char, ...);
}
