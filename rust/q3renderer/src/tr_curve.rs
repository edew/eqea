//! tr_curve.c: turns a raw grid of patch control points read from the map
//! file into a srfGridMesh_t ready for rendering.
//!
//! The level of detail solution is direction independent, based only on
//! subdivided distance from the true curve.
//!
//! The control-point scratch grids (`MAC_STATIC drawVert_t
//! ctrl[MAX_GRID_SIZE][MAX_GRID_SIZE]`, 186 KB) are statics here, as the C
//! makes them on the Mac (MAC_STATIC); the C on Linux has them on the
//! stack. None of these functions is reentrant, and only the parts written
//! first are read, so it makes no difference.
//!
//! Found in the C (kept, defined): the colinear-column cull loops shift
//! the columns down without rechecking index `i`, so of two adjacent
//! colinear columns only the first is removed.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_init::r_subdivisions;
use crate::tr_main::Renderer;
use q3shared::q_math::{AddPointToBounds, ClearBounds, VectorNormalize, VectorNormalize2};

/// tr_curve.c's file statics, in the [`Renderer`](crate::tr_main::Renderer).
pub struct CurveScratch {
    pub(crate) subdivide_ctrl: Ctrl,
    pub(crate) insert_column_ctrl: Ctrl,
    pub(crate) insert_row_ctrl: Ctrl,
}

impl CurveScratch {
    pub(crate) const fn new() -> Self {
        CurveScratch {
            subdivide_ctrl: unsafe { zeroed() },
            insert_column_ctrl: unsafe { zeroed() },
            insert_row_ctrl: unsafe { zeroed() },
        }
    }
}

const MGS: usize = MAX_GRID_SIZE as usize;
type Ctrl = [[drawVert_t; MGS]; MGS];
type ErrorTable = [[f32; MGS]; 2];

/*
============
LerpDrawVert
============
*/
unsafe fn LerpDrawVert(a: *const drawVert_t, b: *const drawVert_t, out: *mut drawVert_t) {
    (*out).xyz[0] = 0.5f32 * ((*a).xyz[0] + (*b).xyz[0]);
    (*out).xyz[1] = 0.5f32 * ((*a).xyz[1] + (*b).xyz[1]);
    (*out).xyz[2] = 0.5f32 * ((*a).xyz[2] + (*b).xyz[2]);

    (*out).st[0] = 0.5f32 * ((*a).st[0] + (*b).st[0]);
    (*out).st[1] = 0.5f32 * ((*a).st[1] + (*b).st[1]);

    (*out).lightmap[0] = 0.5f32 * ((*a).lightmap[0] + (*b).lightmap[0]);
    (*out).lightmap[1] = 0.5f32 * ((*a).lightmap[1] + (*b).lightmap[1]);

    (*out).color[0] = (((*a).color[0] as c_int + (*b).color[0] as c_int) >> 1) as byte;
    (*out).color[1] = (((*a).color[1] as c_int + (*b).color[1] as c_int) >> 1) as byte;
    (*out).color[2] = (((*a).color[2] as c_int + (*b).color[2] as c_int) >> 1) as byte;
    (*out).color[3] = (((*a).color[3] as c_int + (*b).color[3] as c_int) >> 1) as byte;
}

/*
============
Transpose
============
*/
unsafe fn Transpose(width: c_int, height: c_int, ctrl: *mut Ctrl) {
    let ctrl = &mut *ctrl;
    let (width, height) = (width as usize, height as usize);

    if width > height {
        for i in 0..height {
            for j in (i + 1)..width {
                if j < height {
                    // swap the value
                    let temp = ctrl[j][i];
                    ctrl[j][i] = ctrl[i][j];
                    ctrl[i][j] = temp;
                } else {
                    // just copy
                    ctrl[j][i] = ctrl[i][j];
                }
            }
        }
    } else {
        for i in 0..width {
            for j in (i + 1)..height {
                if j < width {
                    // swap the value
                    let temp = ctrl[i][j];
                    ctrl[i][j] = ctrl[j][i];
                    ctrl[j][i] = temp;
                } else {
                    // just copy
                    ctrl[i][j] = ctrl[j][i];
                }
            }
        }
    }
}

/*
=================
MakeMeshNormals

Handles all the complicated wrapping and degenerate cases
=================
*/
static neighbors: [[c_int; 2]; 8] = [[0, 1], [1, 1], [1, 0], [1, -1], [0, -1], [-1, -1], [-1, 0], [-1, 1]];

unsafe fn MakeMeshNormals(width: c_int, height: c_int, ctrl: *mut Ctrl) {
    let ctrl = &mut *ctrl;
    let mut normal: vec3_t = [0.0; 3];
    let mut sum: vec3_t = [0.0; 3];
    let mut base: vec3_t = [0.0; 3];
    let mut delta: vec3_t = [0.0; 3];
    let mut around: [vec3_t; 8] = [[0.0; 3]; 8];
    let mut temp: vec3_t = [0.0; 3];
    let mut good: [qboolean; 8] = [qfalse; 8];
    let mut wrapWidth: qboolean;
    let mut wrapHeight: qboolean;
    let mut len: f32;

    wrapWidth = qfalse;
    let mut i: c_int = 0;
    while i < height {
        VectorSubtract(&ctrl[i as usize][0].xyz, &ctrl[i as usize][(width - 1) as usize].xyz, &mut delta);
        len = VectorLengthSquared(&delta);
        if len as f64 > 1.0 {
            break;
        }
        i += 1;
    }
    if i == height {
        wrapWidth = qtrue;
    }

    wrapHeight = qfalse;
    i = 0;
    while i < width {
        VectorSubtract(&ctrl[0][i as usize].xyz, &ctrl[(height - 1) as usize][i as usize].xyz, &mut delta);
        len = VectorLengthSquared(&delta);
        if len as f64 > 1.0 {
            break;
        }
        i += 1;
    }
    if i == width {
        wrapHeight = qtrue;
    }

    i = 0;
    while i < width {
        let mut j: c_int = 0;
        while j < height {
            let mut count = 0;
            // dv = &ctrl[j][i]
            VectorCopy(&ctrl[j as usize][i as usize].xyz, &mut base);
            for k in 0..8 {
                VectorClear(&mut around[k]);
                good[k] = qfalse;

                let mut dist: c_int = 1;
                while dist <= 3 {
                    let mut x = i + neighbors[k][0] * dist;
                    let mut y = j + neighbors[k][1] * dist;
                    if wrapWidth != 0 {
                        if x < 0 {
                            x = width - 1 + x;
                        } else if x >= width {
                            x = 1 + x - width;
                        }
                    }
                    if wrapHeight != 0 {
                        if y < 0 {
                            y = height - 1 + y;
                        } else if y >= height {
                            y = 1 + y - height;
                        }
                    }

                    if x < 0 || x >= width || y < 0 || y >= height {
                        break; // edge of patch
                    }
                    VectorSubtract(&ctrl[y as usize][x as usize].xyz, &base, &mut temp);
                    if VectorNormalize2(temp.as_ptr(), temp.as_mut_ptr()) == 0.0 {
                        dist += 1;
                        continue; // degenerate edge, get more dist
                    } else {
                        good[k] = qtrue;
                        VectorCopy(&temp, &mut around[k]);
                        break; // good edge
                    }
                }
            }

            VectorClear(&mut sum);
            for k in 0..8usize {
                if good[k] == 0 || good[(k + 1) & 7] == 0 {
                    continue; // didn't get two points
                }
                CrossProduct(&around[(k + 1) & 7], &around[k], &mut normal);
                if VectorNormalize2(normal.as_ptr(), normal.as_mut_ptr()) == 0.0 {
                    continue;
                }
                VectorAdd(addr_of_mut!(normal), addr_of_mut!(sum), addr_of_mut!(sum));
                count += 1;
            }
            if count == 0 {
                //printf("bad normal\n");
                count = 1;
            }
            let _ = count;
            VectorNormalize2(sum.as_ptr(), ctrl[j as usize][i as usize].normal.as_mut_ptr());
            j += 1;
        }
        i += 1;
    }
}

/*
============
InvertCtrl
============
*/
unsafe fn InvertCtrl(width: c_int, height: c_int, ctrl: *mut Ctrl) {
    let ctrl = &mut *ctrl;
    for i in 0..height as usize {
        let mut j: c_int = 0;
        while j < width / 2 {
            let a = j as usize;
            let b = (width - 1 - j) as usize;
            let temp = ctrl[i][a];
            ctrl[i][a] = ctrl[i][b];
            ctrl[i][b] = temp;
            j += 1;
        }
    }
}

/*
=================
InvertErrorTable
=================
*/
unsafe fn InvertErrorTable(errorTable: *mut ErrorTable, width: c_int, height: c_int) {
    let errorTable = &mut *errorTable;
    let copy: ErrorTable = *errorTable;

    for i in 0..width as usize {
        errorTable[1][i] = copy[0][i]; //[width-1-i];
    }

    for i in 0..height as usize {
        errorTable[0][i] = copy[1][height as usize - 1 - i];
    }
}

/*
==================
PutPointsOnCurve
==================
*/
unsafe fn PutPointsOnCurve(ctrl: *mut Ctrl, width: c_int, height: c_int) {
    let ctrl = &mut *ctrl;
    let mut prev: drawVert_t = zeroed();
    let mut next: drawVert_t = zeroed();

    for i in 0..width as usize {
        let mut j: usize = 1;
        while (j as c_int) < height {
            LerpDrawVert(&ctrl[j][i], &ctrl[j + 1][i], &mut prev);
            LerpDrawVert(&ctrl[j][i], &ctrl[j - 1][i], &mut next);
            LerpDrawVert(&prev, &next, &mut ctrl[j][i]);
            j += 2;
        }
    }

    for j in 0..height as usize {
        let mut i: usize = 1;
        while (i as c_int) < width {
            LerpDrawVert(&ctrl[j][i], &ctrl[j][i + 1], &mut prev);
            LerpDrawVert(&ctrl[j][i], &ctrl[j][i - 1], &mut next);
            LerpDrawVert(&prev, &next, &mut ctrl[j][i]);
            i += 2;
        }
    }
}

/*
=================
R_CreateSurfaceGridMesh
=================
*/
pub(crate) unsafe fn R_CreateSurfaceGridMesh(
    width: c_int,
    height: c_int,
    ctrl: *mut [drawVert_t; MGS],
    errorTable: *mut [f32; MGS],
) -> *mut srfGridMesh_t {
    let mut tmpVec: vec3_t = [0.0; 3];

    // copy the results out to a grid
    let size: c_int = (((width.wrapping_mul(height) - 1) as i64 as u64)
        .wrapping_mul(size_of::<drawVert_t>() as u64)
        .wrapping_add(size_of::<srfGridMesh_t>() as u64)) as c_int;

    // PATCH_STITCHING
    let grid = ri!(Malloc(size)) as *mut srfGridMesh_t;
    Com_Memset(grid as *mut c_void, 0, size as usize);

    (*grid).widthLodError = ri!(Malloc(width.wrapping_mul(4))) as *mut f32;
    Com_Memcpy(
        (*grid).widthLodError as *mut c_void,
        (*errorTable.add(0)).as_ptr() as *const c_void,
        width.wrapping_mul(4) as usize,
    );

    (*grid).heightLodError = ri!(Malloc(height.wrapping_mul(4))) as *mut f32;
    Com_Memcpy(
        (*grid).heightLodError as *mut c_void,
        (*errorTable.add(1)).as_ptr() as *const c_void,
        height.wrapping_mul(4) as usize,
    );

    (*grid).width = width;
    (*grid).height = height;
    (*grid).surfaceType = SF_GRID;
    ClearBounds((*grid).meshBounds[0].as_mut_ptr(), (*grid).meshBounds[1].as_mut_ptr());
    let verts = (*grid).verts.as_mut_ptr();
    for i in 0..width {
        for j in 0..height {
            let vert = verts.offset((j * width + i) as isize);
            *vert = (*ctrl.offset(j as isize))[i as usize];
            AddPointToBounds(
                (*vert).xyz.as_ptr(),
                (*grid).meshBounds[0].as_mut_ptr(),
                (*grid).meshBounds[1].as_mut_ptr(),
            );
        }
    }

    // compute local origin and bounds
    VectorAdd(&(*grid).meshBounds[0], &(*grid).meshBounds[1], &mut (*grid).localOrigin);
    VectorScale(addr_of_mut!((*grid).localOrigin), 0.5f32, addr_of_mut!((*grid).localOrigin));
    VectorSubtract(&(*grid).meshBounds[0], &(*grid).localOrigin, &mut tmpVec);
    (*grid).meshRadius = VectorLength(&tmpVec);

    VectorCopy(&(*grid).localOrigin, &mut (*grid).lodOrigin);
    (*grid).lodRadius = (*grid).meshRadius;
    //
    grid
}

/*
=================
R_FreeSurfaceGridMesh
=================
*/
pub(crate) unsafe fn R_FreeSurfaceGridMesh(grid: *mut srfGridMesh_t) {
    ri!(Free((*grid).widthLodError as *mut c_void));
    ri!(Free((*grid).heightLodError as *mut c_void));
    ri!(Free(grid as *mut c_void));
}

/*
=================
R_SubdividePatchToGrid
=================
*/
pub(crate) unsafe fn R_SubdividePatchToGrid(
    r: &mut Renderer,
    mut width: c_int,
    mut height: c_int,
    points: *mut drawVert_t,
) -> *mut srfGridMesh_t {
    let mut prev: drawVert_t = zeroed();
    let mut next: drawVert_t = zeroed();
    let mut mid: drawVert_t = zeroed();
    let mut len: f32;
    let mut maxLen: f32;
    let mut t: c_int;
    let ctrlp: *mut Ctrl = addr_of_mut!(r.curve.subdivide_ctrl);
    let mut errorTable: ErrorTable = [[0.0; MGS]; 2];

    for i in 0..width {
        for j in 0..height {
            (*ctrlp)[j as usize][i as usize] = *points.offset((j * width + i) as isize);
        }
    }

    for dir in 0..2usize {
        for j in 0..MGS {
            errorTable[dir][j] = 0.0;
        }

        // horizontal subdivisions
        let mut j: c_int = 0;
        while j + 2 < width {
            // check subdivided midpoints against control points

            // FIXME: also check midpoints of adjacent patches against the control points
            // this would basically stitch all patches in the same LOD group together.

            maxLen = 0.0;
            let ju = j as usize;
            for i in 0..height as usize {
                let mut midxyz: vec3_t = [0.0; 3];
                let mut midxyz2: vec3_t = [0.0; 3];
                let mut dirv: vec3_t = [0.0; 3];
                let mut projected: vec3_t = [0.0; 3];

                // calculate the point on the curve
                for l in 0..3 {
                    midxyz[l] =
                        ((*ctrlp)[i][ju].xyz[l] + (*ctrlp)[i][ju + 1].xyz[l] * 2.0f32 + (*ctrlp)[i][ju + 2].xyz[l])
                            * 0.25f32;
                }

                // see how far off the line it is
                // using dist-from-line will not account for internal
                // texture warping, but it gives a lot less polygons than
                // dist-from-midpoint
                VectorSubtract(addr_of_mut!(midxyz), &(*ctrlp)[i][ju].xyz, addr_of_mut!(midxyz));
                VectorSubtract(&(*ctrlp)[i][ju + 2].xyz, &(*ctrlp)[i][ju].xyz, &mut dirv);
                VectorNormalize(dirv.as_mut_ptr());

                let d = DotProduct(&midxyz, &dirv);
                VectorScale(&dirv, d, &mut projected);
                VectorSubtract(&midxyz, &projected, &mut midxyz2);
                len = VectorLengthSquared(&midxyz2); // we will do the sqrt later
                if len > maxLen {
                    maxLen = len;
                }
            }

            maxLen = (maxLen as f64).sqrt() as f32;

            // if all the points are on the lines, remove the entire columns
            if maxLen < 0.1f32 {
                errorTable[dir][ju + 1] = 999.0;
                j += 2;
                continue;
            }

            // see if we want to insert subdivided columns
            if width + 2 > MAX_GRID_SIZE {
                errorTable[dir][ju + 1] = 1.0f32 / maxLen;
                j += 2;
                continue; // can't subdivide any more
            }

            if maxLen <= r_subdivisions.get().value() {
                errorTable[dir][ju + 1] = 1.0f32 / maxLen;
                j += 2;
                continue; // didn't need subdivision
            }

            errorTable[dir][ju + 2] = 1.0f32 / maxLen;

            // insert two columns and replace the peak
            width += 2;
            for i in 0..height as usize {
                LerpDrawVert(&(*ctrlp)[i][ju], &(*ctrlp)[i][ju + 1], &mut prev);
                LerpDrawVert(&(*ctrlp)[i][ju + 1], &(*ctrlp)[i][ju + 2], &mut next);
                LerpDrawVert(&prev, &next, &mut mid);

                let mut k = width - 1;
                while k > j + 3 {
                    (*ctrlp)[i][k as usize] = (*ctrlp)[i][(k - 2) as usize];
                    k -= 1;
                }
                (*ctrlp)[i][ju + 1] = prev;
                (*ctrlp)[i][ju + 2] = mid;
                (*ctrlp)[i][ju + 3] = next;
            }

            // back up and recheck this set again, it may need more subdivision
            j -= 2;

            j += 2;
        }

        Transpose(width, height, ctrlp);
        t = width;
        width = height;
        height = t;
    }

    // put all the aproximating points on the curve
    PutPointsOnCurve(ctrlp, width, height);

    // cull out any rows or columns that are colinear
    let mut i: c_int = 1;
    while i < width - 1 {
        if errorTable[0][i as usize] != 999.0 {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < width {
            for k in 0..height as usize {
                (*ctrlp)[k][(j - 1) as usize] = (*ctrlp)[k][j as usize];
            }
            errorTable[0][(j - 1) as usize] = errorTable[0][j as usize];
            j += 1;
        }
        width -= 1;
        i += 1;
    }

    i = 1;
    while i < height - 1 {
        if errorTable[1][i as usize] != 999.0 {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < height {
            for k in 0..width as usize {
                (*ctrlp)[(j - 1) as usize][k] = (*ctrlp)[j as usize][k];
            }
            errorTable[1][(j - 1) as usize] = errorTable[1][j as usize];
            j += 1;
        }
        height -= 1;
        i += 1;
    }

    // #if 1
    // flip for longest tristrips as an optimization
    // the results should be visually identical with or
    // without this step
    if height > width {
        Transpose(width, height, ctrlp);
        InvertErrorTable(&mut errorTable, width, height);
        t = width;
        width = height;
        height = t;
        InvertCtrl(width, height, ctrlp);
    }
    // #endif

    // calculate normals
    MakeMeshNormals(width, height, ctrlp);

    R_CreateSurfaceGridMesh(width, height, (*ctrlp).as_mut_ptr(), errorTable.as_mut_ptr())
}

/*
===============
R_GridInsertColumn
===============
*/
pub(crate) unsafe fn R_GridInsertColumn(
    r: &mut Renderer,
    mut grid: *mut srfGridMesh_t,
    column: c_int,
    row: c_int,
    point: *mut vec_t,
    loderror: f32,
) -> *mut srfGridMesh_t {
    let ctrlp: *mut Ctrl = addr_of_mut!(r.curve.insert_column_ctrl);
    let ctrl = &mut *ctrlp;
    let mut errorTable: ErrorTable = [[0.0; MGS]; 2];
    let mut lodOrigin: vec3_t = [0.0; 3];

    let mut oldwidth: c_int = 0;
    let width = (*grid).width + 1;
    if width > MAX_GRID_SIZE {
        return null_mut();
    }
    let height = (*grid).height;
    let gw = (*grid).width;
    let verts = (*grid).verts.as_mut_ptr();
    for i in 0..width {
        if i == column {
            //insert new column
            for j in 0..(*grid).height {
                LerpDrawVert(
                    verts.offset((j * gw + i - 1) as isize),
                    verts.offset((j * gw + i) as isize),
                    &mut ctrl[j as usize][i as usize],
                );
                if j == row {
                    VectorCopy(point, &mut ctrl[j as usize][i as usize].xyz);
                }
            }
            errorTable[0][i as usize] = loderror;
            continue;
        }
        errorTable[0][i as usize] = *(*grid).widthLodError.offset(oldwidth as isize);
        for j in 0..(*grid).height {
            ctrl[j as usize][i as usize] = *verts.offset((j * gw + oldwidth) as isize);
        }
        oldwidth += 1;
    }
    for j in 0..(*grid).height {
        errorTable[1][j as usize] = *(*grid).heightLodError.offset(j as isize);
    }
    // put all the aproximating points on the curve
    //PutPointsOnCurve( ctrl, width, height );
    // calculate normals
    MakeMeshNormals(width, height, ctrlp);

    VectorCopy(&(*grid).lodOrigin, &mut lodOrigin);
    let lodRadius = (*grid).lodRadius;
    // free the old grid
    R_FreeSurfaceGridMesh(grid);
    // create a new grid
    grid = R_CreateSurfaceGridMesh(width, height, (*ctrlp).as_mut_ptr(), errorTable.as_mut_ptr());
    (*grid).lodRadius = lodRadius;
    VectorCopy(&lodOrigin, &mut (*grid).lodOrigin);
    grid
}

/*
===============
R_GridInsertRow
===============
*/
pub(crate) unsafe fn R_GridInsertRow(
    r: &mut Renderer,
    mut grid: *mut srfGridMesh_t,
    row: c_int,
    column: c_int,
    point: *mut vec_t,
    loderror: f32,
) -> *mut srfGridMesh_t {
    let ctrlp: *mut Ctrl = addr_of_mut!(r.curve.insert_row_ctrl);
    let ctrl = &mut *ctrlp;
    let mut errorTable: ErrorTable = [[0.0; MGS]; 2];
    let mut lodOrigin: vec3_t = [0.0; 3];

    let mut oldheight: c_int = 0;
    let width = (*grid).width;
    let height = (*grid).height + 1;
    if height > MAX_GRID_SIZE {
        return null_mut();
    }
    let gw = (*grid).width;
    let verts = (*grid).verts.as_mut_ptr();
    for i in 0..height {
        if i == row {
            //insert new row
            for j in 0..(*grid).width {
                LerpDrawVert(
                    verts.offset(((i - 1) * gw + j) as isize),
                    verts.offset((i * gw + j) as isize),
                    &mut ctrl[i as usize][j as usize],
                );
                if j == column {
                    VectorCopy(point, &mut ctrl[i as usize][j as usize].xyz);
                }
            }
            errorTable[1][i as usize] = loderror;
            continue;
        }
        errorTable[1][i as usize] = *(*grid).heightLodError.offset(oldheight as isize);
        for j in 0..(*grid).width {
            ctrl[i as usize][j as usize] = *verts.offset((oldheight * gw + j) as isize);
        }
        oldheight += 1;
    }
    for j in 0..(*grid).width {
        errorTable[0][j as usize] = *(*grid).widthLodError.offset(j as isize);
    }
    // put all the aproximating points on the curve
    //PutPointsOnCurve( ctrl, width, height );
    // calculate normals
    MakeMeshNormals(width, height, ctrlp);

    VectorCopy(&(*grid).lodOrigin, &mut lodOrigin);
    let lodRadius = (*grid).lodRadius;
    // free the old grid
    R_FreeSurfaceGridMesh(grid);
    // create a new grid
    grid = R_CreateSurfaceGridMesh(width, height, (*ctrlp).as_mut_ptr(), errorTable.as_mut_ptr());
    (*grid).lodRadius = lodRadius;
    VectorCopy(&lodOrigin, &mut (*grid).lodOrigin);
    grid
}
