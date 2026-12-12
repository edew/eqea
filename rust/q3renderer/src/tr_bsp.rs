//! tr_bsp.c: loads and prepares a map file for scene rendering.
//!
//! A single entry point: `RE_LoadWorldMap( const char *name )`. The map is
//! parsed into a [`world_t`] that owns its arrays; `tr.world` is set once
//! the whole level has loaded.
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
//!   the map instead. In r_vertexLight mode the C counts the lightmaps but
//!   makes none (NULL images); `tr.lightmaps` has that many entries of image 0.
//! - R_ColorShiftLightingBytes: a negative shift (r_mapOverBrightBits below
//!   tr.overbrightBits) is undefined in C; x86 masks the count to 5 bits,
//!   and so does the port (`wrapping_shl`).
//! - R_LoadVisibility: a visibility lump shorter than 8 bytes asks the hunk
//!   for a negative size; the port drops the map.
//! - R_LoadEntities: `strcpy` of the entity lump runs past the lump (and
//!   past the hunk block it copies into) when the lump has no terminating
//!   0; the port copies at most `filelen` bytes and terminates. The
//!   worldspawn is parsed from that copy. The `gridsize` key is read as
//!   sscanf's `%f %f %f` does for plain decimal numbers (not inf, nan or
//!   hex floats).
//! - R_LoadSubmodels: when R_AllocModel fails (MAX_MOD_KNOWN models) the C
//!   writes through NULL (the assert is compiled out); the port drops the
//!   map.
//! - R_StitchPatches: the two loops that walk an edge backwards insert the
//!   lod error `widthLodError[k+1]` / `heightLodError[k+1]` with k starting
//!   at the last column/row, one float past the malloc'd table (heap
//!   garbage in the C). The port uses 0 for that one past-the-end read.
//! - R_TryStitchingPatch keeps its first grid's pointer across stitches,
//!   and a grid can stitch to itself, which frees it; the port looks the
//!   grid up again.
//!
//! Found in the C (kept, defined behaviour):
//! - R_MovePatchSurfacesToHunk copies `grid->heightLodError` onto itself,
//!   so the moved copy's heightLodError stays all zero.
//! - RE_LoadWorldMap passes `sizeof(s_worldData.name)` as the size of
//!   baseName (the same size).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_cmds::R_SyncRenderThread;
use crate::tr_curve::{R_GridInsertColumn, R_GridInsertRow, R_SubdividePatchToGrid};
use crate::tr_image::R_CreateImage;
use crate::tr_init::{r_fullbright, r_lightmap, r_mapOverBrightBits, r_singleShader, r_vertexLight};
use std::mem::offset_of;

use crate::tr_model::R_AllocModel;
use crate::tr_shader::{R_FindShader, R_RemapShader};
use q3shared::q_math::{vec3_origin, AddPointToBounds, ClearBounds, ColorBytes4, SetPlaneSignbits, VectorNormalize};
use q3shared::q_shared::{
    COM_Parse, COM_ParseExt, COM_SkipPath, COM_StripExtension_in_place, Q_strncmp, Q_strncpyz, Q_stricmp,
};

/// tr_bsp.c's file statics: what the loader keeps between maps (nothing:
/// the world is built in RE_LoadWorldMap and handed to `tr.world`).
pub struct BspLoad;

impl BspLoad {
    pub(crate) const fn new() -> Self {
        BspLoad
    }
}

const LIGHTMAP_SIZE: usize = 128;

/// The little-endian int at `at` in `d`.
fn int_at(d: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(d[at..at + 4].try_into().unwrap())
}

/// The little-endian float at `at` in `d`.
fn float_at(d: &[u8], at: usize) -> f32 {
    f32::from_le_bytes(d[at..at + 4].try_into().unwrap())
}

/// The three little-endian floats at `at` in `d`.
fn vec3_at(d: &[u8], at: usize) -> vec3_t {
    [float_at(d, at), float_at(d, at + 4), float_at(d, at + 8)]
}

const BAD: &str = "has a lump past the end of the file or of a funny size";

/// Lump `n` of the file: its bytes (empty for a lump of length 0, wherever
/// it points), or why it is not inside the file.
fn lump_bytes(file: &[u8], n: i32) -> Result<&[u8], &'static str> {
    let at = offset_of!(dheader_t, lumps) + n as usize * size_of::<lump_t>();
    let (ofs, len) = (int_at(file, at), int_at(file, at + 4));
    if len == 0 {
        return Ok(&file[..0]);
    }
    let ofs = usize::try_from(ofs).ok();
    let len = usize::try_from(len).ok();
    let r = ofs.zip(len).and_then(|(o, l)| Some(o..o.checked_add(l)?)).filter(|r| r.end <= file.len());
    r.map(|r| &file[r]).ok_or(BAD)
}

/// [`lump_bytes`] of a file check_world has passed
fn lump_of(file: &[u8], n: i32) -> &[u8] {
    lump_bytes(file, n).unwrap_or(&[])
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
    const RANGE: &str = "has an index out of range";
    if file.len() < size_of::<dheader_t>() {
        return Err(BAD);
    }
    let bytes = |n: i32| lump_bytes(file, n);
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
fn PlaneTypeForNormal(x: &[f32]) -> c_int {
    if x[0] as f64 == 1.0 {
        PLANE_X
    } else if x[1] as f64 == 1.0 {
        PLANE_Y
    } else if x[2] as f64 == 1.0 {
        PLANE_Z
    } else {
        PLANE_NON_AXIAL
    }
}

/// A dsurface_t record
fn dsurface_at(d: &[u8]) -> dsurface_t {
    let i = |o: usize| int_at(d, o);
    dsurface_t {
        shaderNum: i(offset_of!(dsurface_t, shaderNum)),
        fogNum: i(offset_of!(dsurface_t, fogNum)),
        surfaceType: i(offset_of!(dsurface_t, surfaceType)),
        firstVert: i(offset_of!(dsurface_t, firstVert)),
        numVerts: i(offset_of!(dsurface_t, numVerts)),
        firstIndex: i(offset_of!(dsurface_t, firstIndex)),
        numIndexes: i(offset_of!(dsurface_t, numIndexes)),
        lightmapNum: i(offset_of!(dsurface_t, lightmapNum)),
        lightmapX: i(offset_of!(dsurface_t, lightmapX)),
        lightmapY: i(offset_of!(dsurface_t, lightmapY)),
        lightmapWidth: i(offset_of!(dsurface_t, lightmapWidth)),
        lightmapHeight: i(offset_of!(dsurface_t, lightmapHeight)),
        lightmapOrigin: vec3_at(d, offset_of!(dsurface_t, lightmapOrigin)),
        lightmapVecs: std::array::from_fn(|n| vec3_at(d, offset_of!(dsurface_t, lightmapVecs) + n * 12)),
        patchWidth: i(offset_of!(dsurface_t, patchWidth)),
        patchHeight: i(offset_of!(dsurface_t, patchHeight)),
    }
}

/// A drawVert_t record
fn drawvert_at(d: &[u8]) -> drawVert_t {
    let c = offset_of!(drawVert_t, color);
    drawVert_t {
        xyz: vec3_at(d, offset_of!(drawVert_t, xyz)),
        st: [float_at(d, offset_of!(drawVert_t, st)), float_at(d, offset_of!(drawVert_t, st) + 4)],
        lightmap: [float_at(d, offset_of!(drawVert_t, lightmap)), float_at(d, offset_of!(drawVert_t, lightmap) + 4)],
        normal: vec3_at(d, offset_of!(drawVert_t, normal)),
        color: [d[c], d[c + 1], d[c + 2], d[c + 3]],
    }
}

//===============================================================================

fn HSVtoRGB(mut h: f32, s: f32, v: f32) -> vec3_t {
    h *= 5.0;

    let i = c_dtoi((h as f64).floor());
    let f = h - i as f32;

    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));

    match i {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        5 => [v, p, q],
        _ => [0.0; 3],
    }
}

/*
===============
R_ColorShiftLightingBytes

(the red, green and blue shifted; the alpha as it is)
===============
*/
fn R_ColorShiftLightingBytes(r: &Renderer, in_: [byte; 4]) -> [byte; 4] {
    // shift the color data based on overbright range
    let shift = r_mapOverBrightBits.get().integer().wrapping_sub(r.tr.overbrightBits);

    // shift the data based on overbright range
    let mut red = (in_[0] as c_int).wrapping_shl(shift as u32);
    let mut g = (in_[1] as c_int).wrapping_shl(shift as u32);
    let mut b = (in_[2] as c_int).wrapping_shl(shift as u32);

    // normalize by color instead of saturating to white
    if (red | g | b) > 255 {
        let mut max = if red > g { red } else { g };
        max = if max > b { max } else { b };
        red = red.wrapping_mul(255) / max;
        g = g.wrapping_mul(255) / max;
        b = b.wrapping_mul(255) / max;
    }

    [red as byte, g as byte, b as byte, in_[3]]
}

/*
===============
R_LoadLightmaps

===============
*/
fn R_LoadLightmaps(r: &mut Renderer, w: &world_t, file: &[u8]) {
    let mut maxIntensity: f32 = 0.0;
    let mut image = vec![0 as byte; LIGHTMAP_SIZE * LIGHTMAP_SIZE * 4];
    let mut buf_p = vec![0 as byte; LIGHTMAP_SIZE * LIGHTMAP_SIZE * 3];

    let l = lump_of(file, LUMP_LIGHTMAPS);
    let len = l.len() as c_int;
    if len == 0 {
        return;
    }
    let fileofs = int_at(file, offset_of!(dheader_t, lumps) + LUMP_LIGHTMAPS as usize * size_of::<lump_t>()) as usize;

    // we are about to upload textures
    R_SyncRenderThread(r);

    // create all the lightmaps
    let mut numLightmaps = len / (LIGHTMAP_SIZE * LIGHTMAP_SIZE * 3) as c_int;
    if numLightmaps == 1 {
        //FIXME: HACK: maps with only one lightmap turn up fullbright for some reason.
        //this avoids this, but isn't the correct solution.
        numLightmaps += 1;
    }
    r.tr.lightmaps = vec![0; numLightmaps as usize];

    // if we are in r_vertexLight mode, we don't need the lightmaps at all
    if r_vertexLight.get().integer() != 0 {
        return;
    }

    let mut i: c_int = 0;
    while i < numLightmaps {
        if i >= MAX_LIGHTMAPS {
            ri_error!(ERR_DROP, "LoadMap: more than %i lightmaps in %s", MAX_LIGHTMAPS, w.name.as_ptr());
        }
        // expand the 24 bit on-disk to 32 bit
        // (a lightmap that reaches past the end of the file is read as 0 past it)
        let start = fileofs + i as usize * (LIGHTMAP_SIZE * LIGHTMAP_SIZE * 3);
        let avail = file.len().saturating_sub(start).min(buf_p.len());
        buf_p.fill(0);
        buf_p[..avail].copy_from_slice(&file[start..start + avail]);

        if r_lightmap.get().integer() == 2 {
            // color code by intensity as development tool	(FIXME: check range)
            for j in 0..LIGHTMAP_SIZE * LIGHTMAP_SIZE {
                let red = buf_p[j * 3] as f32;
                let g = buf_p[j * 3 + 1] as f32;
                let b = buf_p[j * 3 + 2] as f32;
                let mut intensity: f32;

                intensity = 0.33f32 * red + 0.685f32 * g + 0.063f32 * b;

                if intensity > 255.0 {
                    intensity = 1.0f32;
                } else {
                    intensity /= 255.0f32;
                }

                if intensity > maxIntensity {
                    maxIntensity = intensity;
                }

                let out = HSVtoRGB(intensity, 1.00, 0.50);

                image[j * 4] = c_ftoi(out[0] * 255.0) as byte;
                image[j * 4 + 1] = c_ftoi(out[1] * 255.0) as byte;
                image[j * 4 + 2] = c_ftoi(out[2] * 255.0) as byte;
                image[j * 4 + 3] = 255;
            }
        } else {
            for j in 0..LIGHTMAP_SIZE * LIGHTMAP_SIZE {
                let c = R_ColorShiftLightingBytes(r, [buf_p[j * 3], buf_p[j * 3 + 1], buf_p[j * 3 + 2], 0]);
                image[j * 4..j * 4 + 3].copy_from_slice(&c[..3]);
                image[j * 4 + 3] = 255;
            }
        }
        r.tr.lightmaps[i as usize] = R_CreateImage(
            r,
            &va!(c"*lightmap%d", i),
            &image,
            LIGHTMAP_SIZE as c_int,
            LIGHTMAP_SIZE as c_int,
            qfalse,
            qfalse,
            GL_CLAMP as c_int,
        );
        i += 1;
    }

    if r_lightmap.get().integer() == 2 {
        ri_printf!(PRINT_ALL, "Brightest lightmap value: %d\n", c_ftoi(maxIntensity * 255.0));
    }
}

/*
=================
R_LoadVisibility
=================
*/
fn R_LoadVisibility(w: &mut world_t, l: &[u8]) {
    let len = w.numClusters.wrapping_add(63) & !63;
    w.novis = vec![0xff; len.max(0) as usize];

    if l.is_empty() {
        return;
    }

    w.numClusters = int_at(l, 0);
    w.clusterBytes = int_at(l, 4);

    // the C would share CM_Load's copy through RE_SetWorldVisData, which
    // nothing calls
    w.visData = l[8..].to_vec();
    w.vis = true;
}

//===============================================================================

/*
===============
ShaderForShaderNum
===============
*/
fn ShaderForShaderNum(r: &mut Renderer, w: &world_t, shaderNum: c_int, mut lightmapNum: c_int) -> ShaderId {
    let Some(dsh) = w.shaders.get(shaderNum as usize) else {
        ri_error!(ERR_DROP, "ShaderForShaderNum: bad num %i", shaderNum);
    };

    if r_vertexLight.get().integer() != 0 {
        lightmapNum = LIGHTMAP_BY_VERTEX;
    }

    if r_fullbright.get().integer() != 0 {
        lightmapNum = LIGHTMAP_WHITEIMAGE;
    }

    let shader = R_FindShader(r, &c_str(&dsh.shader), lightmapNum, qtrue);

    // if the shader had errors, just use default shader
    if r.tr.shaders[shader].defaultShader != 0 {
        return r.tr.defaultShader;
    }

    shader
}

/// ShaderForShaderNum, and r_singleShader's default shader for all but sky
fn SurfaceShader(r: &mut Renderer, w: &world_t, shaderNum: c_int, lightmapNum: c_int) -> ShaderId {
    let shader = ShaderForShaderNum(r, w, shaderNum, lightmapNum);
    if r_singleShader.get().integer() != 0 && r.tr.shaders[shader].isSky == 0 {
        return r.tr.defaultShader;
    }
    shader
}

/*
===============
ParseFace
===============
*/
fn ParseFace(r: &mut Renderer, w: &world_t, ds: &dsurface_t, verts: &[u8], indexes: &[u8]) -> msurface_t {
    let mut surf = msurface_t::default();
    let lightmapNum = ds.lightmapNum;

    // get fog volume
    surf.fogIndex = ds.fogNum.wrapping_add(1);

    // get shader value
    surf.shader = SurfaceShader(r, w, ds.shaderNum, lightmapNum);

    let mut numPoints = ds.numVerts;
    if numPoints > MAX_FACE_POINTS {
        ri_printf!(PRINT_WARNING, "WARNING: MAX_FACE_POINTS exceeded: %i\n", numPoints);
        numPoints = MAX_FACE_POINTS;
        surf.shader = r.tr.defaultShader;
    }

    let numIndexes = ds.numIndexes;

    // create the srfSurfaceFace_t
    let mut cv = srfSurfaceFace_t::default();

    let verts = &verts[ds.firstVert as usize * size_of::<drawVert_t>()..];
    for i in 0..numPoints as usize {
        let v = drawvert_at(&verts[i * size_of::<drawVert_t>()..]);
        let mut p = [0f32; 8];
        for j in 0..3 {
            p[j] = v.xyz[j];
        }
        for j in 0..2 {
            p[3 + j] = v.st[j];
            p[5 + j] = v.lightmap[j];
        }
        let c = R_ColorShiftLightingBytes(r, v.color);
        p[7] = f32::from_bits(u32::from_ne_bytes(c));
        cv.points.push(p);
    }

    let indexes = &indexes[ds.firstIndex as usize * 4..];
    cv.indices = (0..numIndexes as usize).map(|i| int_at(indexes, i * 4)).collect();

    // take the plane information from the lightmap vector
    for i in 0..3 {
        cv.plane.normal[i] = ds.lightmapVecs[2][i];
    }
    // (a face without points takes the first float after its header in the C)
    let p0 = cv.points.first().copied().unwrap_or([0.0; 8]);
    cv.plane.dist = DotProduct(&p0, &cv.plane.normal);
    SetPlaneSignbits(&mut cv.plane);
    cv.plane.type_ = PlaneTypeForNormal(&cv.plane.normal) as byte;

    surf.data = SurfData::Face(cv);
    surf
}

/*
===============
ParseMesh
===============
*/
fn ParseMesh(r: &mut Renderer, w: &world_t, ds: &dsurface_t, verts: &[u8]) -> msurface_t {
    let mut surf = msurface_t::default();
    let mut bounds: [vec3_t; 2] = [[0.0; 3]; 2];
    let mut tmpVec: vec3_t = [0.0; 3];

    let lightmapNum = ds.lightmapNum;

    // get fog volume
    surf.fogIndex = ds.fogNum.wrapping_add(1);

    // get shader value
    surf.shader = SurfaceShader(r, w, ds.shaderNum, lightmapNum);

    // we may have a nodraw surface, because they might still need to
    // be around for movement clipping
    if w.shaders[ds.shaderNum as usize].surfaceFlags & SURF_NODRAW != 0 {
        surf.data = SurfData::Skip;
        return surf;
    }

    let width = ds.patchWidth;
    let height = ds.patchHeight;

    let verts = &verts[ds.firstVert as usize * size_of::<drawVert_t>()..];
    let numPoints = width.wrapping_mul(height);
    let mut points = Vec::with_capacity(numPoints as usize);
    for i in 0..numPoints as usize {
        let mut p = drawvert_at(&verts[i * size_of::<drawVert_t>()..]);
        p.color = R_ColorShiftLightingBytes(r, p.color);
        points.push(p);
    }

    // pre-tesseleate
    let mut grid = R_SubdividePatchToGrid(r, width, height, &points);

    // copy the level of detail origin, which is the center
    // of the group of all curves that must subdivide the same
    // to avoid cracking
    for i in 0..3 {
        bounds[0][i] = ds.lightmapVecs[0][i];
        bounds[1][i] = ds.lightmapVecs[1][i];
    }
    let (b0, b1) = (bounds[0], bounds[1]);
    VectorAdd(&b0, &b1, &mut bounds[1]);
    VectorScale(&bounds[1], 0.5f32, &mut grid.lodOrigin);
    VectorSubtract(&bounds[0], &grid.lodOrigin, &mut tmpVec);
    grid.lodRadius = VectorLength(&tmpVec);

    surf.data = SurfData::Grid(grid);
    surf
}

/*
===============
ParseTriSurf
===============
*/
fn ParseTriSurf(r: &mut Renderer, w: &world_t, ds: &dsurface_t, verts: &[u8], indexes: &[u8]) -> msurface_t {
    let mut surf = msurface_t::default();

    // get fog volume
    surf.fogIndex = ds.fogNum.wrapping_add(1);

    // get shader
    surf.shader = SurfaceShader(r, w, ds.shaderNum, LIGHTMAP_BY_VERTEX);

    let numVerts = ds.numVerts;
    let numIndexes = ds.numIndexes;

    let mut tri = srfTriangles_t::default();

    // copy vertexes
    let [mins, maxs] = &mut tri.bounds;
    ClearBounds(mins, maxs);
    let verts = &verts[ds.firstVert as usize * size_of::<drawVert_t>()..];
    for i in 0..numVerts as usize {
        let v = drawvert_at(&verts[i * size_of::<drawVert_t>()..]);
        let mut t = drawVert_t::default();
        for j in 0..3 {
            t.xyz[j] = v.xyz[j];
            t.normal[j] = v.normal[j];
        }
        AddPointToBounds(&t.xyz, mins, maxs);
        for j in 0..2 {
            t.st[j] = v.st[j];
            t.lightmap[j] = v.lightmap[j];
        }

        t.color = R_ColorShiftLightingBytes(r, v.color);
        tri.verts.push(t);
    }

    // copy indexes
    let indexes = &indexes[ds.firstIndex as usize * 4..];
    for i in 0..numIndexes as usize {
        let x = int_at(indexes, i * 4);
        tri.indexes.push(x);
        if x < 0 || x >= numVerts {
            ri_error!(ERR_DROP, "Bad index in triangle surface");
        }
    }

    surf.data = SurfData::Triangles(tri);
    surf
}

/*
===============
ParseFlare
===============
*/
fn ParseFlare(r: &mut Renderer, w: &world_t, ds: &dsurface_t) -> msurface_t {
    let mut surf = msurface_t::default();

    // get fog volume (none for a fog past the map's fogs; see the module doc)
    surf.fogIndex = ds.fogNum.wrapping_add(1);
    if !(0..w.fogs.len() as c_int).contains(&surf.fogIndex) {
        surf.fogIndex = 0;
    }

    // get shader
    surf.shader = SurfaceShader(r, w, ds.shaderNum, LIGHTMAP_BY_VERTEX);

    let mut flare = srfFlare_t::default();
    for i in 0..3 {
        flare.origin[i] = ds.lightmapOrigin[i];
        flare.color[i] = ds.lightmapVecs[0][i];
        flare.normal[i] = ds.lightmapVecs[2][i];
    }
    surf.data = SurfData::Flare(flare);
    surf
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
fn far(v1: &vec3_t, v2: &vec3_t) -> bool {
    far1(v1[0], v2[0]) || far1(v1[1], v2[1]) || far1(v1[2], v2[2])
}

/// `fabs(v1[0] - v2[0]) < .01 && fabs(v1[1] - v2[1]) < .01 && fabs(v1[2] - v2[2]) < .01`
#[inline]
fn near(v1: &vec3_t, v2: &vec3_t) -> bool {
    near01(v1[0], v2[0]) && near01(v1[1], v2[1]) && near01(v1[2], v2[2])
}

/// `grid->verts[i].xyz`
#[inline]
fn gxyz(grid: &srfGridMesh_t, i: c_int) -> &vec3_t {
    &grid.verts[i as usize].xyz
}

/// the grid of surface `i` (the caller has seen it is one)
fn grid_at(w: &world_t, i: usize) -> &srfGridMesh_t {
    match &w.surfaces[i].data {
        SurfData::Grid(g) => g,
        _ => unreachable!("surface {i} is not a grid"),
    }
}

/// whether surface `i` is a grid
fn is_grid(w: &world_t, i: usize) -> bool {
    matches!(w.surfaces[i].data, SurfData::Grid(_))
}

/// grids in the same LOD group have the exact same lod radius and origin
fn same_lod_group(g1: &srfGridMesh_t, g2: &srfGridMesh_t) -> bool {
    !(g1.lodRadius != g2.lodRadius
        || g1.lodOrigin[0] != g2.lodOrigin[0]
        || g1.lodOrigin[1] != g2.lodOrigin[1]
        || g1.lodOrigin[2] != g2.lodOrigin[2])
}

/*
=================
R_MergedWidthPoints

returns true if there are grid points merged on a width edge
=================
*/
fn R_MergedWidthPoints(grid: &srfGridMesh_t, offset: c_int) -> bool {
    let mut i = 1;
    while i < grid.width - 1 {
        let mut j = i + 1;
        while j < grid.width - 1 {
            if !far(gxyz(grid, i + offset), gxyz(grid, j + offset)) {
                return true;
            }
            j += 1;
        }
        i += 1;
    }
    false
}

/*
=================
R_MergedHeightPoints

returns true if there are grid points merged on a height edge
=================
*/
fn R_MergedHeightPoints(grid: &srfGridMesh_t, offset: c_int) -> bool {
    let mut i = 1;
    while i < grid.height - 1 {
        let mut j = i + 1;
        while j < grid.height - 1 {
            if !far(gxyz(grid, grid.width * i + offset), gxyz(grid, grid.width * j + offset)) {
                return true;
            }
            j += 1;
        }
        i += 1;
    }
    false
}

/// two different elements of `s`, the second mutable
fn pair_mut(s: &mut [msurface_t], a: usize, b: usize) -> (&msurface_t, &mut msurface_t) {
    if a < b {
        let (lo, hi) = s.split_at_mut(b);
        (&lo[a], &mut hi[0])
    } else {
        let (lo, hi) = s.split_at_mut(a);
        (&hi[0], &mut lo[b])
    }
}

/*
=================
R_FixSharedVertexLodError_r

NOTE: never sync LoD through grid edges with merged points!

FIXME: write generalized version that also avoids cracks between a patch and one that meets half way?
=================
*/
fn R_FixSharedVertexLodError_r(w: &mut world_t, start: usize, grid1num: usize) {
    let mut j = start;
    while j < w.surfaces.len() {
        let jj = j;
        j += 1;
        //
        // (grid1 has lodFixed 2, which skips it as grid2)
        if jj == grid1num {
            continue;
        }
        let (s1, s2) = pair_mut(&mut w.surfaces, grid1num, jj);
        let SurfData::Grid(grid1) = &s1.data else { continue };
        // if this surface is not a grid
        let SurfData::Grid(grid2) = &mut s2.data else { continue };
        // if the LOD errors are already fixed for this patch
        if grid2.lodFixed == 2 {
            continue;
        }
        // grids in the same LOD group should have the exact same lod radius
        // and the exact same lod origin
        if !same_lod_group(grid1, grid2) {
            continue;
        }
        //
        let mut touch = qfalse;
        for n in 0..2 {
            //
            let offset1 = if n != 0 { (grid1.height - 1) * grid1.width } else { 0 };
            if R_MergedWidthPoints(grid1, offset1) {
                continue;
            }
            let mut k = 1;
            while k < grid1.width - 1 {
                for m in 0..2 {
                    let offset2 = if m != 0 { (grid2.height - 1) * grid2.width } else { 0 };
                    if R_MergedWidthPoints(grid2, offset2) {
                        continue;
                    }
                    let mut l = 1;
                    while l < grid2.width - 1 {
                        //
                        if !far(gxyz(grid1, k + offset1), gxyz(grid2, l + offset2)) {
                            // ok the points are equal and should have the same lod error
                            grid2.widthLodError[l as usize] = grid1.widthLodError[k as usize];
                            touch = qtrue;
                        }
                        l += 1;
                    }
                }
                for m in 0..2 {
                    let offset2 = if m != 0 { grid2.width - 1 } else { 0 };
                    if R_MergedHeightPoints(grid2, offset2) {
                        continue;
                    }
                    let mut l = 1;
                    while l < grid2.height - 1 {
                        //
                        if !far(gxyz(grid1, k + offset1), gxyz(grid2, grid2.width * l + offset2)) {
                            // ok the points are equal and should have the same lod error
                            grid2.heightLodError[l as usize] = grid1.widthLodError[k as usize];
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
            let offset1 = if n != 0 { grid1.width - 1 } else { 0 };
            if R_MergedHeightPoints(grid1, offset1) {
                continue;
            }
            let mut k = 1;
            while k < grid1.height - 1 {
                for m in 0..2 {
                    let offset2 = if m != 0 { (grid2.height - 1) * grid2.width } else { 0 };
                    if R_MergedWidthPoints(grid2, offset2) {
                        continue;
                    }
                    let mut l = 1;
                    while l < grid2.width - 1 {
                        //
                        if !far(gxyz(grid1, grid1.width * k + offset1), gxyz(grid2, l + offset2)) {
                            // ok the points are equal and should have the same lod error
                            grid2.widthLodError[l as usize] = grid1.heightLodError[k as usize];
                            touch = qtrue;
                        }
                        l += 1;
                    }
                }
                for m in 0..2 {
                    let offset2 = if m != 0 { grid2.width - 1 } else { 0 };
                    if R_MergedHeightPoints(grid2, offset2) {
                        continue;
                    }
                    let mut l = 1;
                    while l < grid2.height - 1 {
                        //
                        if !far(gxyz(grid1, grid1.width * k + offset1), gxyz(grid2, grid2.width * l + offset2)) {
                            // ok the points are equal and should have the same lod error
                            grid2.heightLodError[l as usize] = grid1.heightLodError[k as usize];
                            touch = qtrue;
                        }
                        l += 1;
                    }
                }
                k += 1;
            }
        }
        if touch != 0 {
            grid2.lodFixed = 2;
            R_FixSharedVertexLodError_r(w, start, jj);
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
fn R_FixSharedVertexLodError(w: &mut world_t) {
    let mut i = 0;
    while i < w.surfaces.len() {
        let SurfData::Grid(grid1) = &mut w.surfaces[i].data else {
            // if this surface is not a grid
            i += 1;
            continue;
        };
        //
        if grid1.lodFixed != 0 {
            i += 1;
            continue;
        }
        //
        grid1.lodFixed = 2;
        // recursively fix other patches in the same LOD group
        R_FixSharedVertexLodError_r(w, i + 1, i);
        i += 1;
    }
}

/// `grid1->widthLodError[k+1]` / `heightLodError[k+1]`, 0 for the one
/// read past the end of the table the C makes (see the module doc)
#[inline]
fn lod_error_at(table: &[f32], index: c_int) -> f32 {
    table.get(index as usize).copied().unwrap_or(0.0)
}

/// One of R_StitchPatches' four passes over an edge of grid1: along its
/// width edges (`height_edge` false) or height edges, walking forwards
/// (`reverse` false: points k, k+2, inserting k+1) or backwards (k, k-2,
/// inserting k-1). Each pass tries to insert a column into grid2, then a
/// row, exactly as the C's four copies of the code do. Returns true
/// (having replaced grid2 in the world) when it stitched.
fn stitch_pass(r: &mut Renderer, w: &mut world_t, grid1num: usize, grid2num: usize, height_edge: bool, reverse: bool) -> bool {
    let grid1 = grid_at(w, grid1num);
    let grid2 = grid_at(w, grid2num);
    let mut stitched: Option<srfGridMesh_t> = None;
    'passes: for n in 0..2 {
        //
        let offset1;
        if !height_edge {
            offset1 = if n != 0 { (grid1.height - 1) * grid1.width } else { 0 };
            if R_MergedWidthPoints(grid1, offset1) {
                continue;
            }
        } else {
            offset1 = if n != 0 { grid1.width - 1 } else { 0 };
            if R_MergedHeightPoints(grid1, offset1) {
                continue;
            }
        }
        // grid1's point e along this edge
        let p1 = |e: c_int| -> &vec3_t {
            if !height_edge {
                gxyz(grid1, e + offset1)
            } else {
                gxyz(grid1, grid1.width * e + offset1)
            }
        };
        let edge_len = if !height_edge { grid1.width } else { grid1.height };
        let lodTable = if !height_edge { &grid1.widthLodError } else { &grid1.heightLodError };
        let step: c_int = if reverse { -2 } else { 2 };
        let half: c_int = if reverse { -1 } else { 1 };
        let mut k = if reverse { edge_len - 1 } else { 0 };
        loop {
            let more = if reverse { k > 1 } else { k < edge_len - 2 };
            if !more {
                break;
            }
            for m in 0..2 {
                if grid2.width >= MAX_GRID_SIZE {
                    break;
                }
                let offset2 = if m != 0 { (grid2.height - 1) * grid2.width } else { 0 };
                let mut l = 0;
                while l < grid2.width - 1 {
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
                    let row = if m != 0 { grid2.height - 1 } else { 0 };
                    let point = *p1(k + half);
                    stitched = R_GridInsertColumn(r, grid2, l + 1, row, &point, lod_error_at(lodTable, k + 1));
                    break 'passes;
                }
            }
            for m in 0..2 {
                if grid2.height >= MAX_GRID_SIZE {
                    break;
                }
                let offset2 = if m != 0 { grid2.width - 1 } else { 0 };
                let mut l = 0;
                while l < grid2.height - 1 {
                    //
                    let mut v1 = p1(k);
                    let mut v2 = gxyz(grid2, grid2.width * l + offset2);
                    if far(v1, v2) {
                        l += 1;
                        continue;
                    }

                    v1 = p1(k + step);
                    v2 = gxyz(grid2, grid2.width * (l + 1) + offset2);
                    if far(v1, v2) {
                        l += 1;
                        continue;
                    }
                    //
                    v1 = gxyz(grid2, grid2.width * l + offset2);
                    v2 = gxyz(grid2, grid2.width * (l + 1) + offset2);
                    if near(v1, v2) {
                        l += 1;
                        continue;
                    }
                    //
                    //ri.Printf( PRINT_ALL, "found highest LoD crack between two patches\n" );
                    // insert row into grid2 right after after row l
                    let column = if m != 0 { grid2.width - 1 } else { 0 };
                    let point = *p1(k + half);
                    // (R_GridInsertRow cannot fail here: the height was checked)
                    stitched = R_GridInsertRow(r, grid2, l + 1, column, &point, lod_error_at(lodTable, k + 1));
                    break 'passes;
                }
            }
            k += step;
        }
    }
    let Some(mut g) = stitched else { return false };
    g.lodStitched = qfalse as c_int;
    w.surfaces[grid2num].data = SurfData::Grid(g);
    true
}

/*
===============
R_StitchPatches
===============
*/
fn R_StitchPatches(r: &mut Renderer, w: &mut world_t, grid1num: usize, grid2num: usize) -> bool {
    // the width edges walked forwards, the height edges forwards, the width
    // edges backwards, the height edges backwards
    for (height_edge, reverse) in [(false, false), (true, false), (false, true), (true, true)] {
        if stitch_pass(r, w, grid1num, grid2num, height_edge, reverse) {
            return true;
        }
    }
    false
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
fn R_TryStitchingPatch(r: &mut Renderer, w: &mut world_t, grid1num: usize) -> c_int {
    let mut numstitches: c_int = 0;
    let mut j = 0;
    while j < w.surfaces.len() {
        let jj = j;
        j += 1;
        //
        // if this surface is not a grid
        if !is_grid(w, jj) {
            continue;
        }
        // grids in the same LOD group should have the exact same lod radius and origin
        if !same_lod_group(grid_at(w, grid1num), grid_at(w, jj)) {
            continue;
        }
        //
        while R_StitchPatches(r, w, grid1num, jj) {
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
fn R_StitchAllPatches(r: &mut Renderer, w: &mut world_t) {
    let mut stitched: qboolean;
    let mut numstitches: c_int = 0;
    loop {
        stitched = qfalse;
        let mut i = 0;
        while i < w.surfaces.len() {
            let ii = i;
            i += 1;
            //
            // if this surface is not a grid
            let SurfData::Grid(grid1) = &mut w.surfaces[ii].data else { continue };
            //
            if grid1.lodStitched != 0 {
                continue;
            }
            //
            grid1.lodStitched = qtrue as c_int;
            stitched = qtrue;
            //
            numstitches = numstitches.wrapping_add(R_TryStitchingPatch(r, w, ii));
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

The C copies each grid onto the hunk, and its heightLodError from itself
onto itself (see the module doc): the copy's table is all zero.
===============
*/
fn R_MovePatchSurfacesToHunk(w: &mut world_t) {
    for s in w.surfaces.iter_mut() {
        // if this surface is not a grid
        let SurfData::Grid(grid) = &mut s.data else { continue };
        //
        grid.heightLodError.fill(0.0);
    }
}

/*
===============
R_LoadSurfaces
===============
*/
fn R_LoadSurfaces(r: &mut Renderer, w: &mut world_t, surfs: &[u8], verts: &[u8], indexes: &[u8]) {
    let mut numFaces = 0;
    let mut numMeshes = 0;
    let mut numTriSurfs = 0;
    let mut numFlares = 0;

    let mut surfaces = Vec::with_capacity(surfs.len() / size_of::<dsurface_t>());
    for rec in surfs.chunks_exact(size_of::<dsurface_t>()) {
        let ds = dsurface_at(rec);
        surfaces.push(match ds.surfaceType as mapSurfaceType_t {
            MST_PATCH => {
                numMeshes += 1;
                ParseMesh(r, w, &ds, verts)
            }
            MST_TRIANGLE_SOUP => {
                numTriSurfs += 1;
                ParseTriSurf(r, w, &ds, verts, indexes)
            }
            MST_PLANAR => {
                numFaces += 1;
                ParseFace(r, w, &ds, verts, indexes)
            }
            MST_FLARE => {
                numFlares += 1;
                ParseFlare(r, w, &ds)
            }
            _ => {
                ri_error!(ERR_DROP, "Bad surfaceType");
            }
        });
    }
    w.surfaces = surfaces;

    // PATCH_STITCHING
    R_StitchAllPatches(r, w);

    R_FixSharedVertexLodError(w);

    // PATCH_STITCHING
    R_MovePatchSurfacesToHunk(w);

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
fn R_LoadSubmodels(r: &mut Renderer, w: &mut world_t, l: &[u8]) {
    let count = l.len() / size_of::<dmodel_t>();

    w.bmodels = vec![bmodel_t::default(); count];

    for (i, rec) in l.chunks_exact(size_of::<dmodel_t>()).enumerate() {
        let Some(model) = R_AllocModel(r) else {
            // assert( model != NULL );			// this should never happen
            ri_error!(ERR_DROP, "R_LoadSubmodels: R_AllocModel() failed in %s", w.name.as_ptr());
        };

        let out = &mut w.bmodels[i];
        for j in 0..3 {
            out.bounds[0][j] = float_at(rec, offset_of!(dmodel_t, mins) + j * 4);
            out.bounds[1][j] = float_at(rec, offset_of!(dmodel_t, maxs) + j * 4);
        }

        out.firstSurface = int_at(rec, offset_of!(dmodel_t, firstSurface)) as usize;
        out.numSurfaces = int_at(rec, offset_of!(dmodel_t, numSurfaces));

        let model = &mut r.tr.models[model];
        model.type_ = MOD_BRUSH;
        model.bmodel = Some(*out);
        com_sprintf!(&mut model.name, c"*%d", i as c_int);
    }
}

//==================================================================

/*
=================
R_SetParent
=================
*/
fn R_SetParent(nodes: &mut [mnode_t], node: NodeId, parent: Option<NodeId>) {
    nodes[node].parent = parent;
    if nodes[node].contents != -1 {
        return;
    }
    let [c0, c1] = nodes[node].children;
    R_SetParent(nodes, c0, Some(node));
    R_SetParent(nodes, c1, Some(node));
}

/*
=================
R_LoadNodesAndLeafs
=================
*/
fn R_LoadNodesAndLeafs(w: &mut world_t, nodeLump: &[u8], leafLump: &[u8]) {
    let numNodes = (nodeLump.len() / size_of::<dnode_t>()) as c_int;
    let numLeafs = leafLump.len() / size_of::<dleaf_t>();

    w.nodes = vec![mnode_t::default(); numNodes as usize + numLeafs];
    w.numDecisionNodes = numNodes as usize;

    // load nodes
    for (i, rec) in nodeLump.chunks_exact(size_of::<dnode_t>()).enumerate() {
        let out = &mut w.nodes[i];
        for j in 0..3 {
            out.mins[j] = int_at(rec, offset_of!(dnode_t, mins) + j * 4) as f32;
            out.maxs[j] = int_at(rec, offset_of!(dnode_t, maxs) + j * 4) as f32;
        }

        let mut p = int_at(rec, offset_of!(dnode_t, planeNum));
        out.plane = p as usize;

        out.contents = CONTENTS_NODE; // differentiate from leafs

        for j in 0..2 {
            p = int_at(rec, offset_of!(dnode_t, children) + j * 4);
            if p >= 0 {
                out.children[j] = p as usize;
            } else {
                out.children[j] = (numNodes - 1 - p) as usize;
            }
        }
    }

    // load leafs
    for (i, rec) in leafLump.chunks_exact(size_of::<dleaf_t>()).enumerate() {
        let out = &mut w.nodes[numNodes as usize + i];
        for j in 0..3 {
            out.mins[j] = int_at(rec, offset_of!(dleaf_t, mins) + j * 4) as f32;
            out.maxs[j] = int_at(rec, offset_of!(dleaf_t, maxs) + j * 4) as f32;
        }

        out.cluster = int_at(rec, offset_of!(dleaf_t, cluster));
        out.area = int_at(rec, offset_of!(dleaf_t, area));

        if out.cluster >= w.numClusters {
            w.numClusters = out.cluster.wrapping_add(1);
        }

        out.firstmarksurface = int_at(rec, offset_of!(dleaf_t, firstLeafSurface)) as usize;
        out.nummarksurfaces = int_at(rec, offset_of!(dleaf_t, numLeafSurfaces));
    }

    // chain decendants
    R_SetParent(&mut w.nodes, 0, None);
}

//=============================================================================

/*
=================
R_LoadShaders
=================
*/
fn R_LoadShaders(w: &mut world_t, l: &[u8]) {
    w.shaders = l
        .chunks_exact(size_of::<dshader_t>())
        .map(|rec| {
            let mut s = dshader_t::default();
            for (i, c) in s.shader.iter_mut().enumerate() {
                *c = rec[offset_of!(dshader_t, shader) + i] as c_char;
            }
            s.surfaceFlags = int_at(rec, offset_of!(dshader_t, surfaceFlags));
            s.contentFlags = int_at(rec, offset_of!(dshader_t, contentFlags));
            s
        })
        .collect();
}

/*
=================
R_LoadMarksurfaces
=================
*/
fn R_LoadMarksurfaces(w: &mut world_t, l: &[u8]) {
    w.marksurfaces = l.chunks_exact(4).map(|c| int_at(c, 0) as usize).collect();
}

/*
=================
R_LoadPlanes
=================
*/
fn R_LoadPlanes(w: &mut world_t, l: &[u8]) {
    let count = l.len() / size_of::<dplane_t>();
    // (twice the planes, as the C allocates)
    w.planes = vec![cplane_t::default(); count * 2];

    for (i, rec) in l.chunks_exact(size_of::<dplane_t>()).enumerate() {
        let out = &mut w.planes[i];
        let mut bits = 0;
        for j in 0..3 {
            out.normal[j] = float_at(rec, offset_of!(dplane_t, normal) + j * 4);
            if out.normal[j] < 0.0 {
                bits |= 1 << j;
            }
        }

        out.dist = float_at(rec, offset_of!(dplane_t, dist));
        out.type_ = PlaneTypeForNormal(&out.normal) as byte;
        out.signbits = bits as byte;
    }
}

/*
=================
R_LoadFogs

=================
*/
fn R_LoadFogs(r: &mut Renderer, w: &mut world_t, l: &[u8], brushesLump: &[u8], sidesLump: &[u8]) {
    let count = l.len() / size_of::<dfog_t>();

    // create fog strucutres for them
    w.fogs = vec![fog_t::default(); count + 1];

    if count == 0 {
        return;
    }

    let side_plane = |sideNum: c_int| -> usize {
        int_at(sidesLump, sideNum as usize * size_of::<dbrushside_t>() + offset_of!(dbrushside_t, planeNum)) as usize
    };

    for (i, fog) in l.chunks_exact(size_of::<dfog_t>()).enumerate() {
        let planes = &w.planes;
        let plane_dist = |planeNum: usize| -> f32 { planes[planeNum].dist };
        let out = &mut w.fogs[i + 1];
        out.originalBrushNumber = int_at(fog, offset_of!(dfog_t, brushNum));
        let brush = &brushesLump[out.originalBrushNumber as usize * size_of::<dbrush_t>()..];

        let firstSide = int_at(brush, offset_of!(dbrush_t, firstSide));

        // brushes are always sorted with the axial sides first
        let mut sideNum = firstSide + 0;
        let mut planeNum = side_plane(sideNum);
        out.bounds[0][0] = -plane_dist(planeNum);

        sideNum = firstSide + 1;
        planeNum = side_plane(sideNum);
        out.bounds[1][0] = plane_dist(planeNum);

        sideNum = firstSide + 2;
        planeNum = side_plane(sideNum);
        out.bounds[0][1] = -plane_dist(planeNum);

        sideNum = firstSide + 3;
        planeNum = side_plane(sideNum);
        out.bounds[1][1] = plane_dist(planeNum);

        sideNum = firstSide + 4;
        planeNum = side_plane(sideNum);
        out.bounds[0][2] = -plane_dist(planeNum);

        sideNum = firstSide + 5;
        planeNum = side_plane(sideNum);
        out.bounds[1][2] = plane_dist(planeNum);

        // get information from the shader for fog parameters
        let mut name = dfog_t::default();
        for (n, c) in name.shader.iter_mut().enumerate() {
            *c = fog[offset_of!(dfog_t, shader) + n] as c_char;
        }
        let shader = R_FindShader(r, &c_str(&name.shader), LIGHTMAP_NONE, qtrue);
        let shader = &r.tr.shaders[shader];

        out.parms = shader.fogParms;

        out.colorInt = ColorBytes4(
            shader.fogParms.color[0] * r.tr.identityLight,
            shader.fogParms.color[1] * r.tr.identityLight,
            shader.fogParms.color[2] * r.tr.identityLight,
            1.0,
        );

        let d: f32 = if shader.fogParms.depthForOpaque < 1.0 { 1.0 } else { shader.fogParms.depthForOpaque };
        out.tcScale = 1.0f32 / (d * 8.0);

        // set the gradient vector
        sideNum = int_at(fog, offset_of!(dfog_t, visibleSide));

        if sideNum == -1 {
            out.hasSurface = qfalse;
        } else {
            out.hasSurface = qtrue;
            planeNum = side_plane(firstSide.wrapping_add(sideNum));
            VectorSubtract(&vec3_origin, &planes[planeNum].normal, &mut out.surface);
            out.surface[3] = -plane_dist(planeNum);
        }
    }
}

/*
================
R_LoadLightGrid

================
*/
fn R_LoadLightGrid(r: &Renderer, w: &mut world_t, l: &[u8]) {
    let mut maxs: vec3_t = [0.0; 3];

    w.lightGridInverseSize[0] = 1.0f32 / w.lightGridSize[0];
    w.lightGridInverseSize[1] = 1.0f32 / w.lightGridSize[1];
    w.lightGridInverseSize[2] = 1.0f32 / w.lightGridSize[2];

    let wMins = w.bmodels[0].bounds[0];
    let wMaxs = w.bmodels[0].bounds[1];

    for i in 0..3 {
        w.lightGridOrigin[i] = (w.lightGridSize[i] as f64 * ((wMins[i] / w.lightGridSize[i]) as f64).ceil()) as f32;
        maxs[i] = (w.lightGridSize[i] as f64 * ((wMaxs[i] / w.lightGridSize[i]) as f64).floor()) as f32;
        w.lightGridBounds[i] = c_ftoi((maxs[i] - w.lightGridOrigin[i]) / w.lightGridSize[i] + 1.0);
    }

    let numGridPoints = w.lightGridBounds[0].wrapping_mul(w.lightGridBounds[1]).wrapping_mul(w.lightGridBounds[2]);

    if l.len() as c_int != numGridPoints.wrapping_mul(8) {
        ri_printf!(PRINT_WARNING, "WARNING: light grid mismatch\n");
        w.lightGridData = Vec::new();
        return;
    }

    w.lightGridData = l.to_vec();

    // deal with overbright bits
    for point in w.lightGridData.chunks_exact_mut(8) {
        let c = R_ColorShiftLightingBytes(r, [point[0], point[1], point[2], point[3]]);
        point[..3].copy_from_slice(&c[..3]);
        let c = R_ColorShiftLightingBytes(r, [point[3], point[4], point[5], point[6]]);
        point[3..6].copy_from_slice(&c[..3]);
    }
}

/// sscanf's `%f %f %f` on `s`: the floats it converts, at most three
/// (plain decimal numbers; see the module doc)
fn scan_floats(s: &[u8]) -> Vec<f32> {
    let mut out = Vec::new();
    let mut i = 0;
    while out.len() < 3 {
        while i < s.len() && matches!(s[i], b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
            i += 1;
        }
        let start = i;
        if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
            i += 1;
        }
        let mut digits = 0;
        while i < s.len() && s[i].is_ascii_digit() {
            i += 1;
            digits += 1;
        }
        if i < s.len() && s[i] == b'.' {
            i += 1;
            while i < s.len() && s[i].is_ascii_digit() {
                i += 1;
                digits += 1;
            }
        }
        if digits == 0 {
            break;
        }
        if i < s.len() && (s[i] == b'e' || s[i] == b'E') {
            let mut j = i + 1;
            if j < s.len() && (s[j] == b'+' || s[j] == b'-') {
                j += 1;
            }
            if j < s.len() && s[j].is_ascii_digit() {
                while j < s.len() && s[j].is_ascii_digit() {
                    j += 1;
                }
                i = j;
            }
        }
        match std::str::from_utf8(&s[start..i]).ok().and_then(|t| t.parse::<f32>().ok()) {
            Some(f) => out.push(f),
            None => break,
        }
    }
    out
}

/*
================
R_LoadEntities
================
*/
fn R_LoadEntities(r: &mut Renderer, w: &mut world_t, l: &[u8]) {
    w.lightGridSize[0] = 64.0;
    w.lightGridSize[1] = 64.0;
    w.lightGridSize[2] = 128.0;

    // store for reference by the cgame
    // strcpy( w->entityString, p ), stopped at the lump's end
    let n = l.iter().position(|&c| c == 0).unwrap_or(l.len());
    let es: Vec<c_char> = l[..n].iter().map(|&c| c as c_char).chain(std::iter::once(0)).collect();
    w.entityParsePoint = 0;

    parse_worldspawn(r, &es, &mut w.lightGridSize);
    w.entityString = es;
}

/// R_LoadEntities' parse of the world spawn: the shader remaps and the
/// grid size
fn parse_worldspawn(r: &mut Renderer, es: &[c_char], lightGridSize: &mut vec3_t) {
    let mut p: Option<&[c_char]> = Some(es);

    let mut token = COM_ParseExt(&mut p, true);
    if token.to_bytes().first() != Some(&b'{') {
        return;
    }

    // only parse the world spawn
    loop {
        // parse key
        token = COM_ParseExt(&mut p, true);

        if token.to_bytes().is_empty() || token.to_bytes()[0] == b'}' {
            break;
        }
        let keyname = token;

        // parse value
        token = COM_ParseExt(&mut p, true);

        if token.to_bytes().is_empty() || token.to_bytes()[0] == b'}' {
            break;
        }
        let value = token;

        // check for remapping of shaders for vertex lighting
        let mut s = c"vertexremapshader";
        if Q_strncmp(&keyname, s, s.to_bytes().len() as c_int) == 0 {
            let Some(semi) = value.to_bytes().iter().position(|&c| c == b';') else {
                ri_printf!(PRINT_WARNING, "WARNING: no semi colon in vertexshaderremap '%s'\n", value.as_ptr());
                break;
            };
            let (old, new) = (&value.to_bytes()[..semi], &value.to_bytes()[semi + 1..]);
            if r_vertexLight.get().integer() != 0 {
                R_RemapShader(r, &CString::new(old).unwrap(), &CString::new(new).unwrap(), Some(c"0"));
            }
            continue;
        }
        // check for remapping of shaders
        s = c"remapshader";
        if Q_strncmp(&keyname, s, s.to_bytes().len() as c_int) == 0 {
            let Some(semi) = value.to_bytes().iter().position(|&c| c == b';') else {
                ri_printf!(PRINT_WARNING, "WARNING: no semi colon in shaderremap '%s'\n", value.as_ptr());
                break;
            };
            let (old, new) = (&value.to_bytes()[..semi], &value.to_bytes()[semi + 1..]);
            R_RemapShader(r, &CString::new(old).unwrap(), &CString::new(new).unwrap(), Some(c"0"));
            continue;
        }
        // check for a different grid size
        if Q_stricmp(&keyname, c"gridsize") == 0 {
            for (i, f) in scan_floats(value.to_bytes()).into_iter().enumerate() {
                lightGridSize[i] = f;
            }
            continue;
        }
    }
}

/*
=================
R_GetEntityToken
=================
*/
pub(crate) fn R_GetEntityToken(r: &mut Renderer, buffer: &mut [c_char]) -> qboolean {
    let Some(w) = r.tr.world.as_mut() else { return qfalse };
    let es = &w.entityString;
    let mut p: Option<&[c_char]> = es.get(w.entityParsePoint..);
    let s = COM_Parse(&mut p);
    Q_strncpyz(buffer, &s);
    match p {
        Some(rest) if !s.to_bytes().is_empty() => {
            // the cursor is a tail of the entity string
            w.entityParsePoint = (rest.as_ptr() as usize - es.as_ptr() as usize) / size_of::<c_char>();
            qtrue
        }
        _ => {
            w.entityParsePoint = 0;
            qfalse
        }
    }
}

/*
=================
RE_LoadWorldMap

Called directly from cgame
=================
*/
pub(crate) fn RE_LoadWorldMap(r: &mut Renderer, name: &CStr) {
    if r.tr.worldMapLoaded != 0 {
        ri_error!(ERR_DROP, "ERROR: attempted to redundantly load world map\n");
    }

    // set default sun direction to be used if it isn't
    // overridden by a shader
    r.tr.sunDirection[0] = 0.45f32;
    r.tr.sunDirection[1] = 0.3f32;
    r.tr.sunDirection[2] = 0.9f32;

    VectorNormalize(&mut r.tr.sunDirection);

    r.tr.worldMapLoaded = qtrue;

    // load it
    let Some(file) = ri!(FS_ReadFile(name)) else {
        ri_error!(ERR_DROP, "RE_LoadWorldMap: %s not found", name.as_ptr());
    };

    // clear tr.world so if the level fails to load, the next
    // try will not look at the partially loaded version
    r.tr.world = None;

    let mut w = world_t::default();
    let mut buf = [0 as c_char; 64];
    Q_strncpyz(&mut buf, name);
    w.name = c_str(&buf);

    Q_strncpyz(&mut buf, COM_SkipPath(&w.name));
    COM_StripExtension_in_place(&mut buf);
    w.baseName = c_str(&buf);

    let version = file.get(..8).map_or(0, |h| int_at(h, offset_of!(dheader_t, version)));
    if version != BSP_VERSION {
        ri_error!(
            ERR_DROP,
            "RE_LoadWorldMap: %s has wrong version number (%i should be %i)",
            name.as_ptr(),
            version,
            BSP_VERSION
        );
    }
    if let Err(why) = check_world(&file) {
        let why = CString::new(why).unwrap();
        ri_error!(ERR_DROP, "RE_LoadWorldMap: %s %s", name.as_ptr(), why.as_ptr());
    }

    // load into heap
    let lump = |n: i32| lump_of(&file, n);
    R_LoadShaders(&mut w, lump(LUMP_SHADERS));
    R_LoadLightmaps(r, &w, &file);
    R_LoadPlanes(&mut w, lump(LUMP_PLANES));
    R_LoadFogs(r, &mut w, lump(LUMP_FOGS), lump(LUMP_BRUSHES), lump(LUMP_BRUSHSIDES));
    R_LoadSurfaces(r, &mut w, lump(LUMP_SURFACES), lump(LUMP_DRAWVERTS), lump(LUMP_DRAWINDEXES));
    R_LoadMarksurfaces(&mut w, lump(LUMP_LEAFSURFACES));
    R_LoadNodesAndLeafs(&mut w, lump(LUMP_NODES), lump(LUMP_LEAFS));
    R_LoadSubmodels(r, &mut w, lump(LUMP_MODELS));
    R_LoadVisibility(&mut w, lump(LUMP_VISIBILITY));
    R_LoadEntities(r, &mut w, lump(LUMP_ENTITIES));
    R_LoadLightGrid(r, &mut w, lump(LUMP_LIGHTGRID));

    // only set tr.world now that we know the entire level has loaded properly
    r.tr.world = Some(Box::new(w));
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
