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
    // as the x87 code: each value is rounded once, where the C stores it
    let v = dot_x87(&vup, normal);
    for i in 0..3 {
        vup[i] = (vup[i] as f64 - v * normal[i] as f64) as f32;
    }
    normalize_x87(&mut vup);
    let org = scale(normal, dist);
    let u = vup.map(f64::from);
    let n = [0, 1, 2].map(|i| normal[i] as f64);
    let vright = [u[1] * n[2] - u[2] * n[1], u[2] * n[0] - u[0] * n[2], u[0] * n[1] - u[1] * n[0]];
    let vright = vright.map(|x| (x * MAX_MAP_BOUNDS as f64) as f32);
    let vup = scale(&vup, MAX_MAP_BOUNDS);
    let corner = |r: f32, u: f32| -> [f32; 3] {
        let mut p = [0f32; 3];
        for i in 0..3 {
            p[i] = ((org[i] as f64 + r as f64 * vright[i] as f64) + u as f64 * vup[i] as f64) as f32;
        }
        p
    };

    let mut w = Winding { n: 4, p: [[0.0; 3]; MAX_POINTS_ON_WINDING] };
    w.p[0] = corner(-1.0, 1.0);
    w.p[1] = corner(1.0, 1.0);
    w.p[2] = corner(1.0, -1.0);
    w.p[3] = corner(-1.0, -1.0);
    Ok(w)
}

/// p1 + d1 / (d1 - d2) * (p2 - p1), as the x87 code computes the split
/// point: in extended precision, each component rounded once to float.
/// Here f64 is not enough: a corner of the 65535-unit base winding clipped
/// to near 0 cancels most of its bits, and 1.32's patch planes come out an
/// ulp away. So it runs on the x87 unit, under the default control word's
/// 64-bit precision, as 1.32's Linux build does.
fn split_x87(d1: f32, d2: f32, p1: &[f32; 3], p2: &[f32; 3]) -> [f32; 3] {
    let mut out = [0f32; 3];
    // SAFETY: reads d1, d2, p1 and p2 and writes out; the x87 stack is left
    // empty
    unsafe {
        std::arch::asm!(
            "fld dword ptr [{d1}]",
            "fsub dword ptr [{d2}]",
            "fdivr dword ptr [{d1}]",
            "fld dword ptr [{p2}]",
            "fsub dword ptr [{p1}]",
            "fmul st(0), st(1)",
            "fadd dword ptr [{p1}]",
            "fstp dword ptr [{o}]",
            "fld dword ptr [{p2} + 4]",
            "fsub dword ptr [{p1} + 4]",
            "fmul st(0), st(1)",
            "fadd dword ptr [{p1} + 4]",
            "fstp dword ptr [{o} + 4]",
            "fld dword ptr [{p2} + 8]",
            "fsub dword ptr [{p1} + 8]",
            "fmul st(0), st(1)",
            "fadd dword ptr [{p1} + 8]",
            "fstp dword ptr [{o} + 8]",
            "fstp st(0)",
            d1 = in(reg) &d1,
            d2 = in(reg) &d2,
            p1 = in(reg) p1.as_ptr(),
            p2 = in(reg) p2.as_ptr(),
            o = in(reg) out.as_mut_ptr(),
            out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
            out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
            options(nostack),
        );
    }
    out
}

/// ChopWindingInPlace: the part of w in front of the plane, or None if
/// nothing is.
pub fn chop_winding(w: &Winding, normal: &[f32], dist: f32, epsilon: f32) -> ComResult<Option<Winding>> {
    let n = w.n;
    let mut dists = [0f32; MAX_POINTS_ON_WINDING + 1];
    let mut sides = [0 as c_int; MAX_POINTS_ON_WINDING + 1];
    let mut counts = [0usize; 3];
    for (i, p) in w.points().iter().enumerate() {
        // the x87 code stores dists[i] as a float, but sorts the point by
        // its extended value
        let d = dot_x87(p, normal) - dist as f64;
        dists[i] = d as f32;
        sides[i] = if d > epsilon as f64 {
            SIDE_FRONT
        } else if d < -epsilon as f64 {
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
        let lerp = split_x87(dists[i], dists[i + 1], &p1, &p2);
        let mut mid = [0f32; 3];
        for j in 0..3 {
            mid[j] = if normal[j] == 1.0 {
                dist
            } else if normal[j] == -1.0 {
                -dist
            } else {
                lerp[j]
            };
        }
        f.push(maxpts, mid)?;
    }
    Ok(Some(f))
}
