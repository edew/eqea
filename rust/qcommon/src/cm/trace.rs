//! cm_trace.c: sweeping boxes, capsules and points through the BSP tree,
//! brushes, patches and the temporary box and capsule models.

use std::ffi::c_int;
use std::ptr::null_mut;

use super::load::{
    c_brush_traces, c_patch_traces, c_traces, cm, cm_noCurves, CM_ClipHandleToModel,
    CM_ModelBounds, CM_TempBoxModel,
};
use super::patch::{CM_PositionTestInPatchCollide, CM_TraceThroughPatchCollide};
use super::test::{CM_BoxLeafnums_r, CM_StoreLeafs};
use super::*;
use crate::sys::{
    cLeaf_t, cPatch_t, cbrush_t, cbrushside_t, cplane_t, leafList_t, sphere_t, traceWork_t,
    trace_t, vec3_t,
};

const RADIUS_EPSILON: f32 = 1.0;
const MAX_POSITION_LEAFS: usize = 1024;

// BASIC MATH

#[no_mangle]
pub unsafe extern "C" fn RotatePoint(point: *mut f32, matrix: *mut vec3_t) {
    let m = std::slice::from_raw_parts(matrix, 3);
    let tvec = *v3(point);
    let point = std::slice::from_raw_parts_mut(point, 3);
    point[0] = dot(&m[0], &tvec);
    point[1] = dot(&m[1], &tvec);
    point[2] = dot(&m[2], &tvec);
}

#[no_mangle]
pub unsafe extern "C" fn TransposeMatrix(matrix: *mut vec3_t, transpose: *mut vec3_t) {
    for i in 0..3 {
        for j in 0..3 {
            (*transpose.add(i))[j] = (*matrix.add(j))[i];
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn CreateRotationMatrix(angles: *const f32, matrix: *mut vec3_t) {
    AngleVectors(
        angles,
        (*matrix.add(0)).as_mut_ptr(),
        (*matrix.add(1)).as_mut_ptr(),
        (*matrix.add(2)).as_mut_ptr(),
    );
    // VectorInverse
    let m1 = &mut *matrix.add(1);
    m1[0] = -m1[0];
    m1[1] = -m1[1];
    m1[2] = -m1[2];
}

#[no_mangle]
pub unsafe extern "C" fn CM_ProjectPointOntoVector(
    point: *mut f32,
    v_start: *mut f32,
    v_dir: *mut f32,
    v_proj: *mut f32,
) {
    let p_vec = sub(v3(point), v3(v_start));
    // project onto the directional vector for this segment
    *(v_proj as *mut vec3_t) = ma(v3(v_start), dot(&p_vec, v3(v_dir)), v3(v_dir));
}

#[no_mangle]
pub unsafe extern "C" fn CM_DistanceFromLineSquared(
    p: *mut f32,
    lp1: *mut f32,
    lp2: *mut f32,
    dir: *mut f32,
) -> f32 {
    let mut proj = [0f32; 3];
    CM_ProjectPointOntoVector(p, lp1, dir, proj.as_mut_ptr());
    let (p, lp1, lp2) = (v3(p), v3(lp1), v3(lp2));
    let mut j = 0;
    while j < 3 {
        if (proj[j] > lp1[j] && proj[j] > lp2[j]) || (proj[j] < lp1[j] && proj[j] < lp2[j]) {
            break;
        }
        j += 1;
    }
    if j < 3 {
        let t = if ((proj[j] - lp1[j]) as f64).abs() < ((proj[j] - lp2[j]) as f64).abs() {
            sub(p, lp1)
        } else {
            sub(p, lp2)
        };
        return length_squared(&t);
    }
    length_squared(&sub(p, &proj))
}

#[no_mangle]
pub unsafe extern "C" fn CM_VectorDistanceSquared(p1: *mut f32, p2: *mut f32) -> f32 {
    length_squared(&sub(v3(p2), v3(p1)))
}

#[no_mangle]
pub extern "C" fn SquareRootFloat(number: f32) -> f32 {
    const F: f32 = 1.5;
    let x = number * 0.5;
    let i = 0x5f3759dfi32.wrapping_sub((number.to_bits() as i32) >> 1);
    let mut y = f32::from_bits(i as u32);
    y = y * (F - (x * y * y));
    y = y * (F - (x * y * y));
    number * y
}

// POSITION TESTING

/// The point of a capsule nearest to a plane: start - offset when the plane
/// faces along the offset, start + offset otherwise.
#[inline]
fn sphere_point(t: f32, p: &[f32; 3], offset: &[f32; 3]) -> [f32; 3] {
    if t > 0.0 {
        sub(p, offset)
    } else {
        add(p, offset)
    }
}

#[no_mangle]
pub unsafe extern "C" fn CM_TestBoxInBrush(tw: *mut traceWork_t, brush: *mut cbrush_t) {
    let tw = &mut *tw;
    if (*brush).numsides == 0 {
        return;
    }

    // special test for axial
    let b = &(*brush).bounds;
    if tw.bounds[0][0] > b[1][0]
        || tw.bounds[0][1] > b[1][1]
        || tw.bounds[0][2] > b[1][2]
        || tw.bounds[1][0] < b[0][0]
        || tw.bounds[1][1] < b[0][1]
        || tw.bounds[1][2] < b[0][2]
    {
        return;
    }

    if tw.sphere.use_ != 0 {
        // the first six planes are the axial planes, so we only
        // need to test the remainder
        for i in 6..(*brush).numsides {
            let side = (*brush).sides.add(i as usize);
            let plane = &*(*side).plane;

            // adjust the plane distance apropriately for radius
            let dist = plane.dist + tw.sphere.radius;
            // find the closest point on the capsule to the plane
            let t = dot(&plane.normal, &tw.sphere.offset);
            let startp = sphere_point(t, &tw.start, &tw.sphere.offset);
            let d1 = dot(&startp, &plane.normal) - dist;
            // if completely in front of face, no intersection
            if d1 > 0.0 {
                return;
            }
        }
    } else {
        // the first six planes are the axial planes, so we only
        // need to test the remainder
        for i in 6..(*brush).numsides {
            let side = (*brush).sides.add(i as usize);
            let plane = &*(*side).plane;

            // adjust the plane distance apropriately for mins/maxs
            let dist = plane.dist - dot(&tw.offsets[plane.signbits as usize], &plane.normal);
            let d1 = dot(&tw.start, &plane.normal) - dist;
            // if completely in front of face, no intersection
            if d1 > 0.0 {
                return;
            }
        }
    }

    // inside this brush
    tw.trace.startsolid = 1;
    tw.trace.allsolid = 1;
    tw.trace.fraction = 0.0;
    tw.trace.contents = (*brush).contents;
}

/// cm.leafbrushes[leaf->firstLeafBrush + k]: a submodel's firstLeafBrush
/// points at its own hunk block.
#[inline]
pub(crate) unsafe fn leaf_brush(leaf: *const cLeaf_t, k: c_int) -> *mut cbrush_t {
    let brushnum = *cm
        .leafbrushes
        .wrapping_offset((*leaf).firstLeafBrush.wrapping_add(k) as isize);
    cm.brushes.offset(brushnum as isize)
}

#[inline]
pub(crate) unsafe fn leaf_patch(leaf: *const cLeaf_t, k: c_int) -> *mut cPatch_t {
    let surfnum = *cm
        .leafsurfaces
        .wrapping_offset((*leaf).firstLeafSurface.wrapping_add(k) as isize);
    *cm.surfaces.offset(surfnum as isize)
}

#[no_mangle]
pub unsafe extern "C" fn CM_TestInLeaf(tw: *mut traceWork_t, leaf: *mut cLeaf_t) {
    // test box position against all brushes in the leaf
    for k in 0..(*leaf).numLeafBrushes {
        let b = leaf_brush(leaf, k);
        if (*b).checkcount == cm.checkcount {
            continue; // already checked this brush in another leaf
        }
        (*b).checkcount = cm.checkcount;

        if (*b).contents & (*tw).contents == 0 {
            continue;
        }

        CM_TestBoxInBrush(tw, b);
        if (*tw).trace.allsolid != 0 {
            return;
        }
    }

    // test against all patches
    if (*cm_noCurves).integer == 0 {
        for k in 0..(*leaf).numLeafSurfaces {
            let patch = leaf_patch(leaf, k);
            if patch.is_null() {
                continue;
            }
            if (*patch).checkcount == cm.checkcount {
                continue; // already checked this brush in another leaf
            }
            (*patch).checkcount = cm.checkcount;

            if (*patch).contents & (*tw).contents == 0 {
                continue;
            }

            if CM_PositionTestInPatchCollide(tw, (*patch).pc) != 0 {
                (*tw).trace.startsolid = 1;
                (*tw).trace.allsolid = 1;
                (*tw).trace.fraction = 0.0;
                (*tw).trace.contents = (*patch).contents;
                return;
            }
        }
    }
}

/// offset = (mins + maxs) * 0.5 (a double multiply) and the bounds about it.
#[inline]
fn symmetric(mins: &[f32; 3], maxs: &[f32; 3]) -> ([f32; 3], [[f32; 3]; 2]) {
    let mut offset = [0f32; 3];
    let mut size = [[0f32; 3]; 2];
    for i in 0..3 {
        offset[i] = ((mins[i] + maxs[i]) as f64 * 0.5) as f32;
        size[0][i] = mins[i] - offset[i];
        size[1][i] = maxs[i] - offset[i];
    }
    (offset, size)
}

/// capsule inside capsule check
#[no_mangle]
pub unsafe extern "C" fn CM_TestCapsuleInCapsule(tw: *mut traceWork_t, model: c_int) {
    let tw = &mut *tw;
    let mut mins = [0f32; 3];
    let mut maxs = [0f32; 3];
    CM_ModelBounds(model, mins.as_mut_ptr(), maxs.as_mut_ptr());

    let mut top = add(&tw.start, &tw.sphere.offset);
    let bottom = sub(&tw.start, &tw.sphere.offset);
    let (offset, symetric_size) = symmetric(&mins, &maxs);
    let halfwidth = symetric_size[1][0];
    let halfheight = symetric_size[1][2];
    let radius = if halfwidth > halfheight {
        halfheight
    } else {
        halfwidth
    };
    let offs = halfheight - radius;

    let r = (tw.sphere.radius + radius) * (tw.sphere.radius + radius);
    // check if any of the spheres overlap
    let mut p1 = offset;
    p1[2] += offs;
    if length_squared(&sub(&p1, &top)) < r {
        tw.trace.startsolid = 1;
        tw.trace.allsolid = 1;
        tw.trace.fraction = 0.0;
    }
    if length_squared(&sub(&p1, &bottom)) < r {
        tw.trace.startsolid = 1;
        tw.trace.allsolid = 1;
        tw.trace.fraction = 0.0;
    }
    let mut p2 = offset;
    p2[2] -= offs;
    if length_squared(&sub(&p2, &top)) < r {
        tw.trace.startsolid = 1;
        tw.trace.allsolid = 1;
        tw.trace.fraction = 0.0;
    }
    if length_squared(&sub(&p2, &bottom)) < r {
        tw.trace.startsolid = 1;
        tw.trace.allsolid = 1;
        tw.trace.fraction = 0.0;
    }
    // if between cylinder up and lower bounds
    if (top[2] >= p1[2] && top[2] <= p2[2]) || (bottom[2] >= p1[2] && bottom[2] <= p2[2]) {
        // 2d coordinates
        top[2] = 0.0;
        p1[2] = 0.0;
        // if the cylinders overlap
        if length_squared(&sub(&top, &p1)) < r {
            tw.trace.startsolid = 1;
            tw.trace.allsolid = 1;
            tw.trace.fraction = 0.0;
        }
    }
}

/// Makes tw a capsule about the model's bounds and the model a box of
/// tw's size, for the bounding box vs. capsule cases.
unsafe fn swap_box_and_capsule(tw: &mut traceWork_t, model: c_int) -> *mut cLeaf_t {
    let mut mins = [0f32; 3];
    let mut maxs = [0f32; 3];
    CM_ModelBounds(model, mins.as_mut_ptr(), maxs.as_mut_ptr());

    // offset for capsule center
    let (offset, size) = symmetric(&mins, &maxs);
    for i in 0..3 {
        tw.start[i] -= offset[i];
        tw.end[i] -= offset[i];
    }

    // replace the bounding box with the capsule
    tw.sphere.use_ = 1;
    tw.sphere.radius = if size[1][0] > size[1][2] {
        size[1][2]
    } else {
        size[1][0]
    };
    tw.sphere.halfheight = size[1][2];
    tw.sphere.offset = [0.0, 0.0, size[1][2] - tw.sphere.radius];

    // replace the capsule with the bounding box
    let h = CM_TempBoxModel(tw.size[0].as_ptr(), tw.size[1].as_ptr(), 0);
    // calculate collision
    let cmod = CM_ClipHandleToModel(h);
    &mut (*cmod).leaf
}

/// bounding box inside capsule check
#[no_mangle]
pub unsafe extern "C" fn CM_TestBoundingBoxInCapsule(tw: *mut traceWork_t, model: c_int) {
    let leaf = swap_box_and_capsule(&mut *tw, model);
    CM_TestInLeaf(tw, leaf);
}

#[no_mangle]
pub unsafe extern "C" fn CM_PositionTest(tw: *mut traceWork_t) {
    let mut leafs = [0 as c_int; MAX_POSITION_LEAFS];
    let mut ll: leafList_t = std::mem::zeroed();

    // identify the leafs we are touching
    ll.bounds[0] = add(&(*tw).start, &(*tw).size[0]);
    ll.bounds[1] = add(&(*tw).start, &(*tw).size[1]);

    for i in 0..3 {
        ll.bounds[0][i] -= 1.0;
        ll.bounds[1][i] += 1.0;
    }

    ll.count = 0;
    ll.maxcount = MAX_POSITION_LEAFS as c_int;
    ll.list = leafs.as_mut_ptr();
    ll.storeLeafs = Some(CM_StoreLeafs);
    ll.lastLeaf = 0;
    ll.overflowed = 0;

    cm.checkcount = cm.checkcount.wrapping_add(1);

    CM_BoxLeafnums_r(&mut ll, 0);

    cm.checkcount = cm.checkcount.wrapping_add(1);

    // test the contents of the leafs
    for i in 0..ll.count as usize {
        CM_TestInLeaf(tw, cm.leafs.offset(leafs[i] as isize));
        if (*tw).trace.allsolid != 0 {
            break;
        }
    }
}

// TRACING

#[no_mangle]
pub unsafe extern "C" fn CM_TraceThroughPatch(tw: *mut traceWork_t, patch: *mut cPatch_t) {
    c_patch_traces = c_patch_traces.wrapping_add(1);

    let old_frac = (*tw).trace.fraction;

    CM_TraceThroughPatchCollide(tw, (*patch).pc);

    if (*tw).trace.fraction < old_frac {
        (*tw).trace.surfaceFlags = (*patch).surfaceFlags;
        (*tw).trace.contents = (*patch).contents;
    }
}

#[no_mangle]
pub unsafe extern "C" fn CM_TraceThroughBrush(tw: *mut traceWork_t, brush: *mut cbrush_t) {
    let tw = &mut *tw;
    let mut enter_frac: f32 = -1.0;
    let mut leave_frac: f32 = 1.0;
    let mut clipplane: *mut cplane_t = null_mut();

    if (*brush).numsides == 0 {
        return;
    }

    c_brush_traces = c_brush_traces.wrapping_add(1);

    let mut getout = false;
    let mut startout = false;

    let mut leadside: *mut cbrushside_t = null_mut();

    // compare the trace against all planes of the brush
    // find the latest time the trace crosses a plane towards the interior
    // and the earliest time the trace crosses a plane towards the exterior
    for i in 0..(*brush).numsides {
        let side = (*brush).sides.add(i as usize);
        let plane = (*side).plane;

        let (d1, d2);
        if tw.sphere.use_ != 0 {
            // adjust the plane distance apropriately for radius
            let dist = (*plane).dist + tw.sphere.radius;

            // find the closest point on the capsule to the plane
            let t = dot(&(*plane).normal, &tw.sphere.offset);
            let (startp, endp) = if t > 0.0 {
                (
                    sub(&tw.start, &tw.sphere.offset),
                    sub(&tw.end, &tw.sphere.offset),
                )
            } else {
                (
                    add(&tw.start, &tw.sphere.offset),
                    add(&tw.end, &tw.sphere.offset),
                )
            };

            d1 = dot(&startp, &(*plane).normal) - dist;
            d2 = dot(&endp, &(*plane).normal) - dist;
        } else {
            // adjust the plane distance apropriately for mins/maxs
            let dist =
                (*plane).dist - dot(&tw.offsets[(*plane).signbits as usize], &(*plane).normal);

            d1 = dot(&tw.start, &(*plane).normal) - dist;
            d2 = dot(&tw.end, &(*plane).normal) - dist;
        }

        if d2 > 0.0 {
            getout = true; // endpoint is not in solid
        }
        if d1 > 0.0 {
            startout = true;
        }

        // if completely in front of face, no intersection with the entire brush
        if d1 > 0.0 && (d2 as f64 >= SURFACE_CLIP_EPSILON || d2 >= d1) {
            return;
        }

        // if it doesn't cross the plane, the plane isn't relevent
        if d1 <= 0.0 && d2 <= 0.0 {
            continue;
        }

        // crosses face
        if d1 > d2 {
            // enter
            let mut f = ((d1 as f64 - SURFACE_CLIP_EPSILON) / (d1 - d2) as f64) as f32;
            if f < 0.0 {
                f = 0.0;
            }
            if f > enter_frac {
                enter_frac = f;
                clipplane = plane;
                leadside = side;
            }
        } else {
            // leave
            let mut f = ((d1 as f64 + SURFACE_CLIP_EPSILON) / (d1 - d2) as f64) as f32;
            if f > 1.0 {
                f = 1.0;
            }
            if f < leave_frac {
                leave_frac = f;
            }
        }
    }

    // all planes have been checked, and the trace was not
    // completely outside the brush
    if !startout {
        // original point was inside brush
        tw.trace.startsolid = 1;
        if !getout {
            tw.trace.allsolid = 1;
            tw.trace.fraction = 0.0;
            tw.trace.contents = (*brush).contents;
        }
        return;
    }

    if enter_frac < leave_frac && enter_frac > -1.0 && enter_frac < tw.trace.fraction {
        if enter_frac < 0.0 {
            enter_frac = 0.0;
        }
        tw.trace.fraction = enter_frac;
        tw.trace.plane = *clipplane;
        tw.trace.surfaceFlags = (*leadside).surfaceFlags;
        tw.trace.contents = (*brush).contents;
    }
}

#[no_mangle]
pub unsafe extern "C" fn CM_TraceThroughLeaf(tw: *mut traceWork_t, leaf: *mut cLeaf_t) {
    // trace line against all brushes in the leaf
    for k in 0..(*leaf).numLeafBrushes {
        let b = leaf_brush(leaf, k);
        if (*b).checkcount == cm.checkcount {
            continue; // already checked this brush in another leaf
        }
        (*b).checkcount = cm.checkcount;

        if (*b).contents & (*tw).contents == 0 {
            continue;
        }

        CM_TraceThroughBrush(tw, b);
        if (*tw).trace.fraction == 0.0 {
            return;
        }
    }

    // trace line against all patches in the leaf
    if (*cm_noCurves).integer == 0 {
        for k in 0..(*leaf).numLeafSurfaces {
            let patch = leaf_patch(leaf, k);
            if patch.is_null() {
                continue;
            }
            if (*patch).checkcount == cm.checkcount {
                continue; // already checked this patch in another leaf
            }
            (*patch).checkcount = cm.checkcount;

            if (*patch).contents & (*tw).contents == 0 {
                continue;
            }

            CM_TraceThroughPatch(tw, patch);
            if (*tw).trace.fraction == 0.0 {
                return;
            }
        }
    }
}

/// get the first intersection of the ray with the sphere
#[no_mangle]
pub unsafe extern "C" fn CM_TraceThroughSphere(
    tw: *mut traceWork_t,
    origin: *mut f32,
    radius: f32,
    start: *mut f32,
    end: *mut f32,
) {
    let tw = &mut *tw;
    let (origin_p, start_p, end_p) = (origin, start, end);
    let (origin, start, end) = (*v3(origin), *v3(start), *v3(end));

    // if inside the sphere
    let mut dir = sub(&start, &origin);
    let mut l1 = length_squared(&dir);
    if l1 < radius * radius {
        tw.trace.fraction = 0.0;
        tw.trace.startsolid = 1;
        // test for allsolid
        dir = sub(&end, &origin);
        l1 = length_squared(&dir);
        if l1 < radius * radius {
            tw.trace.allsolid = 1;
        }
        return;
    }
    dir = sub(&end, &start);
    let length = VectorNormalize(dir.as_mut_ptr());
    l1 = CM_DistanceFromLineSquared(origin_p, start_p, end_p, dir.as_mut_ptr());
    let v1 = sub(&end, &origin);
    let l2 = length_squared(&v1);
    // if no intersection with the sphere and the end point is at least an epsilon away
    let re = radius as f64 + SURFACE_CLIP_EPSILON;
    if l1 >= radius * radius && l2 as f64 > re * re {
        return;
    }
    //
    // | origin - (start + t * dir) | = radius
    // a = dir[0]^2 + dir[1]^2 + dir[2]^2;
    // b = 2 * (dir[0] * (start[0] - origin[0]) + dir[1] * (start[1] - origin[1]) + dir[2] * (start[2] - origin[2]));
    // c = (start[0] - origin[0])^2 + (start[1] - origin[1])^2 + (start[2] - origin[2])^2 - radius^2;
    //
    let v1 = sub(&start, &origin);
    // dir is normalized so a = 1
    let b = 2.0f32 * (dir[0] * v1[0] + dir[1] * v1[1] + dir[2] * v1[2]);
    let c = v1[0] * v1[0] + v1[1] * v1[1] + v1[2] * v1[2]
        - (radius + RADIUS_EPSILON) * (radius + RADIUS_EPSILON);

    let d = b * b - 4.0f32 * c;
    if d > 0.0 {
        let sqrtd = SquareRootFloat(d);
        // = (- b + sqrtd) * 0.5f; // / (2.0f * a);
        let mut fraction = (-b - sqrtd) * 0.5f32;
        if fraction < 0.0 {
            fraction = 0.0;
        } else {
            fraction /= length;
        }
        if fraction < tw.trace.fraction {
            tw.trace.fraction = fraction;
            let dir = sub(&end, &start);
            let mut intersection = ma(&start, fraction, &dir);
            let dir = sub(&intersection, &origin);
            let s = 1.0 / (radius + RADIUS_EPSILON);
            let dir = scale(&dir, s);
            tw.trace.plane.normal = dir;
            intersection = add(&tw.modelOrigin, &intersection);
            tw.trace.plane.dist = dot(&tw.trace.plane.normal, &intersection);
            tw.trace.contents = CONTENTS_BODY;
        }
    }
}

/// get the first intersection of the ray with the cylinder
/// the cylinder extends halfheight above and below the origin
#[no_mangle]
pub unsafe extern "C" fn CM_TraceThroughVerticalCylinder(
    tw: *mut traceWork_t,
    origin: *mut f32,
    radius: f32,
    halfheight: f32,
    start: *mut f32,
    end: *mut f32,
) {
    let tw = &mut *tw;
    let (origin, start, end) = (*v3(origin), *v3(start), *v3(end));

    let mut start2d = [start[0], start[1], 0.0];
    let mut end2d = [end[0], end[1], 0.0];
    let mut org2d = [origin[0], origin[1], 0.0];
    // if between lower and upper cylinder bounds
    if start[2] <= origin[2] + halfheight && start[2] >= origin[2] - halfheight {
        // if inside the cylinder
        let dir = sub(&start2d, &org2d);
        let l1 = length_squared(&dir);
        if l1 < radius * radius {
            tw.trace.fraction = 0.0;
            tw.trace.startsolid = 1;
            let dir = sub(&end2d, &org2d);
            let l1 = length_squared(&dir);
            if l1 < radius * radius {
                tw.trace.allsolid = 1;
            }
            return;
        }
    }
    let mut dir = sub(&end2d, &start2d);
    let length = VectorNormalize(dir.as_mut_ptr());
    let l1 = CM_DistanceFromLineSquared(
        org2d.as_mut_ptr(),
        start2d.as_mut_ptr(),
        end2d.as_mut_ptr(),
        dir.as_mut_ptr(),
    );
    let v1 = sub(&end2d, &org2d);
    let l2 = length_squared(&v1);
    // if no intersection with the cylinder and the end point is at least an epsilon away
    let re = radius as f64 + SURFACE_CLIP_EPSILON;
    if l1 >= radius * radius && l2 as f64 > re * re {
        return;
    }
    //
    // (start[0] - origin[0] - t * dir[0]) ^ 2 + (start[1] - origin[1] - t * dir[1]) ^ 2 = radius ^ 2
    // (v1[0] + t * dir[0]) ^ 2 + (v1[1] + t * dir[1]) ^ 2 = radius ^ 2;
    // v1[0] ^ 2 + 2 * v1[0] * t * dir[0] + (t * dir[0]) ^ 2 +
    //						v1[1] ^ 2 + 2 * v1[1] * t * dir[1] + (t * dir[1]) ^ 2 = radius ^ 2
    // t ^ 2 * (dir[0] ^ 2 + dir[1] ^ 2) + t * (2 * v1[0] * dir[0] + 2 * v1[1] * dir[1]) +
    //						v1[0] ^ 2 + v1[1] ^ 2 - radius ^ 2 = 0
    //
    let v1 = sub(&start, &origin);
    // dir is normalized so we can use a = 1
    let b = 2.0f32 * (v1[0] * dir[0] + v1[1] * dir[1]);
    let c = v1[0] * v1[0] + v1[1] * v1[1] - (radius + RADIUS_EPSILON) * (radius + RADIUS_EPSILON);

    let d = b * b - 4.0f32 * c;
    if d > 0.0 {
        let sqrtd = SquareRootFloat(d);
        let mut fraction = (-b - sqrtd) * 0.5f32;
        if fraction < 0.0 {
            fraction = 0.0;
        } else {
            fraction /= length;
        }
        if fraction < tw.trace.fraction {
            let dir = sub(&end, &start);
            let mut intersection = ma(&start, fraction, &dir);
            // if the intersection is between the cylinder lower and upper bound
            if intersection[2] <= origin[2] + halfheight
                && intersection[2] >= origin[2] - halfheight
            {
                tw.trace.fraction = fraction;
                let mut dir = sub(&intersection, &origin);
                dir[2] = 0.0;
                let s = 1.0 / (radius + RADIUS_EPSILON);
                let dir = scale(&dir, s);
                tw.trace.plane.normal = dir;
                intersection = add(&tw.modelOrigin, &intersection);
                tw.trace.plane.dist = dot(&tw.trace.plane.normal, &intersection);
                tw.trace.contents = CONTENTS_BODY;
            }
        }
    }
}

/// capsule vs. capsule collision (not rotated)
#[no_mangle]
pub unsafe extern "C" fn CM_TraceCapsuleThroughCapsule(tw: *mut traceWork_t, model: c_int) {
    let twr = &mut *tw;
    let mut mins = [0f32; 3];
    let mut maxs = [0f32; 3];
    CM_ModelBounds(model, mins.as_mut_ptr(), maxs.as_mut_ptr());

    // test trace bounds vs. capsule bounds
    if twr.bounds[0][0] > maxs[0] + RADIUS_EPSILON
        || twr.bounds[0][1] > maxs[1] + RADIUS_EPSILON
        || twr.bounds[0][2] > maxs[2] + RADIUS_EPSILON
        || twr.bounds[1][0] < mins[0] - RADIUS_EPSILON
        || twr.bounds[1][1] < mins[1] - RADIUS_EPSILON
        || twr.bounds[1][2] < mins[2] - RADIUS_EPSILON
    {
        return;
    }
    // top origin and bottom origin of each sphere at start and end of trace
    let mut starttop = add(&twr.start, &twr.sphere.offset);
    let mut startbottom = sub(&twr.start, &twr.sphere.offset);
    let mut endtop = add(&twr.end, &twr.sphere.offset);
    let mut endbottom = sub(&twr.end, &twr.sphere.offset);

    // calculate top and bottom of the capsule spheres to collide with
    let (mut offset, symetric_size) = symmetric(&mins, &maxs);
    let halfwidth = symetric_size[1][0];
    let halfheight = symetric_size[1][2];
    let mut radius = if halfwidth > halfheight {
        halfheight
    } else {
        halfwidth
    };
    let offs = halfheight - radius;
    let mut top = offset;
    top[2] += offs;
    let mut bottom = offset;
    bottom[2] -= offs;
    // expand radius of spheres
    radius += twr.sphere.radius;
    // if there is horizontal movement
    if twr.start[0] != twr.end[0] || twr.start[1] != twr.end[1] {
        // height of the expanded cylinder is the height of both cylinders minus the radius of both spheres
        let h = halfheight + twr.sphere.halfheight - radius;
        // if the cylinder has a height
        if h > 0.0 {
            // test for collisions between the cylinders
            let mut s = twr.start;
            let mut e = twr.end;
            CM_TraceThroughVerticalCylinder(
                tw,
                offset.as_mut_ptr(),
                radius,
                h,
                s.as_mut_ptr(),
                e.as_mut_ptr(),
            );
        }
    }
    // test for collision between the spheres
    CM_TraceThroughSphere(
        tw,
        top.as_mut_ptr(),
        radius,
        startbottom.as_mut_ptr(),
        endbottom.as_mut_ptr(),
    );
    CM_TraceThroughSphere(
        tw,
        bottom.as_mut_ptr(),
        radius,
        starttop.as_mut_ptr(),
        endtop.as_mut_ptr(),
    );
}

/// bounding box vs. capsule collision
#[no_mangle]
pub unsafe extern "C" fn CM_TraceBoundingBoxThroughCapsule(tw: *mut traceWork_t, model: c_int) {
    let leaf = swap_box_and_capsule(&mut *tw, model);
    CM_TraceThroughLeaf(tw, leaf);
}

/// Traverse all the contacted leafs from the start to the end position.
/// If the trace is a point, they will be exactly in order, but for larger
/// trace volumes it is possible to hit something in a later leaf with
/// a smaller intercept fraction.
#[no_mangle]
pub unsafe extern "C" fn CM_TraceThroughTree(
    tw: *mut traceWork_t,
    num: c_int,
    p1f: f32,
    p2f: f32,
    p1: *mut f32,
    p2: *mut f32,
) {
    trace_through_tree(tw, num, p1f, p2f, *v3(p1), *v3(p2));
}

unsafe fn trace_through_tree(
    tw: *mut traceWork_t,
    num: c_int,
    p1f: f32,
    p2f: f32,
    p1: [f32; 3],
    p2: [f32; 3],
) {
    if (*tw).trace.fraction <= p1f {
        return; // already hit something nearer
    }

    // if < 0, we are in a leaf node
    if num < 0 {
        CM_TraceThroughLeaf(tw, cm.leafs.offset((-1 - num) as isize));
        return;
    }

    // find the point distances to the seperating plane
    // and the offset for the size of the box
    let node = cm.nodes.add(num as usize);
    let plane = &*(*node).plane;

    // adjust the plane distance apropriately for mins/maxs
    let (t1, t2, offset);
    if plane.type_ < 3 {
        t1 = p1[plane.type_ as usize] - plane.dist;
        t2 = p2[plane.type_ as usize] - plane.dist;
        offset = (*tw).extents[plane.type_ as usize];
    } else {
        t1 = dot(&plane.normal, &p1) - plane.dist;
        t2 = dot(&plane.normal, &p2) - plane.dist;
        offset = if (*tw).isPoint != 0 { 0.0 } else { 2048.0 };
    }

    // see which sides we need to consider
    if t1 >= offset + 1.0 && t2 >= offset + 1.0 {
        trace_through_tree(tw, (*node).children[0], p1f, p2f, p1, p2);
        return;
    }
    if t1 < -offset - 1.0 && t2 < -offset - 1.0 {
        trace_through_tree(tw, (*node).children[1], p1f, p2f, p1, p2);
        return;
    }

    // put the crosspoint SURFACE_CLIP_EPSILON pixels on the near side
    let side;
    let mut frac;
    let mut frac2;
    if t1 < t2 {
        let idist = (1.0 / (t1 - t2) as f64) as f32;
        side = 1;
        frac2 = (((t1 + offset) as f64 + SURFACE_CLIP_EPSILON) * idist as f64) as f32;
        frac = (((t1 - offset) as f64 + SURFACE_CLIP_EPSILON) * idist as f64) as f32;
    } else if t1 > t2 {
        let idist = (1.0 / (t1 - t2) as f64) as f32;
        side = 0;
        frac2 = (((t1 - offset) as f64 - SURFACE_CLIP_EPSILON) * idist as f64) as f32;
        frac = (((t1 + offset) as f64 + SURFACE_CLIP_EPSILON) * idist as f64) as f32;
    } else {
        side = 0;
        frac = 1.0;
        frac2 = 0.0;
    }

    // move up to the node
    if frac < 0.0 {
        frac = 0.0;
    }
    if frac > 1.0 {
        frac = 1.0;
    }

    let midf = p1f + (p2f - p1f) * frac;
    let mid = [
        p1[0] + frac * (p2[0] - p1[0]),
        p1[1] + frac * (p2[1] - p1[1]),
        p1[2] + frac * (p2[2] - p1[2]),
    ];

    trace_through_tree(tw, (*node).children[side], p1f, midf, p1, mid);

    // go past the node
    if frac2 < 0.0 {
        frac2 = 0.0;
    }
    if frac2 > 1.0 {
        frac2 = 1.0;
    }

    let midf = p1f + (p2f - p1f) * frac2;
    let mid = [
        p1[0] + frac2 * (p2[0] - p1[0]),
        p1[1] + frac2 * (p2[1] - p1[1]),
        p1[2] + frac2 * (p2[2] - p1[2]),
    ];

    trace_through_tree(tw, (*node).children[side ^ 1], midf, p2f, mid, p2);
}

#[no_mangle]
pub unsafe extern "C" fn CM_Trace(
    results: *mut trace_t,
    start: *const f32,
    end: *const f32,
    mins: *mut f32,
    maxs: *mut f32,
    model: c_int,
    origin: *const f32,
    brushmask: c_int,
    capsule: c_int,
    sphere: *mut sphere_t,
) {
    let cmod = CM_ClipHandleToModel(model);

    cm.checkcount = cm.checkcount.wrapping_add(1); // for multi-check avoidance

    c_traces = c_traces.wrapping_add(1); // for statistics, may be zeroed

    // fill in a default trace
    let mut tw: traceWork_t = std::mem::zeroed();
    tw.trace.fraction = 1.0; // assume it goes the entire distance until shown otherwise
    tw.modelOrigin = *v3(origin);

    if cm.numNodes == 0 {
        *results = tw.trace;
        return; // map not loaded, shouldn't happen
    }

    // allow NULL to be passed in for 0,0,0
    let origin3 = [0f32; 3];
    let mins = if mins.is_null() { origin3 } else { *v3(mins) };
    let maxs = if maxs.is_null() { origin3 } else { *v3(maxs) };
    let (start, end) = (*v3(start), *v3(end));

    // set basic parms
    tw.contents = brushmask;

    // adjust so that mins and maxs are always symetric, which
    // avoids some complications with plane expanding of rotated
    // bmodels
    let (offset, size) = symmetric(&mins, &maxs);
    tw.size = size;
    for i in 0..3 {
        tw.start[i] = start[i] + offset[i];
        tw.end[i] = end[i] + offset[i];
    }

    // if a sphere is already specified
    if !sphere.is_null() {
        tw.sphere = *sphere;
    } else {
        tw.sphere.use_ = capsule as u32;
        tw.sphere.radius = if tw.size[1][0] > tw.size[1][2] {
            tw.size[1][2]
        } else {
            tw.size[1][0]
        };
        tw.sphere.halfheight = tw.size[1][2];
        tw.sphere.offset = [0.0, 0.0, tw.size[1][2] - tw.sphere.radius];
    }

    tw.maxOffset = tw.size[1][0] + tw.size[1][1] + tw.size[1][2];

    // tw.offsets[signbits] = vector to apropriate corner from origin
    for (k, o) in tw.offsets.iter_mut().enumerate() {
        *o = [
            tw.size[k & 1][0],
            tw.size[(k >> 1) & 1][1],
            tw.size[(k >> 2) & 1][2],
        ];
    }

    //
    // calculate bounds
    //
    if tw.sphere.use_ != 0 {
        for i in 0..3 {
            let off = (tw.sphere.offset[i] as f64).abs();
            let r = tw.sphere.radius as f64;
            if tw.start[i] < tw.end[i] {
                tw.bounds[0][i] = (tw.start[i] as f64 - off - r) as f32;
                tw.bounds[1][i] = (tw.end[i] as f64 + off + r) as f32;
            } else {
                tw.bounds[0][i] = (tw.end[i] as f64 - off - r) as f32;
                tw.bounds[1][i] = (tw.start[i] as f64 + off + r) as f32;
            }
        }
    } else {
        for i in 0..3 {
            if tw.start[i] < tw.end[i] {
                tw.bounds[0][i] = tw.start[i] + tw.size[0][i];
                tw.bounds[1][i] = tw.end[i] + tw.size[1][i];
            } else {
                tw.bounds[0][i] = tw.end[i] + tw.size[0][i];
                tw.bounds[1][i] = tw.start[i] + tw.size[1][i];
            }
        }
    }

    //
    // check for position test special case
    //
    if start[0] == end[0] && start[1] == end[1] && start[2] == end[2] {
        if model != 0 {
            if model == CAPSULE_MODEL_HANDLE {
                if tw.sphere.use_ != 0 {
                    CM_TestCapsuleInCapsule(&mut tw, model);
                } else {
                    CM_TestBoundingBoxInCapsule(&mut tw, model);
                }
            } else {
                CM_TestInLeaf(&mut tw, &mut (*cmod).leaf);
            }
        } else {
            CM_PositionTest(&mut tw);
        }
    } else {
        //
        // check for point special case
        //
        if tw.size[0][0] == 0.0 && tw.size[0][1] == 0.0 && tw.size[0][2] == 0.0 {
            tw.isPoint = 1;
            tw.extents = [0.0; 3];
        } else {
            tw.isPoint = 0;
            tw.extents = tw.size[1];
        }

        //
        // general sweeping through world
        //
        if model != 0 {
            if model == CAPSULE_MODEL_HANDLE {
                if tw.sphere.use_ != 0 {
                    CM_TraceCapsuleThroughCapsule(&mut tw, model);
                } else {
                    CM_TraceBoundingBoxThroughCapsule(&mut tw, model);
                }
            } else {
                CM_TraceThroughLeaf(&mut tw, &mut (*cmod).leaf);
            }
        } else {
            let (s, e) = (tw.start, tw.end);
            trace_through_tree(&mut tw, 0, 0.0, 1.0, s, e);
        }
    }

    // generate endpos from the original, unmodified start/end
    if tw.trace.fraction == 1.0 {
        tw.trace.endpos = end;
    } else {
        for i in 0..3 {
            tw.trace.endpos[i] = start[i] + tw.trace.fraction * (end[i] - start[i]);
        }
    }

    *results = tw.trace;
}

#[no_mangle]
pub unsafe extern "C" fn CM_BoxTrace(
    results: *mut trace_t,
    start: *const f32,
    end: *const f32,
    mins: *mut f32,
    maxs: *mut f32,
    model: c_int,
    brushmask: c_int,
    capsule: c_int,
) {
    let origin = [0f32; 3];
    CM_Trace(
        results,
        start,
        end,
        mins,
        maxs,
        model,
        origin.as_ptr(),
        brushmask,
        capsule,
        null_mut(),
    );
}

/// Handles offseting and rotation of the end points for moving and
/// rotating entities.
#[no_mangle]
pub unsafe extern "C" fn CM_TransformedBoxTrace(
    results: *mut trace_t,
    start: *const f32,
    end: *const f32,
    mins: *mut f32,
    maxs: *mut f32,
    model: c_int,
    brushmask: c_int,
    origin: *const f32,
    angles: *const f32,
    capsule: c_int,
) {
    // allow NULL to be passed in for 0,0,0
    let origin3 = [0f32; 3];
    let mins = if mins.is_null() { origin3 } else { *v3(mins) };
    let maxs = if maxs.is_null() { origin3 } else { *v3(maxs) };
    let (start, end, org, a) = (*v3(start), *v3(end), *v3(origin), *v3(angles));

    // adjust so that mins and maxs are always symetric, which
    // avoids some complications with plane expanding of rotated
    // bmodels
    let (offset, mut symetric_size) = symmetric(&mins, &maxs);
    let mut start_l = [0f32; 3];
    let mut end_l = [0f32; 3];
    for i in 0..3 {
        start_l[i] = start[i] + offset[i];
        end_l[i] = end[i] + offset[i];
    }

    // subtract origin offset
    start_l = sub(&start_l, &org);
    end_l = sub(&end_l, &org);

    // rotate start and end into the models frame of reference
    let rotated = model != BOX_MODEL_HANDLE && (a[0] != 0.0 || a[1] != 0.0 || a[2] != 0.0);

    let halfwidth = symetric_size[1][0];
    let halfheight = symetric_size[1][2];

    let mut sphere: sphere_t = std::mem::zeroed();
    sphere.use_ = capsule as u32;
    sphere.radius = if halfwidth > halfheight {
        halfheight
    } else {
        halfwidth
    };
    sphere.halfheight = halfheight;
    let t = halfheight - sphere.radius;

    let mut matrix = [[0f32; 3]; 3];
    if rotated {
        // rotation on trace line (start-end) instead of rotating the bmodel
        // NOTE: This is still incorrect for bounding boxes because the actual bounding
        //		 box that is swept through the model is not rotated. We cannot rotate
        //		 the bounding box or the bmodel because that would make all the brush
        //		 bevels invalid.
        //		 However this is correct for capsules since a capsule itself is rotated too.
        CreateRotationMatrix(angles, matrix.as_mut_ptr());
        RotatePoint(start_l.as_mut_ptr(), matrix.as_mut_ptr());
        RotatePoint(end_l.as_mut_ptr(), matrix.as_mut_ptr());
        // rotated sphere offset for capsule
        sphere.offset[0] = matrix[0][2] * t;
        sphere.offset[1] = -matrix[1][2] * t;
        sphere.offset[2] = matrix[2][2] * t;
    } else {
        sphere.offset = [0.0, 0.0, t];
    }

    // sweep the box through the model
    let mut trace: trace_t = std::mem::zeroed();
    let (s0, s1) = symetric_size.split_at_mut(1);
    CM_Trace(
        &mut trace,
        start_l.as_ptr(),
        end_l.as_ptr(),
        s0[0].as_mut_ptr(),
        s1[0].as_mut_ptr(),
        model,
        origin,
        brushmask,
        capsule,
        &mut sphere,
    );

    // if the bmodel was rotated and there was a collision
    if rotated && trace.fraction != 1.0 {
        // rotation of bmodel collision plane
        let mut transpose = [[0f32; 3]; 3];
        TransposeMatrix(matrix.as_mut_ptr(), transpose.as_mut_ptr());
        RotatePoint(trace.plane.normal.as_mut_ptr(), transpose.as_mut_ptr());
    }

    // re-calculate the end position of the trace because the trace.endpos
    // calculated by CM_Trace could be rotated and have an offset
    trace.endpos[0] = start[0] + trace.fraction * (end[0] - start[0]);
    trace.endpos[1] = start[1] + trace.fraction * (end[1] - start[1]);
    trace.endpos[2] = start[2] + trace.fraction * (end[2] - start[2]);

    *results = trace;
}
