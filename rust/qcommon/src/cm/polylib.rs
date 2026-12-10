//! cm_polylib.c: convex polygons (windings), for the patch facet checks
//! and the debug drawing. The C allocates each winding from the zone at its
//! exact size; here a winding is a fixed array on the stack, so nothing is
//! freed (or leaked, where the C forgets to free) and no heap value is held
//! across a Com_Error.

use q3shared::com_err;
use q3shared::error::ComResult;
use std::ffi::c_int;

use super::*;
use crate::common::ERR_DROP;
use q3shared::c;

pub const MAX_POINTS_ON_WINDING: usize = 64;
pub const MAX_MAP_BOUNDS: f32 = 65535.0;

pub const SIDE_FRONT: c_int = 0;
pub const SIDE_BACK: c_int = 1;
pub const SIDE_ON: c_int = 2;

/// A convex polygon of up to MAX_POINTS_ON_WINDING points.
#[derive(Clone, Copy)]
pub struct Winding {
    n: usize,
    p: [[f32; 3]; MAX_POINTS_ON_WINDING],
}

impl Winding {
    pub fn points(&self) -> &[[f32; 3]] {
        &self.p[..self.n]
    }

    pub fn points_mut(&mut self) -> &mut [[f32; 3]] {
        &mut self.p[..self.n]
    }

    /// Appends p to a winding the C allocated for maxpts points; past that,
    /// or past MAX_POINTS_ON_WINDING, it is the error the C reports once it
    /// has finished clipping.
    fn push(&mut self, maxpts: usize, p: [f32; 3]) -> ComResult<()> {
        if self.n >= maxpts {
            return com_err!(ERR_DROP, c!("ClipWinding: points exceeded estimate"));
        }
        if self.n >= MAX_POINTS_ON_WINDING {
            return com_err!(ERR_DROP, c!("ClipWinding: MAX_POINTS_ON_WINDING"));
        }
        self.p[self.n] = p;
        self.n += 1;
        Ok(())
    }
}

/// VectorNormalize2 in place.
fn normalize(v: &mut [f32; 3]) {
    // SAFETY: both pointers are to v's three floats
    unsafe { VectorNormalize2(v.as_ptr(), v.as_mut_ptr()) };
}

/// The winding's (mins, maxs).
pub fn winding_bounds(w: &Winding) -> ([f32; 3], [f32; 3]) {
    let mut mins = [MAX_MAP_BOUNDS; 3];
    let mut maxs = [-MAX_MAP_BOUNDS; 3];
    for p in w.points() {
        for j in 0..3 {
            if p[j] < mins[j] {
                mins[j] = p[j];
            }
            if p[j] > maxs[j] {
                maxs[j] = p[j];
            }
        }
    }
    (mins, maxs)
}

/// A really big axis aligned box projected onto the plane.
pub fn base_winding_for_plane(normal: &[f32], dist: f32) -> ComResult<Winding> {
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
        return com_err!(ERR_DROP, c!("BaseWindingForPlane: no axis found"));
    }
    let mut vup = [0f32; 3];
    match x {
        0 | 1 => vup[2] = 1.0,
        _ => vup[0] = 1.0,
    }
    let v = dot(&vup, normal);
    vup = ma(&vup, -v, normal);
    normalize(&mut vup);
    let org = scale(normal, dist);
    let mut vright = cross(&vup, normal);
    vup = scale(&vup, MAX_MAP_BOUNDS);
    vright = scale(&vright, MAX_MAP_BOUNDS);

    let mut w = Winding { n: 4, p: [[0.0; 3]; MAX_POINTS_ON_WINDING] };
    w.p[0] = add(&sub(&org, &vright), &vup);
    w.p[1] = add(&add(&org, &vright), &vup);
    w.p[2] = sub(&add(&org, &vright), &vup);
    w.p[3] = sub(&sub(&org, &vright), &vup);
    Ok(w)
}

/// ChopWindingInPlace: the part of w in front of the plane, or None if
/// nothing is.
pub fn chop_winding(w: &Winding, normal: &[f32], dist: f32, epsilon: f32) -> ComResult<Option<Winding>> {
    let n = w.n;
    let mut dists = [0f32; MAX_POINTS_ON_WINDING + 1];
    let mut sides = [0 as c_int; MAX_POINTS_ON_WINDING + 1];
    let mut counts = [0usize; 3];
    for (i, p) in w.points().iter().enumerate() {
        let mut d = dot(p, normal);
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

    if counts[0] == 0 {
        return Ok(None);
    }
    if counts[1] == 0 {
        return Ok(Some(*w));
    }

    let maxpts = n + 4; // cant use counts[0]+2 because of fp grouping errors
    let mut f = Winding { n: 0, p: [[0.0; 3]; MAX_POINTS_ON_WINDING] };
    for i in 0..n {
        let p1 = w.p[i];
        if sides[i] == SIDE_ON {
            f.push(maxpts, p1)?;
            continue;
        }
        if sides[i] == SIDE_FRONT {
            f.push(maxpts, p1)?;
        }
        if sides[i + 1] == SIDE_ON || sides[i + 1] == sides[i] {
            continue;
        }
        // generate a split point, avoiding round off error when possible
        let p2 = w.p[(i + 1) % n];
        let d = dists[i] / (dists[i] - dists[i + 1]);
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
        f.push(maxpts, mid)?;
    }
    Ok(Some(f))
}
