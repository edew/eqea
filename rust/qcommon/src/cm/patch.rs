//! cm_patch.c: collision for curved surfaces. A patch mesh is subdivided
//! into a grid flat enough for collision, each grid cell becomes one or two
//! facets (a surface plane bounded by border planes plus axial and edge
//! bevels), and traces clip against those as against brushes.
//!
//! The generation state (the plane and facet arrays, the grid, the grid's
//! planes) is static, as in the C (the grid and grid planes are stack
//! arrays there; nothing reads a cell the current patch has not written).

use q3shared::global::Global;
use super::load::cms;
use q3shared::cvar::{CvarCell, CvarRef};
use std::ffi::c_int;
use std::mem::size_of;
use std::ptr::{addr_of_mut, copy_nonoverlapping, null, write_bytes};

use super::load::cm_playerCurveClip;
use super::polylib::*;
use super::*;
use q3shared::c;
use crate::cvar::Cvar_Get;
use crate::common::{ERR_DROP, ERR_FATAL};
use crate::sys::{
    cGrid_t, facet_t, patchCollide_s, patchCollide_t, patchPlane_t, traceWork_t, vec3_t,
    winding_t,
};

const MAX_FACETS: c_int = 1024;
const MAX_PATCH_PLANES: c_int = 2048;
const MAX_GRID_SIZE: c_int = 129;
const MAX_BORDERS: c_int = 4 + 6 + 16;

/// An int in the C, compared with a float.
const SUBDIVIDE_DISTANCE: f32 = 16.0;
/// Doubles in the C.
const PLANE_TRI_EPSILON: f64 = 0.1;
const WRAP_POINT_EPSILON: f64 = 0.1;
const POINT_EPSILON: f64 = 0.1;
const NORMAL_EPSILON: f64 = 0.0001;
const DIST_EPSILON: f64 = 0.02;

const EN_TOP: usize = 0;
const EN_RIGHT: usize = 1;
const EN_BOTTOM: usize = 2;
const EN_LEFT: usize = 3;

/// cm_patch.c's working state: the planes and facets of the patch being
/// built, its grid, the per-plane arrays of a point trace, and what
/// CM_DrawDebugSurface shows.
struct PatchState {
    num_planes: c_int,
    planes: [patchPlane_t; MAX_PATCH_PLANES as usize],
    num_facets: c_int,
    // maybe MAX_FACETS ??
    facets: [facet_t; MAX_PATCH_PLANES as usize],
    grid_planes: GridPlanes,
    grid: cGrid_t,
    /// CM_TracePointThroughPatchCollide's per-plane arrays, stack arrays
    /// in the C; only the entries of the current patch's planes are read
    front_facing: [bool; MAX_PATCH_PLANES as usize],
    intersection: [f32; MAX_PATCH_PLANES as usize],
    debug_patch_collide: *const patchCollide_t,
    debug_facet: *const facet_t,
    debug_block: bool,
    debug_block_points: [vec3_t; 4],
}

type GridPlanes = [[[c_int; 2]; MAX_GRID_SIZE as usize]; MAX_GRID_SIZE as usize];

static PATCH: Global<PatchState> = Global::new(PatchState {
    num_planes: 0,
    planes: [patchPlane_t { plane: [0.0; 4], signbits: 0 }; MAX_PATCH_PLANES as usize],
    num_facets: 0,
    // SAFETY: C structs of ints and floats
    facets: unsafe { std::mem::zeroed() },
    grid_planes: [[[0; 2]; MAX_GRID_SIZE as usize]; MAX_GRID_SIZE as usize],
    grid: unsafe { std::mem::zeroed() },
    front_facing: [false; MAX_PATCH_PLANES as usize],
    intersection: [0.0; MAX_PATCH_PLANES as usize],
    debug_patch_collide: null(),
    debug_facet: null(),
    debug_block: false,
    debug_block_points: [[0.0; 3]; 4],
});

/// The state. Patch building and tracing call nothing that comes back
/// here (Com_Error longjmps out), so the borrows, which the C's statics
/// were, never meet a second entry.
#[inline(always)]
fn ps() -> &'static mut PatchState {
    // SAFETY: see above
    unsafe { PATCH.get() }
}

static CV_TRACE_POINT: CvarCell = CvarCell::new();
static CV_TRACE: CvarCell = CvarCell::new();
static CV_DEBUG_SIZE: CvarCell = CvarCell::new();
static CV_DEBUG_SURFACE: CvarCell = CvarCell::new();

// The border arrays of a facet as the C indexes them: past 26 entries the
// borderPlanes index runs on into borderInward, and so on, inside the
// static facets array.
#[inline]
unsafe fn border_planes(f: *mut facet_t) -> *mut c_int {
    addr_of_mut!((*f).borderPlanes) as *mut c_int
}
#[inline]
unsafe fn border_inward(f: *mut facet_t) -> *mut c_int {
    addr_of_mut!((*f).borderInward) as *mut c_int
}
#[inline]
unsafe fn border_no_adjust(f: *mut facet_t) -> *mut c_int {
    addr_of_mut!((*f).borderNoAdjust) as *mut c_int
}

#[inline]
unsafe fn plane_of(p: c_int) -> *mut patchPlane_t {
    ps().planes.as_mut_ptr().add(p as usize)
}

/// planes[p].plane for CM_EdgePlaneNum, where p is -1 when CM_GridPlane
/// fails: the C reads before the array, here a zero plane.
#[inline]
unsafe fn edge_up_plane(p: c_int) -> [f32; 4] {
    if p < 0 {
        [0.0; 4]
    } else {
        ps().planes[p as usize].plane
    }
}

pub unsafe fn CM_ClearLevelPatches() {
    ps().debug_patch_collide = null();
    ps().debug_facet = null();
}

fn signbits_for_normal(normal: &[f32]) -> c_int {
    let mut bits = 0;
    for j in 0..3 {
        if normal[j] < 0.0 {
            bits |= 1 << j;
        }
    }
    bits
}

/// Returns false if the triangle is degenrate.
/// The normal will point out of the clock for clockwise ordered points.
unsafe fn plane_from_points(plane: &mut [f32; 4], a: &[f32], b: &[f32], c: &[f32]) -> bool {
    let d1 = sub(b, a);
    let d2 = sub(c, a);
    copy3(&cross(&d2, &d1), plane);
    if VectorNormalize(plane.as_mut_ptr()) == 0.0 {
        return false;
    }
    plane[3] = dot(a, plane);
    true
}

// GRID SUBDIVISION

/// Returns true if the given quadratic curve is not flat enough for our
/// collision detection purposes.
fn needs_subdivision(a: &[f32; 3], b: &[f32; 3], c: &[f32; 3]) -> bool {
    let mut cmid = [0f32; 3];
    let mut lmid = [0f32; 3];
    // calculate the linear midpoint
    for i in 0..3 {
        lmid[i] = (0.5 * (a[i] + c[i]) as f64) as f32;
    }
    // calculate the exact curve midpoint
    for i in 0..3 {
        cmid[i] = (0.5 * (0.5 * (a[i] + b[i]) as f64 + 0.5 * (b[i] + c[i]) as f64)) as f32;
    }
    // see if the curve is far enough away from the linear mid
    let delta = sub(&cmid, &lmid);
    let dist = length(&delta);
    dist >= SUBDIVIDE_DISTANCE
}

/// a, b, and c are control points.
/// the subdivided sequence will be: a, out1, out2, out3, c
fn subdivide(a: &[f32; 3], b: &[f32; 3], c: &[f32; 3]) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let mut out1 = [0f32; 3];
    let mut out2 = [0f32; 3];
    let mut out3 = [0f32; 3];
    for i in 0..3 {
        out1[i] = (0.5 * (a[i] + b[i]) as f64) as f32;
        out3[i] = (0.5 * (b[i] + c[i]) as f64) as f32;
        out2[i] = (0.5 * (out1[i] + out3[i]) as f64) as f32;
    }
    (out1, out2, out3)
}

/// Swaps the rows and columns in place.
fn transpose_grid(grid: &mut cGrid_t) {
    let (w, h) = (grid.width as usize, grid.height as usize);
    if w > h {
        for i in 0..h {
            for j in i + 1..w {
                if j < h {
                    // swap the value
                    let temp = grid.points[i][j];
                    grid.points[i][j] = grid.points[j][i];
                    grid.points[j][i] = temp;
                } else {
                    // just copy
                    grid.points[i][j] = grid.points[j][i];
                }
            }
        }
    } else {
        for i in 0..w {
            for j in i + 1..h {
                if j < w {
                    // swap the value
                    let temp = grid.points[j][i];
                    grid.points[j][i] = grid.points[i][j];
                    grid.points[i][j] = temp;
                } else {
                    // just copy
                    grid.points[j][i] = grid.points[i][j];
                }
            }
        }
    }

    std::mem::swap(&mut grid.width, &mut grid.height);
    std::mem::swap(&mut grid.wrapWidth, &mut grid.wrapHeight);
}

/// If the left and right columns are exactly equal, set grid->wrapWidth qtrue.
fn set_grid_wrap_width(grid: &mut cGrid_t) {
    let w = grid.width as usize;
    let mut i = 0;
    while i < grid.height as usize {
        let mut j = 0;
        while j < 3 {
            let d = grid.points[0][i][j] - grid.points[w - 1][i][j];
            if (d as f64) < -WRAP_POINT_EPSILON || d as f64 > WRAP_POINT_EPSILON {
                break;
            }
            j += 1;
        }
        if j != 3 {
            break;
        }
        i += 1;
    }
    grid.wrapWidth = (i == grid.height as usize) as u32;
}

/// Adds columns as necessary to the grid until all the aproximating points
/// are within SUBDIVIDE_DISTANCE from the true curve.
fn subdivide_grid_columns(grid: &mut cGrid_t) {
    let mut i = 0usize;
    while (i as c_int) < grid.width - 2 {
        // grid->points[i][x] is an interpolating control point
        // grid->points[i+1][x] is an aproximating control point
        // grid->points[i+2][x] is an interpolating control point

        //
        // first see if we can collapse the aproximating collumn away
        //
        let h = grid.height as usize;
        let mut j = 0;
        while j < h {
            if needs_subdivision(
                &grid.points[i][j],
                &grid.points[i + 1][j],
                &grid.points[i + 2][j],
            ) {
                break;
            }
            j += 1;
        }
        if j == h {
            // all of the points were close enough to the linear midpoints
            // that we can collapse the entire column away
            for j in 0..h {
                // remove the column
                for k in i + 2..grid.width as usize {
                    grid.points[k - 1][j] = grid.points[k][j];
                }
            }

            grid.width -= 1;

            // go to the next curve segment
            i += 1;
            continue;
        }

        //
        // we need to subdivide the curve
        //
        for j in 0..h {
            let prev = grid.points[i][j];
            let mid = grid.points[i + 1][j];
            let next = grid.points[i + 2][j];

            // make room for two additional columns in the grid
            // columns i+1 will be replaced, column i+2 will become i+4
            // i+1, i+2, and i+3 will be generated
            let mut k = grid.width as usize - 1;
            while k > i + 1 {
                grid.points[k + 2][j] = grid.points[k][j];
                k -= 1;
            }

            // generate the subdivided points
            let (o1, o2, o3) = subdivide(&prev, &mid, &next);
            grid.points[i + 1][j] = o1;
            grid.points[i + 2][j] = o2;
            grid.points[i + 3][j] = o3;
        }

        grid.width += 2;

        // the new aproximating point at i+1 may need to be removed
        // or subdivided farther, so don't advance i
    }
}

fn compare_points(a: &[f32; 3], b: &[f32; 3]) -> bool {
    for k in 0..3 {
        let d = a[k] - b[k];
        if (d as f64) < -POINT_EPSILON || d as f64 > POINT_EPSILON {
            return false;
        }
    }
    true
}

/// If there are any identical columns, remove them.
fn remove_degenerate_columns(grid: &mut cGrid_t) {
    let mut i: c_int = 0;
    while i < grid.width - 1 {
        let iu = i as usize;
        let h = grid.height as usize;
        let mut j = 0;
        while j < h {
            if !compare_points(&grid.points[iu][j], &grid.points[iu + 1][j]) {
                break;
            }
            j += 1;
        }

        if j != h {
            i += 1;
            continue; // not degenerate
        }

        for j in 0..h {
            // remove the column
            for k in iu + 2..grid.width as usize {
                grid.points[k - 1][j] = grid.points[k][j];
            }
        }
        grid.width -= 1;

        // check against the next column
        // (i-- then the loop's i++)
    }
}

// PATCH COLLIDE GENERATION

pub unsafe fn CM_PlaneEqual(
    p: *mut patchPlane_t,
    plane: *mut f32,
    flipped: *mut c_int,
) -> c_int {
    let pp = &(*p).plane;
    let plane = std::slice::from_raw_parts(plane, 4);
    let near = |a: f32, b: f32, eps: f64| ((a - b) as f64).abs() < eps;

    if near(pp[0], plane[0], NORMAL_EPSILON)
        && near(pp[1], plane[1], NORMAL_EPSILON)
        && near(pp[2], plane[2], NORMAL_EPSILON)
        && near(pp[3], plane[3], DIST_EPSILON)
    {
        *flipped = 0;
        return 1;
    }

    let n = neg(plane);
    let invplane = [n[0], n[1], n[2], -plane[3]];

    if near(pp[0], invplane[0], NORMAL_EPSILON)
        && near(pp[1], invplane[1], NORMAL_EPSILON)
        && near(pp[2], invplane[2], NORMAL_EPSILON)
        && near(pp[3], invplane[3], DIST_EPSILON)
    {
        *flipped = 1;
        return 1;
    }

    0
}

pub unsafe fn CM_SnapVector(normal: *mut f32) {
    let normal = std::slice::from_raw_parts_mut(normal, 3);
    for i in 0..3 {
        if (((normal[i] - 1.0) as f64).abs()) < NORMAL_EPSILON {
            normal[0] = 0.0;
            normal[1] = 0.0;
            normal[2] = 0.0;
            normal[i] = 1.0;
            break;
        }
        if (((normal[i] - -1.0) as f64).abs()) < NORMAL_EPSILON {
            normal[0] = 0.0;
            normal[1] = 0.0;
            normal[2] = 0.0;
            normal[i] = -1.0;
            break;
        }
    }
}

unsafe fn add_plane(plane: &[f32]) -> c_int {
    if ps().num_planes == MAX_PATCH_PLANES {
        com_error!(ERR_DROP, c!("MAX_PATCH_PLANES"));
    }
    let p = &mut ps().planes[ps().num_planes as usize];
    p.plane.copy_from_slice(&plane[..4]);
    p.signbits = signbits_for_normal(plane);
    ps().num_planes += 1;
    ps().num_planes - 1
}

pub unsafe fn CM_FindPlane2(plane: *mut f32, flipped: *mut c_int) -> c_int {
    // see if the points are close enough to an existing plane
    for i in 0..ps().num_planes {
        if CM_PlaneEqual(plane_of(i), plane, flipped) != 0 {
            return i;
        }
    }

    // add a new plane
    let n = add_plane(std::slice::from_raw_parts(plane, 4));
    *flipped = 0;
    n
}

unsafe fn find_plane(p1: &[f32; 3], p2: &[f32; 3], p3: &[f32; 3]) -> c_int {
    let mut plane = [0f32; 4];
    if !plane_from_points(&mut plane, p1, p2, p3) {
        return -1;
    }

    // see if the points are close enough to an existing plane
    'planes: for i in 0..ps().num_planes as usize {
        let pp = &ps().planes[i].plane;
        if dot(&plane, pp) < 0.0 {
            continue; // allow backwards planes?
        }
        for p in [p1, p2, p3] {
            let d = dot(p, pp) - pp[3];
            if (d as f64) < -PLANE_TRI_EPSILON || d as f64 > PLANE_TRI_EPSILON {
                continue 'planes;
            }
        }
        // found it
        return i as c_int;
    }

    // add a new plane
    add_plane(&plane)
}

unsafe fn point_on_plane_side(p: &[f32; 3], plane_num: c_int) -> c_int {
    if plane_num == -1 {
        return SIDE_ON;
    }
    let plane = &ps().planes[plane_num as usize].plane;

    let d = dot(p, plane) - plane[3];

    if d as f64 > PLANE_TRI_EPSILON {
        return SIDE_FRONT;
    }
    if (d as f64) < -PLANE_TRI_EPSILON {
        return SIDE_BACK;
    }
    SIDE_ON
}

unsafe fn grid_plane(grid_planes: &GridPlanes, i: usize, j: usize, tri: usize) -> c_int {
    let p = grid_planes[i][j][tri];
    if p != -1 {
        return p;
    }
    let p = grid_planes[i][j][(tri == 0) as usize];
    if p != -1 {
        return p;
    }

    // should never happen
    com_printf!(c!("WARNING: CM_GridPlane unresolvable\n"));
    -1
}

unsafe fn edge_plane_num(
    grid: &cGrid_t,
    grid_planes: &GridPlanes,
    i: usize,
    j: usize,
    k: c_int,
) -> c_int {
    let pts = &grid.points;
    let (p1, p2, tri, flip) = match k {
        0 => (&pts[i][j], &pts[i + 1][j], 0, false), // top border
        2 => (&pts[i][j + 1], &pts[i + 1][j + 1], 1, true), // bottom border
        3 => (&pts[i][j], &pts[i][j + 1], 1, true),  // left border
        1 => (&pts[i + 1][j], &pts[i + 1][j + 1], 0, false), // right border
        4 => (&pts[i + 1][j + 1], &pts[i][j], 0, false), // diagonal out of triangle 0
        5 => (&pts[i][j], &pts[i + 1][j + 1], 1, false), // diagonal out of triangle 1
        _ => com_error!(ERR_DROP, c!("CM_EdgePlaneNum: bad k")),
    };
    let p = grid_plane(grid_planes, i, j, tri);
    let up = ma(p1, 4.0, &edge_up_plane(p));
    if flip {
        find_plane(p2, p1, &up)
    } else {
        find_plane(p1, p2, &up)
    }
}

unsafe fn set_border_inward(facet: *mut facet_t, grid: &cGrid_t, i: usize, j: usize, which: c_int) {
    let pts = &grid.points;
    let mut points: [&[f32; 3]; 4] = [&pts[i][j]; 4];
    let num_points;

    match which {
        -1 => {
            points[0] = &pts[i][j];
            points[1] = &pts[i + 1][j];
            points[2] = &pts[i + 1][j + 1];
            points[3] = &pts[i][j + 1];
            num_points = 4;
        }
        0 => {
            points[0] = &pts[i][j];
            points[1] = &pts[i + 1][j];
            points[2] = &pts[i + 1][j + 1];
            num_points = 3;
        }
        1 => {
            points[0] = &pts[i + 1][j + 1];
            points[1] = &pts[i][j + 1];
            points[2] = &pts[i][j];
            num_points = 3;
        }
        _ => com_error!(ERR_FATAL, c!("CM_SetBorderInward: bad parameter")),
    }

    for k in 0..(*facet).numBorders as usize {
        let mut front = 0;
        let mut back = 0;

        for l in 0..num_points {
            let side = point_on_plane_side(points[l], *border_planes(facet).add(k));
            if side == SIDE_FRONT {
                front += 1;
            }
            if side == SIDE_BACK {
                back += 1;
            }
        }

        if front != 0 && back == 0 {
            *border_inward(facet).add(k) = 1;
        } else if back != 0 && front == 0 {
            *border_inward(facet).add(k) = 0;
        } else if front == 0 && back == 0 {
            // flat side border
            *border_planes(facet).add(k) = -1;
        } else {
            // bisecting side border
            com_dprintf!(c!("WARNING: CM_SetBorderInward: mixed plane sides\n"));
            *border_inward(facet).add(k) = 0;
            if !ps().debug_block {
                ps().debug_block = true;
                ps().debug_block_points[0] = pts[i][j];
                ps().debug_block_points[1] = pts[i + 1][j];
                ps().debug_block_points[2] = pts[i + 1][j + 1];
                ps().debug_block_points[3] = pts[i][j + 1];
            }
        }
    }
}

/// The plane, turned to face out of the facet when the border is not
/// inward: VectorSubtract( vec3_origin, plane, plane ), so 0 - x.
#[inline]
fn outward(plane: &mut [f32; 4]) {
    plane[0] = 0.0 - plane[0];
    plane[1] = 0.0 - plane[1];
    plane[2] = 0.0 - plane[2];
    plane[3] = -plane[3];
}

/// If the facet isn't bounded by its borders, we screwed up.
unsafe fn validate_facet(facet: *mut facet_t) -> bool {
    if (*facet).surfacePlane == -1 {
        return false;
    }

    let mut plane = ps().planes[(*facet).surfacePlane as usize].plane;
    let mut w = BaseWindingForPlane(plane.as_mut_ptr(), plane[3]);
    let mut j = 0;
    while j < (*facet).numBorders && !w.is_null() {
        let bp = *border_planes(facet).add(j as usize);
        if bp == -1 {
            // the C leaks the winding here
            return false;
        }
        plane = ps().planes[bp as usize].plane;
        if *border_inward(facet).add(j as usize) == 0 {
            outward(&mut plane);
        }
        ChopWindingInPlace(&mut w, plane.as_mut_ptr(), plane[3], 0.1f32);
        j += 1;
    }

    if w.is_null() {
        return false; // winding was completely chopped away
    }

    // see if the facet is unreasonably large
    let mut bounds = [[0f32; 3]; 2];
    WindingBounds(w, bounds[0].as_mut_ptr(), bounds[1].as_mut_ptr());
    FreeWinding(w);

    for j in 0..3 {
        if bounds[1][j] - bounds[0][j] > MAX_MAP_BOUNDS {
            return false; // we must be missing a plane
        }
        if bounds[0][j] >= MAX_MAP_BOUNDS {
            return false;
        }
        if bounds[1][j] <= -MAX_MAP_BOUNDS {
            return false;
        }
    }
    true // winding is fine
}

/// Appends a bevel border to the facet; past 26 borders the C writes on
/// into the arrays that follow.
#[inline]
unsafe fn push_border(facet: *mut facet_t, plane: *mut f32, flipped: &mut c_int) {
    let n = (*facet).numBorders as usize;
    if (*facet).numBorders > MAX_BORDERS {
        com_printf!(c!("ERROR: too many bevels\n"));
    }
    *border_planes(facet).add(n) = CM_FindPlane2(plane, flipped);
}

#[no_mangle]
pub unsafe extern "C" fn CM_AddFacetBevels(facet: *mut facet_t) {
    let mut flipped: c_int = 0;
    let mut plane = ps().planes[(*facet).surfacePlane as usize].plane;

    let mut w = BaseWindingForPlane(plane.as_mut_ptr(), plane[3]);
    let mut j = 0;
    while j < (*facet).numBorders && !w.is_null() {
        let bp = *border_planes(facet).add(j as usize);
        j += 1;
        if bp == (*facet).surfacePlane {
            continue;
        }
        plane = ps().planes[bp as usize].plane;
        if *border_inward(facet).add(j as usize - 1) == 0 {
            outward(&mut plane);
        }
        ChopWindingInPlace(&mut w, plane.as_mut_ptr(), plane[3], 0.1f32);
    }
    if w.is_null() {
        return;
    }

    let mut mins = [0f32; 3];
    let mut maxs = [0f32; 3];
    WindingBounds(w, mins.as_mut_ptr(), maxs.as_mut_ptr());

    // add the axial planes
    for axis in 0..3 {
        let mut dir = -1;
        while dir <= 1 {
            plane[0] = 0.0;
            plane[1] = 0.0;
            plane[2] = 0.0;
            plane[axis] = dir as f32;
            if dir == 1 {
                plane[3] = maxs[axis];
            } else {
                plane[3] = -mins[axis];
            }
            // if it's the surface plane
            if CM_PlaneEqual(
                plane_of((*facet).surfacePlane),
                plane.as_mut_ptr(),
                &mut flipped,
            ) != 0
            {
                dir += 2;
                continue;
            }
            // see if the plane is allready present
            let mut i = 0;
            while i < (*facet).numBorders {
                if CM_PlaneEqual(
                    plane_of(*border_planes(facet).add(i as usize)),
                    plane.as_mut_ptr(),
                    &mut flipped,
                ) != 0
                {
                    break;
                }
                i += 1;
            }

            if i == (*facet).numBorders {
                let n = (*facet).numBorders as usize;
                push_border(facet, plane.as_mut_ptr(), &mut flipped);
                *border_no_adjust(facet).add(n) = 0;
                *border_inward(facet).add(n) = flipped;
                (*facet).numBorders += 1;
            }
            dir += 2;
        }
    }
    //
    // add the edge bevels
    //
    // test the non-axial plane edges
    for j in 0..(*w).numpoints {
        let k = (j + 1) % (*w).numpoints;
        let mut vec = sub(&*wp(w, j), &*wp(w, k));
        // if it's a degenerate edge
        if (VectorNormalize(vec.as_mut_ptr()) as f64) < 0.5 {
            continue;
        }
        CM_SnapVector(vec.as_mut_ptr());
        let mut k = 0;
        while k < 3 {
            if vec[k] == -1.0 || vec[k] == 1.0 {
                break; // axial
            }
            k += 1;
        }
        if k < 3 {
            continue; // only test non-axial edges
        }

        // try the six possible slanted axials from this edge
        for axis in 0..3 {
            let mut dir = -1;
            while dir <= 1 {
                // construct a plane
                let mut vec2 = [0f32; 3];
                vec2[axis] = dir as f32;
                copy3(&cross(&vec, &vec2), &mut plane);
                if (VectorNormalize(plane.as_mut_ptr()) as f64) < 0.5 {
                    dir += 2;
                    continue;
                }
                plane[3] = dot(&*wp(w, j), &plane);

                // if all the points of the facet winding are
                // behind this plane, it is a proper edge bevel
                let mut l = 0;
                while l < (*w).numpoints {
                    let d = dot(&*wp(w, l), &plane) - plane[3];
                    if d as f64 > 0.1 {
                        break; // point in front
                    }
                    l += 1;
                }
                if l < (*w).numpoints {
                    dir += 2;
                    continue;
                }

                // if it's the surface plane
                if CM_PlaneEqual(
                    plane_of((*facet).surfacePlane),
                    plane.as_mut_ptr(),
                    &mut flipped,
                ) != 0
                {
                    dir += 2;
                    continue;
                }
                // see if the plane is allready present
                let mut i = 0;
                while i < (*facet).numBorders {
                    if CM_PlaneEqual(
                        plane_of(*border_planes(facet).add(i as usize)),
                        plane.as_mut_ptr(),
                        &mut flipped,
                    ) != 0
                    {
                        break;
                    }
                    i += 1;
                }

                if i == (*facet).numBorders {
                    let n = (*facet).numBorders as usize;
                    push_border(facet, plane.as_mut_ptr(), &mut flipped);

                    for k in 0..n {
                        if *border_planes(facet).add(n) == *border_planes(facet).add(k) {
                            com_printf!(c!("WARNING: bevel plane already used\n"));
                        }
                    }

                    *border_no_adjust(facet).add(n) = 0;
                    *border_inward(facet).add(n) = flipped;
                    //
                    let mut w2 = CopyWinding(w);
                    let mut newplane = ps().planes[*border_planes(facet).add(n) as usize].plane;
                    if *border_inward(facet).add(n) == 0 {
                        let ng = neg(&newplane);
                        newplane = [ng[0], ng[1], ng[2], -newplane[3]];
                    }
                    ChopWindingInPlace(&mut w2, newplane.as_mut_ptr(), newplane[3], 0.1f32);
                    if w2.is_null() {
                        com_dprintf!(c!("WARNING: CM_AddFacetBevels... invalid bevel\n"));
                        dir += 2;
                        continue;
                    } else {
                        FreeWinding(w2);
                    }
                    //
                    (*facet).numBorders += 1;
                    // already got a bevel
                    //					break;
                }
                dir += 2;
            }
        }
    }
    FreeWinding(w);

    // add opposite plane
    let n = (*facet).numBorders as usize;
    *border_planes(facet).add(n) = (*facet).surfacePlane;
    *border_no_adjust(facet).add(n) = 0;
    *border_inward(facet).add(n) = 1;
    (*facet).numBorders += 1;
}

/// A new facet at facets[numFacets], cleared.
unsafe fn next_facet() -> *mut facet_t {
    if ps().num_facets == MAX_FACETS {
        com_error!(ERR_DROP, c!("MAX_FACETS"));
    }
    // from the array's start: CM_AddFacetBevels writes on past a facet
    let facet = ps().facets.as_mut_ptr().add(ps().num_facets as usize);
    write_bytes(facet, 0, 1);
    facet
}

unsafe fn finish_facet(facet: *mut facet_t) {
    if validate_facet(facet) {
        CM_AddFacetBevels(facet);
        ps().num_facets += 1;
    }
}

unsafe fn patch_collide_from_grid(grid: &cGrid_t, pf: *mut patchCollide_t) {
    let gp = &mut ps().grid_planes;
    let pts = &grid.points;
    let (w, h) = (grid.width as usize, grid.height as usize);

    ps().num_planes = 0;
    ps().num_facets = 0;

    // find the planes for each triangle of the grid
    for i in 0..w.saturating_sub(1) {
        for j in 0..h.saturating_sub(1) {
            gp[i][j][0] = find_plane(&pts[i][j], &pts[i + 1][j], &pts[i + 1][j + 1]);
            gp[i][j][1] = find_plane(&pts[i + 1][j + 1], &pts[i][j + 1], &pts[i][j]);
        }
    }

    // create the borders for each facet
    for i in 0..w.saturating_sub(1) {
        for j in 0..h.saturating_sub(1) {
            let mut borders = [0 as c_int; 4];
            let mut no_adjust = [0 as c_int; 4];

            borders[EN_TOP] = -1;
            if j > 0 {
                borders[EN_TOP] = gp[i][j - 1][1];
            } else if grid.wrapHeight != 0 {
                borders[EN_TOP] = gp[i][h - 2][1];
            }
            no_adjust[EN_TOP] = (borders[EN_TOP] == gp[i][j][0]) as c_int;
            if borders[EN_TOP] == -1 || no_adjust[EN_TOP] != 0 {
                borders[EN_TOP] = edge_plane_num(grid, gp, i, j, 0);
            }

            borders[EN_BOTTOM] = -1;
            if j + 2 < h {
                borders[EN_BOTTOM] = gp[i][j + 1][0];
            } else if grid.wrapHeight != 0 {
                borders[EN_BOTTOM] = gp[i][0][0];
            }
            no_adjust[EN_BOTTOM] = (borders[EN_BOTTOM] == gp[i][j][1]) as c_int;
            if borders[EN_BOTTOM] == -1 || no_adjust[EN_BOTTOM] != 0 {
                borders[EN_BOTTOM] = edge_plane_num(grid, gp, i, j, 2);
            }

            borders[EN_LEFT] = -1;
            if i > 0 {
                borders[EN_LEFT] = gp[i - 1][j][0];
            } else if grid.wrapWidth != 0 {
                borders[EN_LEFT] = gp[w - 2][j][0];
            }
            no_adjust[EN_LEFT] = (borders[EN_LEFT] == gp[i][j][1]) as c_int;
            if borders[EN_LEFT] == -1 || no_adjust[EN_LEFT] != 0 {
                borders[EN_LEFT] = edge_plane_num(grid, gp, i, j, 3);
            }

            borders[EN_RIGHT] = -1;
            if i + 2 < w {
                borders[EN_RIGHT] = gp[i + 1][j][1];
            } else if grid.wrapWidth != 0 {
                borders[EN_RIGHT] = gp[0][j][1];
            }
            no_adjust[EN_RIGHT] = (borders[EN_RIGHT] == gp[i][j][0]) as c_int;
            if borders[EN_RIGHT] == -1 || no_adjust[EN_RIGHT] != 0 {
                borders[EN_RIGHT] = edge_plane_num(grid, gp, i, j, 1);
            }

            let facet = next_facet();

            if gp[i][j][0] == gp[i][j][1] {
                if gp[i][j][0] == -1 {
                    continue; // degenrate
                }
                (*facet).surfacePlane = gp[i][j][0];
                (*facet).numBorders = 4;
                (*facet).borderPlanes[0] = borders[EN_TOP];
                (*facet).borderNoAdjust[0] = no_adjust[EN_TOP] as u32;
                (*facet).borderPlanes[1] = borders[EN_RIGHT];
                (*facet).borderNoAdjust[1] = no_adjust[EN_RIGHT] as u32;
                (*facet).borderPlanes[2] = borders[EN_BOTTOM];
                (*facet).borderNoAdjust[2] = no_adjust[EN_BOTTOM] as u32;
                (*facet).borderPlanes[3] = borders[EN_LEFT];
                (*facet).borderNoAdjust[3] = no_adjust[EN_LEFT] as u32;
                set_border_inward(facet, grid, i, j, -1);
                finish_facet(facet);
            } else {
                // two seperate triangles
                (*facet).surfacePlane = gp[i][j][0];
                (*facet).numBorders = 3;
                (*facet).borderPlanes[0] = borders[EN_TOP];
                (*facet).borderNoAdjust[0] = no_adjust[EN_TOP] as u32;
                (*facet).borderPlanes[1] = borders[EN_RIGHT];
                (*facet).borderNoAdjust[1] = no_adjust[EN_RIGHT] as u32;
                (*facet).borderPlanes[2] = gp[i][j][1];
                if (*facet).borderPlanes[2] == -1 {
                    (*facet).borderPlanes[2] = borders[EN_BOTTOM];
                    if (*facet).borderPlanes[2] == -1 {
                        (*facet).borderPlanes[2] = edge_plane_num(grid, gp, i, j, 4);
                    }
                }
                set_border_inward(facet, grid, i, j, 0);
                finish_facet(facet);

                let facet = next_facet();

                (*facet).surfacePlane = gp[i][j][1];
                (*facet).numBorders = 3;
                (*facet).borderPlanes[0] = borders[EN_BOTTOM];
                (*facet).borderNoAdjust[0] = no_adjust[EN_BOTTOM] as u32;
                (*facet).borderPlanes[1] = borders[EN_LEFT];
                (*facet).borderNoAdjust[1] = no_adjust[EN_LEFT] as u32;
                (*facet).borderPlanes[2] = gp[i][j][0];
                if (*facet).borderPlanes[2] == -1 {
                    (*facet).borderPlanes[2] = borders[EN_TOP];
                    if (*facet).borderPlanes[2] == -1 {
                        (*facet).borderPlanes[2] = edge_plane_num(grid, gp, i, j, 5);
                    }
                }
                set_border_inward(facet, grid, i, j, 1);
                finish_facet(facet);
            }
        }
    }

    // copy the results out
    (*pf).numPlanes = ps().num_planes;
    (*pf).numFacets = ps().num_facets;
    let fsize = (ps().num_facets as usize) * size_of::<facet_t>();
    (*pf).facets = Hunk_Alloc(fsize as c_int, H_HIGH) as *mut facet_t;
    copy_nonoverlapping(ps().facets.as_ptr(), (*pf).facets, ps().num_facets as usize);
    let psize = (ps().num_planes as usize) * size_of::<patchPlane_t>();
    (*pf).planes = Hunk_Alloc(psize as c_int, H_HIGH) as *mut patchPlane_t;
    copy_nonoverlapping(ps().planes.as_ptr(), (*pf).planes, ps().num_planes as usize);
}

/// Creates an internal structure that will be used to perform
/// collision detection with a patch mesh.
///
/// Points is packed as concatenated rows.
pub unsafe fn CM_GeneratePatchCollide(
    width: c_int,
    height: c_int,
    points: *mut vec3_t,
) -> *mut patchCollide_s {
    if width <= 2 || height <= 2 || points.is_null() {
        com_error!(
            ERR_DROP,
            c!("CM_GeneratePatchFacets: bad parameters: (%i, %i, %p)"),
            width,
            height,
            points,
        );
    }

    if width & 1 == 0 || height & 1 == 0 {
        com_error!(
            ERR_DROP,
            c!("CM_GeneratePatchFacets: even sizes are invalid for quadratic meshes"),
        );
    }

    if width > MAX_GRID_SIZE || height > MAX_GRID_SIZE {
        com_error!(
            ERR_DROP,
            c!("CM_GeneratePatchFacets: source is > MAX_GRID_SIZE"),
        );
    }

    // build a grid
    let grid = &mut ps().grid;
    grid.width = width;
    grid.height = height;
    grid.wrapWidth = 0;
    grid.wrapHeight = 0;
    for i in 0..width as usize {
        for j in 0..height as usize {
            grid.points[i][j] = *points.add(j * width as usize + i);
        }
    }

    // subdivide the grid
    set_grid_wrap_width(grid);
    subdivide_grid_columns(grid);
    remove_degenerate_columns(grid);

    transpose_grid(grid);

    set_grid_wrap_width(grid);
    subdivide_grid_columns(grid);
    remove_degenerate_columns(grid);

    // we now have a grid of points exactly on the curve
    // the aproximate surface defined by these points will be
    // collided against
    let pf = Hunk_Alloc(size_of::<patchCollide_t>() as c_int, H_HIGH) as *mut patchCollide_t;
    ClearBounds((*pf).bounds[0].as_mut_ptr(), (*pf).bounds[1].as_mut_ptr());
    for i in 0..grid.width as usize {
        for j in 0..grid.height as usize {
            AddPointToBounds(
                grid.points[i][j].as_ptr(),
                (*pf).bounds[0].as_mut_ptr(),
                (*pf).bounds[1].as_mut_ptr(),
            );
        }
    }

    cms().c_total_patch_blocks = cms().c_total_patch_blocks.wrapping_add((grid.width - 1) * (grid.height - 1));

    // generate a bsp tree for the surface
    patch_collide_from_grid(grid, pf);

    // expand by one unit for epsilon purposes
    (*pf).bounds[0][0] -= 1.0;
    (*pf).bounds[0][1] -= 1.0;
    (*pf).bounds[0][2] -= 1.0;

    (*pf).bounds[1][0] += 1.0;
    (*pf).bounds[1][1] += 1.0;
    (*pf).bounds[1][2] += 1.0;

    pf
}

// TRACE TESTING

/// special case for point traces because the patch collide "brushes" have no volume
pub unsafe fn CM_TracePointThroughPatchCollide(
    tw: *mut traceWork_t,
    pc: *const patchCollide_s,
) {
    let tw = &mut *tw;
    if cm_playerCurveClip.get().integer() == 0 || tw.isPoint == 0 {
        return;
    }

    let front_facing = &mut ps().front_facing;
    let intersection = &mut ps().intersection;

    // determine the trace's relationship to all planes
    for i in 0..(*pc).numPlanes as usize {
        let planes = &*(*pc).planes.add(i);
        let offset = dot(&tw.offsets[planes.signbits as usize], &planes.plane);
        let d1 = dot(&tw.start, &planes.plane) - planes.plane[3] + offset;
        let d2 = dot(&tw.end, &planes.plane) - planes.plane[3] + offset;
        // if ( d1 <= 0 ) qfalse, else qtrue (a NaN is front facing)
        front_facing[i] = !(d1 <= 0.0);
        if d1 == d2 {
            intersection[i] = 99999.0;
        } else {
            intersection[i] = d1 / (d1 - d2);
            if intersection[i] <= 0.0 {
                intersection[i] = 99999.0;
            }
        }
    }

    // see if any of the surface planes are intersected
    for i in 0..(*pc).numFacets as usize {
        let facet = (*pc).facets.add(i);
        let sp = (*facet).surfacePlane as usize;
        if !front_facing[sp] {
            continue;
        }
        let intersect = intersection[sp];
        if intersect < 0.0 {
            continue; // surface is behind the starting point
        }
        if intersect > tw.trace.fraction {
            continue; // already hit something closer
        }
        let mut j = 0;
        while j < (*facet).numBorders {
            let k = *border_planes(facet).add(j as usize) as usize;
            let inward = *border_inward(facet).add(j as usize);
            if (front_facing[k] as c_int ^ inward) != 0 {
                if intersection[k] > intersect {
                    break;
                }
            } else if intersection[k] < intersect {
                break;
            }
            j += 1;
        }
        if j == (*facet).numBorders {
            // we hit this facet
            if CV_TRACE_POINT.try_get().is_none() {
                CV_TRACE_POINT.set(CvarRef::from_ptr(Cvar_Get(c!("r_debugSurfaceUpdate"), c!("1"), 0)));
            }
            if CV_TRACE_POINT.get().integer() != 0 {
                ps().debug_patch_collide = pc;
                ps().debug_facet = facet;
            }
            let planes = &*(*pc).planes.add(sp);

            // calculate intersection with a slight pushoff
            let offset = dot(&tw.offsets[planes.signbits as usize], &planes.plane);
            let d1 = dot(&tw.start, &planes.plane) - planes.plane[3] + offset;
            let d2 = dot(&tw.end, &planes.plane) - planes.plane[3] + offset;
            tw.trace.fraction = ((d1 as f64 - SURFACE_CLIP_EPSILON) / (d1 - d2) as f64) as f32;

            if tw.trace.fraction < 0.0 {
                tw.trace.fraction = 0.0;
            }

            copy3(&planes.plane, &mut tw.trace.plane.normal);
            tw.trace.plane.dist = planes.plane[3];
        }
    }
}

pub unsafe fn CM_CheckFacetPlane(
    plane: *mut f32,
    start: *mut f32,
    end: *mut f32,
    enter_frac: *mut f32,
    leave_frac: *mut f32,
    hit: *mut c_int,
) -> c_int {
    let plane = std::slice::from_raw_parts(plane, 4);
    *hit = 0;

    let d1 = dot(v3(start), plane) - plane[3];
    let d2 = dot(v3(end), plane) - plane[3];

    // if completely in front of face, no intersection with the entire facet
    if d1 > 0.0 && (d2 as f64 >= SURFACE_CLIP_EPSILON || d2 >= d1) {
        return 0;
    }

    // if it doesn't cross the plane, the plane isn't relevent
    if d1 <= 0.0 && d2 <= 0.0 {
        return 1;
    }

    // crosses face
    if d1 > d2 {
        // enter
        let mut f = ((d1 as f64 - SURFACE_CLIP_EPSILON) / (d1 - d2) as f64) as f32;
        if f < 0.0 {
            f = 0.0;
        }
        // always favor previous plane hits and thus also the surface plane hit
        if f > *enter_frac {
            *enter_frac = f;
            *hit = 1;
        }
    } else {
        // leave
        let mut f = ((d1 as f64 + SURFACE_CLIP_EPSILON) / (d1 - d2) as f64) as f32;
        if f > 1.0 {
            f = 1.0;
        }
        if f < *leave_frac {
            *leave_frac = f;
        }
    }
    1
}

/// The plane of a facet border, facing out of the facet.
#[inline]
unsafe fn border_plane(
    pc: *const patchCollide_s,
    facet: *mut facet_t,
    j: c_int,
) -> (*const patchPlane_t, [f32; 4]) {
    let planes = (*pc)
        .planes
        .add(*border_planes(facet).add(j as usize) as usize);
    let p = &(*planes).plane;
    let plane = if *border_inward(facet).add(j as usize) != 0 {
        let n = neg(p);
        [n[0], n[1], n[2], -p[3]]
    } else {
        *p
    };
    (planes, plane)
}

pub unsafe fn CM_TraceThroughPatchCollide(
    tw: *mut traceWork_t,
    pc: *const patchCollide_s,
) {
    if (*tw).isPoint != 0 {
        CM_TracePointThroughPatchCollide(tw, pc);
        return;
    }
    let tw = &mut *tw;

    let mut bestplane = [0f32; 4];
    for i in 0..(*pc).numFacets as usize {
        let facet = (*pc).facets.add(i);
        let mut enter_frac: f32 = -1.0;
        let mut leave_frac: f32 = 1.0;
        let mut hitnum: c_int = -1;
        let mut hit: c_int = 0;
        //
        let planes = &*(*pc).planes.add((*facet).surfacePlane as usize);
        let mut plane = planes.plane;
        let (mut startp, mut endp);
        if tw.sphere.use_ != 0 {
            // adjust the plane distance apropriately for radius
            plane[3] += tw.sphere.radius;

            // find the closest point on the capsule to the plane
            let t = dot(&plane, &tw.sphere.offset);
            if t > 0.0f32 {
                startp = sub(&tw.start, &tw.sphere.offset);
                endp = sub(&tw.end, &tw.sphere.offset);
            } else {
                startp = add(&tw.start, &tw.sphere.offset);
                endp = add(&tw.end, &tw.sphere.offset);
            }
        } else {
            let offset = dot(&tw.offsets[planes.signbits as usize], &plane);
            plane[3] -= offset;
            startp = tw.start;
            endp = tw.end;
        }

        if CM_CheckFacetPlane(
            plane.as_mut_ptr(),
            startp.as_mut_ptr(),
            endp.as_mut_ptr(),
            &mut enter_frac,
            &mut leave_frac,
            &mut hit,
        ) == 0
        {
            continue;
        }
        if hit != 0 {
            bestplane = plane;
        }

        let mut j = 0;
        while j < (*facet).numBorders {
            let (planes, p) = border_plane(pc, facet, j);
            plane = p;
            if tw.sphere.use_ != 0 {
                // adjust the plane distance apropriately for radius
                plane[3] += tw.sphere.radius;

                // find the closest point on the capsule to the plane
                let t = dot(&plane, &tw.sphere.offset);
                if t > 0.0f32 {
                    startp = sub(&tw.start, &tw.sphere.offset);
                    endp = sub(&tw.end, &tw.sphere.offset);
                } else {
                    startp = add(&tw.start, &tw.sphere.offset);
                    endp = add(&tw.end, &tw.sphere.offset);
                }
            } else {
                // NOTE: this works even though the plane might be flipped because the bbox is centered
                let offset = dot(&tw.offsets[(*planes).signbits as usize], &plane);
                plane[3] = (plane[3] as f64 + (offset as f64).abs()) as f32;
                startp = tw.start;
                endp = tw.end;
            }

            if CM_CheckFacetPlane(
                plane.as_mut_ptr(),
                startp.as_mut_ptr(),
                endp.as_mut_ptr(),
                &mut enter_frac,
                &mut leave_frac,
                &mut hit,
            ) == 0
            {
                break;
            }
            if hit != 0 {
                hitnum = j;
                bestplane = plane;
            }
            j += 1;
        }
        if j < (*facet).numBorders {
            continue;
        }
        // never clip against the back side
        if hitnum == (*facet).numBorders - 1 {
            continue;
        }

        if enter_frac < leave_frac && enter_frac >= 0.0 && enter_frac < tw.trace.fraction {
            if enter_frac < 0.0 {
                enter_frac = 0.0;
            }
            if CV_TRACE.try_get().is_none() {
                CV_TRACE.set(CvarRef::from_ptr(Cvar_Get(c!("r_debugSurfaceUpdate"), c!("1"), 0)));
            }
            if CV_TRACE.try_get().is_some_and(|c| c.integer() != 0) {
                ps().debug_patch_collide = pc;
                ps().debug_facet = facet;
            }

            tw.trace.fraction = enter_frac;
            copy3(&bestplane, &mut tw.trace.plane.normal);
            tw.trace.plane.dist = bestplane[3];
        }
    }
}

// POSITION TEST

pub unsafe fn CM_PositionTestInPatchCollide(
    tw: *mut traceWork_t,
    pc: *const patchCollide_s,
) -> c_int {
    let tw = &mut *tw;
    if tw.isPoint != 0 {
        return 0;
    }
    //
    for i in 0..(*pc).numFacets as usize {
        let facet = (*pc).facets.add(i);
        let planes = &*(*pc).planes.add((*facet).surfacePlane as usize);
        let mut plane = planes.plane;
        let startp;
        if tw.sphere.use_ != 0 {
            // adjust the plane distance apropriately for radius
            plane[3] += tw.sphere.radius;

            // find the closest point on the capsule to the plane
            let t = dot(&plane, &tw.sphere.offset);
            startp = if t > 0.0 {
                sub(&tw.start, &tw.sphere.offset)
            } else {
                add(&tw.start, &tw.sphere.offset)
            };
        } else {
            let offset = dot(&tw.offsets[planes.signbits as usize], &plane);
            plane[3] -= offset;
            startp = tw.start;
        }

        if dot(&plane, &startp) - plane[3] > 0.0f32 {
            continue;
        }

        let mut j = 0;
        while j < (*facet).numBorders {
            let (planes, p) = border_plane(pc, facet, j);
            plane = p;
            let startp = if tw.sphere.use_ != 0 {
                // adjust the plane distance apropriately for radius
                plane[3] += tw.sphere.radius;

                // find the closest point on the capsule to the plane
                let t = dot(&plane, &tw.sphere.offset);
                if t > 0.0f32 {
                    sub(&tw.start, &tw.sphere.offset)
                } else {
                    add(&tw.start, &tw.sphere.offset)
                }
            } else {
                // NOTE: this works even though the plane might be flipped because the bbox is centered
                let offset = dot(&tw.offsets[(*planes).signbits as usize], &plane);
                plane[3] = (plane[3] as f64 + (offset as f64).abs()) as f32;
                tw.start
            };

            if dot(&plane, &startp) - plane[3] > 0.0f32 {
                break;
            }
            j += 1;
        }
        if j < (*facet).numBorders {
            continue;
        }
        // inside this patch facet
        return 1;
    }
    0
}

// DEBUGGING

/// Called from the renderer.
#[no_mangle]
pub unsafe extern "C" fn CM_DrawDebugSurface(draw_poly: DrawPoly) {
    let mins: [f32; 3] = [-15.0, -15.0, -28.0];
    let maxs: [f32; 3] = [15.0, 15.0, 28.0];

    if CV_DEBUG_SURFACE.try_get().is_none() {
        CV_DEBUG_SURFACE.set(CvarRef::from_ptr(Cvar_Get(c!("r_debugSurface"), c!("0"), 0)));
    }

    if CV_DEBUG_SURFACE.get().integer() != 1 {
        crate::host::server().bot_draw_debug_polygons(draw_poly, CV_DEBUG_SURFACE.get().integer());
        return;
    }

    if ps().debug_patch_collide.is_null() {
        return;
    }

    if CV_DEBUG_SIZE.try_get().is_none() {
        CV_DEBUG_SIZE.set(CvarRef::from_ptr(Cvar_Get(c!("cm_debugSize"), c!("2"), 0)));
    }
    let draw = draw_poly.unwrap();
    let pc = ps().debug_patch_collide;

    // the corner of the box on the plane's front, pushed onto the plane
    let push = |plane: &mut [f32; 4], sign: f64| {
        let mut v1 = [0f32; 3];
        for n in 0..3 {
            v1[n] = if plane[n] > 0.0 { maxs[n] } else { mins[n] };
        }
        let v2 = neg(&plane[..]);
        plane[3] = (plane[3] as f64 + sign * (dot(&v1, &v2) as f64).abs()) as f32;
    };

    for i in 0..(*pc).numFacets as usize {
        let facet = (*pc).facets.add(i);

        for k in 0..(*facet).numBorders + 1 {
            let (planenum, inward) = if k < (*facet).numBorders {
                (
                    *border_planes(facet).add(k as usize),
                    *border_inward(facet).add(k as usize),
                )
            } else {
                ((*facet).surfacePlane, 0)
            };

            let mut plane = (*(*pc).planes.add(planenum as usize)).plane;
            if inward != 0 {
                outward(&mut plane);
            }

            plane[3] += CV_DEBUG_SIZE.get().value();
            push(&mut plane, 1.0);

            let mut w: *mut winding_t = BaseWindingForPlane(plane.as_mut_ptr(), plane[3]);

            let mut j = 0;
            while j < (*facet).numBorders + 1 && !w.is_null() {
                let (curplanenum, curinward) = if j < (*facet).numBorders {
                    (
                        *border_planes(facet).add(j as usize),
                        *border_inward(facet).add(j as usize),
                    )
                } else {
                    ((*facet).surfacePlane, 0)
                };
                j += 1;
                //
                if curplanenum == planenum {
                    continue;
                }

                plane = (*(*pc).planes.add(curplanenum as usize)).plane;
                if curinward == 0 {
                    outward(&mut plane);
                }
                plane[3] -= CV_DEBUG_SIZE.get().value();
                push(&mut plane, -1.0);

                ChopWindingInPlace(&mut w, plane.as_mut_ptr(), plane[3], 0.1f32);
            }
            if !w.is_null() {
                if facet as *const facet_t == ps().debug_facet {
                    draw(4, (*w).numpoints, (*wp(w, 0)).as_mut_ptr());
                } else {
                    draw(1, (*w).numpoints, (*wp(w, 0)).as_mut_ptr());
                }
                FreeWinding(w);
            } else {
                com_printf!(c!("winding chopped away by border planes\n"));
            }
        }
    }

    // draw the debug block
    let mut v: [vec3_t; 3] = [
        ps().debug_block_points[0],
        ps().debug_block_points[1],
        ps().debug_block_points[2],
    ];
    draw(2, 3, v[0].as_mut_ptr());

    v = [
        ps().debug_block_points[2],
        ps().debug_block_points[3],
        ps().debug_block_points[0],
    ];
    draw(2, 3, v[0].as_mut_ptr());
}
