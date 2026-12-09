//! cm_polylib.c: convex polygons (windings), for the patch facet checks
//! and the debug drawing. A winding is an int count followed by that many
//! points, allocated from the zone at its exact size, as in the C.

use std::ffi::c_int;
use std::mem::size_of;
use std::ptr::{addr_of_mut, copy_nonoverlapping, null_mut, write_bytes};

use super::*;
use q3shared::c;
use crate::common::{Com_Error, Z_Free, ERR_DROP, ERR_FATAL};
use crate::sys::{vec3_t, vec_t, winding_t};

pub const MAX_POINTS_ON_WINDING: usize = 64;
pub const SIDE_FRONT: c_int = 0;
pub const SIDE_BACK: c_int = 1;
pub const SIDE_ON: c_int = 2;
pub const SIDE_CROSS: c_int = 3;
pub const CLIP_EPSILON: f32 = 0.1;
pub const MAX_MAP_BOUNDS: f32 = 65535.0;
pub const ON_EPSILON: f32 = 0.1;

#[no_mangle]
pub static mut c_active_windings: c_int = 0;
#[no_mangle]
pub static mut c_peak_windings: c_int = 0;
#[no_mangle]
pub static mut c_winding_allocs: c_int = 0;
#[no_mangle]
pub static mut c_winding_points: c_int = 0;

/// w->p[i], keeping the whole allocation's provenance (p is variable-sized).
#[inline]
pub unsafe fn wp(w: *mut winding_t, i: c_int) -> *mut vec3_t {
    (addr_of_mut!((*w).p) as *mut vec3_t).offset(i as isize)
}

#[no_mangle]
pub unsafe extern "C" fn pw(w: *mut winding_t) {
    for i in 0..(*w).numpoints {
        let p = &*wp(w, i);
        printf(
            c!("(%5.1f, %5.1f, %5.1f)\n"),
            p[0] as f64,
            p[1] as f64,
            p[2] as f64,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn AllocWinding(points: c_int) -> *mut winding_t {
    c_winding_allocs = c_winding_allocs.wrapping_add(1);
    c_winding_points = c_winding_points.wrapping_add(points);
    c_active_windings = c_active_windings.wrapping_add(1);
    if c_active_windings > c_peak_windings {
        c_peak_windings = c_active_windings;
    }
    // sizeof(vec_t)*3*points + sizeof(int), in size_t, stored in an int
    let s = (size_of::<vec_t>() * 3)
        .wrapping_mul(points as isize as usize)
        .wrapping_add(size_of::<c_int>()) as c_int;
    let w = Z_Malloc(s) as *mut winding_t;
    write_bytes(w as *mut u8, 0, s as isize as usize);
    w
}

#[no_mangle]
pub unsafe extern "C" fn FreeWinding(w: *mut winding_t) {
    if *(w as *mut u32) == 0xdeaddead {
        Com_Error(ERR_FATAL, c!("FreeWinding: freed a freed winding"));
    }
    *(w as *mut u32) = 0xdeaddead;
    c_active_windings = c_active_windings.wrapping_sub(1);
    Z_Free(w as *mut _);
}

#[no_mangle]
pub unsafe extern "C" fn WindingPlane(w: *mut winding_t, normal: *mut f32, dist: *mut f32) {
    let v1 = sub(&*wp(w, 1), &*wp(w, 0));
    let v2 = sub(&*wp(w, 2), &*wp(w, 0));
    let c = cross(&v2, &v1);
    copy3(&c, std::slice::from_raw_parts_mut(normal, 3));
    VectorNormalize2(normal, normal);
    *dist = dot(&*wp(w, 0), v3(normal));
}

#[no_mangle]
pub unsafe extern "C" fn WindingArea(w: *mut winding_t) -> f32 {
    let mut total = 0f32;
    for i in 2..(*w).numpoints {
        let d1 = sub(&*wp(w, i - 1), &*wp(w, 0));
        let d2 = sub(&*wp(w, i), &*wp(w, 0));
        let c = cross(&d1, &d2);
        total = (total as f64 + 0.5 * length(&c) as f64) as f32;
    }
    total
}

#[no_mangle]
pub unsafe extern "C" fn WindingBounds(w: *mut winding_t, mins: *mut f32, maxs: *mut f32) {
    let mins = std::slice::from_raw_parts_mut(mins, 3);
    let maxs = std::slice::from_raw_parts_mut(maxs, 3);
    mins[0] = MAX_MAP_BOUNDS;
    mins[1] = MAX_MAP_BOUNDS;
    mins[2] = MAX_MAP_BOUNDS;
    maxs[0] = -MAX_MAP_BOUNDS;
    maxs[1] = -MAX_MAP_BOUNDS;
    maxs[2] = -MAX_MAP_BOUNDS;
    for i in 0..(*w).numpoints {
        for j in 0..3 {
            let v = (*wp(w, i))[j];
            if v < mins[j] {
                mins[j] = v;
            }
            if v > maxs[j] {
                maxs[j] = v;
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn BaseWindingForPlane(normal: *mut f32, dist: f32) -> *mut winding_t {
    let normal = v3(normal);
    // find the major axis
    let mut max = -MAX_MAP_BOUNDS;
    let mut x = -1;
    for i in 0..3 {
        let v = normal[i].abs();
        if v > max {
            x = i as c_int;
            max = v;
        }
    }
    if x == -1 {
        Com_Error(ERR_DROP, c!("BaseWindingForPlane: no axis found"));
    }
    let mut vup = [0f32; 3];
    match x {
        0 | 1 => vup[2] = 1.0,
        _ => vup[0] = 1.0,
    }
    let v = dot(&vup, normal);
    vup = ma(&vup, -v, normal);
    VectorNormalize2(vup.as_ptr(), vup.as_mut_ptr());
    let org = scale(normal, dist);
    let mut vright = cross(&vup, normal);
    vup = scale(&vup, MAX_MAP_BOUNDS);
    vright = scale(&vright, MAX_MAP_BOUNDS);

    // project a really big axis aligned box onto the plane
    let w = AllocWinding(4);
    *wp(w, 0) = add(&sub(&org, &vright), &vup);
    *wp(w, 1) = add(&add(&org, &vright), &vup);
    *wp(w, 2) = sub(&add(&org, &vright), &vup);
    *wp(w, 3) = sub(&sub(&org, &vright), &vup);
    (*w).numpoints = 4;
    w
}

#[no_mangle]
pub unsafe extern "C" fn CopyWinding(w: *mut winding_t) -> *mut winding_t {
    let c = AllocWinding((*w).numpoints);
    // offsetof(winding_t, p[w->numpoints])
    let size = (size_of::<c_int>() as isize + 12 * (*w).numpoints as isize) as c_int;
    copy_nonoverlapping(w as *const u8, c as *mut u8, size as isize as usize);
    c
}

/// Appends p to a winding allocated for maxpts points; an overflow is the
/// error the C reports after it has written past the allocation.
#[inline]
unsafe fn push_point(w: *mut winding_t, maxpts: c_int, p: &[f32; 3]) {
    if (*w).numpoints >= maxpts {
        Com_Error(ERR_DROP, c!("ClipWinding: points exceeded estimate"));
    }
    *wp(w, (*w).numpoints) = *p;
    (*w).numpoints += 1;
}

/// The sides and distances of in's points from a plane, the first repeated
/// after the last, and the count on each side.
unsafe fn classify(
    inw: *mut winding_t,
    normal: &[f32; 3],
    dist: f32,
    epsilon: f32,
    dists: &mut [f32; MAX_POINTS_ON_WINDING + 4],
    sides: &mut [c_int; MAX_POINTS_ON_WINDING + 4],
) -> [c_int; 3] {
    let mut counts = [0 as c_int; 3];
    let n = (*inw).numpoints as usize;
    for i in 0..n {
        let mut d = dot(&*wp(inw, i as c_int), normal);
        d -= dist;
        dists[i] = d;
        sides[i] = if d > epsilon {
            SIDE_FRONT
        } else if d < -epsilon {
            SIDE_BACK
        } else {
            SIDE_ON
        };
        counts[sides[i] as usize] += 1;
    }
    sides[n] = sides[0];
    dists[n] = dists[0];
    counts
}

/// The point where the edge from p1 to p2 crosses the plane, avoiding round
/// off error when possible.
#[inline]
fn split_point(p1: &[f32; 3], p2: &[f32; 3], normal: &[f32; 3], dist: f32, d: f32) -> [f32; 3] {
    let mut mid = [0f32; 3];
    for j in 0..3 {
        mid[j] = if normal[j] == 1.0 {
            dist
        } else if normal[j] == -1.0 {
            -dist
        } else {
            p1[j] + d * (p2[j] - p1[j])
        };
    }
    mid
}

#[no_mangle]
pub unsafe extern "C" fn ClipWindingEpsilon(
    inw: *mut winding_t,
    normal: *mut f32,
    dist: f32,
    epsilon: f32,
    front: *mut *mut winding_t,
    back: *mut *mut winding_t,
) {
    let normal = v3(normal);
    let mut dists = [0f32; MAX_POINTS_ON_WINDING + 4];
    let mut sides = [0 as c_int; MAX_POINTS_ON_WINDING + 4];
    let counts = classify(inw, normal, dist, epsilon, &mut dists, &mut sides);

    *front = null_mut();
    *back = null_mut();
    if counts[0] == 0 {
        *back = CopyWinding(inw);
        return;
    }
    if counts[1] == 0 {
        *front = CopyWinding(inw);
        return;
    }

    let n = (*inw).numpoints;
    let maxpts = n + 4; // cant use counts[0]+2 because of fp grouping errors
    let f = AllocWinding(maxpts);
    let b = AllocWinding(maxpts);
    *front = f;
    *back = b;

    for i in 0..n as usize {
        let p1 = *wp(inw, i as c_int);
        if sides[i] == SIDE_ON {
            push_point(f, maxpts, &p1);
            push_point(b, maxpts, &p1);
            continue;
        }
        if sides[i] == SIDE_FRONT {
            push_point(f, maxpts, &p1);
        }
        if sides[i] == SIDE_BACK {
            push_point(b, maxpts, &p1);
        }
        if sides[i + 1] == SIDE_ON || sides[i + 1] == sides[i] {
            continue;
        }
        // generate a split point
        let p2 = *wp(inw, ((i + 1) % n as usize) as c_int);
        let d = dists[i] / (dists[i] - dists[i + 1]);
        let mid = split_point(&p1, &p2, normal, dist, d);
        push_point(f, maxpts, &mid);
        push_point(b, maxpts, &mid);
    }

    if (*f).numpoints > maxpts || (*b).numpoints > maxpts {
        Com_Error(ERR_DROP, c!("ClipWinding: points exceeded estimate"));
    }
    if (*f).numpoints > MAX_POINTS_ON_WINDING as c_int
        || (*b).numpoints > MAX_POINTS_ON_WINDING as c_int
    {
        Com_Error(ERR_DROP, c!("ClipWinding: MAX_POINTS_ON_WINDING"));
    }
}

#[no_mangle]
pub unsafe extern "C" fn ChopWindingInPlace(
    inout: *mut *mut winding_t,
    normal: *mut f32,
    dist: f32,
    epsilon: f32,
) {
    let normal = v3(normal);
    let inw = *inout;
    let mut dists = [0f32; MAX_POINTS_ON_WINDING + 4];
    let mut sides = [0 as c_int; MAX_POINTS_ON_WINDING + 4];
    let counts = classify(inw, normal, dist, epsilon, &mut dists, &mut sides);

    if counts[0] == 0 {
        FreeWinding(inw);
        *inout = null_mut();
        return;
    }
    if counts[1] == 0 {
        return; // inout stays the same
    }

    let n = (*inw).numpoints;
    let maxpts = n + 4; // cant use counts[0]+2 because of fp grouping errors
    let f = AllocWinding(maxpts);

    for i in 0..n as usize {
        let p1 = *wp(inw, i as c_int);
        if sides[i] == SIDE_ON {
            push_point(f, maxpts, &p1);
            continue;
        }
        if sides[i] == SIDE_FRONT {
            push_point(f, maxpts, &p1);
        }
        if sides[i + 1] == SIDE_ON || sides[i + 1] == sides[i] {
            continue;
        }
        // generate a split point
        let p2 = *wp(inw, ((i + 1) % n as usize) as c_int);
        let d = dists[i] / (dists[i] - dists[i + 1]);
        let mid = split_point(&p1, &p2, normal, dist, d);
        push_point(f, maxpts, &mid);
    }

    if (*f).numpoints > maxpts {
        Com_Error(ERR_DROP, c!("ClipWinding: points exceeded estimate"));
    }
    if (*f).numpoints > MAX_POINTS_ON_WINDING as c_int {
        Com_Error(ERR_DROP, c!("ClipWinding: MAX_POINTS_ON_WINDING"));
    }
    FreeWinding(inw);
    *inout = f;
}

#[no_mangle]
pub unsafe extern "C" fn CheckWinding(w: *mut winding_t) {
    let n = (*w).numpoints;
    if n < 3 {
        Com_Error(ERR_DROP, c!("CheckWinding: %i points"), n);
    }
    let area = WindingArea(w);
    if area < 1.0 {
        Com_Error(ERR_DROP, c!("CheckWinding: %f area"), area as f64);
    }
    let mut facenormal = [0f32; 3];
    let mut facedist = 0f32;
    WindingPlane(w, facenormal.as_mut_ptr(), &mut facedist);

    for i in 0..n {
        let p1 = *wp(w, i);
        for j in 0..3 {
            if p1[j] > MAX_MAP_BOUNDS || p1[j] < -MAX_MAP_BOUNDS {
                Com_Error(ERR_DROP, c!("CheckFace: BUGUS_RANGE: %f"), p1[j] as f64);
            }
        }
        let j = if i + 1 == n { 0 } else { i + 1 };

        // check the point is on the face plane
        let d = dot(&p1, &facenormal) - facedist;
        if d < -ON_EPSILON || d > ON_EPSILON {
            Com_Error(ERR_DROP, c!("CheckWinding: point off plane"));
        }

        // check the edge isnt degenerate
        let p2 = *wp(w, j);
        let dir = sub(&p2, &p1);
        if length(&dir) < ON_EPSILON {
            Com_Error(ERR_DROP, c!("CheckWinding: degenerate edge"));
        }
        let mut edgenormal = cross(&facenormal, &dir);
        VectorNormalize2(edgenormal.as_ptr(), edgenormal.as_mut_ptr());
        let mut edgedist = dot(&p1, &edgenormal);
        edgedist += ON_EPSILON;

        // all other points must be on front side
        for j in 0..n {
            if j == i {
                continue;
            }
            let d = dot(&*wp(w, j), &edgenormal);
            if d > edgedist {
                Com_Error(ERR_DROP, c!("CheckWinding: non-convex"));
            }
        }
    }
}
