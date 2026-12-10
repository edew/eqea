//! tr_bsp.c: loads and prepares a map file for scene rendering.
//!
//! A single entry point: `RE_LoadWorldMap( const char *name )`.
//!
//! Found in the C (undefined behaviour, stopped here at the bound):
//! - Lumps are trusted: a lump the renderer reads that reaches past the end
//!   of the file is read past the file buffer by the C. The port checks
//!   each lump as its loader starts to read it and drops the map
//!   (`ri.Error(ERR_DROP, ...)`, a message the C does not have). The
//!   indexes inside the lumps (firstVert, planeNum, children, ...) are
//!   trusted, as in the C (and CM_LoadMap has loaded the same file).
//! - R_LoadLightmaps: a map with exactly one lightmap gets a second one
//!   ("FIXME: HACK"), read from past the lump; that is usually the next
//!   lump in the file, but past the end of the file it is unallocated
//!   memory. The port reads bytes past the end of the file as 0. More than
//!   MAX_LIGHTMAPS lightmaps overrun tr.lightmaps in the C; the port drops
//!   the map instead.
//! - R_ColorShiftLightingBytes: a negative shift (r_mapOverBrightBits below
//!   tr.overbrightBits) is undefined in C; x86 masks the count to 5 bits,
//!   and so does the port (`wrapping_shl`).
//! - R_LoadVisibility: a visibility lump shorter than 8 bytes asks the hunk
//!   for a negative size; the port drops the map.
//! - R_LoadEntities: `strcpy` of the entity lump runs past the lump (and
//!   past the hunk block it copies into) when the lump has no terminating
//!   0; the port copies at most `filelen` bytes and terminates.
//! - R_LoadSubmodels: when R_AllocModel fails (MAX_MOD_KNOWN models) the C
//!   writes through NULL (the assert is compiled out); the port drops the
//!   map.
//! - R_StitchPatches: the two loops that walk an edge backwards insert the
//!   lod error `widthLodError[k+1]` / `heightLodError[k+1]` with k starting
//!   at the last column/row, one float past the malloc'd table (heap
//!   garbage in the C). The port uses 0 for that one past-the-end read.
//!
//! Found in the C (kept, defined behaviour):
//! - R_MovePatchSurfacesToHunk copies `grid->heightLodError` onto itself,
//!   so the hunk copy's heightLodError stays all zero.
//! - RE_LoadWorldMap passes `sizeof(s_worldData.name)` as the size of
//!   baseName (the same size).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_cmds::R_SyncRenderThread;
use crate::tr_curve::{
    R_FreeSurfaceGridMesh, R_GridInsertColumn, R_GridInsertRow, R_SubdividePatchToGrid,
};
use crate::tr_image::R_CreateImage;
use crate::tr_init::{r_fullbright, r_lightmap, r_mapOverBrightBits, r_singleShader, r_vertexLight};
use crate::tr_main::tr;
use crate::tr_model::R_AllocModel;
use crate::tr_shader::{R_FindShader, R_RemapShader};
use q3shared::q_math::{AddPointToBounds, ClearBounds, ColorBytes4, SetPlaneSignbits, vec3_origin, VectorNormalize};
use q3shared::q_shared::{COM_Parse, COM_ParseExt, COM_SkipPath, COM_StripExtension, Q_stricmp, Q_strncmp, Q_strncpyz};

static mut s_worldData: world_t = unsafe { zeroed() };
static mut fileBase: *mut byte = null_mut();
/// the length of the file fileBase points to (for the lump checks)
static mut fileLen: c_int = 0;

pub(crate) static mut c_gridVerts: c_int = 0;

/// `ri.Hunk_Alloc( size, h_low )` with the C's size_t size expression
/// narrowed to the int parameter
#[inline]
unsafe fn hunk_alloc(size: u64) -> *mut c_void {
    ri!(Hunk_Alloc(size as c_int, h_low))
}

/// `filelen % sizeof(T)` and `filelen / sizeof(T)` as the C computes them
/// (filelen converted to size_t)
#[inline]
fn lump_rem<T>(filelen: c_int) -> u64 {
    (filelen as i64 as u64) % size_of::<T>() as u64
}
#[inline]
fn lump_count<T>(filelen: c_int) -> c_int {
    ((filelen as i64 as u64) / size_of::<T>() as u64) as c_int
}

/// Stops at the bound where the C reads a lump past the end of the file.
unsafe fn check_lump(l: *const lump_t) {
    let ofs = (*l).fileofs as i64;
    let len = (*l).filelen as i64;
    if len != 0 && (ofs < 0 || len < 0 || ofs + len > fileLen as i64) {
        ri_error!(ERR_DROP, "LoadMap: lump past the end of %s", s_worldData.name.as_ptr());
    }
}

/// tr_local.h's PlaneTypeForNormal
#[inline]
unsafe fn PlaneTypeForNormal(x: *const f32) -> c_int {
    if *x as f64 == 1.0 {
        PLANE_X
    } else if *x.add(1) as f64 == 1.0 {
        PLANE_Y
    } else if *x.add(2) as f64 == 1.0 {
        PLANE_Z
    } else {
        PLANE_NON_AXIAL
    }
}

//===============================================================================

unsafe fn HSVtoRGB(mut h: f32, s: f32, v: f32, rgb: *mut f32) {
    h *= 5.0;

    let i = c_dtoi((h as f64).floor());
    let f = h - i as f32;

    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));

    match i {
        0 => {
            *rgb = v;
            *rgb.add(1) = t;
            *rgb.add(2) = p;
        }
        1 => {
            *rgb = q;
            *rgb.add(1) = v;
            *rgb.add(2) = p;
        }
        2 => {
            *rgb = p;
            *rgb.add(1) = v;
            *rgb.add(2) = t;
        }
        3 => {
            *rgb = p;
            *rgb.add(1) = q;
            *rgb.add(2) = v;
        }
        4 => {
            *rgb = t;
            *rgb.add(1) = p;
            *rgb.add(2) = v;
        }
        5 => {
            *rgb = v;
            *rgb.add(1) = p;
            *rgb.add(2) = q;
        }
        _ => {}
    }
}

/*
===============
R_ColorShiftLightingBytes

===============
*/
unsafe fn R_ColorShiftLightingBytes(in_: *const byte, out: *mut byte) {
    // shift the color data based on overbright range
    let shift = r_mapOverBrightBits.get().integer().wrapping_sub(tr.overbrightBits);

    // shift the data based on overbright range
    let mut r = (*in_ as c_int).wrapping_shl(shift as u32);
    let mut g = (*in_.add(1) as c_int).wrapping_shl(shift as u32);
    let mut b = (*in_.add(2) as c_int).wrapping_shl(shift as u32);

    // normalize by color instead of saturating to white
    if (r | g | b) > 255 {
        let mut max = if r > g { r } else { g };
        max = if max > b { max } else { b };
        r = r.wrapping_mul(255) / max;
        g = g.wrapping_mul(255) / max;
        b = b.wrapping_mul(255) / max;
    }

    *out = r as byte;
    *out.add(1) = g as byte;
    *out.add(2) = b as byte;
    *out.add(3) = *in_.add(3);
}

/*
===============
R_LoadLightmaps

===============
*/
const LIGHTMAP_SIZE: usize = 128;
static mut lightmap_image: [byte; LIGHTMAP_SIZE * LIGHTMAP_SIZE * 4] = [0; LIGHTMAP_SIZE * LIGHTMAP_SIZE * 4];

unsafe fn R_LoadLightmaps(l: *mut lump_t) {
    let image = addr_of_mut!(lightmap_image) as *mut byte;
    let mut maxIntensity: f32 = 0.0;
    let mut sumIntensity: f64 = 0.0;
    // a lightmap that reaches past the end of the file, read as 0 past it
    let mut tail = [0 as byte; LIGHTMAP_SIZE * LIGHTMAP_SIZE * 3];

    let len = (*l).filelen;
    if len == 0 {
        return;
    }
    check_lump(l);
    let buf = fileBase.offset((*l).fileofs as isize);

    // we are about to upload textures
    R_SyncRenderThread();

    // create all the lightmaps
    tr.numLightmaps = len / (LIGHTMAP_SIZE * LIGHTMAP_SIZE * 3) as c_int;
    if tr.numLightmaps == 1 {
        //FIXME: HACK: maps with only one lightmap turn up fullbright for some reason.
        //this avoids this, but isn't the correct solution.
        tr.numLightmaps += 1;
    }

    // if we are in r_vertexLight mode, we don't need the lightmaps at all
    if r_vertexLight.get().integer() != 0 {
        return;
    }

    let mut i = 0;
    while i < tr.numLightmaps {
        if i >= MAX_LIGHTMAPS {
            ri_error!(ERR_DROP, "LoadMap: more than %i lightmaps in %s", MAX_LIGHTMAPS, s_worldData.name.as_ptr());
        }
        // expand the 24 bit on-disk to 32 bit
        let start = (*l).fileofs as i64 + i as i64 * (LIGHTMAP_SIZE * LIGHTMAP_SIZE * 3) as i64;
        let mut buf_p = buf.offset(i as isize * (LIGHTMAP_SIZE * LIGHTMAP_SIZE * 3) as isize);
        if start + (LIGHTMAP_SIZE * LIGHTMAP_SIZE * 3) as i64 > fileLen as i64 {
            let avail = (fileLen as i64 - start).max(0) as usize;
            std::ptr::write_bytes(tail.as_mut_ptr(), 0, tail.len());
            std::ptr::copy_nonoverlapping(buf_p, tail.as_mut_ptr(), avail);
            buf_p = tail.as_mut_ptr();
        }

        if r_lightmap.get().integer() == 2 {
            // color code by intensity as development tool	(FIXME: check range)
            for j in 0..LIGHTMAP_SIZE * LIGHTMAP_SIZE {
                let r = *buf_p.add(j * 3) as f32;
                let g = *buf_p.add(j * 3 + 1) as f32;
                let b = *buf_p.add(j * 3 + 2) as f32;
                let mut intensity: f32;
                let mut out = [0f32; 3];

                intensity = 0.33f32 * r + 0.685f32 * g + 0.063f32 * b;

                if intensity > 255.0 {
                    intensity = 1.0f32;
                } else {
                    intensity /= 255.0f32;
                }

                if intensity > maxIntensity {
                    maxIntensity = intensity;
                }

                HSVtoRGB(intensity, 1.00, 0.50, out.as_mut_ptr());

                *image.add(j * 4) = c_ftoi(out[0] * 255.0) as byte;
                *image.add(j * 4 + 1) = c_ftoi(out[1] * 255.0) as byte;
                *image.add(j * 4 + 2) = c_ftoi(out[2] * 255.0) as byte;
                *image.add(j * 4 + 3) = 255;

                sumIntensity += intensity as f64;
            }
        } else {
            for j in 0..LIGHTMAP_SIZE * LIGHTMAP_SIZE {
                R_ColorShiftLightingBytes(buf_p.add(j * 3), image.add(j * 4));
                *image.add(j * 4 + 3) = 255;
            }
        }
        tr.lightmaps[i as usize] = R_CreateImage(
            va!(cs!("*lightmap%d") as *mut c_char, i),
            image,
            LIGHTMAP_SIZE as c_int,
            LIGHTMAP_SIZE as c_int,
            qfalse,
            qfalse,
            GL_CLAMP as c_int,
        );
        i += 1;
    }
    let _ = sumIntensity;

    if r_lightmap.get().integer() == 2 {
        ri_printf!(PRINT_ALL, "Brightest lightmap value: %d\n", c_ftoi(maxIntensity * 255.0));
    }
}

/*
=================
RE_SetWorldVisData

This is called by the clipmodel subsystem so we can share the 1.8 megs of
space in big maps...
=================
*/
pub(crate) unsafe extern "C" fn RE_SetWorldVisData(vis: *const byte) {
    tr.externalVisData = vis;
}

/*
=================
R_LoadVisibility
=================
*/
unsafe fn R_LoadVisibility(l: *mut lump_t) {
    let mut len = (s_worldData.numClusters.wrapping_add(63)) & !63;
    s_worldData.novis = ri!(Hunk_Alloc(len, h_low)) as *mut byte;
    Com_Memset(s_worldData.novis as *mut c_void, 0xff, len as i64 as usize);

    len = (*l).filelen;
    if len == 0 {
        return;
    }
    check_lump(l);
    if len < 8 {
        ri_error!(ERR_DROP, "LoadMap: funny lump size in %s", s_worldData.name.as_ptr());
    }
    let buf = fileBase.offset((*l).fileofs as isize);

    s_worldData.numClusters = LittleLong((buf as *const c_int).read_unaligned());
    s_worldData.clusterBytes = LittleLong((buf as *const c_int).add(1).read_unaligned());

    // CM_Load should have given us the vis data to share, so
    // we don't need to allocate another copy
    if !tr.externalVisData.is_null() {
        s_worldData.vis = tr.externalVisData;
    } else {
        let dest = ri!(Hunk_Alloc(len - 8, h_low)) as *mut byte;
        Com_Memcpy(dest as *mut c_void, buf.add(8) as *const c_void, (len - 8) as usize);
        s_worldData.vis = dest;
    }
}

//===============================================================================

/*
===============
ShaderForShaderNum
===============
*/
unsafe fn ShaderForShaderNum(mut shaderNum: c_int, mut lightmapNum: c_int) -> *mut shader_t {
    shaderNum = LittleLong(shaderNum);
    if shaderNum < 0 || shaderNum >= s_worldData.numShaders {
        ri_error!(ERR_DROP, "ShaderForShaderNum: bad num %i", shaderNum);
    }
    let dsh = s_worldData.shaders.offset(shaderNum as isize);

    if r_vertexLight.get().integer() != 0 {
        lightmapNum = LIGHTMAP_BY_VERTEX;
    }

    if r_fullbright.get().integer() != 0 {
        lightmapNum = LIGHTMAP_WHITEIMAGE;
    }

    let shader = R_FindShader((*dsh).shader.as_ptr(), lightmapNum, qtrue);

    // if the shader had errors, just use default shader
    if (*shader).defaultShader != 0 {
        return tr.defaultShader;
    }

    shader
}

/*
===============
ParseFace
===============
*/
unsafe fn ParseFace(ds: *mut dsurface_t, mut verts: *mut drawVert_t, surf: *mut msurface_t, mut indexes: *mut c_int) {
    let lightmapNum = LittleLong((*ds).lightmapNum);

    // get fog volume
    (*surf).fogIndex = LittleLong((*ds).fogNum).wrapping_add(1);

    // get shader value
    (*surf).shader = ShaderForShaderNum((*ds).shaderNum, lightmapNum);
    if r_singleShader.get().integer() != 0 && (*(*surf).shader).isSky == 0 {
        (*surf).shader = tr.defaultShader;
    }

    let mut numPoints = LittleLong((*ds).numVerts);
    if numPoints > MAX_FACE_POINTS {
        ri_printf!(PRINT_WARNING, "WARNING: MAX_FACE_POINTS exceeded: %i\n", numPoints);
        numPoints = MAX_FACE_POINTS;
        (*surf).shader = tr.defaultShader;
    }

    let numIndexes = LittleLong((*ds).numIndexes);

    // create the srfSurfaceFace_t
    // offsetof( srfSurfaceFace_t, points[numPoints] )
    let mut sfaceSize: c_int = (std::mem::offset_of!(srfSurfaceFace_t, points) as c_int)
        .wrapping_add(numPoints.wrapping_mul(size_of::<[f32; VERTEXSIZE as usize]>() as c_int));
    let ofsIndexes = sfaceSize;
    sfaceSize = ((sfaceSize as i64 as u64).wrapping_add((size_of::<c_int>() as u64).wrapping_mul(numIndexes as i64 as u64)))
        as c_int;

    let cv = ri!(Hunk_Alloc(sfaceSize, h_low)) as *mut srfSurfaceFace_t;
    (*cv).surfaceType = SF_FACE;
    (*cv).numPoints = numPoints;
    (*cv).numIndices = numIndexes;
    (*cv).ofsIndices = ofsIndexes;

    let points = (*cv).points.as_mut_ptr();
    verts = verts.offset(LittleLong((*ds).firstVert) as isize);
    for i in 0..numPoints as isize {
        let p = points.offset(i);
        let v = verts.offset(i);
        for j in 0..3 {
            (*p)[j] = LittleFloat((*v).xyz[j]);
        }
        for j in 0..2 {
            (*p)[3 + j] = LittleFloat((*v).st[j]);
            (*p)[5 + j] = LittleFloat((*v).lightmap[j]);
        }
        R_ColorShiftLightingBytes((*v).color.as_ptr(), (*p).as_mut_ptr().add(7) as *mut byte);
    }

    indexes = indexes.offset(LittleLong((*ds).firstIndex) as isize);
    let dst = (cv as *mut byte).offset((*cv).ofsIndices as isize) as *mut c_int;
    for i in 0..numIndexes as isize {
        *dst.offset(i) = LittleLong(*indexes.offset(i));
    }

    // take the plane information from the lightmap vector
    for i in 0..3 {
        (*cv).plane.normal[i] = LittleFloat((*ds).lightmapVecs[2][i]);
    }
    (*cv).plane.dist = DotProduct(&*points, &(*cv).plane.normal);
    SetPlaneSignbits(&mut (*cv).plane);
    (*cv).plane.type_ = PlaneTypeForNormal((*cv).plane.normal.as_ptr()) as byte;

    (*surf).data = cv as *mut surfaceType_t;
}

/*
===============
ParseMesh
===============
*/
static mut parse_mesh_points: [drawVert_t; (MAX_PATCH_SIZE * MAX_PATCH_SIZE) as usize] =
    unsafe { zeroed() };
static mut skipData: surfaceType_t = SF_SKIP;

unsafe fn ParseMesh(ds: *mut dsurface_t, mut verts: *mut drawVert_t, surf: *mut msurface_t) {
    // MAC_STATIC drawVert_t points[MAX_PATCH_SIZE*MAX_PATCH_SIZE]: a static
    // here, as the C makes it on the Mac
    let points = addr_of_mut!(parse_mesh_points) as *mut drawVert_t;
    let mut bounds: [vec3_t; 2] = [[0.0; 3]; 2];
    let mut tmpVec: vec3_t = [0.0; 3];

    let lightmapNum = LittleLong((*ds).lightmapNum);

    // get fog volume
    (*surf).fogIndex = LittleLong((*ds).fogNum).wrapping_add(1);

    // get shader value
    (*surf).shader = ShaderForShaderNum((*ds).shaderNum, lightmapNum);
    if r_singleShader.get().integer() != 0 && (*(*surf).shader).isSky == 0 {
        (*surf).shader = tr.defaultShader;
    }

    // we may have a nodraw surface, because they might still need to
    // be around for movement clipping
    if (*s_worldData.shaders.offset(LittleLong((*ds).shaderNum) as isize)).surfaceFlags & SURF_NODRAW != 0 {
        (*surf).data = addr_of_mut!(skipData);
        return;
    }

    let width = LittleLong((*ds).patchWidth);
    let height = LittleLong((*ds).patchHeight);

    verts = verts.offset(LittleLong((*ds).firstVert) as isize);
    let numPoints = width.wrapping_mul(height);
    for i in 0..numPoints as isize {
        let p = points.offset(i);
        let v = verts.offset(i);
        for j in 0..3 {
            (*p).xyz[j] = LittleFloat((*v).xyz[j]);
            (*p).normal[j] = LittleFloat((*v).normal[j]);
        }
        for j in 0..2 {
            (*p).st[j] = LittleFloat((*v).st[j]);
            (*p).lightmap[j] = LittleFloat((*v).lightmap[j]);
        }
        R_ColorShiftLightingBytes((*v).color.as_ptr(), (*p).color.as_mut_ptr());
    }

    // pre-tesseleate
    let grid = R_SubdividePatchToGrid(width, height, points);
    (*surf).data = grid as *mut surfaceType_t;

    // copy the level of detail origin, which is the center
    // of the group of all curves that must subdivide the same
    // to avoid cracking
    for i in 0..3 {
        bounds[0][i] = LittleFloat((*ds).lightmapVecs[0][i]);
        bounds[1][i] = LittleFloat((*ds).lightmapVecs[1][i]);
    }
    let b = bounds.as_mut_ptr();
    VectorAdd(b as *mut f32, b.add(1) as *mut f32, b.add(1) as *mut f32);
    VectorScale(&bounds[1], 0.5f32, &mut (*grid).lodOrigin);
    VectorSubtract(&bounds[0], &(*grid).lodOrigin, &mut tmpVec);
    (*grid).lodRadius = VectorLength(&tmpVec);
}

/*
===============
ParseTriSurf
===============
*/
unsafe fn ParseTriSurf(ds: *mut dsurface_t, mut verts: *mut drawVert_t, surf: *mut msurface_t, mut indexes: *mut c_int) {
    // get fog volume
    (*surf).fogIndex = LittleLong((*ds).fogNum).wrapping_add(1);

    // get shader
    (*surf).shader = ShaderForShaderNum((*ds).shaderNum, LIGHTMAP_BY_VERTEX);
    if r_singleShader.get().integer() != 0 && (*(*surf).shader).isSky == 0 {
        (*surf).shader = tr.defaultShader;
    }

    let numVerts = LittleLong((*ds).numVerts);
    let numIndexes = LittleLong((*ds).numIndexes);

    let tri = hunk_alloc(
        (size_of::<srfTriangles_t>() as u64)
            .wrapping_add((numVerts as i64 as u64).wrapping_mul(size_of::<drawVert_t>() as u64))
            .wrapping_add((numIndexes as i64 as u64).wrapping_mul(size_of::<c_int>() as u64)),
    ) as *mut srfTriangles_t;
    (*tri).surfaceType = SF_TRIANGLES;
    (*tri).numVerts = numVerts;
    (*tri).numIndexes = numIndexes;
    (*tri).verts = tri.add(1) as *mut drawVert_t;
    (*tri).indexes = (*tri).verts.offset((*tri).numVerts as isize) as *mut c_int;

    (*surf).data = tri as *mut surfaceType_t;

    // copy vertexes
    ClearBounds((*tri).bounds[0].as_mut_ptr(), (*tri).bounds[1].as_mut_ptr());
    verts = verts.offset(LittleLong((*ds).firstVert) as isize);
    for i in 0..numVerts as isize {
        let t = (*tri).verts.offset(i);
        let v = verts.offset(i);
        for j in 0..3 {
            (*t).xyz[j] = LittleFloat((*v).xyz[j]);
            (*t).normal[j] = LittleFloat((*v).normal[j]);
        }
        AddPointToBounds((*t).xyz.as_ptr(), (*tri).bounds[0].as_mut_ptr(), (*tri).bounds[1].as_mut_ptr());
        for j in 0..2 {
            (*t).st[j] = LittleFloat((*v).st[j]);
            (*t).lightmap[j] = LittleFloat((*v).lightmap[j]);
        }

        R_ColorShiftLightingBytes((*v).color.as_ptr(), (*t).color.as_mut_ptr());
    }

    // copy indexes
    indexes = indexes.offset(LittleLong((*ds).firstIndex) as isize);
    for i in 0..numIndexes as isize {
        let x = (*tri).indexes.offset(i);
        *x = LittleLong(*indexes.offset(i));
        if *x < 0 || *x >= numVerts {
            ri_error!(ERR_DROP, "Bad index in triangle surface");
        }
    }
}

/*
===============
ParseFlare
===============
*/
unsafe fn ParseFlare(ds: *mut dsurface_t, _verts: *mut drawVert_t, surf: *mut msurface_t, _indexes: *mut c_int) {
    // get fog volume
    (*surf).fogIndex = LittleLong((*ds).fogNum).wrapping_add(1);

    // get shader
    (*surf).shader = ShaderForShaderNum((*ds).shaderNum, LIGHTMAP_BY_VERTEX);
    if r_singleShader.get().integer() != 0 && (*(*surf).shader).isSky == 0 {
        (*surf).shader = tr.defaultShader;
    }

    let flare = hunk_alloc(size_of::<srfFlare_t>() as u64) as *mut srfFlare_t;
    (*flare).surfaceType = SF_FLARE;

    (*surf).data = flare as *mut surfaceType_t;

    for i in 0..3 {
        (*flare).origin[i] = LittleFloat((*ds).lightmapOrigin[i]);
        (*flare).color[i] = LittleFloat((*ds).lightmapVecs[0][i]);
        (*flare).normal[i] = LittleFloat((*ds).lightmapVecs[2][i]);
    }
}

/// `grid->verts[i].xyz`
#[inline]
unsafe fn gxyz(grid: *mut srfGridMesh_t, i: c_int) -> *mut f32 {
    (*(*grid).verts.as_mut_ptr().offset(i as isize)).xyz.as_mut_ptr()
}

/// `fabs(a - b) > .1`: the difference in float, the test in double
#[inline]
fn far1(a: f32, b: f32) -> bool {
    ((a - b) as f64).abs() > 0.1
}

/// `fabs(a - b) < .01`
#[inline]
fn near01(a: f32, b: f32) -> bool {
    ((a - b) as f64).abs() < 0.01
}

/// the three `if ( fabs(v1[i] - v2[i]) > .1) continue;` of the C
#[inline]
unsafe fn far(v1: *const f32, v2: *const f32) -> bool {
    far1(*v1, *v2) || far1(*v1.add(1), *v2.add(1)) || far1(*v1.add(2), *v2.add(2))
}

/// `fabs(v1[0] - v2[0]) < .01 && fabs(v1[1] - v2[1]) < .01 && fabs(v1[2] - v2[2]) < .01`
#[inline]
unsafe fn near(v1: *const f32, v2: *const f32) -> bool {
    near01(*v1, *v2) && near01(*v1.add(1), *v2.add(1)) && near01(*v1.add(2), *v2.add(2))
}

/*
=================
R_MergedWidthPoints

returns true if there are grid points merged on a width edge
=================
*/
pub(crate) unsafe fn R_MergedWidthPoints(grid: *mut srfGridMesh_t, offset: c_int) -> c_int {
    let mut i = 1;
    while i < (*grid).width - 1 {
        let mut j = i + 1;
        while j < (*grid).width - 1 {
            if !far(gxyz(grid, i + offset), gxyz(grid, j + offset)) {
                return qtrue as c_int;
            }
            j += 1;
        }
        i += 1;
    }
    qfalse as c_int
}

/*
=================
R_MergedHeightPoints

returns true if there are grid points merged on a height edge
=================
*/
pub(crate) unsafe fn R_MergedHeightPoints(grid: *mut srfGridMesh_t, offset: c_int) -> c_int {
    let mut i = 1;
    while i < (*grid).height - 1 {
        let mut j = i + 1;
        while j < (*grid).height - 1 {
            if !far(gxyz(grid, (*grid).width * i + offset), gxyz(grid, (*grid).width * j + offset)) {
                return qtrue as c_int;
            }
            j += 1;
        }
        i += 1;
    }
    qfalse as c_int
}

/*
=================
R_FixSharedVertexLodError_r

NOTE: never sync LoD through grid edges with merged points!

FIXME: write generalized version that also avoids cracks between a patch and one that meets half way?
=================
*/
pub(crate) unsafe fn R_FixSharedVertexLodError_r(start: c_int, grid1: *mut srfGridMesh_t) {
    let mut j = start;
    while j < s_worldData.numsurfaces {
        let jj = j;
        j += 1;
        //
        let grid2 = (*s_worldData.surfaces.offset(jj as isize)).data as *mut srfGridMesh_t;
        // if this surface is not a grid
        if *(grid2 as *const surfaceType_t) != SF_GRID {
            continue;
        }
        // if the LOD errors are already fixed for this patch
        if (*grid2).lodFixed == 2 {
            continue;
        }
        // grids in the same LOD group should have the exact same lod radius
        if (*grid1).lodRadius != (*grid2).lodRadius {
            continue;
        }
        // grids in the same LOD group should have the exact same lod origin
        if (*grid1).lodOrigin[0] != (*grid2).lodOrigin[0] {
            continue;
        }
        if (*grid1).lodOrigin[1] != (*grid2).lodOrigin[1] {
            continue;
        }
        if (*grid1).lodOrigin[2] != (*grid2).lodOrigin[2] {
            continue;
        }
        //
        let mut touch = qfalse;
        for n in 0..2 {
            //
            let offset1 = if n != 0 { ((*grid1).height - 1) * (*grid1).width } else { 0 };
            if R_MergedWidthPoints(grid1, offset1) != 0 {
                continue;
            }
            let mut k = 1;
            while k < (*grid1).width - 1 {
                for m in 0..2 {
                    let offset2 = if m != 0 { ((*grid2).height - 1) * (*grid2).width } else { 0 };
                    if R_MergedWidthPoints(grid2, offset2) != 0 {
                        continue;
                    }
                    let mut l = 1;
                    while l < (*grid2).width - 1 {
                        //
                        if !far(gxyz(grid1, k + offset1), gxyz(grid2, l + offset2)) {
                            // ok the points are equal and should have the same lod error
                            *(*grid2).widthLodError.offset(l as isize) = *(*grid1).widthLodError.offset(k as isize);
                            touch = qtrue;
                        }
                        l += 1;
                    }
                }
                for m in 0..2 {
                    let offset2 = if m != 0 { (*grid2).width - 1 } else { 0 };
                    if R_MergedHeightPoints(grid2, offset2) != 0 {
                        continue;
                    }
                    let mut l = 1;
                    while l < (*grid2).height - 1 {
                        //
                        if !far(gxyz(grid1, k + offset1), gxyz(grid2, (*grid2).width * l + offset2)) {
                            // ok the points are equal and should have the same lod error
                            *(*grid2).heightLodError.offset(l as isize) = *(*grid1).widthLodError.offset(k as isize);
                            touch = qtrue;
                        }
                        l += 1;
                    }
                }
                k += 1;
            }
        }
        for n in 0..2 {
            //
            let offset1 = if n != 0 { (*grid1).width - 1 } else { 0 };
            if R_MergedHeightPoints(grid1, offset1) != 0 {
                continue;
            }
            let mut k = 1;
            while k < (*grid1).height - 1 {
                for m in 0..2 {
                    let offset2 = if m != 0 { ((*grid2).height - 1) * (*grid2).width } else { 0 };
                    if R_MergedWidthPoints(grid2, offset2) != 0 {
                        continue;
                    }
                    let mut l = 1;
                    while l < (*grid2).width - 1 {
                        //
                        if !far(gxyz(grid1, (*grid1).width * k + offset1), gxyz(grid2, l + offset2)) {
                            // ok the points are equal and should have the same lod error
                            *(*grid2).widthLodError.offset(l as isize) = *(*grid1).heightLodError.offset(k as isize);
                            touch = qtrue;
                        }
                        l += 1;
                    }
                }
                for m in 0..2 {
                    let offset2 = if m != 0 { (*grid2).width - 1 } else { 0 };
                    if R_MergedHeightPoints(grid2, offset2) != 0 {
                        continue;
                    }
                    let mut l = 1;
                    while l < (*grid2).height - 1 {
                        //
                        if !far(gxyz(grid1, (*grid1).width * k + offset1), gxyz(grid2, (*grid2).width * l + offset2)) {
                            // ok the points are equal and should have the same lod error
                            *(*grid2).heightLodError.offset(l as isize) = *(*grid1).heightLodError.offset(k as isize);
                            touch = qtrue;
                        }
                        l += 1;
                    }
                }
                k += 1;
            }
        }
        if touch != 0 {
            (*grid2).lodFixed = 2;
            R_FixSharedVertexLodError_r(start, grid2);
            //NOTE: this would be correct but makes things really slow
            //grid2->lodFixed = 1;
        }
    }
}

/*
=================
R_FixSharedVertexLodError

This function assumes that all patches in one group are nicely stitched together for the highest LoD.
If this is not the case this function will still do its job but won't fix the highest LoD cracks.
=================
*/
pub(crate) unsafe fn R_FixSharedVertexLodError() {
    let mut i = 0;
    while i < s_worldData.numsurfaces {
        //
        let grid1 = (*s_worldData.surfaces.offset(i as isize)).data as *mut srfGridMesh_t;
        // if this surface is not a grid
        if *(grid1 as *const surfaceType_t) != SF_GRID {
            i += 1;
            continue;
        }
        //
        if (*grid1).lodFixed != 0 {
            i += 1;
            continue;
        }
        //
        (*grid1).lodFixed = 2;
        // recursively fix other patches in the same LOD group
        R_FixSharedVertexLodError_r(i + 1, grid1);
        i += 1;
    }
}

/// `grid1->widthLodError[k+1]` / `heightLodError[k+1]`, 0 for the one
/// read past the end of the table the C makes (see the module doc)
#[inline]
unsafe fn lod_error_at(table: *const f32, index: c_int, len: c_int) -> f32 {
    if index >= len {
        return 0.0;
    }
    *table.offset(index as isize)
}

/// One of R_StitchPatches' four passes over an edge of grid1: along its
/// width edges (`height_edge` false) or height edges, walking forwards
/// (`reverse` false: points k, k+2, inserting k+1) or backwards (k, k-2,
/// inserting k-1). Each pass tries to insert a column into grid2, then a
/// row, exactly as the C's four copies of the code do. Returns true
/// (having replaced grid2 in s_worldData) when it stitched.
unsafe fn stitch_pass(grid1: *mut srfGridMesh_t, grid2num: c_int, height_edge: bool, reverse: bool) -> bool {
    let mut grid2 = (*s_worldData.surfaces.offset(grid2num as isize)).data as *mut srfGridMesh_t;
    for n in 0..2 {
        //
        let offset1;
        if !height_edge {
            offset1 = if n != 0 { ((*grid1).height - 1) * (*grid1).width } else { 0 };
            if R_MergedWidthPoints(grid1, offset1) != 0 {
                continue;
            }
        } else {
            offset1 = if n != 0 { (*grid1).width - 1 } else { 0 };
            if R_MergedHeightPoints(grid1, offset1) != 0 {
                continue;
            }
        }
        // grid1's point e along this edge
        let p1 = |e: c_int| -> *mut f32 {
            if !height_edge {
                gxyz(grid1, e + offset1)
            } else {
                gxyz(grid1, (*grid1).width * e + offset1)
            }
        };
        let edge_len = if !height_edge { (*grid1).width } else { (*grid1).height };
        let lodTable = if !height_edge { (*grid1).widthLodError } else { (*grid1).heightLodError };
        let step: c_int = if reverse { -2 } else { 2 };
        let half: c_int = if reverse { -1 } else { 1 };
        let mut k = if reverse { edge_len - 1 } else { 0 };
        loop {
            let more = if reverse { k > 1 } else { k < edge_len - 2 };
            if !more {
                break;
            }
            for m in 0..2 {
                if (*grid2).width >= MAX_GRID_SIZE {
                    break;
                }
                let offset2 = if m != 0 { ((*grid2).height - 1) * (*grid2).width } else { 0 };
                let mut l = 0;
                while l < (*grid2).width - 1 {
                    //
                    let mut v1 = p1(k);
                    let mut v2 = gxyz(grid2, l + offset2);
                    if far(v1, v2) {
                        l += 1;
                        continue;
                    }

                    v1 = p1(k + step);
                    v2 = gxyz(grid2, l + 1 + offset2);
                    if far(v1, v2) {
                        l += 1;
                        continue;
                    }
                    //
                    v1 = gxyz(grid2, l + offset2);
                    v2 = gxyz(grid2, (l + 1) + offset2);
                    if near(v1, v2) {
                        l += 1;
                        continue;
                    }
                    //
                    //ri.Printf( PRINT_ALL, "found highest LoD crack between two patches\n" );
                    // insert column into grid2 right after after column l
                    let row = if m != 0 { (*grid2).height - 1 } else { 0 };
                    grid2 = R_GridInsertColumn(grid2, l + 1, row, p1(k + half), lod_error_at(lodTable, k + 1, edge_len));
                    (*grid2).lodStitched = qfalse as c_int;
                    (*s_worldData.surfaces.offset(grid2num as isize)).data = grid2 as *mut surfaceType_t;
                    return true;
                }
            }
            for m in 0..2 {
                if (*grid2).height >= MAX_GRID_SIZE {
                    break;
                }
                let offset2 = if m != 0 { (*grid2).width - 1 } else { 0 };
                let mut l = 0;
                while l < (*grid2).height - 1 {
                    //
                    let mut v1 = p1(k);
                    let mut v2 = gxyz(grid2, (*grid2).width * l + offset2);
                    if far(v1, v2) {
                        l += 1;
                        continue;
                    }

                    v1 = p1(k + step);
                    v2 = gxyz(grid2, (*grid2).width * (l + 1) + offset2);
                    if far(v1, v2) {
                        l += 1;
                        continue;
                    }
                    //
                    v1 = gxyz(grid2, (*grid2).width * l + offset2);
                    v2 = gxyz(grid2, (*grid2).width * (l + 1) + offset2);
                    if near(v1, v2) {
                        l += 1;
                        continue;
                    }
                    //
                    //ri.Printf( PRINT_ALL, "found highest LoD crack between two patches\n" );
                    // insert row into grid2 right after after row l
                    let column = if m != 0 { (*grid2).width - 1 } else { 0 };
                    let g = R_GridInsertRow(grid2, l + 1, column, p1(k + half), lod_error_at(lodTable, k + 1, edge_len));
                    if g.is_null() && reverse && !height_edge {
                        // the C's third pass checks for this (and
                        // would then read through NULL); R_GridInsertRow
                        // cannot fail here (the height was checked)
                        return false;
                    }
                    grid2 = g;
                    (*grid2).lodStitched = qfalse as c_int;
                    (*s_worldData.surfaces.offset(grid2num as isize)).data = grid2 as *mut surfaceType_t;
                    return true;
                }
            }
            k += step;
        }
    }
    false
}

/*
===============
R_StitchPatches
===============
*/
pub(crate) unsafe fn R_StitchPatches(grid1num: c_int, grid2num: c_int) -> c_int {
    let grid1 = (*s_worldData.surfaces.offset(grid1num as isize)).data as *mut srfGridMesh_t;
    // the width edges walked forwards, the height edges forwards, the width
    // edges backwards, the height edges backwards
    for (height_edge, reverse) in [(false, false), (true, false), (false, true), (true, true)] {
        if stitch_pass(grid1, grid2num, height_edge, reverse) {
            return qtrue as c_int;
        }
    }
    qfalse as c_int
}

/*
===============
R_TryStitchPatch

This function will try to stitch patches in the same LoD group together for the highest LoD.

Only single missing vertice cracks will be fixed.

Vertices will be joined at the patch side a crack is first found, at the other side
of the patch (on the same row or column) the vertices will not be joined and cracks
might still appear at that side.
===============
*/
pub(crate) unsafe fn R_TryStitchingPatch(grid1num: c_int) -> c_int {
    let mut numstitches: c_int = 0;
    let grid1 = (*s_worldData.surfaces.offset(grid1num as isize)).data as *mut srfGridMesh_t;
    let mut j = 0;
    while j < s_worldData.numsurfaces {
        let jj = j;
        j += 1;
        //
        let grid2 = (*s_worldData.surfaces.offset(jj as isize)).data as *mut srfGridMesh_t;
        // if this surface is not a grid
        if *(grid2 as *const surfaceType_t) != SF_GRID {
            continue;
        }
        // grids in the same LOD group should have the exact same lod radius
        if (*grid1).lodRadius != (*grid2).lodRadius {
            continue;
        }
        // grids in the same LOD group should have the exact same lod origin
        if (*grid1).lodOrigin[0] != (*grid2).lodOrigin[0] {
            continue;
        }
        if (*grid1).lodOrigin[1] != (*grid2).lodOrigin[1] {
            continue;
        }
        if (*grid1).lodOrigin[2] != (*grid2).lodOrigin[2] {
            continue;
        }
        //
        while R_StitchPatches(grid1num, jj) != 0 {
            numstitches += 1;
        }
    }
    numstitches
}

/*
===============
R_StitchAllPatches
===============
*/
pub(crate) unsafe fn R_StitchAllPatches() {
    let mut stitched: qboolean;
    let mut numstitches: c_int = 0;
    loop {
        stitched = qfalse;
        let mut i = 0;
        while i < s_worldData.numsurfaces {
            let ii = i;
            i += 1;
            //
            let grid1 = (*s_worldData.surfaces.offset(ii as isize)).data as *mut srfGridMesh_t;
            // if this surface is not a grid
            if *(grid1 as *const surfaceType_t) != SF_GRID {
                continue;
            }
            //
            if (*grid1).lodStitched != 0 {
                continue;
            }
            //
            (*grid1).lodStitched = qtrue as c_int;
            stitched = qtrue;
            //
            numstitches = numstitches.wrapping_add(R_TryStitchingPatch(ii));
        }
        if stitched == 0 {
            break;
        }
    }
    ri_printf!(PRINT_ALL, "stitched %d LoD cracks\n", numstitches);
}

/*
===============
R_MovePatchSurfacesToHunk
===============
*/
pub(crate) unsafe fn R_MovePatchSurfacesToHunk() {
    let mut i = 0;
    while i < s_worldData.numsurfaces {
        //
        let grid = (*s_worldData.surfaces.offset(i as isize)).data as *mut srfGridMesh_t;
        // if this surface is not a grid
        if *(grid as *const surfaceType_t) != SF_GRID {
            i += 1;
            continue;
        }
        //
        let size: c_int = ((((*grid).width * (*grid).height - 1) as i64 as u64)
            .wrapping_mul(size_of::<drawVert_t>() as u64)
            .wrapping_add(size_of::<srfGridMesh_t>() as u64)) as c_int;
        let hunkgrid = ri!(Hunk_Alloc(size, h_low)) as *mut srfGridMesh_t;
        Com_Memcpy(hunkgrid as *mut c_void, grid as *const c_void, size as i64 as usize);

        (*hunkgrid).widthLodError = ri!(Hunk_Alloc((*grid).width * 4, h_low)) as *mut f32;
        Com_Memcpy(
            (*hunkgrid).widthLodError as *mut c_void,
            (*grid).widthLodError as *const c_void,
            ((*grid).width * 4) as i64 as usize,
        );

        (*hunkgrid).heightLodError = ri!(Hunk_Alloc((*grid).height * 4, h_low)) as *mut f32;
        // (sic: grid's own table onto itself; see the module doc)
        Com_Memcpy(
            (*grid).heightLodError as *mut c_void,
            (*grid).heightLodError as *const c_void,
            ((*grid).height * 4) as i64 as usize,
        );

        R_FreeSurfaceGridMesh(grid);

        (*s_worldData.surfaces.offset(i as isize)).data = hunkgrid as *mut surfaceType_t;
        i += 1;
    }
}

/*
===============
R_LoadSurfaces
===============
*/
unsafe fn R_LoadSurfaces(surfs: *mut lump_t, verts: *mut lump_t, indexLump: *mut lump_t) {
    let mut numFaces = 0;
    let mut numMeshes = 0;
    let mut numTriSurfs = 0;
    let mut numFlares = 0;

    check_lump(surfs);
    let mut in_ = fileBase.offset((*surfs).fileofs as isize) as *mut dsurface_t;
    if lump_rem::<dsurface_t>((*surfs).filelen) != 0 {
        ri_error!(ERR_DROP, "LoadMap: funny lump size in %s", s_worldData.name.as_ptr());
    }
    let count = lump_count::<dsurface_t>((*surfs).filelen);

    check_lump(verts);
    let dv = fileBase.offset((*verts).fileofs as isize) as *mut drawVert_t;
    if lump_rem::<drawVert_t>((*verts).filelen) != 0 {
        ri_error!(ERR_DROP, "LoadMap: funny lump size in %s", s_worldData.name.as_ptr());
    }

    check_lump(indexLump);
    let indexes = fileBase.offset((*indexLump).fileofs as isize) as *mut c_int;
    if lump_rem::<c_int>((*indexLump).filelen) != 0 {
        ri_error!(ERR_DROP, "LoadMap: funny lump size in %s", s_worldData.name.as_ptr());
    }

    let mut out =
        hunk_alloc((count as i64 as u64).wrapping_mul(size_of::<msurface_t>() as u64)) as *mut msurface_t;

    s_worldData.surfaces = out;
    s_worldData.numsurfaces = count;

    let mut i = 0;
    while i < count {
        match LittleLong((*in_).surfaceType) as mapSurfaceType_t {
            MST_PATCH => {
                ParseMesh(in_, dv, out);
                numMeshes += 1;
            }
            MST_TRIANGLE_SOUP => {
                ParseTriSurf(in_, dv, out, indexes);
                numTriSurfs += 1;
            }
            MST_PLANAR => {
                ParseFace(in_, dv, out, indexes);
                numFaces += 1;
            }
            MST_FLARE => {
                ParseFlare(in_, dv, out, indexes);
                numFlares += 1;
            }
            _ => {
                ri_error!(ERR_DROP, "Bad surfaceType");
            }
        }
        i += 1;
        in_ = in_.add(1);
        out = out.add(1);
    }

    // PATCH_STITCHING
    R_StitchAllPatches();

    R_FixSharedVertexLodError();

    // PATCH_STITCHING
    R_MovePatchSurfacesToHunk();

    ri_printf!(
        PRINT_ALL,
        "...loaded %d faces, %i meshes, %i trisurfs, %i flares\n",
        numFaces as c_int,
        numMeshes as c_int,
        numTriSurfs as c_int,
        numFlares as c_int
    );
}

/*
=================
R_LoadSubmodels
=================
*/
unsafe fn R_LoadSubmodels(l: *mut lump_t) {
    check_lump(l);
    let mut in_ = fileBase.offset((*l).fileofs as isize) as *mut dmodel_t;
    if lump_rem::<dmodel_t>((*l).filelen) != 0 {
        ri_error!(ERR_DROP, "LoadMap: funny lump size in %s", s_worldData.name.as_ptr());
    }
    let count = lump_count::<dmodel_t>((*l).filelen);

    let mut out = hunk_alloc((count as i64 as u64).wrapping_mul(size_of::<bmodel_t>() as u64)) as *mut bmodel_t;
    s_worldData.bmodels = out;

    let mut i = 0;
    while i < count {
        let model = R_AllocModel();

        // assert( model != NULL );			// this should never happen
        if model.is_null() {
            ri_error!(ERR_DROP, "R_LoadSubmodels: R_AllocModel() failed in %s", s_worldData.name.as_ptr());
        }

        (*model).type_ = MOD_BRUSH;
        (*model).bmodel = out;
        com_sprintf!((*model).name.as_mut_ptr(), size_of::<[c_char; 64]>() as c_int, cs!("*%d"), i);

        for j in 0..3 {
            (*out).bounds[0][j] = LittleFloat((*in_).mins[j]);
            (*out).bounds[1][j] = LittleFloat((*in_).maxs[j]);
        }

        (*out).firstSurface = s_worldData.surfaces.offset(LittleLong((*in_).firstSurface) as isize);
        (*out).numSurfaces = LittleLong((*in_).numSurfaces);
        i += 1;
        in_ = in_.add(1);
        out = out.add(1);
    }
}

//==================================================================

/*
=================
R_SetParent
=================
*/
unsafe fn R_SetParent(node: *mut mnode_t, parent: *mut mnode_t) {
    (*node).parent = parent;
    if (*node).contents != -1 {
        return;
    }
    R_SetParent((*node).children[0], node);
    R_SetParent((*node).children[1], node);
}

/*
=================
R_LoadNodesAndLeafs
=================
*/
unsafe fn R_LoadNodesAndLeafs(nodeLump: *mut lump_t, leafLump: *mut lump_t) {
    check_lump(nodeLump);
    let mut in_ = fileBase.offset((*nodeLump).fileofs as isize) as *mut dnode_t;
    if lump_rem::<dnode_t>((*nodeLump).filelen) != 0 || lump_rem::<dleaf_t>((*leafLump).filelen) != 0 {
        ri_error!(ERR_DROP, "LoadMap: funny lump size in %s", s_worldData.name.as_ptr());
    }
    let numNodes = lump_count::<dnode_t>((*nodeLump).filelen);
    let numLeafs = lump_count::<dleaf_t>((*leafLump).filelen);

    let mut out = hunk_alloc(
        (numNodes.wrapping_add(numLeafs) as i64 as u64).wrapping_mul(size_of::<mnode_t>() as u64),
    ) as *mut mnode_t;

    s_worldData.nodes = out;
    s_worldData.numnodes = numNodes.wrapping_add(numLeafs);
    s_worldData.numDecisionNodes = numNodes;

    // load nodes
    let mut i = 0;
    while i < numNodes {
        for j in 0..3 {
            (*out).mins[j] = LittleLong((*in_).mins[j]) as f32;
            (*out).maxs[j] = LittleLong((*in_).maxs[j]) as f32;
        }

        let mut p = LittleLong((*in_).planeNum);
        (*out).plane = s_worldData.planes.offset(p as isize);

        (*out).contents = CONTENTS_NODE; // differentiate from leafs

        for j in 0..2 {
            p = LittleLong((*in_).children[j]);
            if p >= 0 {
                (*out).children[j] = s_worldData.nodes.offset(p as isize);
            } else {
                (*out).children[j] = s_worldData.nodes.offset(numNodes as isize + (-1 - p as isize));
            }
        }
        i += 1;
        in_ = in_.add(1);
        out = out.add(1);
    }

    // load leafs
    check_lump(leafLump);
    let mut inLeaf = fileBase.offset((*leafLump).fileofs as isize) as *mut dleaf_t;
    i = 0;
    while i < numLeafs {
        for j in 0..3 {
            (*out).mins[j] = LittleLong((*inLeaf).mins[j]) as f32;
            (*out).maxs[j] = LittleLong((*inLeaf).maxs[j]) as f32;
        }

        (*out).cluster = LittleLong((*inLeaf).cluster);
        (*out).area = LittleLong((*inLeaf).area);

        if (*out).cluster >= s_worldData.numClusters {
            s_worldData.numClusters = (*out).cluster.wrapping_add(1);
        }

        (*out).firstmarksurface = s_worldData.marksurfaces.offset(LittleLong((*inLeaf).firstLeafSurface) as isize);
        (*out).nummarksurfaces = LittleLong((*inLeaf).numLeafSurfaces);
        i += 1;
        inLeaf = inLeaf.add(1);
        out = out.add(1);
    }

    // chain decendants
    R_SetParent(s_worldData.nodes, null_mut());
}

//=============================================================================

/*
=================
R_LoadShaders
=================
*/
unsafe fn R_LoadShaders(l: *mut lump_t) {
    check_lump(l);
    let in_ = fileBase.offset((*l).fileofs as isize) as *mut dshader_t;
    if lump_rem::<dshader_t>((*l).filelen) != 0 {
        ri_error!(ERR_DROP, "LoadMap: funny lump size in %s", s_worldData.name.as_ptr());
    }
    let count = lump_count::<dshader_t>((*l).filelen);
    let bytes = (count as i64 as u64).wrapping_mul(size_of::<dshader_t>() as u64);
    let out = hunk_alloc(bytes) as *mut dshader_t;

    s_worldData.shaders = out;
    s_worldData.numShaders = count;

    Com_Memcpy(out as *mut c_void, in_ as *const c_void, bytes as usize);

    for i in 0..count as isize {
        (*out.offset(i)).surfaceFlags = LittleLong((*out.offset(i)).surfaceFlags);
        (*out.offset(i)).contentFlags = LittleLong((*out.offset(i)).contentFlags);
    }
}

/*
=================
R_LoadMarksurfaces
=================
*/
unsafe fn R_LoadMarksurfaces(l: *mut lump_t) {
    check_lump(l);
    let in_ = fileBase.offset((*l).fileofs as isize) as *mut c_int;
    if lump_rem::<c_int>((*l).filelen) != 0 {
        ri_error!(ERR_DROP, "LoadMap: funny lump size in %s", s_worldData.name.as_ptr());
    }
    let count = lump_count::<c_int>((*l).filelen);
    let out = hunk_alloc((count as i64 as u64).wrapping_mul(size_of::<*mut msurface_t>() as u64)) as *mut *mut msurface_t;

    s_worldData.marksurfaces = out;
    s_worldData.nummarksurfaces = count;

    for i in 0..count as isize {
        let j = LittleLong(*in_.offset(i));
        *out.offset(i) = s_worldData.surfaces.offset(j as isize);
    }
}

/*
=================
R_LoadPlanes
=================
*/
unsafe fn R_LoadPlanes(l: *mut lump_t) {
    check_lump(l);
    let mut in_ = fileBase.offset((*l).fileofs as isize) as *mut dplane_t;
    if lump_rem::<dplane_t>((*l).filelen) != 0 {
        ri_error!(ERR_DROP, "LoadMap: funny lump size in %s", s_worldData.name.as_ptr());
    }
    let count = lump_count::<dplane_t>((*l).filelen);
    let mut out =
        hunk_alloc((count as i64 as u64).wrapping_mul(2).wrapping_mul(size_of::<cplane_t>() as u64)) as *mut cplane_t;

    s_worldData.planes = out;
    s_worldData.numplanes = count;

    let mut i = 0;
    while i < count {
        let mut bits = 0;
        for j in 0..3 {
            (*out).normal[j] = LittleFloat((*in_).normal[j]);
            if (*out).normal[j] < 0.0 {
                bits |= 1 << j;
            }
        }

        (*out).dist = LittleFloat((*in_).dist);
        (*out).type_ = PlaneTypeForNormal((*out).normal.as_ptr()) as byte;
        (*out).signbits = bits as byte;
        i += 1;
        in_ = in_.add(1);
        out = out.add(1);
    }
}

/*
=================
R_LoadFogs

=================
*/
unsafe fn R_LoadFogs(l: *mut lump_t, brushesLump: *mut lump_t, sidesLump: *mut lump_t) {
    check_lump(l);
    let mut fogs = fileBase.offset((*l).fileofs as isize) as *mut dfog_t;
    if lump_rem::<dfog_t>((*l).filelen) != 0 {
        ri_error!(ERR_DROP, "LoadMap: funny lump size in %s", s_worldData.name.as_ptr());
    }
    let count = lump_count::<dfog_t>((*l).filelen);

    // create fog strucutres for them
    s_worldData.numfogs = count.wrapping_add(1);
    s_worldData.fogs =
        hunk_alloc((s_worldData.numfogs as i64 as u64).wrapping_mul(size_of::<fog_t>() as u64)) as *mut fog_t;
    let mut out = s_worldData.fogs.add(1);

    if count == 0 {
        return;
    }

    check_lump(brushesLump);
    let brushes = fileBase.offset((*brushesLump).fileofs as isize) as *mut dbrush_t;
    if lump_rem::<dbrush_t>((*brushesLump).filelen) != 0 {
        ri_error!(ERR_DROP, "LoadMap: funny lump size in %s", s_worldData.name.as_ptr());
    }
    let brushesCount = lump_count::<dbrush_t>((*brushesLump).filelen);

    check_lump(sidesLump);
    let sides = fileBase.offset((*sidesLump).fileofs as isize) as *mut dbrushside_t;
    if lump_rem::<dbrushside_t>((*sidesLump).filelen) != 0 {
        ri_error!(ERR_DROP, "LoadMap: funny lump size in %s", s_worldData.name.as_ptr());
    }
    let sidesCount = lump_count::<dbrushside_t>((*sidesLump).filelen);

    let plane_dist = |planeNum: c_int| -> f32 { (*s_worldData.planes.offset(planeNum as isize)).dist };
    let side_plane = |sideNum: c_int| -> c_int { LittleLong((*sides.offset(sideNum as isize)).planeNum) };

    let mut i = 0;
    while i < count {
        (*out).originalBrushNumber = LittleLong((*fogs).brushNum);

        if ((*out).originalBrushNumber as c_uint) >= brushesCount as c_uint {
            ri_error!(ERR_DROP, "fog brushNumber out of range");
        }
        let brush = brushes.offset((*out).originalBrushNumber as isize);

        let firstSide = LittleLong((*brush).firstSide);

        if (firstSide as c_uint) > (sidesCount.wrapping_sub(6)) as c_uint {
            ri_error!(ERR_DROP, "fog brush sideNumber out of range");
        }

        // brushes are always sorted with the axial sides first
        let mut sideNum = firstSide + 0;
        let mut planeNum = side_plane(sideNum);
        (*out).bounds[0][0] = -plane_dist(planeNum);

        sideNum = firstSide + 1;
        planeNum = side_plane(sideNum);
        (*out).bounds[1][0] = plane_dist(planeNum);

        sideNum = firstSide + 2;
        planeNum = side_plane(sideNum);
        (*out).bounds[0][1] = -plane_dist(planeNum);

        sideNum = firstSide + 3;
        planeNum = side_plane(sideNum);
        (*out).bounds[1][1] = plane_dist(planeNum);

        sideNum = firstSide + 4;
        planeNum = side_plane(sideNum);
        (*out).bounds[0][2] = -plane_dist(planeNum);

        sideNum = firstSide + 5;
        planeNum = side_plane(sideNum);
        (*out).bounds[1][2] = plane_dist(planeNum);

        // get information from the shader for fog parameters
        let shader = R_FindShader((*fogs).shader.as_ptr(), LIGHTMAP_NONE, qtrue);

        (*out).parms = (*shader).fogParms;

        (*out).colorInt = ColorBytes4(
            (*shader).fogParms.color[0] * tr.identityLight,
            (*shader).fogParms.color[1] * tr.identityLight,
            (*shader).fogParms.color[2] * tr.identityLight,
            1.0,
        );

        let d: f32 =
            if (*shader).fogParms.depthForOpaque < 1.0 { 1.0 } else { (*shader).fogParms.depthForOpaque };
        (*out).tcScale = 1.0f32 / (d * 8.0);

        // set the gradient vector
        sideNum = LittleLong((*fogs).visibleSide);

        if sideNum == -1 {
            (*out).hasSurface = qfalse;
        } else {
            (*out).hasSurface = qtrue;
            planeNum = side_plane(firstSide.wrapping_add(sideNum));
            VectorSubtract(
                addr_of_mut!(vec3_origin),
                &(*s_worldData.planes.offset(planeNum as isize)).normal,
                &mut (*out).surface,
            );
            (*out).surface[3] = -plane_dist(planeNum);
        }

        out = out.add(1);
        i += 1;
        fogs = fogs.add(1);
    }
}

/*
================
R_LoadLightGrid

================
*/
pub(crate) unsafe fn R_LoadLightGrid(l: *mut lump_t) {
    let mut maxs: vec3_t = [0.0; 3];

    let w = addr_of_mut!(s_worldData);

    (*w).lightGridInverseSize[0] = 1.0f32 / (*w).lightGridSize[0];
    (*w).lightGridInverseSize[1] = 1.0f32 / (*w).lightGridSize[1];
    (*w).lightGridInverseSize[2] = 1.0f32 / (*w).lightGridSize[2];

    let wMins = (*(*w).bmodels).bounds[0];
    let wMaxs = (*(*w).bmodels).bounds[1];

    for i in 0..3 {
        (*w).lightGridOrigin[i] =
            ((*w).lightGridSize[i] as f64 * ((wMins[i] / (*w).lightGridSize[i]) as f64).ceil()) as f32;
        maxs[i] = ((*w).lightGridSize[i] as f64 * ((wMaxs[i] / (*w).lightGridSize[i]) as f64).floor()) as f32;
        (*w).lightGridBounds[i] = c_ftoi((maxs[i] - (*w).lightGridOrigin[i]) / (*w).lightGridSize[i] + 1.0);
    }

    let numGridPoints =
        (*w).lightGridBounds[0].wrapping_mul((*w).lightGridBounds[1]).wrapping_mul((*w).lightGridBounds[2]);

    if (*l).filelen != numGridPoints.wrapping_mul(8) {
        ri_printf!(PRINT_WARNING, "WARNING: light grid mismatch\n");
        (*w).lightGridData = null_mut();
        return;
    }

    check_lump(l);
    (*w).lightGridData = ri!(Hunk_Alloc((*l).filelen, h_low)) as *mut byte;
    Com_Memcpy(
        (*w).lightGridData as *mut c_void,
        fileBase.offset((*l).fileofs as isize) as *const c_void,
        (*l).filelen as i64 as usize,
    );

    // deal with overbright bits
    let data = (*w).lightGridData;
    for i in 0..numGridPoints as isize {
        R_ColorShiftLightingBytes(data.offset(i * 8), data.offset(i * 8));
        R_ColorShiftLightingBytes(data.offset(i * 8 + 3), data.offset(i * 8 + 3));
    }
}

/*
================
R_LoadEntities
================
*/
pub(crate) unsafe fn R_LoadEntities(l: *mut lump_t) {
    let mut keyname = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut value = [0 as c_char; MAX_TOKEN_CHARS as usize];

    let w = addr_of_mut!(s_worldData);
    (*w).lightGridSize[0] = 64.0;
    (*w).lightGridSize[1] = 64.0;
    (*w).lightGridSize[2] = 128.0;

    check_lump(l);
    let mut p = fileBase.offset((*l).fileofs as isize) as *mut c_char;

    // store for reference by the cgame
    (*w).entityString = ri!(Hunk_Alloc((*l).filelen.wrapping_add(1), h_low)) as *mut c_char;
    // strcpy( w->entityString, p ), stopped at the lump's end
    let mut n = 0usize;
    while n < (*l).filelen.max(0) as usize && *p.add(n) != 0 {
        n += 1;
    }
    std::ptr::copy_nonoverlapping(p, (*w).entityString, n);
    *(*w).entityString.add(n) = 0;
    (*w).entityParsePoint = (*w).entityString;

    let mut token = COM_ParseExt(&mut p, qtrue);
    if *token == 0 || *token != b'{' as c_char {
        return;
    }

    // only parse the world spawn
    loop {
        // parse key
        token = COM_ParseExt(&mut p, qtrue);

        if *token == 0 || *token == b'}' as c_char {
            break;
        }
        Q_strncpyz(keyname.as_mut_ptr(), token, size_of::<[c_char; MAX_TOKEN_CHARS as usize]>() as c_int);

        // parse value
        token = COM_ParseExt(&mut p, qtrue);

        if *token == 0 || *token == b'}' as c_char {
            break;
        }
        Q_strncpyz(value.as_mut_ptr(), token, size_of::<[c_char; MAX_TOKEN_CHARS as usize]>() as c_int);

        // check for remapping of shaders for vertex lighting
        let mut s: *mut c_char = cs!("vertexremapshader") as *mut c_char;
        if Q_strncmp(keyname.as_ptr(), s, strlen(s) as c_int) == 0 {
            s = strchr(value.as_ptr(), b';' as c_int);
            if s.is_null() {
                ri_printf!(PRINT_WARNING, "WARNING: no semi colon in vertexshaderremap '%s'\n", value.as_ptr());
                break;
            }
            *s = 0;
            s = s.add(1);
            if r_vertexLight.get().integer() != 0 {
                R_RemapShader(value.as_ptr(), s, cs!("0"));
            }
            continue;
        }
        // check for remapping of shaders
        s = cs!("remapshader") as *mut c_char;
        if Q_strncmp(keyname.as_ptr(), s, strlen(s) as c_int) == 0 {
            s = strchr(value.as_ptr(), b';' as c_int);
            if s.is_null() {
                ri_printf!(PRINT_WARNING, "WARNING: no semi colon in shaderremap '%s'\n", value.as_ptr());
                break;
            }
            *s = 0;
            s = s.add(1);
            R_RemapShader(value.as_ptr(), s, cs!("0"));
            continue;
        }
        // check for a different grid size
        if Q_stricmp(keyname.as_ptr(), cs!("gridsize")) == 0 {
            sscanf(
                value.as_ptr(),
                cs!("%f %f %f"),
                addr_of_mut!((*w).lightGridSize[0]),
                addr_of_mut!((*w).lightGridSize[1]),
                addr_of_mut!((*w).lightGridSize[2]),
            );
            continue;
        }
    }
}

/*
=================
R_GetEntityToken
=================
*/
pub(crate) unsafe extern "C" fn R_GetEntityToken(buffer: *mut c_char, size: c_int) -> qboolean {
    let s = COM_Parse(addr_of_mut!(s_worldData.entityParsePoint));
    Q_strncpyz(buffer, s, size);
    if s_worldData.entityParsePoint.is_null() || *s == 0 {
        s_worldData.entityParsePoint = s_worldData.entityString;
        qfalse
    } else {
        qtrue
    }
}

/*
=================
RE_LoadWorldMap

Called directly from cgame
=================
*/
pub(crate) unsafe extern "C" fn RE_LoadWorldMap(name: *const c_char) {
    let mut buffer: *mut byte = null_mut();

    if tr.worldMapLoaded != 0 {
        ri_error!(ERR_DROP, "ERROR: attempted to redundantly load world map\n");
    }

    // set default sun direction to be used if it isn't
    // overridden by a shader
    tr.sunDirection[0] = 0.45f32;
    tr.sunDirection[1] = 0.3f32;
    tr.sunDirection[2] = 0.9f32;

    VectorNormalize(tr.sunDirection.as_mut_ptr());

    tr.worldMapLoaded = qtrue;

    // load it
    let len = ri!(FS_ReadFile(name, addr_of_mut!(buffer) as *mut *mut c_void));
    if buffer.is_null() {
        ri_error!(ERR_DROP, "RE_LoadWorldMap: %s not found", name);
    }
    fileLen = len;

    // clear tr.world so if the level fails to load, the next
    // try will not look at the partially loaded version
    tr.world = null_mut();

    memzero(addr_of_mut!(s_worldData));
    Q_strncpyz(s_worldData.name.as_mut_ptr(), name, size_of::<[c_char; 64]>() as c_int);

    Q_strncpyz(
        s_worldData.baseName.as_mut_ptr(),
        COM_SkipPath(s_worldData.name.as_mut_ptr()),
        size_of::<[c_char; 64]>() as c_int,
    );
    COM_StripExtension(s_worldData.baseName.as_ptr(), s_worldData.baseName.as_mut_ptr());

    let startMarker = ri!(Hunk_Alloc(0, h_low)) as *mut byte;
    c_gridVerts = 0;

    let header = buffer as *mut dheader_t;
    fileBase = header as *mut byte;

    if (fileLen as usize) < size_of::<dheader_t>() {
        // the header itself would be read past the file
        ri_error!(ERR_DROP, "LoadMap: lump past the end of %s", s_worldData.name.as_ptr());
    }

    let i = LittleLong((*header).version);
    if i != BSP_VERSION {
        ri_error!(
            ERR_DROP,
            "RE_LoadWorldMap: %s has wrong version number (%i should be %i)",
            name,
            i,
            BSP_VERSION
        );
    }

    // swap all the lumps
    for i in 0..size_of::<dheader_t>() / 4 {
        let p = (header as *mut c_int).add(i);
        *p = LittleLong(*p);
    }

    let lumps = (*header).lumps.as_mut_ptr();
    // load into heap
    R_LoadShaders(lumps.add(LUMP_SHADERS as usize));
    R_LoadLightmaps(lumps.add(LUMP_LIGHTMAPS as usize));
    R_LoadPlanes(lumps.add(LUMP_PLANES as usize));
    R_LoadFogs(lumps.add(LUMP_FOGS as usize), lumps.add(LUMP_BRUSHES as usize), lumps.add(LUMP_BRUSHSIDES as usize));
    R_LoadSurfaces(
        lumps.add(LUMP_SURFACES as usize),
        lumps.add(LUMP_DRAWVERTS as usize),
        lumps.add(LUMP_DRAWINDEXES as usize),
    );
    R_LoadMarksurfaces(lumps.add(LUMP_LEAFSURFACES as usize));
    R_LoadNodesAndLeafs(lumps.add(LUMP_NODES as usize), lumps.add(LUMP_LEAFS as usize));
    R_LoadSubmodels(lumps.add(LUMP_MODELS as usize));
    R_LoadVisibility(lumps.add(LUMP_VISIBILITY as usize));
    R_LoadEntities(lumps.add(LUMP_ENTITIES as usize));
    R_LoadLightGrid(lumps.add(LUMP_LIGHTGRID as usize));

    s_worldData.dataSize = (ri!(Hunk_Alloc(0, h_low)) as *mut byte).offset_from(startMarker) as c_int;

    // only set tr.world now that we know the entire level has loaded properly
    tr.world = addr_of_mut!(s_worldData);

    ri!(FS_FreeFile(buffer as *mut c_void));
}
