//! cm_patch.c: collision for curved surfaces. A patch mesh is subdivided
//! into a grid flat enough for collision, each grid cell becomes one or two
//! facets (a surface plane bounded by border planes plus axial and edge
//! bevels), and traces clip against those as against brushes.
//!
//! The planes and facets of the patch being built are working storage in
//! `PatchState`, as the C's statics (the grid and grid planes are stack
//! arrays there; here they are boxed locals of the generation).

use q3shared::com_err;
use q3shared::cvar::CvarCell;
use q3shared::error::ComResult;
use q3shared::global::Global;
use std::ffi::c_int;

use super::load::cm_playerCurveClip;
use super::polylib::*;
use super::*;
use crate::common::{ERR_DROP, ERR_FATAL};
use crate::cvar::Cvar_Get;
use crate::sys::{cGrid_t, patchPlane_t, traceWork_t, vec3_t};
use q3shared::c;

const MAX_FACETS: usize = 1024;
const MAX_PATCH_PLANES: usize = 2048;
const MAX_GRID_SIZE: c_int = 129;
const MAX_BORDERS: usize = 4 + 6 + 16;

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

/// cm_patch.c's facet_t: a surface plane and the border planes that bound
/// it. The C's arrays are 26 long and CM_AddFacetBevels writes on past them
/// (into the arrays that follow, inside the static facets array) after
/// printing "too many bevels"; here the borders are Vecs and just grow.
/// numBorders is their length.
#[derive(Clone, Default)]
pub struct facet_t {
    pub surfacePlane: c_int,
    pub borderPlanes: Vec<c_int>,
    pub borderInward: Vec<c_int>,
    pub borderNoAdjust: Vec<c_int>,
}

impl facet_t {
    #[inline]
    pub fn numBorders(&self) -> usize {
        self.borderPlanes.len()
    }

    /// A facet of the borders (planes, noAdjust), none inward yet.
    fn new(surface_plane: c_int, borders: &[(c_int, c_int)]) -> facet_t {
        facet_t {
            surfacePlane: surface_plane,
            borderPlanes: borders.iter().map(|b| b.0).collect(),
            borderInward: vec![0; borders.len()],
            borderNoAdjust: borders.iter().map(|b| b.1).collect(),
        }
    }
}

/// cm_patch.h's patchCollide_t: a patch's bounds and the planes and
/// facets it is collided as.
#[derive(Clone)]
pub struct patchCollide_t {
    pub bounds: [vec3_t; 2],
    pub planes: Vec<patchPlane_t>,
    pub facets: Vec<facet_t>,
    /// Which patch collide this is (CM_GeneratePatchCollide counts them),
    /// for the debug drawing.
    pub id: u32,
    /// (grid width - 1) * (grid height - 1) of the subdivided grid: what
    /// the caller adds to cm_load's c_totalPatchBlocks.
    pub blocks: c_int,
}

/// cm_patch.c's working state: the planes and facets of the patch being
/// built, the per-plane arrays of a point trace, and what
/// CM_DrawDebugSurface shows.
#[derive(Clone)]
struct PatchState {
    planes: Vec<patchPlane_t>,
    facets: Vec<facet_t>,
    /// CM_TracePointThroughPatchCollide's per-plane arrays, stack arrays
    /// in the C
    front_facing: Vec<bool>,
    intersection: Vec<f32>,
    /// A copy of the patch collide last hit and the index of the facet
    /// (the C's pointers into the clip map)
    debug_patch_collide: Option<(patchCollide_t, usize)>,
    debug_block: bool,
    debug_block_points: [vec3_t; 4],
    next_id: u32,
}

q3shared::global!(static PATCH: PatchState = PatchState {
    planes: Vec::new(),
    facets: Vec::new(),
    front_facing: Vec::new(),
    intersection: Vec::new(),
    debug_patch_collide: None,
    debug_block: false,
    debug_block_points: [[0.0; 3]; 4],
    next_id: 0,
};);

/// The state. Patch building and tracing call nothing that comes back
/// here (Com_Error unwinds out, dropping the guard).
fn ps() -> q3shared::global::Entered<'static, PatchState> {
    PATCH.enter()
}

static CV_TRACE_POINT: CvarCell = CvarCell::new();
static CV_TRACE: CvarCell = CvarCell::new();
static CV_DEBUG_SIZE: CvarCell = CvarCell::new();
static CV_DEBUG_SURFACE: CvarCell = CvarCell::new();

/// The cvar's integer, registering it first time as the C's
/// `if ( !cv ) cv = Cvar_Get(...)`.
fn debug_update_enabled(cell: &CvarCell) -> ComResult<bool> {
    if cell.try_get().is_none() {
        cell.set(Some(Cvar_Get(c"r_debugSurfaceUpdate", c"1", 0)?));
    }
    Ok(cell.get().integer() != 0)
}

pub fn CM_ClearLevelPatches() {
    ps().debug_patch_collide = None;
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
fn plane_from_points(plane: &mut [f32; 4], a: &[f32], b: &[f32], c: &[f32]) -> bool {
    // the x87 code keeps d1 and d2 and the cross product's terms in
    // registers, and rounds each component once
    let d1 = [0, 1, 2].map(|i| b[i] as f64 - a[i] as f64);
    let d2 = [0, 1, 2].map(|i| c[i] as f64 - a[i] as f64);
    plane[0] = (d2[1] * d1[2] - d2[2] * d1[1]) as f32;
    plane[1] = (d2[2] * d1[0] - d2[0] * d1[2]) as f32;
    plane[2] = (d2[0] * d1[1] - d2[1] * d1[0]) as f32;
    if normalize_x87(plane) == 0.0 {
        return false;
    }
    plane[3] = dot_x87(a, plane) as f32;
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
        lmid[i] = (0.5 * (a[i] as f64 + c[i] as f64)) as f32;
    }
    // calculate the exact curve midpoint
    for i in 0..3 {
        cmid[i] = (0.5 * (0.5 * (a[i] as f64 + b[i] as f64) + 0.5 * (b[i] as f64 + c[i] as f64))) as f32;
    }
    // see if the curve is far enough away from the linear mid: the x87
    // code keeps delta in registers and stores only the length
    let delta = [0, 1, 2].map(|i| cmid[i] as f64 - lmid[i] as f64);
    let dist = (delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]).sqrt() as f32;
    dist >= SUBDIVIDE_DISTANCE
}

/// a, b, and c are control points.
/// the subdivided sequence will be: a, out1, out2, out3, c
fn subdivide(a: &[f32; 3], b: &[f32; 3], c: &[f32; 3]) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let mut out1 = [0f32; 3];
    let mut out2 = [0f32; 3];
    let mut out3 = [0f32; 3];
    for i in 0..3 {
        out1[i] = (0.5 * (a[i] as f64 + b[i] as f64)) as f32;
        out3[i] = (0.5 * (b[i] as f64 + c[i] as f64)) as f32;
        out2[i] = (0.5 * (out1[i] as f64 + out3[i] as f64)) as f32;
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
            let d = grid.points[0][i][j] as f64 - grid.points[w - 1][i][j] as f64;
            if d < -WRAP_POINT_EPSILON || d > WRAP_POINT_EPSILON {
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
            if needs_subdivision(&grid.points[i][j], &grid.points[i + 1][j], &grid.points[i + 2][j]) {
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
        // the C writes past the grid here when the points are far apart or
        // not finite; the renderer's R_SubdividePatchToGrid stops at
        // MAX_GRID_SIZE ("can't subdivide any more"), and so does this
        if grid.width + 2 > MAX_GRID_SIZE {
            i += 2;
            continue;
        }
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
        let d = a[k] as f64 - b[k] as f64;
        if d < -POINT_EPSILON || d > POINT_EPSILON {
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

/// The flipped flag if the plane is p (flipped when it is p reversed).
pub fn CM_PlaneEqual(p: &patchPlane_t, plane: &[f32; 4]) -> Option<c_int> {
    let pp = &p.plane;
    let near = |a: f32, b: f32, eps: f64| (a as f64 - b as f64).abs() < eps;

    if near(pp[0], plane[0], NORMAL_EPSILON)
        && near(pp[1], plane[1], NORMAL_EPSILON)
        && near(pp[2], plane[2], NORMAL_EPSILON)
        && near(pp[3], plane[3], DIST_EPSILON)
    {
        return Some(0);
    }

    let n = neg(plane);
    let invplane = [n[0], n[1], n[2], -plane[3]];

    if near(pp[0], invplane[0], NORMAL_EPSILON)
        && near(pp[1], invplane[1], NORMAL_EPSILON)
        && near(pp[2], invplane[2], NORMAL_EPSILON)
        && near(pp[3], invplane[3], DIST_EPSILON)
    {
        return Some(1);
    }

    None
}

pub fn CM_SnapVector(normal: &mut vec3_t) {
    for i in 0..3 {
        if (normal[i] as f64 - 1.0).abs() < NORMAL_EPSILON {
            normal[0] = 0.0;
            normal[1] = 0.0;
            normal[2] = 0.0;
            normal[i] = 1.0;
            break;
        }
        if (normal[i] as f64 + 1.0).abs() < NORMAL_EPSILON {
            normal[0] = 0.0;
            normal[1] = 0.0;
            normal[2] = 0.0;
            normal[i] = -1.0;
            break;
        }
    }
}

fn add_plane(st: &mut PatchState, plane: &[f32; 4]) -> ComResult<c_int> {
    if st.planes.len() == MAX_PATCH_PLANES {
        return com_err!(ERR_DROP, c!("MAX_PATCH_PLANES"));
    }
    st.planes.push(patchPlane_t { plane: *plane, signbits: signbits_for_normal(plane) });
    Ok(st.planes.len() as c_int - 1)
}

/// The plane's number and whether it is the found plane reversed.
fn CM_FindPlane2(st: &mut PatchState, plane: &[f32; 4]) -> ComResult<(c_int, c_int)> {
    // see if the points are close enough to an existing plane
    for (i, p) in st.planes.iter().enumerate() {
        if let Some(flipped) = CM_PlaneEqual(p, plane) {
            return Ok((i as c_int, flipped));
        }
    }

    // add a new plane
    Ok((add_plane(st, plane)?, 0))
}

fn find_plane(st: &mut PatchState, p1: &[f32; 3], p2: &[f32; 3], p3: &[f32; 3]) -> ComResult<c_int> {
    let mut plane = [0f32; 4];
    if !plane_from_points(&mut plane, p1, p2, p3) {
        return Ok(-1);
    }

    // see if the points are close enough to an existing plane
    'planes: for (i, p) in st.planes.iter().enumerate() {
        let pp = &p.plane;
        if dot_x87(&plane, pp) < 0.0 {
            continue; // allow backwards planes?
        }
        for p in [p1, p2, p3] {
            let d = dot_x87(p, pp) - pp[3] as f64;
            if d < -PLANE_TRI_EPSILON || d > PLANE_TRI_EPSILON {
                continue 'planes;
            }
        }
        // found it
        return Ok(i as c_int);
    }

    // add a new plane
    add_plane(st, &plane)
}

fn point_on_plane_side(st: &PatchState, p: &[f32; 3], plane_num: c_int) -> c_int {
    if plane_num == -1 {
        return SIDE_ON;
    }
    let plane = &st.planes[plane_num as usize].plane;

    let d = dot_x87(p, plane) - plane[3] as f64;

    if d > PLANE_TRI_EPSILON {
        return SIDE_FRONT;
    }
    if d < -PLANE_TRI_EPSILON {
        return SIDE_BACK;
    }
    SIDE_ON
}

fn grid_plane(grid_planes: &GridPlanes, i: usize, j: usize, tri: usize) -> c_int {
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

type GridPlanes = [[[c_int; 2]; MAX_GRID_SIZE as usize]; MAX_GRID_SIZE as usize];

fn edge_plane_num(
    st: &mut PatchState,
    grid: &cGrid_t,
    grid_planes: &GridPlanes,
    i: usize,
    j: usize,
    k: c_int,
) -> ComResult<c_int> {
    let pts = &grid.points;
    let (p1, p2, tri, flip) = match k {
        0 => (&pts[i][j], &pts[i + 1][j], 0, false),         // top border
        2 => (&pts[i][j + 1], &pts[i + 1][j + 1], 1, true),  // bottom border
        3 => (&pts[i][j], &pts[i][j + 1], 1, true),          // left border
        1 => (&pts[i + 1][j], &pts[i + 1][j + 1], 0, false), // right border
        4 => (&pts[i + 1][j + 1], &pts[i][j], 0, false),     // diagonal out of triangle 0
        5 => (&pts[i][j], &pts[i + 1][j + 1], 1, false),     // diagonal out of triangle 1
        _ => return com_err!(ERR_DROP, c!("CM_EdgePlaneNum: bad k")),
    };
    let p = grid_plane(grid_planes, i, j, tri);
    // planes[p].plane where p is -1 when CM_GridPlane fails: the C reads
    // before the array, here a zero plane
    let up_plane = if p < 0 { [0.0; 4] } else { st.planes[p as usize].plane };
    let up = ma(p1, 4.0, &up_plane);
    if flip {
        find_plane(st, p2, p1, &up)
    } else {
        find_plane(st, p1, p2, &up)
    }
}

fn set_border_inward(
    st: &mut PatchState,
    facet: &mut facet_t,
    grid: &cGrid_t,
    i: usize,
    j: usize,
    which: c_int,
) -> ComResult<()> {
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
        _ => return com_err!(ERR_FATAL, c!("CM_SetBorderInward: bad parameter")),
    }

    for k in 0..facet.numBorders() {
        let mut front = 0;
        let mut back = 0;

        for l in 0..num_points {
            let side = point_on_plane_side(st, points[l], facet.borderPlanes[k]);
            if side == SIDE_FRONT {
                front += 1;
            }
            if side == SIDE_BACK {
                back += 1;
            }
        }

        if front != 0 && back == 0 {
            facet.borderInward[k] = 1;
        } else if back != 0 && front == 0 {
            facet.borderInward[k] = 0;
        } else if front == 0 && back == 0 {
            // flat side border
            facet.borderPlanes[k] = -1;
        } else {
            // bisecting side border
            com_dprintf!(c!("WARNING: CM_SetBorderInward: mixed plane sides\n"));
            facet.borderInward[k] = 0;
            if !st.debug_block {
                st.debug_block = true;
                st.debug_block_points[0] = pts[i][j];
                st.debug_block_points[1] = pts[i + 1][j];
                st.debug_block_points[2] = pts[i + 1][j + 1];
                st.debug_block_points[3] = pts[i][j + 1];
            }
        }
    }
    Ok(())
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
fn validate_facet(st: &PatchState, facet: &facet_t) -> ComResult<bool> {
    if facet.surfacePlane == -1 {
        return Ok(false);
    }

    let mut plane = st.planes[facet.surfacePlane as usize].plane;
    let mut w = base_winding_for_plane(&plane, plane[3])?;
    for j in 0..facet.numBorders() {
        let bp = facet.borderPlanes[j];
        if bp == -1 {
            return Ok(false);
        }
        plane = st.planes[bp as usize].plane;
        if facet.borderInward[j] == 0 {
            outward(&mut plane);
        }
        match chop_winding(&w, &plane, plane[3], 0.1f32)? {
            Some(c) => w = c,
            None => return Ok(false), // winding was completely chopped away
        }
    }

    // see if the facet is unreasonably large
    let (mins, maxs) = winding_bounds(&w);
    let bounds = [mins, maxs];

    for j in 0..3 {
        if bounds[1][j] - bounds[0][j] > MAX_MAP_BOUNDS {
            return Ok(false); // we must be missing a plane
        }
        if bounds[0][j] >= MAX_MAP_BOUNDS {
            return Ok(false);
        }
        if bounds[1][j] <= -MAX_MAP_BOUNDS {
            return Ok(false);
        }
    }
    Ok(true) // winding is fine
}

/// Appends a border to the facet (an inward flag as the plane found says).
fn push_border(st: &mut PatchState, facet: &mut facet_t, plane: &[f32; 4]) -> ComResult<()> {
    if facet.numBorders() > MAX_BORDERS {
        com_printf!(c!("ERROR: too many bevels\n"));
    }
    let (num, flipped) = CM_FindPlane2(st, plane)?;
    facet.borderPlanes.push(num);
    facet.borderNoAdjust.push(0);
    facet.borderInward.push(flipped);
    Ok(())
}

/// Whether any of the facet's borders is the plane.
fn border_present(st: &PatchState, facet: &facet_t, plane: &[f32; 4]) -> bool {
    facet.borderPlanes.iter().any(|&b| CM_PlaneEqual(&st.planes[b as usize], plane).is_some())
}

fn CM_AddFacetBevels(st: &mut PatchState, facet: &mut facet_t) -> ComResult<()> {
    let mut plane = st.planes[facet.surfacePlane as usize].plane;

    let mut w = base_winding_for_plane(&plane, plane[3])?;
    for j in 0..facet.numBorders() {
        let bp = facet.borderPlanes[j];
        if bp == facet.surfacePlane {
            continue;
        }
        plane = st.planes[bp as usize].plane;
        if facet.borderInward[j] == 0 {
            outward(&mut plane);
        }
        match chop_winding(&w, &plane, plane[3], 0.1f32)? {
            Some(c) => w = c,
            None => return Ok(()),
        }
    }

    let (mins, maxs) = winding_bounds(&w);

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
            if CM_PlaneEqual(&st.planes[facet.surfacePlane as usize], &plane).is_some() {
                dir += 2;
                continue;
            }
            // see if the plane is allready present
            if !border_present(st, facet, &plane) {
                push_border(st, facet, &plane)?;
            }
            dir += 2;
        }
    }
    //
    // add the edge bevels
    //
    // test the non-axial plane edges
    let wpts = w.points();
    for j in 0..wpts.len() {
        let k = (j + 1) % wpts.len();
        let mut vec = sub(&wpts[j], &wpts[k]);
        // if it's a degenerate edge
        if (normalize_x87(&mut vec) as f64) < 0.5 {
            continue;
        }
        CM_SnapVector(&mut vec);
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
                if (normalize_x87(&mut plane) as f64) < 0.5 {
                    dir += 2;
                    continue;
                }
                // the x87 code tests the points against the distance it
                // has before storing it as a float
                let dist = dot_x87(&wpts[j], &plane);
                plane[3] = dist as f32;

                // if all the points of the facet winding are
                // behind this plane, it is a proper edge bevel
                if wpts.iter().any(|p| dot_x87(p, &plane) - dist > 0.1) {
                    // a point in front
                    dir += 2;
                    continue;
                }

                // if it's the surface plane
                if CM_PlaneEqual(&st.planes[facet.surfacePlane as usize], &plane).is_some() {
                    dir += 2;
                    continue;
                }
                // see if the plane is allready present
                if !border_present(st, facet, &plane) {
                    let n = facet.numBorders();
                    push_border(st, facet, &plane)?;

                    for k in 0..n {
                        if facet.borderPlanes[n] == facet.borderPlanes[k] {
                            com_printf!(c!("WARNING: bevel plane already used\n"));
                        }
                    }

                    //
                    let mut newplane = st.planes[facet.borderPlanes[n] as usize].plane;
                    if facet.borderInward[n] == 0 {
                        let ng = neg(&newplane);
                        newplane = [ng[0], ng[1], ng[2], -newplane[3]];
                    }
                    if chop_winding(&w, &newplane, newplane[3], 0.1f32)?.is_none() {
                        com_dprintf!(c!("WARNING: CM_AddFacetBevels... invalid bevel\n"));
                        // numBorders is not incremented: the entry is
                        // overwritten by the next
                        facet.borderPlanes.pop();
                        facet.borderNoAdjust.pop();
                        facet.borderInward.pop();
                        dir += 2;
                        continue;
                    }
                    //
                    // already got a bevel
                    //					break;
                }
                dir += 2;
            }
        }
    }

    // add opposite plane
    facet.borderPlanes.push(facet.surfacePlane);
    facet.borderNoAdjust.push(0);
    facet.borderInward.push(1);
    Ok(())
}

/// The error for a facet beyond the last the arrays hold.
fn check_facet_room(st: &PatchState) -> ComResult<()> {
    if st.facets.len() == MAX_FACETS {
        return com_err!(ERR_DROP, c!("MAX_FACETS"));
    }
    Ok(())
}

fn finish_facet(st: &mut PatchState, mut facet: facet_t) -> ComResult<()> {
    if validate_facet(st, &facet)? {
        CM_AddFacetBevels(st, &mut facet)?;
        st.facets.push(facet);
    }
    Ok(())
}

fn patch_collide_from_grid(st: &mut PatchState, grid: &cGrid_t, pf: &mut patchCollide_t) -> ComResult<()> {
    let mut gp: Box<GridPlanes> = Box::new([[[0; 2]; MAX_GRID_SIZE as usize]; MAX_GRID_SIZE as usize]);
    let pts = &grid.points;
    let (w, h) = (grid.width as usize, grid.height as usize);

    st.planes.clear();
    st.facets.clear();

    // find the planes for each triangle of the grid
    for i in 0..w.saturating_sub(1) {
        for j in 0..h.saturating_sub(1) {
            gp[i][j][0] = find_plane(st, &pts[i][j], &pts[i + 1][j], &pts[i + 1][j + 1])?;
            gp[i][j][1] = find_plane(st, &pts[i + 1][j + 1], &pts[i][j + 1], &pts[i][j])?;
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
                borders[EN_TOP] = edge_plane_num(st, grid, &gp, i, j, 0)?;
            }

            borders[EN_BOTTOM] = -1;
            if j + 2 < h {
                borders[EN_BOTTOM] = gp[i][j + 1][0];
            } else if grid.wrapHeight != 0 {
                borders[EN_BOTTOM] = gp[i][0][0];
            }
            no_adjust[EN_BOTTOM] = (borders[EN_BOTTOM] == gp[i][j][1]) as c_int;
            if borders[EN_BOTTOM] == -1 || no_adjust[EN_BOTTOM] != 0 {
                borders[EN_BOTTOM] = edge_plane_num(st, grid, &gp, i, j, 2)?;
            }

            borders[EN_LEFT] = -1;
            if i > 0 {
                borders[EN_LEFT] = gp[i - 1][j][0];
            } else if grid.wrapWidth != 0 {
                borders[EN_LEFT] = gp[w - 2][j][0];
            }
            no_adjust[EN_LEFT] = (borders[EN_LEFT] == gp[i][j][1]) as c_int;
            if borders[EN_LEFT] == -1 || no_adjust[EN_LEFT] != 0 {
                borders[EN_LEFT] = edge_plane_num(st, grid, &gp, i, j, 3)?;
            }

            borders[EN_RIGHT] = -1;
            if i + 2 < w {
                borders[EN_RIGHT] = gp[i + 1][j][1];
            } else if grid.wrapWidth != 0 {
                borders[EN_RIGHT] = gp[0][j][1];
            }
            no_adjust[EN_RIGHT] = (borders[EN_RIGHT] == gp[i][j][0]) as c_int;
            if borders[EN_RIGHT] == -1 || no_adjust[EN_RIGHT] != 0 {
                borders[EN_RIGHT] = edge_plane_num(st, grid, &gp, i, j, 1)?;
            }

            check_facet_room(st)?;

            if gp[i][j][0] == gp[i][j][1] {
                if gp[i][j][0] == -1 {
                    continue; // degenrate
                }
                let mut facet = facet_t::new(
                    gp[i][j][0],
                    &[
                        (borders[EN_TOP], no_adjust[EN_TOP]),
                        (borders[EN_RIGHT], no_adjust[EN_RIGHT]),
                        (borders[EN_BOTTOM], no_adjust[EN_BOTTOM]),
                        (borders[EN_LEFT], no_adjust[EN_LEFT]),
                    ],
                );
                set_border_inward(st, &mut facet, grid, i, j, -1)?;
                finish_facet(st, facet)?;
            } else {
                // two seperate triangles
                let mut third = gp[i][j][1];
                if third == -1 {
                    third = borders[EN_BOTTOM];
                    if third == -1 {
                        third = edge_plane_num(st, grid, &gp, i, j, 4)?;
                    }
                }
                let mut facet = facet_t::new(
                    gp[i][j][0],
                    &[(borders[EN_TOP], no_adjust[EN_TOP]), (borders[EN_RIGHT], no_adjust[EN_RIGHT]), (third, 0)],
                );
                set_border_inward(st, &mut facet, grid, i, j, 0)?;
                finish_facet(st, facet)?;

                check_facet_room(st)?;

                let mut third = gp[i][j][0];
                if third == -1 {
                    third = borders[EN_TOP];
                    if third == -1 {
                        third = edge_plane_num(st, grid, &gp, i, j, 5)?;
                    }
                }
                let mut facet = facet_t::new(
                    gp[i][j][1],
                    &[(borders[EN_BOTTOM], no_adjust[EN_BOTTOM]), (borders[EN_LEFT], no_adjust[EN_LEFT]), (third, 0)],
                );
                set_border_inward(st, &mut facet, grid, i, j, 1)?;
                finish_facet(st, facet)?;
            }
        }
    }

    // copy the results out
    pf.facets = std::mem::take(&mut st.facets);
    pf.planes = std::mem::take(&mut st.planes);
    Ok(())
}

/// Creates an internal structure that will be used to perform
/// collision detection with a patch mesh.
///
/// Points is packed as concatenated rows.
pub fn CM_GeneratePatchCollide(width: c_int, height: c_int, points: &[vec3_t]) -> ComResult<patchCollide_t> {
    if width <= 2 || height <= 2 || points.is_empty() || points.len() < width as usize * height as usize {
        return com_err!(ERR_DROP, c!("CM_GeneratePatchFacets: bad parameters: (%i, %i, %p)"), width, height, points.as_ptr() as usize,);
    }

    if width & 1 == 0 || height & 1 == 0 {
        return com_err!(ERR_DROP, c!("CM_GeneratePatchFacets: even sizes are invalid for quadratic meshes"),);
    }

    if width > MAX_GRID_SIZE || height > MAX_GRID_SIZE {
        return com_err!(ERR_DROP, c!("CM_GeneratePatchFacets: source is > MAX_GRID_SIZE"),);
    }

    // build a grid
    let mut grid = Box::<cGrid_t>::default();
    grid.width = width;
    grid.height = height;
    grid.wrapWidth = 0;
    grid.wrapHeight = 0;
    for i in 0..width as usize {
        for j in 0..height as usize {
            grid.points[i][j] = points[j * width as usize + i];
        }
    }

    // subdivide the grid
    set_grid_wrap_width(&mut grid);
    subdivide_grid_columns(&mut grid);
    remove_degenerate_columns(&mut grid);

    transpose_grid(&mut grid);

    set_grid_wrap_width(&mut grid);
    subdivide_grid_columns(&mut grid);
    remove_degenerate_columns(&mut grid);

    // we now have a grid of points exactly on the curve
    // the aproximate surface defined by these points will be
    // collided against
    let mut pf =
        patchCollide_t { bounds: [[0.0; 3]; 2], planes: Vec::new(), facets: Vec::new(), id: 0, blocks: 0 };
    let [mins, maxs] = &mut pf.bounds;
    ClearBounds(mins, maxs);
    for i in 0..grid.width as usize {
        for j in 0..grid.height as usize {
            AddPointToBounds(&grid.points[i][j], mins, maxs);
        }
    }

    pf.blocks = (grid.width - 1) * (grid.height - 1);

    // generate a bsp tree for the surface
    {
        let mut st = ps();
        st.next_id = st.next_id.wrapping_add(1);
        pf.id = st.next_id;
        patch_collide_from_grid(&mut st, &grid, &mut pf)?;
    }
    // expand by one unit for epsilon purposes
    pf.bounds[0][0] -= 1.0;
    pf.bounds[0][1] -= 1.0;
    pf.bounds[0][2] -= 1.0;

    pf.bounds[1][0] += 1.0;
    pf.bounds[1][1] += 1.0;
    pf.bounds[1][2] += 1.0;

    Ok(pf)
}

// TRACE TESTING

/// special case for point traces because the patch collide "brushes" have no volume
pub fn CM_TracePointThroughPatchCollide(tw: &mut traceWork_t, pc: &patchCollide_t) -> ComResult<()> {
    if cm_playerCurveClip.get().integer() == 0 || tw.isPoint == 0 {
        return Ok(());
    }

    let mut guard = ps();
    let st = &mut *guard;
    let front_facing = &mut st.front_facing;
    let intersection = &mut st.intersection;
    front_facing.clear();
    front_facing.resize(pc.planes.len(), false);
    intersection.clear();
    intersection.resize(pc.planes.len(), 0.0);

    // determine the trace's relationship to all planes
    for (i, planes) in pc.planes.iter().enumerate() {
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
    for (fi, facet) in pc.facets.iter().enumerate() {
        let sp = facet.surfacePlane as usize;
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
        while j < facet.numBorders() {
            let k = facet.borderPlanes[j] as usize;
            let inward = facet.borderInward[j];
            if (front_facing[k] as c_int ^ inward) != 0 {
                if intersection[k] > intersect {
                    break;
                }
            } else if intersection[k] < intersect {
                break;
            }
            j += 1;
        }
        if j == facet.numBorders() {
            // we hit this facet
            if debug_update_enabled(&CV_TRACE_POINT)? {
                set_debug_hit(&mut st.debug_patch_collide, pc, fi);
            }
            let planes = &pc.planes[sp];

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
    Ok(())
}

/// debugPatchCollide = pc; debugFacet = facet: the copy of pc is kept
/// until another patch collide is hit.
fn set_debug_hit(debug: &mut Option<(patchCollide_t, usize)>, pc: &patchCollide_t, facet: usize) {
    match debug {
        Some((d, f)) if d.id == pc.id => *f = facet,
        _ => *debug = Some((pc.clone(), facet)),
    }
}

/// Whether the facet plane is relevant to the trace, and whether it is
/// where the trace enters the facet (None: the trace is outside the
/// facet).
pub fn CM_CheckFacetPlane(
    plane: &[f32; 4],
    start: &vec3_t,
    end: &vec3_t,
    enter_frac: &mut f32,
    leave_frac: &mut f32,
) -> Option<bool> {
    let mut hit = false;

    let d1 = dot(start, plane) - plane[3];
    let d2 = dot(end, plane) - plane[3];

    // if completely in front of face, no intersection with the entire facet
    if d1 > 0.0 && (d2 as f64 >= SURFACE_CLIP_EPSILON || d2 >= d1) {
        return None;
    }

    // if it doesn't cross the plane, the plane isn't relevent
    if d1 <= 0.0 && d2 <= 0.0 {
        return Some(hit);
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
            hit = true;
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
    Some(hit)
}

/// The plane of a facet border, facing out of the facet, and the
/// patch plane it is from.
#[inline]
fn border_plane<'a>(pc: &'a patchCollide_t, facet: &facet_t, j: usize) -> (&'a patchPlane_t, [f32; 4]) {
    let planes = &pc.planes[facet.borderPlanes[j] as usize];
    let p = &planes.plane;
    let plane = if facet.borderInward[j] != 0 {
        let n = neg(p);
        [n[0], n[1], n[2], -p[3]]
    } else {
        *p
    };
    (planes, plane)
}

pub fn CM_TraceThroughPatchCollide(tw: &mut traceWork_t, pc: &patchCollide_t) -> ComResult<()> {
    if tw.isPoint != 0 {
        CM_TracePointThroughPatchCollide(tw, pc)?;
        return Ok(());
    }

    let mut bestplane = [0f32; 4];
    for (fi, facet) in pc.facets.iter().enumerate() {
        let mut enter_frac: f32 = -1.0;
        let mut leave_frac: f32 = 1.0;
        let mut hitnum: c_int = -1;
        //
        let planes = &pc.planes[facet.surfacePlane as usize];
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

        let Some(hit) = CM_CheckFacetPlane(&plane, &startp, &endp, &mut enter_frac, &mut leave_frac) else {
            continue;
        };
        if hit {
            bestplane = plane;
        }

        let mut j = 0;
        while j < facet.numBorders() {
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
                let offset = dot(&tw.offsets[planes.signbits as usize], &plane);
                plane[3] = (plane[3] as f64 + (offset as f64).abs()) as f32;
                startp = tw.start;
                endp = tw.end;
            }

            let Some(hit) = CM_CheckFacetPlane(&plane, &startp, &endp, &mut enter_frac, &mut leave_frac) else {
                break;
            };
            if hit {
                hitnum = j as c_int;
                bestplane = plane;
            }
            j += 1;
        }
        if j < facet.numBorders() {
            continue;
        }
        // never clip against the back side
        if hitnum == facet.numBorders() as c_int - 1 {
            continue;
        }

        if enter_frac < leave_frac && enter_frac >= 0.0 && enter_frac < tw.trace.fraction {
            if enter_frac < 0.0 {
                enter_frac = 0.0;
            }
            if debug_update_enabled(&CV_TRACE)? {
                set_debug_hit(&mut ps().debug_patch_collide, pc, fi);
            }

            tw.trace.fraction = enter_frac;
            copy3(&bestplane, &mut tw.trace.plane.normal);
            tw.trace.plane.dist = bestplane[3];
        }
    }
    Ok(())
}

// POSITION TEST

pub fn CM_PositionTestInPatchCollide(tw: &traceWork_t, pc: &patchCollide_t) -> bool {
    if tw.isPoint != 0 {
        return false;
    }
    //
    for facet in &pc.facets {
        let planes = &pc.planes[facet.surfacePlane as usize];
        let mut plane = planes.plane;
        let startp;
        if tw.sphere.use_ != 0 {
            // adjust the plane distance apropriately for radius
            plane[3] += tw.sphere.radius;

            // find the closest point on the capsule to the plane
            let t = dot(&plane, &tw.sphere.offset);
            startp = if t > 0.0 { sub(&tw.start, &tw.sphere.offset) } else { add(&tw.start, &tw.sphere.offset) };
        } else {
            let offset = dot(&tw.offsets[planes.signbits as usize], &plane);
            plane[3] -= offset;
            startp = tw.start;
        }

        if dot(&plane, &startp) - plane[3] > 0.0f32 {
            continue;
        }

        let mut j = 0;
        while j < facet.numBorders() {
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
                let offset = dot(&tw.offsets[planes.signbits as usize], &plane);
                plane[3] = (plane[3] as f64 + (offset as f64).abs()) as f32;
                tw.start
            };

            if dot(&plane, &startp) - plane[3] > 0.0f32 {
                break;
            }
            j += 1;
        }
        if j < facet.numBorders() {
            continue;
        }
        // inside this patch facet
        return true;
    }
    false
}

// DEBUGGING

/// Called from the renderer. `draw_poly(color, points)` draws a polygon.
/// With r_debugSurface 1 it draws the patch collide's facet and returns
/// true; otherwise it returns false: the bots' debug polygons
/// (BotDrawDebugPolygons, the server's) are the caller's to draw, with
/// r_debugSurface's value.
pub fn CM_DrawDebugSurface(draw_poly: &mut dyn FnMut(c_int, &[vec3_t])) -> ComResult<bool> {
    let mins: [f32; 3] = [-15.0, -15.0, -28.0];
    let maxs: [f32; 3] = [15.0, 15.0, 28.0];

    if CV_DEBUG_SURFACE.try_get().is_none() {
        CV_DEBUG_SURFACE.set(Some(Cvar_Get(c"r_debugSurface", c"0", 0)?));
    }

    if CV_DEBUG_SURFACE.get().integer() != 1 {
        return Ok(false);
    }

    let (pc, debug_facet, debug_block_points) = {
        let st = ps();
        let Some((pc, f)) = st.debug_patch_collide.clone() else {
            return Ok(true);
        };
        (pc, f, st.debug_block_points)
    };

    if CV_DEBUG_SIZE.try_get().is_none() {
        CV_DEBUG_SIZE.set(Some(Cvar_Get(c"cm_debugSize", c"2", 0)?));
    }
    let debug_size = CV_DEBUG_SIZE.get().value();

    // the corner of the box on the plane's front, pushed onto the plane
    let push = |plane: &mut [f32; 4], sign: f64| {
        let mut v1 = [0f32; 3];
        for n in 0..3 {
            v1[n] = if plane[n] > 0.0 { maxs[n] } else { mins[n] };
        }
        let v2 = neg(&plane[..]);
        plane[3] = (plane[3] as f64 + sign * dot_x87(&v1, &v2).abs()) as f32;
    };

    for (fi, facet) in pc.facets.iter().enumerate() {
        let n = facet.numBorders();
        for k in 0..n + 1 {
            let (planenum, inward) =
                if k < n { (facet.borderPlanes[k], facet.borderInward[k]) } else { (facet.surfacePlane, 0) };

            let mut plane = pc.planes[planenum as usize].plane;
            if inward != 0 {
                outward(&mut plane);
            }

            plane[3] += debug_size;
            push(&mut plane, 1.0);

            let mut w = Some(base_winding_for_plane(&plane, plane[3])?);

            let mut j = 0;
            while j < n + 1 && w.is_some() {
                let (curplanenum, curinward) =
                    if j < n { (facet.borderPlanes[j], facet.borderInward[j]) } else { (facet.surfacePlane, 0) };
                j += 1;
                //
                if curplanenum == planenum {
                    continue;
                }

                plane = pc.planes[curplanenum as usize].plane;
                if curinward == 0 {
                    outward(&mut plane);
                }
                plane[3] -= debug_size;
                push(&mut plane, -1.0);

                w = chop_winding(w.as_ref().unwrap(), &plane, plane[3], 0.1f32)?;
            }
            if let Some(w) = w {
                let color = if fi == debug_facet { 4 } else { 1 };
                draw_poly(color, w.points());
            } else {
                com_printf!(c!("winding chopped away by border planes\n"));
            }
        }
    }

    // draw the debug block
    let p = debug_block_points;
    draw_poly(2, &[p[0], p[1], p[2]]);
    draw_poly(2, &[p[2], p[3], p[0]]);
    Ok(true)
}
