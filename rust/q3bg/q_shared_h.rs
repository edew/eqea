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
// A C header's vocabulary (numbers the data files and protocol use):
// kept whole, used or not.
#![allow(dead_code)]

use super::*;

pub use q3types::q_shared_h::*;
// names the including module also has from q3shared: the header's here
pub use q3types::q_shared_h::_flag_status as flagStatus_t;
pub use q3types::q_shared_h::{PITCH, Q_COLOR_ESCAPE, ROLL, YAW};

// ---- the function-like macros and static inline functions ----------------

/// `random()`: rand() & 0x7fff over 0x7fff, in float. `rand` is the
/// including module's: libc's, or bg_lib.c's where the module emulates
/// the QVM's
#[inline]
pub unsafe fn random() -> f32 {
    (super::rand() & 0x7fff) as f32 / (0x7fff as f32)
}

/// `crandom()`: `2.0 * (random() - 0.5)`, in float as the QVMs compute
/// it (q3lcc's double is a float; the native C's is a double)
#[inline]
pub unsafe fn crandom() -> f32 {
    2.0 * (random() - 0.5)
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
/// here, as everything is in the QVMs.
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
/// root the sqrt trap's (a double root narrowed: the float root)
#[inline(always)]
pub unsafe fn VectorLength(v: *const vec_t) -> vec_t {
    (*v * *v + *v.add(1) * *v.add(1) + *v.add(2) * *v.add(2)).sqrt()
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
/// `SHORT2ANGLE(x)`: `((x)*(360.0/65536))`, in float as the QVMs compute
/// it (the constant is exact)
#[inline(always)]
pub fn SHORT2ANGLE(x: c_int) -> f32 {
    x as f32 * (360.0 / 65536.0)
}
/// `DEG2RAD(a)`: `(((a) * M_PI) / 180.0F)`, in float as the QVMs compute it
#[inline(always)]
pub fn DEG2RAD(a: f32) -> f32 {
    (a * q3shared::q_math::M_PI as f32) / 180.0
}
/// `RAD2DEG(a)`: `(((a) * 180.0f) / M_PI)`, in float as the QVMs compute it
#[inline(always)]
pub fn RAD2DEG(a: f32) -> f32 {
    (a * 180.0) / q3shared::q_math::M_PI as f32
}
/// `ColorIndex(c)`: `(((c) - '0') & 7)`
#[inline(always)]
pub fn ColorIndex(c: c_int) -> c_int {
    (c - b'0' as c_int) & 7
}

// ---- functions q_shared.h declares that the module including it defines ----

// Com_Error and Com_Printf: each module defines its own (g_main.rs,
// cg_main.rs, ui_atoms.rs) as call-site macros (com_printf! ...), without
// a C symbol, so the modules and the engine link into one executable;
// q3shared's own calls reach the engine's (qcommon's Com_PrintString ...).
