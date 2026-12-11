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
/// including module's: bg_lib.c's, as the QVMs link it (q3bg's bg_lib.rs)
#[inline]
pub fn random() -> f32 {
    (super::rand() & 0x7fff) as f32 / (0x7fff as f32)
}

/// `crandom()`: `2.0 * (random() - 0.5)`, in float as the QVMs compute
/// it (q3lcc's double is a float; the native C's is a double)
#[inline]
pub fn crandom() -> f32 {
    2.0 * (random() - 0.5)
}

// The vector macros on references. A C call whose output aliased an input
// (`VectorMA(v, s, d, v)`) passes a copy of the input: each component is
// computed from the same components it replaces, so the result is the same.
#[inline(always)]
pub fn DotProduct(x: &vec3_t, y: &vec3_t) -> vec_t {
    x[0] * y[0] + x[1] * y[1] + x[2] * y[2]
}
#[inline(always)]
pub fn VectorSubtract(a: &vec3_t, b: &vec3_t, c: &mut vec3_t) {
    c[0] = a[0] - b[0];
    c[1] = a[1] - b[1];
    c[2] = a[2] - b[2];
}
#[inline(always)]
pub fn VectorAdd(a: &vec3_t, b: &vec3_t, c: &mut vec3_t) {
    c[0] = a[0] + b[0];
    c[1] = a[1] + b[1];
    c[2] = a[2] + b[2];
}
#[inline(always)]
pub fn VectorCopy(a: &vec3_t, b: &mut vec3_t) {
    *b = *a;
}
/// `VectorScale(v, s, o)`: s is whatever type the caller passes; a float
/// here, as everything is in the QVMs.
#[inline(always)]
pub fn VectorScale(v: &vec3_t, s: vec_t, o: &mut vec3_t) {
    o[0] = v[0] * s;
    o[1] = v[1] * s;
    o[2] = v[2] * s;
}
#[inline(always)]
pub fn VectorMA(v: &vec3_t, s: vec_t, b: &vec3_t, o: &mut vec3_t) {
    o[0] = v[0] + b[0] * s;
    o[1] = v[1] + b[1] * s;
    o[2] = v[2] + b[2] * s;
}
#[inline(always)]
pub fn VectorClear(a: &mut vec3_t) {
    *a = [0.0; 3];
}
#[inline(always)]
pub fn VectorNegate(a: &vec3_t, b: &mut vec3_t) {
    b[0] = -a[0];
    b[1] = -a[1];
    b[2] = -a[2];
}
#[inline(always)]
pub fn VectorSet(v: &mut vec3_t, x: vec_t, y: vec_t, z: vec_t) {
    v[0] = x;
    v[1] = y;
    v[2] = z;
}
/// `SnapVector(v)`: each component through (int), as x86 converts
#[inline(always)]
pub fn SnapVector(v: &mut vec3_t) {
    v[0] = q3shared::c_ftoi(v[0]) as vec_t;
    v[1] = q3shared::c_ftoi(v[1]) as vec_t;
    v[2] = q3shared::c_ftoi(v[2]) as vec_t;
}
#[inline(always)]
pub fn VectorCompare(v1: &vec3_t, v2: &vec3_t) -> bool {
    !(v1[0] != v2[0] || v1[1] != v2[1] || v1[2] != v2[2])
}
/// `(vec_t)sqrt(v[0]*v[0] + v[1]*v[1] + v[2]*v[2])`: the sum in float, the
/// root the sqrt trap's (a double root narrowed: the float root)
#[inline(always)]
pub fn VectorLength(v: &vec3_t) -> vec_t {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}
#[inline(always)]
pub fn VectorLengthSquared(v: &vec3_t) -> vec_t {
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}
#[inline(always)]
pub fn Distance(p1: &vec3_t, p2: &vec3_t) -> vec_t {
    let mut v: vec3_t = [0.0; 3];
    VectorSubtract(p2, p1, &mut v);
    VectorLength(&v)
}
#[inline(always)]
pub fn VectorInverse(v: &mut vec3_t) {
    v[0] = -v[0];
    v[1] = -v[1];
    v[2] = -v[2];
}
#[inline(always)]
pub fn CrossProduct(v1: &vec3_t, v2: &vec3_t, cross: &mut vec3_t) {
    cross[0] = v1[1] * v2[2] - v1[2] * v2[1];
    cross[1] = v1[2] * v2[0] - v1[0] * v2[2];
    cross[2] = v1[0] * v2[1] - v1[1] * v2[0];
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
// q3shared's own calls reach the engine's through q3shared's Console.
