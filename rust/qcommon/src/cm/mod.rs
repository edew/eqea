//! cm_load.c, cm_patch.c, cm_polylib.c, cm_test.c and cm_trace.c: the
//! collision map. A BSP's planes, nodes, leafs, brushes and patch meshes
//! are loaded into `Vec`s and boxes, capsules and points are traced
//! through them.
//!
//! # The collision map's types and entry points (settled by cm/load.rs)
//!
//! The map is one `clipMap_t` in a `Global`, entered through
//! `load::cm() -> Entered<'static, clipMap_t>` (a guard: never hold one across
//! a call that enters again, and never two `cm()` live at once). The trace
//! counters (`c_traces`, `c_brush_traces`, `c_patch_traces`, `c_pointcontents`,
//! `c_total_patch_blocks`) and the load's checksum live in a second `Global`,
//! `load::cms() -> Entered<'static, CmState>`; a short temporary
//! (`cms().c_traces = ...`) is fine while a `cm()` guard is held.
//! Entry points (`CM_BoxTrace`, `CM_PointContents`...) enter `cm()` once, take
//! `let cm: &mut clipMap_t = &mut *guard;` and pass `cm` DOWN to every helper
//! (`fn foo(cm: &mut clipMap_t, ...)`); helpers never call `cm()` themselves.
//!
//! Pointers between records are indices into the clipMap_t's Vecs:
//! - `cNode_t { plane: c_int (cm.planes), children: [c_int; 2] }`
//! - `cbrushside_t { plane: c_int (cm.planes), surfaceFlags, shaderNum }`
//! - `cbrush_t { shaderNum, contents, bounds, numsides, firstSide: c_int
//!   (cm.brushsides), checkcount }`; its sides are
//!   `cm.brushsides[firstSide..firstSide + numsides]` (`cm.brush_sides(b)`)
//! - `cLeaf_t`, `cmodel_t`, `cArea_t`, `cplane_t` are the plain `sys` types.
//!   `cLeaf_t.firstLeafBrush` indexes `cm.leafbrushes`, whose entries index
//!   `cm.brushes`; `firstLeafSurface` indexes `cm.leafsurfaces`, whose entries
//!   index `cm.surfaces: Vec<Option<cPatch_t>>` (`None` for non-patches).
//! - `cPatch_t { checkcount, surfaceFlags, contents, pc: patchCollide_t }`
//!   (`patchCollide_t` is cm/patch.rs's, owned by it). Loading calls
//!   `patch::CM_GeneratePatchCollide(width: c_int, height: c_int,
//!   points: &[vec3_t]) -> ComResult<patchCollide_t>`.
//! - the box hull's model is `cm.box_model` (its planes, brush and sides are
//!   past the map's own in the Vecs, as in the C); `CM_ClearMap` keeps it.
//!
//! `cmodel_t`, `cLeaf_t` and the other records are `Copy`: the model and
//! leaf of a handle are copied out of the map, not borrowed.
//!
//! Public signatures (all take/return safe types, vectors as `&vec3_t`):
//! - load: `CM_LoadMap(name: &CStr, clientload: c_int) -> ComResult<c_int>`
//!   (the BSP's checksum), `CM_ClearMap()`,
//!   `CM_ClipHandleToModel(handle) -> ComResult<cmodel_t>`,
//!   `CM_InlineModel(i) -> ComResult<c_int>`, `CM_NumInlineModels() -> c_int`,
//!   `CM_EntityString() -> CString`, `CM_LeafCluster/CM_LeafArea(leafnum)
//!   -> ComResult<c_int>`, `CM_TempBoxModel(mins: &vec3_t, maxs: &vec3_t,
//!   capsule: c_int) -> c_int`, `CM_ModelBounds(model) -> ComResult<(vec3_t,
//!   vec3_t)>`.
//!   For callers that hold `cm`: `clip_handle_to_model(cm: &clipMap_t,
//!   handle) -> ComResult<cmodel_t>`, `model_bounds(cm: &clipMap_t, model)
//!   -> ComResult<(vec3_t, vec3_t)>`, `temp_box_model(cm: &mut clipMap_t,
//!   mins, maxs, capsule) -> c_int`.
//! - test: `CM_PointLeafnum(p: &vec3_t) -> c_int`, `CM_BoxLeafnums(mins:
//!   &vec3_t, maxs: &vec3_t, list: &mut [c_int]) -> (count, lastLeaf)`,
//!   `CM_PointContents(p: &vec3_t, model) -> ComResult<c_int>`,
//!   `CM_TransformedPointContents(p, model, origin: &vec3_t, angles: &vec3_t)`,
//!   `CM_ClusterPVS(cluster) -> Vec<byte>` (the cluster's row, clusterBytes
//!   long), `CM_AdjustAreaPortalState(a1, a2, open: c_int) -> ComResult<()>`,
//!   `CM_AreasConnected(a1, a2) -> ComResult<c_int>`,
//!   `CM_WriteAreaBits(buffer: &mut [byte], area) -> c_int`.
//!   For tracing: `test::LeafList { list: &mut [c_int], count, overflowed,
//!   bounds: [vec3_t; 2], lastLeaf }` with `LeafList::new(list, mins, maxs)`,
//!   `test::CM_BoxLeafnums_r(cm: &clipMap_t, ll: &mut LeafList, nodenum)`
//!   (its storeLeafs is CM_StoreLeafs, the only one), and
//!   `test::CM_PointLeafnum_r(cm: &clipMap_t, p: &vec3_t, num) -> c_int`.
//!   (`CM_BoxLeafnums` increments `cm.checkcount`; the `_r` does not.)

//! The structs keep the C layout, from bindgen (cm_local.h, cm_patch.h,
//! cm_polylib.h, qfiles.h), but for clipMap_t, cPatch_t and patchCollide_t,
//! which own their arrays. Every non-static C name, functions and globals,
//! is exported unchanged.
//! The q_math.c functions (VectorNormalize, AngleVectors, BoxOnPlaneSide,
//! ...) are q3shared's.
//!
//! The float arithmetic is the C's, operation for operation: the vector
//! macros are left to right in float; a double constant (0.125, 0.5,
//! 0.1, 0.0001, 0.02) or fabs() makes the C compute in double and round
//! once to float on assignment, and the port does the same in f64 at those
//! places. The engine is built without -ffast-math and x86-64 has no FMA in
//! its baseline, so nothing is fused on either side.
//! The patch collision builder (cm_patch.c's generation, cm_polylib.c) is
//! the exception: it follows 1.32's x87 code, which keeps every
//! intermediate in an 80-bit register (Linux's default control word) and
//! rounds to float only where gcc stores a value to memory. Its windings
//! are clipped from a 65535-unit base winding, so float intermediates
//! there move a corner by thousandths of a unit, enough to turn an edge
//! into a new bevel plane. f64 stands in for the extended registers
//! (`dot_x87`, `normalize_x87`), but for ChopWindingInPlace's split point,
//! which runs on the x87 unit (`polylib::split_x87`). Every patch of the
//! baseq3 and Team Arena maps builds the same planes and facets as 1.32's,
//! bit for bit.
//!
//! The C's quirks are kept:
//! - Handle 254 (CAPSULE_MODEL_HANDLE) only works when the map has more
//!   than 254 submodels (CM_ClipHandleToModel rejects it otherwise), and
//!   then it is a real submodel's bounds that make the capsule.
//! - CM_AddFacetBevels only prints "too many bevels" and goes on writing
//!   past borderPlanes into borderInward (and borderNoAdjust, and the next
//!   facet), all inside the static facets array; here too, through raw
//!   pointers into that array, so it is defined behaviour.
//!
//! Differences, none reachable with a well-formed map:
//! - CM_EdgePlaneNum reads planes[-1] (memory before the static plane
//!   array) when both triangles of a grid cell are degenerate; the C
//!   prints "WARNING: CM_GridPlane unresolvable" first. Here that plane
//!   reads as all zero.
//! - ChopWindingInPlace writes past the winding it allocated before it
//!   reports "points exceeded estimate"; here the error is raised at the
//!   first write that would overflow. Windings are not zone allocations.
//! - Lump offsets, plane, side, vertex and shader numbers are trusted as in
//!   the C (out-of-range ones are wild pointers there and here).
//! - The assert at the end of CM_Trace is compiled out of the engine
//!   (-DNDEBUG) and is not ported.
//! - LittleLong / LittleFloat are no-ops: the port is little-endian only.

#![allow(clippy::missing_safety_doc)] // the C callers' pointers, as in cm_*.c
#![allow(non_upper_case_globals, non_snake_case, non_camel_case_types)]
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

use std::ffi::c_int;

use crate::sys::vec3_t;

pub const MAX_SUBMODELS: c_int = 256;
pub const BOX_MODEL_HANDLE: c_int = 255;
pub const CAPSULE_MODEL_HANDLE: c_int = 254;
/// A double in the C: `(0.125)`.
pub const SURFACE_CLIP_EPSILON: f64 = 0.125;
pub const CONTENTS_BODY: c_int = 0x2000000;

pub use crate::host::DrawPoly;
pub use load::clipMap_t;

pub use q3shared::q_math::{
    AddPointToBounds, AngleVectors, BoxOnPlaneSide, ClearBounds, SetPlaneSignbits, VectorNormalize, VectorNormalize2,
};

// The q_shared.h macros and inline functions, in the C's operation order.

/// DotProduct
#[inline]
pub fn dot(x: &[f32], y: &[f32]) -> f32 {
    x[0] * y[0] + x[1] * y[1] + x[2] * y[2]
}

/// DotProduct as 1.32's x87 code computes it, in extended precision, for
/// the patch collision code (see `patch`): f64 stands in for the 80-bit
/// registers. The products of floats are exact in either.
#[inline]
pub fn dot_x87(x: &[f32], y: &[f32]) -> f64 {
    x[0] as f64 * y[0] as f64 + x[1] as f64 * y[1] as f64 + x[2] as f64 * y[2] as f64
}

/// VectorNormalize (and VectorNormalize2 in place) as 1.32's x87 code
/// computes it: the sum and sqrt in extended precision, the length stored
/// as a float, then its reciprocal and the products in extended precision,
/// each component rounded once.
#[inline]
pub fn normalize_x87(v: &mut [f32]) -> f32 {
    let length = dot_x87(v, v).sqrt() as f32;
    if length != 0.0 {
        let ilength = 1.0 / length as f64;
        for x in &mut v[..3] {
            *x = (*x as f64 * ilength) as f32;
        }
    }
    length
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
    [v1[1] * v2[2] - v1[2] * v2[1], v1[2] * v2[0] - v1[0] * v2[2], v1[0] * v2[1] - v1[1] * v2[0]]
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

/// cm_local.h's cNode_t; `plane` indexes clipMap_t.planes
#[derive(Debug, Default, Copy, Clone)]
pub struct cNode_t {
    pub plane: c_int,
    pub children: [c_int; 2],
}

/// cm_local.h's cbrushside_t; `plane` indexes clipMap_t.planes
#[derive(Debug, Default, Copy, Clone)]
pub struct cbrushside_t {
    pub plane: c_int,
    pub surfaceFlags: c_int,
    pub shaderNum: c_int,
}

/// cm_local.h's cbrush_t; its sides are clipMap_t.brushsides[firstSide..firstSide + numsides]
#[derive(Debug, Default, Copy, Clone)]
pub struct cbrush_t {
    pub shaderNum: c_int,
    pub contents: c_int,
    pub bounds: [vec3_t; 2],
    pub numsides: c_int,
    pub firstSide: c_int,
    pub checkcount: c_int,
}
