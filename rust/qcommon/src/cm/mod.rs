//! cm_load.c, cm_patch.c, cm_polylib.c, cm_test.c and cm_trace.c: the
//! collision map. A BSP's planes, nodes, leafs, brushes and patch meshes
//! are loaded onto the hunk and boxes, capsules and points are traced
//! through them.
//!
//! Every struct keeps the C layout, from bindgen (cm_local.h, cm_patch.h,
//! cm_polylib.h, qfiles.h), and every allocation is the same Hunk_Alloc or
//! Z_Malloc call in the same order, so the hunk is laid out as before.
//! Every non-static C name, functions and globals, is exported unchanged.
//! The q_math.c functions the C calls (VectorNormalize, AngleVectors,
//! BoxOnPlaneSide, ...) are still C and are called as before.
//!
//! The float arithmetic is the C's, operation for operation: the vector
//! macros are left to right in float; a double constant (0.125, 0.5,
//! 0.1, 0.0001, 0.02) or fabs() makes the C compute in double and round
//! once to float on assignment, and the port does the same in f64 at those
//! places. The engine is built without -ffast-math and x86-64 has no FMA in
//! its baseline, so nothing is fused on either side.
//!
//! The C's quirks are kept:
//! - A submodel's leaf indexes are allocated on their own and its
//!   firstLeafBrush / firstLeafSurface are pointer differences from
//!   cm.leafbrushes / cm.leafsurfaces, truncated to int.
//! - Handle 254 (CAPSULE_MODEL_HANDLE) only works when the map has more
//!   than 254 submodels (CM_ClipHandleToModel rejects it otherwise), and
//!   then it is a real submodel's bounds that make the capsule.
//! - CM_AddFacetBevels only prints "too many bevels" and goes on writing
//!   past borderPlanes into borderInward (and borderNoAdjust, and the next
//!   facet), all inside the static facets array; here too, through raw
//!   pointers into that array, so it is defined behaviour.
//! - FreeWinding marks a freed winding 0xdeaddead and the next free of it
//!   is an error.
//!
//! Differences, none reachable with a well-formed map:
//! - CM_EdgePlaneNum reads planes[-1] (memory before the static plane
//!   array) when both triangles of a grid cell are degenerate; the C
//!   prints "WARNING: CM_GridPlane unresolvable" first. Here that plane
//!   reads as all zero.
//! - ClipWindingEpsilon and ChopWindingInPlace write past the winding they
//!   allocated before they report "points exceeded estimate"; here the
//!   error is raised at the first write that would overflow.
//! - A visibility lump shorter than its 8-byte header makes the C memcpy
//!   a negative length; here nothing is copied.
//! - Lump offsets, plane, side, vertex and shader numbers are trusted as in
//!   the C (out-of-range ones are wild pointers there and here).
//! - The assert at the end of CM_Trace is compiled out of the engine
//!   (-DNDEBUG) and is not ported.
//! - LittleLong / LittleFloat are no-ops: the port is little-endian only.

#![allow(clippy::missing_safety_doc)] // the C callers' pointers, as in cm_*.c
#![allow(static_mut_refs)]
#![allow(non_upper_case_globals, non_snake_case)]
// the C's own shapes, kept so the port reads against it line for line
// (index loops over vec3_t, late-assigned locals, !(a > b) for NaN,
// x & 31, the clamp of frac in two ifs, pointer ==)
#![allow(
    clippy::needless_range_loop,
    clippy::needless_late_init,
    clippy::neg_cmp_op_on_partial_ord,
    clippy::manual_is_multiple_of,
    clippy::manual_clamp,
    clippy::ptr_eq
)]

pub mod load;
pub mod patch;
pub mod polylib;
pub mod test;
pub mod trace;

use std::ffi::{c_char, c_int, c_void};

use crate::sys::cplane_t;

pub const MAX_SUBMODELS: c_int = 256;
pub const BOX_MODEL_HANDLE: c_int = 255;
pub const CAPSULE_MODEL_HANDLE: c_int = 254;
/// A double in the C: `(0.125)`.
pub const SURFACE_CLIP_EPSILON: f64 = 0.125;
pub const CONTENTS_BODY: c_int = 0x2000000;
/// ha_pref h_high
pub const H_HIGH: c_int = 0;

pub type DrawPoly = Option<unsafe extern "C" fn(color: c_int, num_points: c_int, points: *mut f32)>;

extern "C" {
    // q_math.c
    pub fn VectorNormalize(v: *mut f32) -> f32;
    pub fn VectorNormalize2(v: *const f32, out: *mut f32) -> f32;
    pub fn AngleVectors(angles: *const f32, forward: *mut f32, right: *mut f32, up: *mut f32);
    pub fn BoxOnPlaneSide(emins: *mut f32, emaxs: *mut f32, plane: *mut cplane_t) -> c_int;
    pub fn SetPlaneSignbits(out: *mut cplane_t);
    pub fn ClearBounds(mins: *mut f32, maxs: *mut f32);
    pub fn AddPointToBounds(v: *const f32, mins: *mut f32, maxs: *mut f32);

    // common.c, files.c, be_interface.c
    pub fn Hunk_Alloc(size: c_int, preference: c_int) -> *mut c_void;
    pub fn Z_Malloc(size: c_int) -> *mut c_void;
    pub fn FS_ReadFile(qpath: *const c_char, buffer: *mut *mut c_void) -> c_int;
    pub fn FS_FreeFile(buffer: *mut c_void);
    pub fn BotDrawDebugPolygons(draw_poly: DrawPoly, value: c_int);

    pub fn printf(fmt: *const c_char, ...) -> c_int;
}

// The q_shared.h macros and inline functions, in the C's operation order.

/// DotProduct
#[inline]
pub fn dot(x: &[f32], y: &[f32]) -> f32 {
    x[0] * y[0] + x[1] * y[1] + x[2] * y[2]
}

/// VectorSubtract
#[inline]
pub fn sub(a: &[f32], b: &[f32]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// VectorAdd
#[inline]
pub fn add(a: &[f32], b: &[f32]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// VectorMA(v, s, b, o): o = v + b*s
#[inline]
pub fn ma(v: &[f32], s: f32, b: &[f32]) -> [f32; 3] {
    [v[0] + b[0] * s, v[1] + b[1] * s, v[2] + b[2] * s]
}

/// VectorScale
#[inline]
pub fn scale(v: &[f32], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

/// VectorNegate
#[inline]
pub fn neg(a: &[f32]) -> [f32; 3] {
    [-a[0], -a[1], -a[2]]
}

/// VectorCopy into the first three floats of a longer array
#[inline]
pub fn copy3(src: &[f32], dst: &mut [f32]) {
    dst[0] = src[0];
    dst[1] = src[1];
    dst[2] = src[2];
}

/// VectorLengthSquared
#[inline]
pub fn length_squared(v: &[f32]) -> f32 {
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}

/// VectorLength: the sum in float, sqrt in double
#[inline]
pub fn length(v: &[f32]) -> f32 {
    ((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]) as f64).sqrt() as f32
}

/// CrossProduct
#[inline]
pub fn cross(v1: &[f32], v2: &[f32]) -> [f32; 3] {
    [
        v1[1] * v2[2] - v1[2] * v2[1],
        v1[2] * v2[0] - v1[0] * v2[2],
        v1[0] * v2[1] - v1[1] * v2[0],
    ]
}

/// PlaneTypeForNormal
#[inline]
pub fn plane_type_for_normal(x: &[f32]) -> u8 {
    if x[0] == 1.0 {
        0
    } else if x[1] == 1.0 {
        1
    } else if x[2] == 1.0 {
        2
    } else {
        3
    }
}

/// The three floats at p.
#[inline]
pub unsafe fn v3<'a>(p: *const f32) -> &'a [f32; 3] {
    &*(p as *const [f32; 3])
}
