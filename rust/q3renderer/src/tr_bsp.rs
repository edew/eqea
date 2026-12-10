//! tr_bsp.c: loads and prepares a map file for scene rendering.
//!
//! A single entry point: `RE_LoadWorldMap( const char *name )`.
//!
//! Found in the C (undefined behaviour, stopped here at the bound):
//! - The file is trusted: a lump past the end of the file, or an index in a
//!   lump (firstVert, planeNum, children, a face's indexes, a patch's size,
//!   ...) past what it indexes, is read and written past its buffer. The
//!   port checks the whole file first (check_world) and drops the map
//!   (`ri.Error(ERR_DROP, ...)`, a message the C does not have).
//! - ParseFlare: id's maps give flares fog 0 when the map has no fogs,
//!   which the C turns into fog index 1, past the one-entry fogs (nothing
//!   reads it: 1.32 draws no flares). The port gives such a flare no fog.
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
use crate::tr_curve::{R_FreeSurfaceGridMesh, R_GridInsertColumn, R_GridInsertRow, R_SubdividePatchToGrid};
use crate::tr_image::R_CreateImage;
use crate::tr_init::{r_fullbright, r_lightmap, r_mapOverBrightBits, r_singleShader, r_vertexLight};
use crate::tr_main::Renderer;
use std::mem::offset_of;

use crate::tr_model::R_AllocModel;
use crate::tr_shader::{R_FindShader, R_RemapShader};
use q3shared::q_math::{vec3_origin, AddPointToBounds, ClearBounds, ColorBytes4, SetPlaneSignbits, VectorNormalize};
use q3shared::q_shared::{COM_Parse, COM_ParseExt, COM_SkipPath, COM_StripExtension, Q_stricmp, Q_strncmp, Q_strncpyz};

/// tr_bsp.c's file statics, in the [`Renderer`](crate::tr_main::Renderer).
pub struct BspLoad {
    pub(crate) s_worldData: world_t,
    pub(crate) fileBase: *mut byte,
    /// the length of the file fileBase points to (for the lump checks)
    pub(crate) fileLen: c_int,
    pub(crate) c_gridVerts: c_int,
    pub(crate) lightmap_image: [byte; LIGHTMAP_SIZE * LIGHTMAP_SIZE * 4],
    pub(crate) parse_mesh_points: [drawVert_t; (MAX_PATCH_SIZE * MAX_PATCH_SIZE) as usize],
}

impl BspLoad {
    pub(crate) const fn new() -> Self {
        BspLoad {
            s_worldData: unsafe { zeroed() },
            fileBase: null_mut(),
            fileLen: 0,
            c_gridVerts: 0,
            lightmap_image: [0; LIGHTMAP_SIZE * LIGHTMAP_SIZE * 4],
            parse_mesh_points: unsafe { zeroed() },
        }
    }
}

/// `ri.Hunk_Alloc( size, h_low )` with the C's size_t size expression
/// narrowed to the int parameter
#[inline]
unsafe fn hunk_alloc(size: u64) -> *mut c_void {
    ri!(Hunk_Alloc(size as c_int, h_low))
}

/// `filelen / sizeof(T)`: the record count of a lump check_world has passed
#[inline]
fn lump_count<T>(filelen: c_int) -> c_int {
    (filelen as usize / size_of::<T>()) as c_int
}

/// The little-endian int at `at` in `d`.
fn int_at(d: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(d[at..at + 4].try_into().unwrap())
}

/// Checks that a BSP is one the renderer can load and draw: each lump it
/// reads lies in the file and is a whole number of records, and every
/// index the loaders and the drawing follow stays inside what it indexes:
/// node planes and children (a child node after its parent, so
/// R_SetParent ends), leaf surfaces, submodel surfaces, brush side planes,
/// fog brushes and their sides, and each surface's fog, shader, vertexes
/// and indexes (a face's indexes inside its points, a patch no bigger than
/// the MAX_PATCH_SIZE square ParseMesh copies it into). Leaf clusters stay
/// inside the visibility rows, leaf areas inside the areamask (or -1), and
/// there is a world model. The C trusted all of this.
fn check_world(file: &[u8]) -> Result<(), &'static str> {
    const BAD: &str = "has a lump past the end of the file or of a funny size";
    const RANGE: &str = "has an index out of range";
    if file.len() < size_of::<dheader_t>() {
        return Err(BAD);
    }
    let bytes = |n: i32| {
        let at = offset_of!(dheader_t, lumps) + n as usize * size_of::<lump_t>();
        let (ofs, len) = (int_at(file, at), int_at(file, at + 4));
        if len == 0 {
            return Ok(&file[..0]);
        }
        let ofs = usize::try_from(ofs).ok();
        let len = usize::try_from(len).ok();
        let r = ofs.zip(len).and_then(|(o, l)| Some(o..o.checked_add(l)?)).filter(|r| r.end <= file.len());
        r.map(|r| &file[r]).ok_or(BAD)
    };
    let lump = |n, size| bytes(n).and_then(|d| (d.len() % size == 0).then(|| d.chunks_exact(size)).ok_or(BAD));
    // `first..first + num` inside `0..total`
    let span = |first: i32, num: i32, total: usize| first >= 0 && num >= 0 && first as usize + num as usize <= total;
    let index = |i: i32, total: usize| span(i, 1, total);

    let shaders = lump(LUMP_SHADERS, size_of::<dshader_t>())?.len();
    let planes = lump(LUMP_PLANES, size_of::<dplane_t>())?.len();
    let fogs = lump(LUMP_FOGS, size_of::<dfog_t>())?;
    let brushes = lump(LUMP_BRUSHES, size_of::<dbrush_t>())?;
    let sides = lump(LUMP_BRUSHSIDES, size_of::<dbrushside_t>())?;
    let surfaces = lump(LUMP_SURFACES, size_of::<dsurface_t>())?;
    let verts = lump(LUMP_DRAWVERTS, size_of::<drawVert_t>())?.len();
    let indexes = bytes(LUMP_DRAWINDEXES)?;
    let marks = lump(LUMP_LEAFSURFACES, 4)?;
    let n_marks = marks.len();
    let nodes = lump(LUMP_NODES, size_of::<dnode_t>())?;
    let leafs = lump(LUMP_LEAFS, size_of::<dleaf_t>())?;
    let models = lump(LUMP_MODELS, size_of::<dmodel_t>())?;
    let vis = bytes(LUMP_VISIBILITY)?;
    for n in [LUMP_LIGHTMAPS, LUMP_ENTITIES, LUMP_LIGHTGRID] {
        bytes(n)?;
    }
    if indexes.len() % 4 != 0 {
        return Err(BAD);
    }
    let n_indexes = indexes.len() / 4;
    let (n_nodes, n_leafs, n_sides, n_surfaces) = (nodes.len(), leafs.len(), sides.len(), surfaces.len());

    for s in sides.clone() {
        if !index(int_at(s, offset_of!(dbrushside_t, planeNum)), planes) {
            return Err(RANGE);
        }
    }
    for f in fogs.clone() {
        let brush = int_at(f, offset_of!(dfog_t, brushNum));
        if !index(brush, brushes.len()) {
            return Err(RANGE);
        }
        let first = int_at(brushes.clone().nth(brush as usize).unwrap(), offset_of!(dbrush_t, firstSide));
        let visible = int_at(f, offset_of!(dfog_t, visibleSide));
        // the six axial sides, and the visible one
        if !span(first, 6, n_sides) || visible != -1 && !index(first.saturating_add(visible), n_sides) {
            return Err(RANGE);
        }
    }
    for s in surfaces.clone() {
        let field = |f| int_at(s, f);
        let kind = field(offset_of!(dsurface_t, surfaceType)) as mapSurfaceType_t;
        // (id's flares have fog 0 in maps without fogs: ParseFlare drops it)
        let fog = field(offset_of!(dsurface_t, fogNum));
        let fog_ok = kind == MST_FLARE || (-1..fogs.len() as i32).contains(&fog);
        if !fog_ok || !index(field(offset_of!(dsurface_t, shaderNum)), shaders) {
            return Err(RANGE);
        }
        let first_vert = field(offset_of!(dsurface_t, firstVert));
        let (first_index, num_indexes) =
            (field(offset_of!(dsurface_t, firstIndex)), field(offset_of!(dsurface_t, numIndexes)));
        match kind {
            MST_PLANAR => {
                let points = field(offset_of!(dsurface_t, numVerts)).min(MAX_FACE_POINTS);
                if !span(first_vert, points, verts) || !span(first_index, num_indexes, n_indexes) {
                    return Err(RANGE);
                }
                let face = &indexes[first_index as usize * 4..][..num_indexes as usize * 4];
                if face.chunks_exact(4).any(|i| !index(int_at(i, 0), points as usize)) {
                    return Err(RANGE);
                }
            }
            MST_TRIANGLE_SOUP => {
                if !span(first_vert, field(offset_of!(dsurface_t, numVerts)), verts)
                    || !span(first_index, num_indexes, n_indexes)
                {
                    return Err(RANGE);
                }
            }
            MST_PATCH => {
                let (w, h) = (field(offset_of!(dsurface_t, patchWidth)), field(offset_of!(dsurface_t, patchHeight)));
                let size = 1..=MAX_PATCH_SIZE;
                if !size.contains(&w) || !size.contains(&h) || !span(first_vert, w * h, verts) {
                    return Err("has a patch of a bad size");
                }
            }
            _ => {}
        }
    }
    for m in marks {
        if !index(int_at(m, 0), n_surfaces) {
            return Err(RANGE);
        }
    }
    for (i, n) in nodes.enumerate() {
        let child = |c: i32| if c >= 0 { c as usize > i && (c as usize) < n_nodes } else { index(-1 - c, n_leafs) };
        let children = offset_of!(dnode_t, children);
        if !index(int_at(n, offset_of!(dnode_t, planeNum)), planes)
            || !child(int_at(n, children))
            || !child(int_at(n, children + 4))
        {
            return Err(RANGE);
        }
    }
    if n_nodes + n_leafs == 0 || models.len() == 0 {
        return Err("has no world");
    }
    for m in models {
        let field = |f| int_at(m, f);
        if !span(field(offset_of!(dmodel_t, firstSurface)), field(offset_of!(dmodel_t, numSurfaces)), n_surfaces) {
            return Err(RANGE);
        }
    }

    // the visibility: numClusters rows of clusterBytes after an 8-byte header
    let vis_clusters = match vis.len() {
        0 => None,
        len => {
            let header = vis.get(..8).ok_or(BAD)?;
            let (clusters, row) = (int_at(header, 0), int_at(header, 4));
            if clusters < 0 || row < 0 || (row as i64) * 8 < clusters as i64 {
                return Err("has bad visibility");
            }
            if clusters as i64 * row as i64 > (len - 8) as i64 {
                return Err(BAD);
            }
            Some(clusters)
        }
    };
    for l in leafs {
        let (cluster, area) = (int_at(l, offset_of!(dleaf_t, cluster)), int_at(l, offset_of!(dleaf_t, area)));
        // (id's maps have leafs in clusters with area -1: R_MarkLeaves reads
        // the byte before the areamask, inside `tr`, as the C does)
        let area_ok = (-1..MAX_MAP_AREA_BYTES * 8).contains(&area);
        if cluster < -1 || vis_clusters.is_some_and(|c| cluster >= c) || !area_ok {
            return Err(RANGE);
        }
        if !span(
            int_at(l, offset_of!(dleaf_t, firstLeafSurface)),
            int_at(l, offset_of!(dleaf_t, numLeafSurfaces)),
            n_marks,
        ) {
            return Err(RANGE);
        }
    }
    Ok(())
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
unsafe fn R_ColorShiftLightingBytes(r: &mut Renderer, in_: *const byte, out: *mut byte) {
    // shift the color data based on overbright range
    let shift = r_mapOverBrightBits.get().integer().wrapping_sub(r.tr.overbrightBits);

    // shift the data based on overbright range
    let mut red = (*in_ as c_int).wrapping_shl(shift as u32);
    let mut g = (*in_.add(1) as c_int).wrapping_shl(shift as u32);
    let mut b = (*in_.add(2) as c_int).wrapping_shl(shift as u32);

    // normalize by color instead of saturating to white
    if (red | g | b) > 255 {
        let mut max = if red > g { red } else { g };
        max = if max > b { max } else { b };
        red = red.wrapping_mul(255) / max;
        g = g.wrapping_mul(255) / max;
        b = b.wrapping_mul(255) / max;
    }

    *out = red as byte;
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

unsafe fn R_LoadLightmaps(r: &mut Renderer, l: *mut lump_t) {
    let image = addr_of_mut!(r.bsp.lightmap_image) as *mut byte;
    let mut maxIntensity: f32 = 0.0;
    let mut sumIntensity: f64 = 0.0;
    // a lightmap that reaches past the end of the file, read as 0 past it
    let mut tail = [0 as byte; LIGHTMAP_SIZE * LIGHTMAP_SIZE * 3];

    let len = (*l).filelen;
    if len == 0 {
        return;
    }
    let buf = r.bsp.fileBase.offset((*l).fileofs as isize);

    // we are about to upload textures
    R_SyncRenderThread(r);

    // create all the lightmaps
    r.tr.numLightmaps = len / (LIGHTMAP_SIZE * LIGHTMAP_SIZE * 3) as c_int;
    if r.tr.numLightmaps == 1 {
        //FIXME: HACK: maps with only one lightmap turn up fullbright for some reason.
        //this avoids this, but isn't the correct solution.
        r.tr.numLightmaps += 1;
    }

    // if we are in r_vertexLight mode, we don't need the lightmaps at all
    if r_vertexLight.get().integer() != 0 {
        return;
    }

    let mut i = 0;
    while i < r.tr.numLightmaps {
        if i >= MAX_LIGHTMAPS {
            ri_error!(
                ERR_DROP,
                "LoadMap: more than %i lightmaps in %s",
                MAX_LIGHTMAPS,
                r.bsp.s_worldData.name.as_ptr()
            );
        }
        // expand the 24 bit on-disk to 32 bit
        let start = (*l).fileofs as i64 + i as i64 * (LIGHTMAP_SIZE * LIGHTMAP_SIZE * 3) as i64;
        let mut buf_p = buf.offset(i as isize * (LIGHTMAP_SIZE * LIGHTMAP_SIZE * 3) as isize);
        if start + (LIGHTMAP_SIZE * LIGHTMAP_SIZE * 3) as i64 > r.bsp.fileLen as i64 {
            let avail = (r.bsp.fileLen as i64 - start).max(0) as usize;
            std::ptr::write_bytes(tail.as_mut_ptr(), 0, tail.len());
            std::ptr::copy_nonoverlapping(buf_p, tail.as_mut_ptr(), avail);
            buf_p = tail.as_mut_ptr();
        }

        if r_lightmap.get().integer() == 2 {
            // color code by intensity as development tool	(FIXME: check range)
            for j in 0..LIGHTMAP_SIZE * LIGHTMAP_SIZE {
                let red = *buf_p.add(j * 3) as f32;
                let g = *buf_p.add(j * 3 + 1) as f32;
                let b = *buf_p.add(j * 3 + 2) as f32;
                let mut intensity: f32;
                let mut out = [0f32; 3];

                intensity = 0.33f32 * red + 0.685f32 * g + 0.063f32 * b;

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
                R_ColorShiftLightingBytes(r, buf_p.add(j * 3), image.add(j * 4));
                *image.add(j * 4 + 3) = 255;
            }
        }
        r.tr.lightmaps[i as usize] = R_CreateImage(
            r,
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
pub(crate) fn RE_SetWorldVisData(r: &mut Renderer, vis: *const byte) {
    r.tr.externalVisData = vis;
}

/*
=================
R_LoadVisibility
=================
*/
unsafe fn R_LoadVisibility(r: &mut Renderer, l: *mut lump_t) {
    let mut len = (r.bsp.s_worldData.numClusters.wrapping_add(63)) & !63;
    r.bsp.s_worldData.novis = ri!(Hunk_Alloc(len, h_low)) as *mut byte;
    Com_Memset(r.bsp.s_worldData.novis as *mut c_void, 0xff, len as i64 as usize);

    len = (*l).filelen;
    if len == 0 {
        return;
    }
    let buf = r.bsp.fileBase.offset((*l).fileofs as isize);

    r.bsp.s_worldData.numClusters = LittleLong((buf as *const c_int).read_unaligned());
    r.bsp.s_worldData.clusterBytes = LittleLong((buf as *const c_int).add(1).read_unaligned());

    // CM_Load should have given us the vis data to share, so
    // we don't need to allocate another copy
    if !r.tr.externalVisData.is_null() {
        r.bsp.s_worldData.vis = r.tr.externalVisData;
    } else {
        let dest = ri!(Hunk_Alloc(len - 8, h_low)) as *mut byte;
        Com_Memcpy(dest as *mut c_void, buf.add(8) as *const c_void, (len - 8) as usize);
        r.bsp.s_worldData.vis = dest;
    }
}

//===============================================================================

/*
===============
ShaderForShaderNum
===============
*/
unsafe fn ShaderForShaderNum(r: &mut Renderer, mut shaderNum: c_int, mut lightmapNum: c_int) -> *mut shader_t {
    shaderNum = LittleLong(shaderNum);
    if shaderNum < 0 || shaderNum >= r.bsp.s_worldData.numShaders {
        ri_error!(ERR_DROP, "ShaderForShaderNum: bad num %i", shaderNum);
    }
    let dsh = r.bsp.s_worldData.shaders.offset(shaderNum as isize);

    if r_vertexLight.get().integer() != 0 {
        lightmapNum = LIGHTMAP_BY_VERTEX;
    }

    if r_fullbright.get().integer() != 0 {
        lightmapNum = LIGHTMAP_WHITEIMAGE;
    }

    let shader = R_FindShader(r, (*dsh).shader.as_ptr(), lightmapNum, qtrue);

    // if the shader had errors, just use default shader
    if (*shader).defaultShader != 0 {
        return r.tr.defaultShader;
    }

    shader
}

/*
===============
ParseFace
===============
*/
unsafe fn ParseFace(
    r: &mut Renderer,
    ds: *mut dsurface_t,
    mut verts: *mut drawVert_t,
    surf: *mut msurface_t,
    mut indexes: *mut c_int,
) {
    let lightmapNum = LittleLong((*ds).lightmapNum);

    // get fog volume
    (*surf).fogIndex = LittleLong((*ds).fogNum).wrapping_add(1);

    // get shader value
    (*surf).shader = ShaderForShaderNum(r, (*ds).shaderNum, lightmapNum);
    if r_singleShader.get().integer() != 0 && (*(*surf).shader).isSky == 0 {
        (*surf).shader = r.tr.defaultShader;
    }

    let mut numPoints = LittleLong((*ds).numVerts);
    if numPoints > MAX_FACE_POINTS {
        ri_printf!(PRINT_WARNING, "WARNING: MAX_FACE_POINTS exceeded: %i\n", numPoints);
        numPoints = MAX_FACE_POINTS;
        (*surf).shader = r.tr.defaultShader;
    }

    let numIndexes = LittleLong((*ds).numIndexes);

    // create the srfSurfaceFace_t
    // offsetof( srfSurfaceFace_t, points[numPoints] )
    let mut sfaceSize: c_int = (offset_of!(srfSurfaceFace_t, points) as c_int)
        .wrapping_add(numPoints.wrapping_mul(size_of::<[f32; VERTEXSIZE as usize]>() as c_int));
    let ofsIndexes = sfaceSize;
    sfaceSize = ((sfaceSize as i64 as u64)
        .wrapping_add((size_of::<c_int>() as u64).wrapping_mul(numIndexes as i64 as u64))) as c_int;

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
        R_ColorShiftLightingBytes(r, (*v).color.as_ptr(), (*p).as_mut_ptr().add(7) as *mut byte);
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
static skipData: surfaceType_t = SF_SKIP;

unsafe fn ParseMesh(r: &mut Renderer, ds: *mut dsurface_t, mut verts: *mut drawVert_t, surf: *mut msurface_t) {
    // MAC_STATIC drawVert_t points[MAX_PATCH_SIZE*MAX_PATCH_SIZE]: a static
    // here, as the C makes it on the Mac
    let points = addr_of_mut!(r.bsp.parse_mesh_points) as *mut drawVert_t;
    let mut bounds: [vec3_t; 2] = [[0.0; 3]; 2];
    let mut tmpVec: vec3_t = [0.0; 3];

    let lightmapNum = LittleLong((*ds).lightmapNum);

    // get fog volume
    (*surf).fogIndex = LittleLong((*ds).fogNum).wrapping_add(1);

    // get shader value
    (*surf).shader = ShaderForShaderNum(r, (*ds).shaderNum, lightmapNum);
    if r_singleShader.get().integer() != 0 && (*(*surf).shader).isSky == 0 {
        (*surf).shader = r.tr.defaultShader;
    }

    // we may have a nodraw surface, because they might still need to
    // be around for movement clipping
    if (*r.bsp.s_worldData.shaders.offset(LittleLong((*ds).shaderNum) as isize)).surfaceFlags & SURF_NODRAW != 0 {
        (*surf).data = addr_of!(skipData) as *mut surfaceType_t;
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
        R_ColorShiftLightingBytes(r, (*v).color.as_ptr(), (*p).color.as_mut_ptr());
    }

    // pre-tesseleate
    let grid = R_SubdividePatchToGrid(r, width, height, points);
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
unsafe fn ParseTriSurf(
    r: &mut Renderer,
    ds: *mut dsurface_t,
    mut verts: *mut drawVert_t,
    surf: *mut msurface_t,
    mut indexes: *mut c_int,
) {
    // get fog volume
    (*surf).fogIndex = LittleLong((*ds).fogNum).wrapping_add(1);

    // get shader
    (*surf).shader = ShaderForShaderNum(r, (*ds).shaderNum, LIGHTMAP_BY_VERTEX);
    if r_singleShader.get().integer() != 0 && (*(*surf).shader).isSky == 0 {
        (*surf).shader = r.tr.defaultShader;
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

        R_ColorShiftLightingBytes(r, (*v).color.as_ptr(), (*t).color.as_mut_ptr());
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
unsafe fn ParseFlare(
    r: &mut Renderer,
    ds: *mut dsurface_t,
    _verts: *mut drawVert_t,
    surf: *mut msurface_t,
    _indexes: *mut c_int,
) {
    // get fog volume (none for a fog past the map's fogs; see the module doc)
    (*surf).fogIndex = LittleLong((*ds).fogNum).wrapping_add(1);
    if !(0..r.bsp.s_worldData.numfogs).contains(&(*surf).fogIndex) {
        (*surf).fogIndex = 0;
    }

    // get shader
    (*surf).shader = ShaderForShaderNum(r, (*ds).shaderNum, LIGHTMAP_BY_VERTEX);
    if r_singleShader.get().integer() != 0 && (*(*surf).shader).isSky == 0 {
        (*surf).shader = r.tr.defaultShader;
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
pub(crate) unsafe fn R_FixSharedVertexLodError_r(r: &mut Renderer, start: c_int, grid1: *mut srfGridMesh_t) {
    let mut j = start;
    while j < r.bsp.s_worldData.numsurfaces {
        let jj = j;
        j += 1;
        //
        let grid2 = (*r.bsp.s_worldData.surfaces.offset(jj as isize)).data as *mut srfGridMesh_t;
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
            R_FixSharedVertexLodError_r(r, start, grid2);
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
pub(crate) unsafe fn R_FixSharedVertexLodError(r: &mut Renderer) {
    let mut i = 0;
    while i < r.bsp.s_worldData.numsurfaces {
        //
        let grid1 = (*r.bsp.s_worldData.surfaces.offset(i as isize)).data as *mut srfGridMesh_t;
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
        R_FixSharedVertexLodError_r(r, i + 1, grid1);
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
unsafe fn stitch_pass(
    r: &mut Renderer,
    grid1: *mut srfGridMesh_t,
    grid2num: c_int,
    height_edge: bool,
    reverse: bool,
) -> bool {
    let mut grid2 = (*r.bsp.s_worldData.surfaces.offset(grid2num as isize)).data as *mut srfGridMesh_t;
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
                    grid2 =
                        R_GridInsertColumn(r, grid2, l + 1, row, p1(k + half), lod_error_at(lodTable, k + 1, edge_len));
                    (*grid2).lodStitched = qfalse as c_int;
                    (*r.bsp.s_worldData.surfaces.offset(grid2num as isize)).data = grid2 as *mut surfaceType_t;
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
                    let g =
                        R_GridInsertRow(r, grid2, l + 1, column, p1(k + half), lod_error_at(lodTable, k + 1, edge_len));
                    if g.is_null() && reverse && !height_edge {
                        // the C's third pass checks for this (and
                        // would then read through NULL); R_GridInsertRow
                        // cannot fail here (the height was checked)
                        return false;
                    }
                    grid2 = g;
                    (*grid2).lodStitched = qfalse as c_int;
                    (*r.bsp.s_worldData.surfaces.offset(grid2num as isize)).data = grid2 as *mut surfaceType_t;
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
pub(crate) unsafe fn R_StitchPatches(r: &mut Renderer, grid1num: c_int, grid2num: c_int) -> c_int {
    let grid1 = (*r.bsp.s_worldData.surfaces.offset(grid1num as isize)).data as *mut srfGridMesh_t;
    // the width edges walked forwards, the height edges forwards, the width
    // edges backwards, the height edges backwards
    for (height_edge, reverse) in [(false, false), (true, false), (false, true), (true, true)] {
        if stitch_pass(r, grid1, grid2num, height_edge, reverse) {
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
pub(crate) unsafe fn R_TryStitchingPatch(r: &mut Renderer, grid1num: c_int) -> c_int {
    let mut numstitches: c_int = 0;
    let grid1 = (*r.bsp.s_worldData.surfaces.offset(grid1num as isize)).data as *mut srfGridMesh_t;
    let mut j = 0;
    while j < r.bsp.s_worldData.numsurfaces {
        let jj = j;
        j += 1;
        //
        let grid2 = (*r.bsp.s_worldData.surfaces.offset(jj as isize)).data as *mut srfGridMesh_t;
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
        while R_StitchPatches(r, grid1num, jj) != 0 {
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
pub(crate) unsafe fn R_StitchAllPatches(r: &mut Renderer) {
    let mut stitched: qboolean;
    let mut numstitches: c_int = 0;
    loop {
        stitched = qfalse;
        let mut i = 0;
        while i < r.bsp.s_worldData.numsurfaces {
            let ii = i;
            i += 1;
            //
            let grid1 = (*r.bsp.s_worldData.surfaces.offset(ii as isize)).data as *mut srfGridMesh_t;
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
            numstitches = numstitches.wrapping_add(R_TryStitchingPatch(r, ii));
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
pub(crate) unsafe fn R_MovePatchSurfacesToHunk(r: &mut Renderer) {
    let mut i = 0;
    while i < r.bsp.s_worldData.numsurfaces {
        //
        let grid = (*r.bsp.s_worldData.surfaces.offset(i as isize)).data as *mut srfGridMesh_t;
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

        (*r.bsp.s_worldData.surfaces.offset(i as isize)).data = hunkgrid as *mut surfaceType_t;
        i += 1;
    }
}

/*
===============
R_LoadSurfaces
===============
*/
unsafe fn R_LoadSurfaces(r: &mut Renderer, surfs: *mut lump_t, verts: *mut lump_t, indexLump: *mut lump_t) {
    let mut numFaces = 0;
    let mut numMeshes = 0;
    let mut numTriSurfs = 0;
    let mut numFlares = 0;

    let mut in_ = r.bsp.fileBase.offset((*surfs).fileofs as isize) as *mut dsurface_t;
    let count = lump_count::<dsurface_t>((*surfs).filelen);

    let dv = r.bsp.fileBase.offset((*verts).fileofs as isize) as *mut drawVert_t;

    let indexes = r.bsp.fileBase.offset((*indexLump).fileofs as isize) as *mut c_int;

    let mut out = hunk_alloc((count as i64 as u64).wrapping_mul(size_of::<msurface_t>() as u64)) as *mut msurface_t;

    r.bsp.s_worldData.surfaces = out;
    r.bsp.s_worldData.numsurfaces = count;

    let mut i = 0;
    while i < count {
        match LittleLong((*in_).surfaceType) as mapSurfaceType_t {
            MST_PATCH => {
                ParseMesh(r, in_, dv, out);
                numMeshes += 1;
            }
            MST_TRIANGLE_SOUP => {
                ParseTriSurf(r, in_, dv, out, indexes);
                numTriSurfs += 1;
            }
            MST_PLANAR => {
                ParseFace(r, in_, dv, out, indexes);
                numFaces += 1;
            }
            MST_FLARE => {
                ParseFlare(r, in_, dv, out, indexes);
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
    R_StitchAllPatches(r);

    R_FixSharedVertexLodError(r);

    // PATCH_STITCHING
    R_MovePatchSurfacesToHunk(r);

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
unsafe fn R_LoadSubmodels(r: &mut Renderer, l: *mut lump_t) {
    let mut in_ = r.bsp.fileBase.offset((*l).fileofs as isize) as *mut dmodel_t;
    let count = lump_count::<dmodel_t>((*l).filelen);

    let mut out = hunk_alloc((count as i64 as u64).wrapping_mul(size_of::<bmodel_t>() as u64)) as *mut bmodel_t;
    r.bsp.s_worldData.bmodels = out;

    let mut i = 0;
    while i < count {
        let model = R_AllocModel(r);

        // assert( model != NULL );			// this should never happen
        if model.is_null() {
            ri_error!(ERR_DROP, "R_LoadSubmodels: R_AllocModel() failed in %s", r.bsp.s_worldData.name.as_ptr());
        }

        (*model).type_ = MOD_BRUSH;
        (*model).bmodel = out;
        com_sprintf!((*model).name.as_mut_ptr(), size_of::<[c_char; 64]>() as c_int, cs!("*%d"), i);

        for j in 0..3 {
            (*out).bounds[0][j] = LittleFloat((*in_).mins[j]);
            (*out).bounds[1][j] = LittleFloat((*in_).maxs[j]);
        }

        (*out).firstSurface = r.bsp.s_worldData.surfaces.offset(LittleLong((*in_).firstSurface) as isize);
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
unsafe fn R_LoadNodesAndLeafs(r: &mut Renderer, nodeLump: *mut lump_t, leafLump: *mut lump_t) {
    let mut in_ = r.bsp.fileBase.offset((*nodeLump).fileofs as isize) as *mut dnode_t;
    let numNodes = lump_count::<dnode_t>((*nodeLump).filelen);
    let numLeafs = lump_count::<dleaf_t>((*leafLump).filelen);

    let mut out = hunk_alloc((numNodes.wrapping_add(numLeafs) as i64 as u64).wrapping_mul(size_of::<mnode_t>() as u64))
        as *mut mnode_t;

    r.bsp.s_worldData.nodes = out;
    r.bsp.s_worldData.numnodes = numNodes.wrapping_add(numLeafs);
    r.bsp.s_worldData.numDecisionNodes = numNodes;

    // load nodes
    let mut i = 0;
    while i < numNodes {
        for j in 0..3 {
            (*out).mins[j] = LittleLong((*in_).mins[j]) as f32;
            (*out).maxs[j] = LittleLong((*in_).maxs[j]) as f32;
        }

        let mut p = LittleLong((*in_).planeNum);
        (*out).plane = r.bsp.s_worldData.planes.offset(p as isize);

        (*out).contents = CONTENTS_NODE; // differentiate from leafs

        for j in 0..2 {
            p = LittleLong((*in_).children[j]);
            if p >= 0 {
                (*out).children[j] = r.bsp.s_worldData.nodes.offset(p as isize);
            } else {
                (*out).children[j] = r.bsp.s_worldData.nodes.offset(numNodes as isize + (-1 - p as isize));
            }
        }
        i += 1;
        in_ = in_.add(1);
        out = out.add(1);
    }

    // load leafs
    let mut inLeaf = r.bsp.fileBase.offset((*leafLump).fileofs as isize) as *mut dleaf_t;
    i = 0;
    while i < numLeafs {
        for j in 0..3 {
            (*out).mins[j] = LittleLong((*inLeaf).mins[j]) as f32;
            (*out).maxs[j] = LittleLong((*inLeaf).maxs[j]) as f32;
        }

        (*out).cluster = LittleLong((*inLeaf).cluster);
        (*out).area = LittleLong((*inLeaf).area);

        if (*out).cluster >= r.bsp.s_worldData.numClusters {
            r.bsp.s_worldData.numClusters = (*out).cluster.wrapping_add(1);
        }

        (*out).firstmarksurface =
            r.bsp.s_worldData.marksurfaces.offset(LittleLong((*inLeaf).firstLeafSurface) as isize);
        (*out).nummarksurfaces = LittleLong((*inLeaf).numLeafSurfaces);
        i += 1;
        inLeaf = inLeaf.add(1);
        out = out.add(1);
    }

    // chain decendants
    R_SetParent(r.bsp.s_worldData.nodes, null_mut());
}

//=============================================================================

/*
=================
R_LoadShaders
=================
*/
unsafe fn R_LoadShaders(r: &mut Renderer, l: *mut lump_t) {
    let in_ = r.bsp.fileBase.offset((*l).fileofs as isize) as *mut dshader_t;
    let count = lump_count::<dshader_t>((*l).filelen);
    let bytes = (count as i64 as u64).wrapping_mul(size_of::<dshader_t>() as u64);
    let out = hunk_alloc(bytes) as *mut dshader_t;

    r.bsp.s_worldData.shaders = out;
    r.bsp.s_worldData.numShaders = count;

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
unsafe fn R_LoadMarksurfaces(r: &mut Renderer, l: *mut lump_t) {
    let in_ = r.bsp.fileBase.offset((*l).fileofs as isize) as *mut c_int;
    let count = lump_count::<c_int>((*l).filelen);
    let out =
        hunk_alloc((count as i64 as u64).wrapping_mul(size_of::<*mut msurface_t>() as u64)) as *mut *mut msurface_t;

    r.bsp.s_worldData.marksurfaces = out;
    r.bsp.s_worldData.nummarksurfaces = count;

    for i in 0..count as isize {
        let j = LittleLong(*in_.offset(i));
        *out.offset(i) = r.bsp.s_worldData.surfaces.offset(j as isize);
    }
}

/*
=================
R_LoadPlanes
=================
*/
unsafe fn R_LoadPlanes(r: &mut Renderer, l: *mut lump_t) {
    let mut in_ = r.bsp.fileBase.offset((*l).fileofs as isize) as *mut dplane_t;
    let count = lump_count::<dplane_t>((*l).filelen);
    let mut out =
        hunk_alloc((count as i64 as u64).wrapping_mul(2).wrapping_mul(size_of::<cplane_t>() as u64)) as *mut cplane_t;

    r.bsp.s_worldData.planes = out;
    r.bsp.s_worldData.numplanes = count;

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
unsafe fn R_LoadFogs(r: &mut Renderer, l: *mut lump_t, brushesLump: *mut lump_t, sidesLump: *mut lump_t) {
    let mut fogs = r.bsp.fileBase.offset((*l).fileofs as isize) as *mut dfog_t;
    let count = lump_count::<dfog_t>((*l).filelen);

    // create fog strucutres for them
    r.bsp.s_worldData.numfogs = count.wrapping_add(1);
    r.bsp.s_worldData.fogs =
        hunk_alloc((r.bsp.s_worldData.numfogs as i64 as u64).wrapping_mul(size_of::<fog_t>() as u64)) as *mut fog_t;
    let mut out = r.bsp.s_worldData.fogs.add(1);

    if count == 0 {
        return;
    }

    let brushes = r.bsp.fileBase.offset((*brushesLump).fileofs as isize) as *mut dbrush_t;
    let sides = r.bsp.fileBase.offset((*sidesLump).fileofs as isize) as *mut dbrushside_t;

    let planes = r.bsp.s_worldData.planes;
    let plane_dist = |planeNum: c_int| -> f32 { (*planes.offset(planeNum as isize)).dist };
    let side_plane = |sideNum: c_int| -> c_int { LittleLong((*sides.offset(sideNum as isize)).planeNum) };

    let mut i = 0;
    while i < count {
        (*out).originalBrushNumber = LittleLong((*fogs).brushNum);
        let brush = brushes.offset((*out).originalBrushNumber as isize);

        let firstSide = LittleLong((*brush).firstSide);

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
        let shader = R_FindShader(r, (*fogs).shader.as_ptr(), LIGHTMAP_NONE, qtrue);

        (*out).parms = (*shader).fogParms;

        (*out).colorInt = ColorBytes4(
            (*shader).fogParms.color[0] * r.tr.identityLight,
            (*shader).fogParms.color[1] * r.tr.identityLight,
            (*shader).fogParms.color[2] * r.tr.identityLight,
            1.0,
        );

        let d: f32 = if (*shader).fogParms.depthForOpaque < 1.0 { 1.0 } else { (*shader).fogParms.depthForOpaque };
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
                &(*r.bsp.s_worldData.planes.offset(planeNum as isize)).normal,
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
pub(crate) unsafe fn R_LoadLightGrid(r: &mut Renderer, l: *mut lump_t) {
    let mut maxs: vec3_t = [0.0; 3];

    let w = addr_of_mut!(r.bsp.s_worldData);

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

    (*w).lightGridData = ri!(Hunk_Alloc((*l).filelen, h_low)) as *mut byte;
    Com_Memcpy(
        (*w).lightGridData as *mut c_void,
        r.bsp.fileBase.offset((*l).fileofs as isize) as *const c_void,
        (*l).filelen as i64 as usize,
    );

    // deal with overbright bits
    let data = (*w).lightGridData;
    for i in 0..numGridPoints as isize {
        R_ColorShiftLightingBytes(r, data.offset(i * 8), data.offset(i * 8));
        R_ColorShiftLightingBytes(r, data.offset(i * 8 + 3), data.offset(i * 8 + 3));
    }
}

/*
================
R_LoadEntities
================
*/
pub(crate) unsafe fn R_LoadEntities(r: &mut Renderer, l: *mut lump_t) {
    let mut keyname = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut value = [0 as c_char; MAX_TOKEN_CHARS as usize];

    let w = addr_of_mut!(r.bsp.s_worldData);
    (*w).lightGridSize[0] = 64.0;
    (*w).lightGridSize[1] = 64.0;
    (*w).lightGridSize[2] = 128.0;

    let mut p = r.bsp.fileBase.offset((*l).fileofs as isize) as *mut c_char;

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
                R_RemapShader(r, value.as_ptr(), s, cs!("0"));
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
            R_RemapShader(r, value.as_ptr(), s, cs!("0"));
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
pub(crate) unsafe fn R_GetEntityToken(r: &mut Renderer, buffer: *mut c_char, size: c_int) -> qboolean {
    let s = COM_Parse(addr_of_mut!(r.bsp.s_worldData.entityParsePoint));
    Q_strncpyz(buffer, s, size);
    if r.bsp.s_worldData.entityParsePoint.is_null() || *s == 0 {
        r.bsp.s_worldData.entityParsePoint = r.bsp.s_worldData.entityString;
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
pub(crate) unsafe fn RE_LoadWorldMap(r: &mut Renderer, name: *const c_char) {
    let mut buffer: *mut byte = null_mut();

    if r.tr.worldMapLoaded != 0 {
        ri_error!(ERR_DROP, "ERROR: attempted to redundantly load world map\n");
    }

    // set default sun direction to be used if it isn't
    // overridden by a shader
    r.tr.sunDirection[0] = 0.45f32;
    r.tr.sunDirection[1] = 0.3f32;
    r.tr.sunDirection[2] = 0.9f32;

    VectorNormalize(r.tr.sunDirection.as_mut_ptr());

    r.tr.worldMapLoaded = qtrue;

    // load it
    let len = ri!(FS_ReadFile(name, addr_of_mut!(buffer) as *mut *mut c_void));
    if buffer.is_null() {
        ri_error!(ERR_DROP, "RE_LoadWorldMap: %s not found", name);
    }
    r.bsp.fileLen = len;

    // clear tr.world so if the level fails to load, the next
    // try will not look at the partially loaded version
    r.tr.world = null_mut();

    memzero(addr_of_mut!(r.bsp.s_worldData));
    Q_strncpyz(r.bsp.s_worldData.name.as_mut_ptr(), name, size_of::<[c_char; 64]>() as c_int);

    Q_strncpyz(
        r.bsp.s_worldData.baseName.as_mut_ptr(),
        COM_SkipPath(r.bsp.s_worldData.name.as_mut_ptr()),
        size_of::<[c_char; 64]>() as c_int,
    );
    COM_StripExtension(r.bsp.s_worldData.baseName.as_ptr(), r.bsp.s_worldData.baseName.as_mut_ptr());

    let startMarker = ri!(Hunk_Alloc(0, h_low)) as *mut byte;
    r.bsp.c_gridVerts = 0;

    let header = buffer as *mut dheader_t;
    r.bsp.fileBase = header as *mut byte;

    let file = std::slice::from_raw_parts(buffer as *const u8, len.max(0) as usize);
    let version = file.get(..8).map_or(0, |h| int_at(h, offset_of!(dheader_t, version)));
    if version != BSP_VERSION {
        ri!(FS_FreeFile(buffer as *mut c_void));
        ri_error!(
            ERR_DROP,
            "RE_LoadWorldMap: %s has wrong version number (%i should be %i)",
            name,
            version,
            BSP_VERSION
        );
    }
    if let Err(why) = check_world(file) {
        ri!(FS_FreeFile(buffer as *mut c_void));
        ri_error!(ERR_DROP, "RE_LoadWorldMap: %s %s", name, std::ffi::CString::new(why).unwrap().as_ptr());
    }

    // swap all the lumps
    for i in 0..size_of::<dheader_t>() / 4 {
        let p = (header as *mut c_int).add(i);
        *p = LittleLong(*p);
    }

    let lumps = (*header).lumps.as_mut_ptr();
    // load into heap
    R_LoadShaders(r, lumps.add(LUMP_SHADERS as usize));
    R_LoadLightmaps(r, lumps.add(LUMP_LIGHTMAPS as usize));
    R_LoadPlanes(r, lumps.add(LUMP_PLANES as usize));
    R_LoadFogs(r, lumps.add(LUMP_FOGS as usize), lumps.add(LUMP_BRUSHES as usize), lumps.add(LUMP_BRUSHSIDES as usize));
    R_LoadSurfaces(
        r,
        lumps.add(LUMP_SURFACES as usize),
        lumps.add(LUMP_DRAWVERTS as usize),
        lumps.add(LUMP_DRAWINDEXES as usize),
    );
    R_LoadMarksurfaces(r, lumps.add(LUMP_LEAFSURFACES as usize));
    R_LoadNodesAndLeafs(r, lumps.add(LUMP_NODES as usize), lumps.add(LUMP_LEAFS as usize));
    R_LoadSubmodels(r, lumps.add(LUMP_MODELS as usize));
    R_LoadVisibility(r, lumps.add(LUMP_VISIBILITY as usize));
    R_LoadEntities(r, lumps.add(LUMP_ENTITIES as usize));
    R_LoadLightGrid(r, lumps.add(LUMP_LIGHTGRID as usize));

    r.bsp.s_worldData.dataSize = (ri!(Hunk_Alloc(0, h_low)) as *mut byte).offset_from(startMarker) as c_int;

    // only set tr.world now that we know the entire level has loaded properly
    r.tr.world = addr_of_mut!(r.bsp.s_worldData);

    ri!(FS_FreeFile(buffer as *mut c_void));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(d: &mut [u8], at: usize, v: i32) {
        d[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }

    /// A record of `size` bytes with `fields` set.
    fn record(size: usize, fields: &[(usize, i32)]) -> Vec<u8> {
        let mut r = vec![0u8; size];
        fields.iter().for_each(|&(at, v)| put(&mut r, at, v));
        r
    }

    /// A small BSP that check_world accepts: a node over two leafs, a fog
    /// brush, a triangle face in the fog and a 3x3 patch, one cluster of
    /// visibility. Returns it and each lump's offset.
    fn bsp() -> (Vec<u8>, [usize; 17]) {
        let int = |v: &[i32]| v.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<u8>>();
        let surf = size_of::<dsurface_t>();
        let face = record(
            surf,
            &[
                (offset_of!(dsurface_t, surfaceType), MST_PLANAR as i32),
                (offset_of!(dsurface_t, numVerts), 3),
                (offset_of!(dsurface_t, numIndexes), 3),
            ],
        );
        let patch = record(
            surf,
            &[
                (offset_of!(dsurface_t, surfaceType), MST_PATCH as i32),
                (offset_of!(dsurface_t, fogNum), -1),
                (offset_of!(dsurface_t, patchWidth), 3),
                (offset_of!(dsurface_t, patchHeight), 3),
            ],
        );
        let leaf = |cluster, area| {
            record(
                size_of::<dleaf_t>(),
                &[
                    (offset_of!(dleaf_t, cluster), cluster),
                    (offset_of!(dleaf_t, area), area),
                    (offset_of!(dleaf_t, numLeafSurfaces), 1),
                ],
            )
        };
        let mut lumps: [Vec<u8>; 17] = Default::default();
        lumps[LUMP_ENTITIES as usize] = b"{}\0".to_vec();
        lumps[LUMP_SHADERS as usize] = vec![0; size_of::<dshader_t>()];
        lumps[LUMP_PLANES as usize] = vec![0; size_of::<dplane_t>()];
        lumps[LUMP_FOGS as usize] = record(size_of::<dfog_t>(), &[(offset_of!(dfog_t, visibleSide), -1)]);
        lumps[LUMP_BRUSHES as usize] = int(&[0, 6, 0]);
        lumps[LUMP_BRUSHSIDES as usize] = vec![0; 6 * size_of::<dbrushside_t>()];
        lumps[LUMP_SURFACES as usize] = [face, patch].concat();
        lumps[LUMP_DRAWVERTS as usize] = vec![0; 9 * size_of::<drawVert_t>()];
        lumps[LUMP_DRAWINDEXES as usize] = int(&[0, 1, 2]);
        lumps[LUMP_LEAFSURFACES as usize] = int(&[0]);
        lumps[LUMP_NODES as usize] = record(
            size_of::<dnode_t>(),
            &[(offset_of!(dnode_t, children), -1), (offset_of!(dnode_t, children) + 4, -2)],
        );
        lumps[LUMP_LEAFS as usize] = [leaf(0, 0), leaf(-1, -1)].concat();
        lumps[LUMP_MODELS as usize] = record(size_of::<dmodel_t>(), &[(offset_of!(dmodel_t, numSurfaces), 2)]);
        lumps[LUMP_VISIBILITY as usize] = [int(&[1, 1]), vec![1]].concat();

        let mut d = vec![0u8; size_of::<dheader_t>()];
        put(&mut d, offset_of!(dheader_t, version), BSP_VERSION);
        let mut ofs = [0; 17];
        for (n, l) in lumps.iter().enumerate() {
            ofs[n] = d.len();
            let at = offset_of!(dheader_t, lumps) + n * size_of::<lump_t>();
            let (o, len) = (d.len() as i32, l.len() as i32);
            put(&mut d, at, o);
            put(&mut d, at + 4, len);
            d.extend_from_slice(l);
        }
        (d, ofs)
    }

    #[test]
    fn check_world_bounds() {
        let (good, ofs) = bsp();
        assert_eq!(check_world(&good), Ok(()));
        assert!(check_world(&good[..good.len() - 1]).is_err());
        assert!(check_world(&good[..size_of::<dheader_t>() - 1]).is_err());

        let bad = |at: usize, v: i32| {
            let mut d = good.clone();
            put(&mut d, at, v);
            check_world(&d)
        };
        let lump = |n: i32| offset_of!(dheader_t, lumps) + n as usize * size_of::<lump_t>();
        let surf = |n: usize, f: usize| ofs[LUMP_SURFACES as usize] + n * size_of::<dsurface_t>() + f;
        let at = |n: i32, f: usize| ofs[n as usize] + f;
        assert!(bad(lump(LUMP_PLANES) + 4, 5).is_err()); // funny size
        assert!(bad(lump(LUMP_LIGHTGRID), -4).is_ok()); // empty lumps can point anywhere
        assert!(bad(lump(LUMP_NODES), -4).is_err());
        assert!(bad(at(LUMP_NODES, offset_of!(dnode_t, planeNum)), 1).is_err());
        assert!(bad(at(LUMP_NODES, offset_of!(dnode_t, children)), 0).is_err()); // a node its own child
        assert!(bad(at(LUMP_NODES, offset_of!(dnode_t, children)), -3).is_err());
        assert!(bad(at(LUMP_LEAFS, offset_of!(dleaf_t, cluster)), 1).is_err()); // past the visibility
        assert!(bad(at(LUMP_LEAFS, offset_of!(dleaf_t, area)), 256).is_err()); // past the areamask
        assert!(bad(at(LUMP_LEAFS, offset_of!(dleaf_t, area)), -2).is_err());
        assert!(bad(at(LUMP_LEAFS, offset_of!(dleaf_t, numLeafSurfaces)), 2).is_err());
        assert!(bad(at(LUMP_LEAFSURFACES, 0), 2).is_err());
        assert!(bad(at(LUMP_MODELS, offset_of!(dmodel_t, numSurfaces)), 3).is_err());
        assert!(bad(lump(LUMP_MODELS) + 4, 0).is_err()); // no world model
        assert!(bad(at(LUMP_BRUSHSIDES, offset_of!(dbrushside_t, planeNum)), 1).is_err());
        assert!(bad(at(LUMP_FOGS, offset_of!(dfog_t, brushNum)), 1).is_err());
        assert!(bad(at(LUMP_FOGS, offset_of!(dfog_t, visibleSide)), 6).is_err());
        assert!(bad(at(LUMP_FOGS, offset_of!(dfog_t, visibleSide)), 5).is_ok());
        assert!(bad(at(LUMP_BRUSHES, 0), 1).is_err()); // a fog brush's sides past the lump
        assert!(bad(surf(0, offset_of!(dsurface_t, fogNum)), 1).is_err());
        assert!(bad(surf(0, offset_of!(dsurface_t, shaderNum)), 1).is_err());
        assert!(bad(surf(0, offset_of!(dsurface_t, firstVert)), 7).is_err());
        assert!(bad(surf(0, offset_of!(dsurface_t, firstIndex)), 1).is_err());
        assert!(bad(at(LUMP_DRAWINDEXES, 8), 3).is_err()); // past the face's points
        assert!(bad(surf(1, offset_of!(dsurface_t, patchWidth)), MAX_PATCH_SIZE + 1).is_err());
        assert!(bad(surf(1, offset_of!(dsurface_t, firstVert)), 1).is_err());
        assert!(bad(at(LUMP_VISIBILITY, 0), 9).is_err()); // more clusters than bits
        assert!(bad(at(LUMP_VISIBILITY, 4), 2).is_err()); // rows past the lump
    }
}
