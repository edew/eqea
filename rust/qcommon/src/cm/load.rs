//! cm_load.c: loading the collision map from a BSP onto the hunk, the box
//! hull that boxes are traced against, and the map queries.

use q3shared::cvar::{CvarCell, CvarRef};
use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, c_uint, c_void, CString};
use std::mem::{offset_of, size_of};
use std::ptr::null_mut;

use q3shared::global::Global;

use super::patch::{patchCollide_t, CM_ClearLevelPatches, CM_GeneratePatchCollide};
use super::test::CM_FloodAreaConnections;
use super::*;
use crate::common::ERR_DROP;
use crate::cvar::Cvar_Get;
use crate::md4::block_checksum;
use crate::sys::{
    byte, cArea_t, cLeaf_t, cNode_t, cbrush_t, cbrushside_t, cmodel_t, cplane_t, dbrush_t, dbrushside_t, dheader_t,
    dleaf_t, dmodel_t, dnode_t, dplane_t, drawVert_t, dshader_t, dsurface_t, lump_t, vec3_t, MAX_MAP_AREAS,
};
use q3shared::libc::strcmp;
use q3shared::q_shared::Q_strncpyz;
use q3shared::{c, com_err};

const BOX_BRUSHES: c_int = 1;
const BOX_SIDES: c_int = 6;
const BOX_LEAFS: c_int = 2;
const BOX_PLANES: c_int = 12;

const BSP_VERSION: c_int = 46;
const LUMP_ENTITIES: usize = 0;
const LUMP_SHADERS: usize = 1;
const LUMP_PLANES: usize = 2;
const LUMP_NODES: usize = 3;
const LUMP_LEAFS: usize = 4;
const LUMP_LEAFSURFACES: usize = 5;
const LUMP_LEAFBRUSHES: usize = 6;
const LUMP_MODELS: usize = 7;
const LUMP_BRUSHES: usize = 8;
const LUMP_BRUSHSIDES: usize = 9;
const LUMP_DRAWVERTS: usize = 10;
const LUMP_SURFACES: usize = 13;
const LUMP_VISIBILITY: usize = 16;
const MST_PATCH: c_int = 2;

const CVAR_ARCHIVE: c_int = 1;
const CVAR_CHEAT: c_int = 512;

const VIS_HEADER: c_int = 8;
const MAX_PATCH_VERTS: usize = 1024;

/// cm_local.h's clipMap_t. The planes, brush sides, brushes and leafs
/// have the box hull's after the map's own (numPlanes and the like count
/// the map's), and so do the leaf brushes, which then have each submodel's
/// brushes; the leaf surfaces have each submodel's surfaces after the map's.
pub struct clipMap_t {
    pub name: [c_char; 64],
    pub shaders: Vec<dshader_t>,
    pub numBrushSides: c_int,
    pub brushsides: Vec<cbrushside_t>,
    pub numPlanes: c_int,
    pub planes: Vec<cplane_t>,
    pub nodes: Vec<cNode_t>,
    pub numLeafs: c_int,
    pub leafs: Vec<cLeaf_t>,
    pub numLeafBrushes: c_int,
    pub leafbrushes: Vec<c_int>,
    pub leafsurfaces: Vec<c_int>,
    pub cmodels: Vec<cmodel_t>,
    pub numBrushes: c_int,
    pub brushes: Vec<cbrush_t>,
    pub numClusters: c_int,
    pub clusterBytes: c_int,
    pub visibility: Vec<byte>,
    pub vised: c_int,
    pub entityString: Vec<c_char>,
    pub numAreas: c_int,
    pub areas: Vec<cArea_t>,
    /// numAreas x numAreas
    pub areaPortals: Vec<c_int>,
    /// each surface's patch; None for the other kinds of surface
    pub surfaces: Vec<Option<cPatch_t>>,
    pub floodvalid: c_int,
    pub checkcount: c_int,
}

/// cm_local.h's cPatch_t
pub struct cPatch_t {
    pub checkcount: c_int,
    pub surfaceFlags: c_int,
    pub contents: c_int,
    pub pc: patchCollide_t,
}

impl clipMap_t {
    const EMPTY: clipMap_t = clipMap_t {
        name: [0; 64],
        shaders: Vec::new(),
        numBrushSides: 0,
        brushsides: Vec::new(),
        numPlanes: 0,
        planes: Vec::new(),
        nodes: Vec::new(),
        numLeafs: 0,
        leafs: Vec::new(),
        numLeafBrushes: 0,
        leafbrushes: Vec::new(),
        leafsurfaces: Vec::new(),
        cmodels: Vec::new(),
        numBrushes: 0,
        brushes: Vec::new(),
        numClusters: 0,
        clusterBytes: 0,
        visibility: Vec::new(),
        vised: 0,
        entityString: Vec::new(),
        numAreas: 0,
        areas: Vec::new(),
        areaPortals: Vec::new(),
        surfaces: Vec::new(),
        floodvalid: 0,
        checkcount: 0,
    };
}

static CM: Global<clipMap_t> = Global::new(clipMap_t::EMPTY);

/// The clip map, for one step: as [`cms`], but some steps hold an element
/// of one of its Vecs (a leaf, a node, an area) across another `cm()`,
/// which is fine (the elements are on the heap, not in the clipMap_t); no
/// step holds a borrow of the clipMap_t itself across one.
#[inline(always)]
pub(crate) fn cm() -> &'static mut clipMap_t {
    // SAFETY: short borrows on the engine's one thread
    unsafe { CM.get() }
}
pub static cm_noAreas: CvarCell = CvarCell::new();
pub static cm_noCurves: CvarCell = CvarCell::new();
pub static cm_playerCurveClip: CvarCell = CvarCell::new();

/// The collision code's state other than the clip map: the trace
/// counters (com_showtrace's), the box hull and the load's bookkeeping.
pub(crate) struct CmState {
    pub(crate) c_pointcontents: c_int,
    pub(crate) c_traces: c_int,
    pub(crate) c_brush_traces: c_int,
    pub(crate) c_patch_traces: c_int,
    /// cm_patch.c's c_totalPatchBlocks
    pub(crate) c_total_patch_blocks: c_int,
    /// the BSP being loaded
    cmod_base: *mut byte,
    /// the box hull's model (its planes and brush are past the map's own
    /// in cm's arrays)
    box_model: cmodel_t,
    last_checksum: c_uint,
}

static CMS: Global<CmState> = Global::new(CmState {
    c_pointcontents: 0,
    c_traces: 0,
    c_brush_traces: 0,
    c_patch_traces: 0,
    c_total_patch_blocks: 0,
    cmod_base: null_mut(),
    // SAFETY: cmodel_t is a C struct of floats and ints
    box_model: unsafe { std::mem::zeroed() },
    last_checksum: 0,
});

/// The state, for one step (the collision code calls nothing that comes
/// back here but Com_Error).
#[inline(always)]
pub(crate) fn cms() -> &'static mut CmState {
    // SAFETY: short borrows on the engine's one thread
    unsafe { CMS.get() }
}

/// `l->filelen % sizeof(*in)` and `l->filelen / sizeof(*in)`: the int
/// length is converted to size_t, the count back to int.
#[inline]
unsafe fn lump_count(l: *const lump_t, size: usize, msg: *const c_char) -> ComResult<c_int> {
    let len = (*l).filelen as isize as usize;
    if len % size != 0 {
        return com_err!(ERR_DROP, msg);
    }
    Ok((len / size) as c_int)
}

/// The little-endian int at `at` in `d`.
fn bsp_int(d: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(d[at..at + 4].try_into().unwrap())
}

/// Checks that a BSP is one the collision map can load and trace: each
/// lump lies in the file and is a whole number of records, and every index
/// the loaders and the traces follow stays inside the lump it indexes:
/// node planes and children, brush sides and their planes, leaf brushes
/// and surfaces, submodel brushes and surfaces, patch vertexes and shaders,
/// and leaf clusters inside the visibility data. Brushes have the six axial
/// sides CM_BoundBrush reads, areas and clusters are -1 or more, and the
/// entity string ends in a NUL. Areas are below MAX_MAP_AREAS. The C
/// trusted all of this.
fn check_bsp(file: &[u8]) -> Result<(), &'static str> {
    const BAD: &str = "has a lump past the end of the file or of a funny size";
    const RANGE: &str = "has an index out of range";
    if file.len() < size_of::<dheader_t>() {
        return Err(BAD);
    }
    let bytes = |n: usize| {
        let at = offset_of!(dheader_t, lumps) + n * size_of::<lump_t>();
        let ofs = usize::try_from(bsp_int(file, at)).ok();
        let len = usize::try_from(bsp_int(file, at + 4)).ok();
        let r = ofs.zip(len).and_then(|(o, l)| Some(o..o.checked_add(l)?)).filter(|r| r.end <= file.len());
        r.map(|r| &file[r]).ok_or(BAD)
    };
    let lump = |n, size| bytes(n).and_then(|d| (d.len() % size == 0).then(|| d.chunks_exact(size)).ok_or(BAD));
    // `first..first + num` inside `0..total`
    let span = |first: i32, num: i32, total: usize| first >= 0 && num >= 0 && first as usize + num as usize <= total;
    let index = |i: i32, total: usize| span(i, 1, total);
    let int = |r: &[u8], at| bsp_int(r, at);

    let shaders = lump(LUMP_SHADERS, size_of::<dshader_t>())?.len();
    let planes = lump(LUMP_PLANES, size_of::<dplane_t>())?.len();
    let leafs = lump(LUMP_LEAFS, size_of::<dleaf_t>())?;
    let nodes = lump(LUMP_NODES, size_of::<dnode_t>())?;
    let leaf_brushes = lump(LUMP_LEAFBRUSHES, 4)?;
    let leaf_surfaces = lump(LUMP_LEAFSURFACES, 4)?;
    let brushes = lump(LUMP_BRUSHES, size_of::<dbrush_t>())?;
    let sides = lump(LUMP_BRUSHSIDES, size_of::<dbrushside_t>())?;
    let models = lump(LUMP_MODELS, size_of::<dmodel_t>())?;
    let surfaces = lump(LUMP_SURFACES, size_of::<dsurface_t>())?;
    let verts = lump(LUMP_DRAWVERTS, size_of::<drawVert_t>())?.len();
    let entities = bytes(LUMP_ENTITIES)?;
    let vis = bytes(LUMP_VISIBILITY)?;
    let (n_nodes, n_leafs, n_brushes, n_sides) = (nodes.len(), leafs.len(), brushes.len(), sides.len());
    let (n_leaf_brushes, n_leaf_surfaces, n_surfaces) = (leaf_brushes.len(), leaf_surfaces.len(), surfaces.len());

    for n in nodes {
        let child = |c: i32| if c >= 0 { index(c, n_nodes) } else { index(-1 - c, n_leafs) };
        let children = [offset_of!(dnode_t, children), offset_of!(dnode_t, children) + 4];
        if !index(int(n, offset_of!(dnode_t, planeNum)), planes) || !children.iter().all(|&c| child(int(n, c))) {
            return Err(RANGE);
        }
    }
    for s in sides {
        if !index(int(s, offset_of!(dbrushside_t, planeNum)), planes) {
            return Err(RANGE);
        }
    }
    for b in brushes {
        let num = int(b, offset_of!(dbrush_t, numSides));
        if num < 6 || !span(int(b, offset_of!(dbrush_t, firstSide)), num, n_sides) {
            return Err("has a brush without its six axial sides");
        }
    }
    for b in leaf_brushes {
        if !index(int(b, 0), n_brushes) {
            return Err(RANGE);
        }
    }
    for s in leaf_surfaces {
        if !index(int(s, 0), n_surfaces) {
            return Err(RANGE);
        }
    }
    for m in models {
        let field = |f| int(m, f);
        if !span(field(offset_of!(dmodel_t, firstBrush)), field(offset_of!(dmodel_t, numBrushes)), n_brushes)
            || !span(field(offset_of!(dmodel_t, firstSurface)), field(offset_of!(dmodel_t, numSurfaces)), n_surfaces)
        {
            return Err(RANGE);
        }
    }
    for s in surfaces {
        let field = |f| int(s, f);
        if field(offset_of!(dsurface_t, surfaceType)) != MST_PATCH {
            continue;
        }
        let size = field(offset_of!(dsurface_t, patchWidth)) as i64 * field(offset_of!(dsurface_t, patchHeight)) as i64;
        let size = i32::try_from(size.clamp(0, MAX_PATCH_VERTS as i64)).unwrap();
        if !span(field(offset_of!(dsurface_t, firstVert)), size, verts)
            || !index(field(offset_of!(dsurface_t, shaderNum)), shaders)
        {
            return Err(RANGE);
        }
    }

    // the visibility: numClusters rows of clusterBytes after an 8-byte header
    let vis_clusters = match vis.len() {
        0 => None,
        len => {
            let header = vis.get(..VIS_HEADER as usize).ok_or(BAD)?;
            let (clusters, row) = (int(header, 0), int(header, 4));
            if clusters < 0 || row < 0 || (row as i64) * 8 < clusters as i64 {
                return Err("has bad visibility");
            }
            if clusters as i64 * row as i64 > (len - VIS_HEADER as usize) as i64 {
                return Err(BAD);
            }
            Some(clusters)
        }
    };
    for l in leafs {
        let (cluster, area) = (int(l, offset_of!(dleaf_t, cluster)), int(l, offset_of!(dleaf_t, area)));
        // (CM_WriteAreaBits writes an area bit for each area into
        // MAX_MAP_AREA_BYTES)
        if cluster < -1 || !(-1..MAX_MAP_AREAS).contains(&area) || vis_clusters.is_some_and(|c| cluster >= c) {
            return Err(RANGE);
        }
        if !span(
            int(l, offset_of!(dleaf_t, firstLeafBrush)),
            int(l, offset_of!(dleaf_t, numLeafBrushes)),
            n_leaf_brushes,
        ) || !span(
            int(l, offset_of!(dleaf_t, firstLeafSurface)),
            int(l, offset_of!(dleaf_t, numLeafSurfaces)),
            n_leaf_surfaces,
        ) {
            return Err(RANGE);
        }
    }
    if entities.last() != Some(&0) {
        return Err("has an entity string without a NUL");
    }
    Ok(())
}

#[inline]
unsafe fn lump_base(l: *const lump_t) -> *mut byte {
    cms().cmod_base.wrapping_offset((*l).fileofs as isize)
}

pub unsafe fn CMod_LoadShaders(l: *mut lump_t) -> ComResult<()> {
    let inp = lump_base(l) as *const dshader_t;
    let count = lump_count(l, size_of::<dshader_t>(), c!("CMod_LoadShaders: funny lump size"))?;
    if count < 1 {
        return com_err!(ERR_DROP, c!("Map with no shaders"));
    }
    cm().shaders = (0..count as usize).map(|i| inp.add(i).read_unaligned()).collect();
    Ok(())
}

pub unsafe fn CMod_LoadSubmodels(l: *mut lump_t) -> ComResult<()> {
    let inp = lump_base(l) as *const dmodel_t;
    let count = lump_count(l, size_of::<dmodel_t>(), c!("CMod_LoadSubmodels: funny lump size"))?;
    if count < 1 {
        return com_err!(ERR_DROP, c!("Map with no models"));
    }
    if count > MAX_SUBMODELS {
        return com_err!(ERR_DROP, c!("MAX_SUBMODELS exceeded"));
    }

    cm().cmodels = vec![cmodel_t::default(); count as usize];
    for i in 0..count as usize {
        let d = inp.add(i).read_unaligned();
        let out = &mut cm().cmodels[i];
        for j in 0..3 {
            // spread the mins / maxs by a pixel
            out.mins[j] = d.mins[j] - 1.0;
            out.maxs[j] = d.maxs[j] + 1.0;
        }

        if i == 0 {
            continue; // world model doesn't need other info
        }

        // make a "leaf" just to hold the model's brushes and surfaces: its
        // indexes go after the map's (and the box hull's) own
        out.leaf.numLeafBrushes = d.numBrushes;
        out.leaf.firstLeafBrush = cm().leafbrushes.len() as c_int;
        cm().leafbrushes.extend((0..d.numBrushes).map(|j| d.firstBrush + j));

        out.leaf.numLeafSurfaces = d.numSurfaces;
        out.leaf.firstLeafSurface = cm().leafsurfaces.len() as c_int;
        cm().leafsurfaces.extend((0..d.numSurfaces).map(|j| d.firstSurface + j));
    }
    Ok(())
}

pub unsafe fn CMod_LoadNodes(l: *mut lump_t) -> ComResult<()> {
    let inp = lump_base(l) as *const dnode_t;
    let count = lump_count(l, size_of::<dnode_t>(), c!("MOD_LoadBmodel: funny lump size"))?;
    if count < 1 {
        return com_err!(ERR_DROP, c!("Map has no nodes"));
    }
    let planes = cm().planes.as_mut_ptr();
    cm().nodes = (0..count as usize)
        .map(|i| {
            let d = inp.add(i).read_unaligned();
            cNode_t { plane: planes.add(d.planeNum as usize), children: d.children }
        })
        .collect();
    Ok(())
}

pub unsafe fn CM_BoundBrush(b: *mut cbrush_t) {
    let s = (*b).sides;
    (*b).bounds[0][0] = -(*(*s.add(0)).plane).dist;
    (*b).bounds[1][0] = (*(*s.add(1)).plane).dist;
    (*b).bounds[0][1] = -(*(*s.add(2)).plane).dist;
    (*b).bounds[1][1] = (*(*s.add(3)).plane).dist;
    (*b).bounds[0][2] = -(*(*s.add(4)).plane).dist;
    (*b).bounds[1][2] = (*(*s.add(5)).plane).dist;
}

pub unsafe fn CMod_LoadBrushes(l: *mut lump_t) -> ComResult<()> {
    let inp = lump_base(l) as *const dbrush_t;
    let count = lump_count(l, size_of::<dbrush_t>(), c!("MOD_LoadBmodel: funny lump size"))?;
    cm().brushes = vec![cbrush_t::default(); (BOX_BRUSHES + count) as usize];
    cm().numBrushes = count;

    for i in 0..count as usize {
        let d = inp.add(i).read_unaligned();
        let out = &mut cm().brushes[i];
        out.sides = cm().brushsides.as_mut_ptr().add(d.firstSide as usize);
        out.numsides = d.numSides;
        out.shaderNum = d.shaderNum;
        if out.shaderNum < 0 || out.shaderNum as usize >= cm().shaders.len() {
            return com_err!(ERR_DROP, c!("CMod_LoadBrushes: bad shaderNum: %i"), out.shaderNum,);
        }
        out.contents = cm().shaders[out.shaderNum as usize].contentFlags;
        CM_BoundBrush(out);
    }
    Ok(())
}

pub unsafe fn CMod_LoadLeafs(l: *mut lump_t) -> ComResult<()> {
    let inp = lump_base(l) as *const dleaf_t;
    let count = lump_count(l, size_of::<dleaf_t>(), c!("MOD_LoadBmodel: funny lump size"))?;
    if count < 1 {
        return com_err!(ERR_DROP, c!("Map with no leafs"));
    }
    cm().leafs = vec![cLeaf_t::default(); (BOX_LEAFS + count) as usize];
    cm().numLeafs = count;

    for i in 0..count as usize {
        let d = inp.add(i).read_unaligned();
        cm().leafs[i] = cLeaf_t {
            cluster: d.cluster,
            area: d.area,
            firstLeafBrush: d.firstLeafBrush,
            numLeafBrushes: d.numLeafBrushes,
            firstLeafSurface: d.firstLeafSurface,
            numLeafSurfaces: d.numLeafSurfaces,
        };
        cm().numClusters = cm().numClusters.max(d.cluster + 1);
        cm().numAreas = cm().numAreas.max(d.area + 1);
    }

    let areas = cm().numAreas as usize;
    cm().areas = vec![cArea_t::default(); areas];
    cm().areaPortals = vec![0; areas * areas];
    Ok(())
}

pub unsafe fn CMod_LoadPlanes(l: *mut lump_t) -> ComResult<()> {
    let inp = lump_base(l) as *const dplane_t;
    let count = lump_count(l, size_of::<dplane_t>(), c!("MOD_LoadBmodel: funny lump size"))?;
    if count < 1 {
        return com_err!(ERR_DROP, c!("Map with no planes"));
    }
    cm().planes = vec![cplane_t::default(); (BOX_PLANES + count) as usize];
    cm().numPlanes = count;

    for i in 0..count as usize {
        let d = inp.add(i).read_unaligned();
        let out = &mut cm().planes[i];
        let mut bits = 0;
        for j in 0..3 {
            out.normal[j] = d.normal[j];
            if out.normal[j] < 0.0 {
                bits |= 1 << j;
            }
        }
        out.dist = d.dist;
        out.type_ = plane_type_for_normal(&out.normal);
        out.signbits = bits;
    }
    Ok(())
}

/// The lump's ints, with `extra` zeros after them.
unsafe fn load_ints(l: *mut lump_t, extra: c_int) -> ComResult<Vec<c_int>> {
    let inp = lump_base(l) as *const c_int;
    let count = lump_count(l, size_of::<c_int>(), c!("MOD_LoadBmodel: funny lump size"))?;
    let mut v: Vec<c_int> = (0..count as usize).map(|i| inp.add(i).read_unaligned()).collect();
    v.resize(v.len() + extra as usize, 0);
    Ok(v)
}

pub unsafe fn CMod_LoadLeafBrushes(l: *mut lump_t) -> ComResult<()> {
    cm().leafbrushes = load_ints(l, BOX_BRUSHES)?;
    cm().numLeafBrushes = cm().leafbrushes.len() as c_int - BOX_BRUSHES;
    Ok(())
}

pub unsafe fn CMod_LoadLeafSurfaces(l: *mut lump_t) -> ComResult<()> {
    cm().leafsurfaces = load_ints(l, 0)?;
    Ok(())
}

pub unsafe fn CMod_LoadBrushSides(l: *mut lump_t) -> ComResult<()> {
    let inp = lump_base(l) as *const dbrushside_t;
    let count = lump_count(l, size_of::<dbrushside_t>(), c!("MOD_LoadBmodel: funny lump size"))?;
    cm().brushsides = vec![cbrushside_t::default(); (BOX_SIDES + count) as usize];
    cm().numBrushSides = count;

    for i in 0..count as usize {
        let d = inp.add(i).read_unaligned();
        let out = &mut cm().brushsides[i];
        out.plane = cm().planes.as_mut_ptr().add(d.planeNum as usize);
        out.shaderNum = d.shaderNum;
        if out.shaderNum < 0 || out.shaderNum as usize >= cm().shaders.len() {
            return com_err!(ERR_DROP, c!("CMod_LoadBrushSides: bad shaderNum: %i"), out.shaderNum,);
        }
        out.surfaceFlags = cm().shaders[out.shaderNum as usize].surfaceFlags;
    }
    Ok(())
}

pub unsafe fn CMod_LoadEntityString(l: *mut lump_t) -> ComResult<()> {
    let len = (*l).filelen as usize;
    cm().entityString = std::slice::from_raw_parts(lump_base(l) as *const c_char, len).to_vec();
    Ok(())
}

pub unsafe fn CMod_LoadVisibility(l: *mut lump_t) -> ComResult<()> {
    let len = (*l).filelen;
    if len == 0 {
        cm().clusterBytes = (cm().numClusters.wrapping_add(31)) & !31;
        cm().visibility = vec![255; cm().clusterBytes.max(0) as usize];
        return Ok(());
    }
    let buf = lump_base(l);

    cm().vised = 1;
    cm().numClusters = (buf as *const c_int).read_unaligned();
    cm().clusterBytes = (buf as *const c_int).add(1).read_unaligned();
    // check_bsp has checked the header is there
    let n = (len - VIS_HEADER) as usize;
    cm().visibility = std::slice::from_raw_parts(buf.add(VIS_HEADER as usize), n).to_vec();
    Ok(())
}

pub unsafe fn CMod_LoadPatches(surfs: *mut lump_t, verts: *mut lump_t) -> ComResult<()> {
    let inp = lump_base(surfs) as *const dsurface_t;
    let count = lump_count(surfs, size_of::<dsurface_t>(), c!("MOD_LoadBmodel: funny lump size"))?;
    cm().surfaces = Vec::with_capacity(count as usize);

    let dv = lump_base(verts) as *const drawVert_t;
    // the C's stack array
    let mut points = [[0.0f32; 3]; MAX_PATCH_VERTS];
    lump_count(verts, size_of::<drawVert_t>(), c!("MOD_LoadBmodel: funny lump size"))?;

    // scan through all the surfaces, but only load patches,
    // not planar faces
    for i in 0..count as usize {
        let d = inp.add(i).read_unaligned();
        if d.surfaceType != MST_PATCH {
            cm().surfaces.push(None); // ignore other surfaces
            continue;
        }
        // FIXME: check for non-colliding patches

        // load the full drawverts onto the stack
        let width = d.patchWidth;
        let height = d.patchHeight;
        let c = width.wrapping_mul(height);
        if c > MAX_PATCH_VERTS as c_int {
            return com_err!(ERR_DROP, c!("ParseMesh: MAX_PATCH_VERTS"));
        }

        for j in 0..c.max(0) as usize {
            points[j] = dv.add(d.firstVert as usize + j).read_unaligned().xyz;
        }

        let shader = cm().shaders[d.shaderNum as usize];
        cm().surfaces.push(Some(cPatch_t {
            checkcount: 0,
            contents: shader.contentFlags,
            surfaceFlags: shader.surfaceFlags,
            // create the internal facet structure
            pc: CM_GeneratePatchCollide(width, height, points.as_mut_ptr())?,
        }));
    }
    Ok(())
}

/// Loads in the map and all submodels.
pub unsafe fn CM_LoadMap(name: *const c_char, clientload: c_int, checksum: *mut c_int) -> ComResult<()> {
    if name.is_null() || *name == 0 {
        return com_err!(ERR_DROP, c!("CM_LoadMap: NULL name"));
    }

    cm_noAreas.set(CvarRef::from_ptr(Cvar_Get(c!("cm_noAreas"), c!("0"), CVAR_CHEAT)?));
    cm_noCurves.set(CvarRef::from_ptr(Cvar_Get(c!("cm_noCurves"), c!("0"), CVAR_CHEAT)?));
    cm_playerCurveClip.set(CvarRef::from_ptr(Cvar_Get(c!("cm_playerCurveClip"), c!("1"), CVAR_ARCHIVE | CVAR_CHEAT)?));
    com_dprintf!(c!("CM_LoadMap( %s, %i )\n"), name, clientload);

    if strcmp(cm().name.as_ptr(), name) == 0 && clientload != 0 {
        *checksum = cms().last_checksum as c_int;
        return Ok(());
    }

    // free old stuff
    CM_ClearMap();

    // load the file
    let mut buf: *mut c_void = null_mut();
    let length = FS_ReadFile(name, &mut buf)?;

    if buf.is_null() {
        return com_err!(ERR_DROP, c!("Couldn't load %s"), name);
    }

    let file = std::slice::from_raw_parts(buf as *const u8, length.max(0) as usize);
    cms().last_checksum = block_checksum(&[file]);
    *checksum = cms().last_checksum as c_int;

    let version = file.get(..8).map_or(0, |h| bsp_int(h, offset_of!(dheader_t, version)));
    if version != BSP_VERSION {
        FS_FreeFile(buf)?;
        return com_err!(
            ERR_DROP,
            c!("CM_LoadMap: %s has wrong version number (%i should be %i)"),
            name,
            version,
            BSP_VERSION,
        );
    }
    if let Err(why) = check_bsp(file) {
        FS_FreeFile(buf)?;
        return com_err!(ERR_DROP, c!("CM_LoadMap: %s %s"), name, CString::new(why).unwrap().as_ptr());
    }
    let mut header = (buf as *const dheader_t).read_unaligned();
    cms().cmod_base = buf as *mut byte;

    // load into heap
    let l = header.lumps.as_mut_ptr();
    let loaded = (|| {
        CMod_LoadShaders(l.add(LUMP_SHADERS))?;
        CMod_LoadLeafs(l.add(LUMP_LEAFS))?;
        CMod_LoadLeafBrushes(l.add(LUMP_LEAFBRUSHES))?;
        CMod_LoadLeafSurfaces(l.add(LUMP_LEAFSURFACES))?;
        CMod_LoadPlanes(l.add(LUMP_PLANES))?;
        CMod_LoadBrushSides(l.add(LUMP_BRUSHSIDES))?;
        CMod_LoadBrushes(l.add(LUMP_BRUSHES))?;
        CMod_LoadSubmodels(l.add(LUMP_MODELS))?;
        CMod_LoadNodes(l.add(LUMP_NODES))?;
        CMod_LoadEntityString(l.add(LUMP_ENTITIES))?;
        CMod_LoadVisibility(l.add(LUMP_VISIBILITY))?;
        CMod_LoadPatches(l.add(LUMP_SURFACES), l.add(LUMP_DRAWVERTS))
    })();

    // we are NOT freeing the file, because it is cached for the ref
    FS_FreeFile(buf)?;
    loaded?;

    CM_InitBoxHull();

    CM_FloodAreaConnections()?;

    // allow this to be cached if it is loaded by the server
    if clientload == 0 {
        let cm = cm();
        Q_strncpyz(cm.name.as_mut_ptr(), name, cm.name.len() as c_int);
    }
    Ok(())
}

pub unsafe extern "C-unwind" fn CM_ClearMap() {
    CM_ClearLevelPatches();
    *cm() = clipMap_t::EMPTY;
}

pub unsafe fn CM_ClipHandleToModel(handle: c_int) -> ComResult<*mut cmodel_t> {
    if handle < 0 {
        return com_err!(ERR_DROP, c!("CM_ClipHandleToModel: bad handle %i"), handle);
    }
    if let Some(m) = cm().cmodels.get_mut(handle as usize) {
        return Ok(m);
    }
    if handle == BOX_MODEL_HANDLE {
        return Ok(&mut cms().box_model);
    }
    if handle < MAX_SUBMODELS {
        return com_err!(
            ERR_DROP,
            c!("CM_ClipHandleToModel: bad handle %i < %i < %i"),
            cm().cmodels.len() as c_int,
            handle,
            MAX_SUBMODELS,
        );
    }
    return com_err!(ERR_DROP, c!("CM_ClipHandleToModel: bad handle %i"), handle.wrapping_add(MAX_SUBMODELS),);
}

pub unsafe fn CM_InlineModel(index: c_int) -> ComResult<c_int> {
    if index < 0 || index >= CM_NumInlineModels() {
        return com_err!(ERR_DROP, c!("CM_InlineModel: bad number"));
    }
    Ok(index)
}

pub unsafe extern "C-unwind" fn CM_NumInlineModels() -> c_int {
    cm().cmodels.len() as c_int
}

pub unsafe extern "C-unwind" fn CM_EntityString() -> *mut c_char {
    cm().entityString.as_mut_ptr()
}

pub unsafe fn CM_LeafCluster(leafnum: c_int) -> ComResult<c_int> {
    if leafnum < 0 || leafnum >= cm().numLeafs {
        return com_err!(ERR_DROP, c!("CM_LeafCluster: bad number"));
    }
    Ok(cm().leafs[leafnum as usize].cluster)
}

pub unsafe fn CM_LeafArea(leafnum: c_int) -> ComResult<c_int> {
    if leafnum < 0 || leafnum >= cm().numLeafs {
        return com_err!(ERR_DROP, c!("CM_LeafArea: bad number"));
    }
    Ok(cm().leafs[leafnum as usize].area)
}

/// Set up the planes and nodes so that the six floats of a bounding box
/// can just be stored out and get a proper clipping hull structure.
pub unsafe fn CM_InitBoxHull() {
    let (planes, sides, brushes) = (cm().numPlanes as usize, cm().numBrushSides as usize, cm().numBrushes as usize);
    let box_sides = cm().brushsides.as_mut_ptr().add(sides);
    let box_brush = &mut cm().brushes[brushes];
    box_brush.numsides = 6;
    box_brush.sides = box_sides;
    box_brush.contents = CONTENTS_BODY;

    let box_model = &mut cms().box_model;
    box_model.leaf.numLeafBrushes = 1;
    box_model.leaf.firstLeafBrush = cm().numLeafBrushes;
    let (n, b) = (cm().numLeafBrushes as usize, cm().numBrushes);
    cm().leafbrushes[n] = b;

    for i in 0..6 {
        let side = i & 1;

        // brush sides
        let s = &mut cm().brushsides[sides + i];
        s.plane = cm().planes.as_mut_ptr().add(planes + i * 2 + side);
        s.surfaceFlags = 0;

        // planes
        let p = &mut cm().planes[planes + i * 2];
        p.type_ = (i >> 1) as u8;
        p.signbits = 0;
        p.normal = [0.0; 3];
        p.normal[i >> 1] = 1.0;

        let p = &mut cm().planes[planes + i * 2 + 1];
        p.type_ = (3 + (i >> 1)) as u8;
        p.signbits = 0;
        p.normal = [0.0; 3];
        p.normal[i >> 1] = -1.0;

        SetPlaneSignbits(p);
    }
}

/// To keep everything totally uniform, bounding boxes are turned into small
/// BSP trees instead of being compared directly. Capsules are handled
/// differently though.
pub unsafe extern "C-unwind" fn CM_TempBoxModel(mins: *const f32, maxs: *const f32, capsule: c_int) -> c_int {
    let mins = *v3(mins);
    let maxs = *v3(maxs);
    let box_model = &mut cms().box_model;
    box_model.mins = mins;
    box_model.maxs = maxs;

    if capsule != 0 {
        return CAPSULE_MODEL_HANDLE;
    }

    let dists = [
        maxs[0], -maxs[0], mins[0], -mins[0], maxs[1], -maxs[1], mins[1], -mins[1], maxs[2], -maxs[2], mins[2],
        -mins[2],
    ];
    // (no map: no box hull to set)
    let cm = cm();
    let Some(box_brush) = cm.brushes.get_mut(cm.numBrushes as usize) else {
        return BOX_MODEL_HANDLE;
    };
    box_brush.bounds[0] = mins;
    box_brush.bounds[1] = maxs;
    for (k, d) in dists.into_iter().enumerate() {
        cm.planes[cm.numPlanes as usize + k].dist = d;
    }

    BOX_MODEL_HANDLE
}

pub unsafe fn CM_ModelBounds(model: c_int, mins: *mut f32, maxs: *mut f32) -> ComResult<()> {
    let cmod = CM_ClipHandleToModel(model)?;
    *(mins as *mut vec3_t) = (*cmod).mins;
    *(maxs as *mut vec3_t) = (*cmod).maxs;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SURF: usize = size_of::<dsurface_t>();

    /// A small BSP that check_bsp accepts: a node over two leafs, a brush
    /// with six sides, a 3x3 patch, one cluster of visibility. Returns it
    /// and each lump's offset.
    fn bsp() -> (Vec<u8>, [usize; 17]) {
        let int = |v: &[i32]| v.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<u8>>();
        let mut surface = vec![0u8; SURF];
        for (field, v) in [
            (offset_of!(dsurface_t, surfaceType), MST_PATCH),
            (offset_of!(dsurface_t, patchWidth), 3),
            (offset_of!(dsurface_t, patchHeight), 3),
        ] {
            surface[field..field + 4].copy_from_slice(&v.to_le_bytes());
        }
        let mut lumps: [Vec<u8>; 17] = Default::default();
        lumps[LUMP_ENTITIES] = b"{}\0".to_vec();
        lumps[LUMP_SHADERS] = vec![0; size_of::<dshader_t>()];
        lumps[LUMP_PLANES] = vec![0; size_of::<dplane_t>()];
        lumps[LUMP_NODES] = [int(&[0, -1, -2]), vec![0; 24]].concat();
        lumps[LUMP_LEAFS] = [int(&[0, 0]), vec![0; 24], int(&[0, 1, 0, 1]), int(&[-1, -1]), vec![0; 40]].concat();
        lumps[LUMP_LEAFSURFACES] = int(&[0]);
        lumps[LUMP_LEAFBRUSHES] = int(&[0]);
        lumps[LUMP_MODELS] = [vec![0; 24], int(&[0, 1, 0, 1])].concat();
        lumps[LUMP_BRUSHES] = int(&[0, 6, 0]);
        lumps[LUMP_BRUSHSIDES] = vec![0; 6 * size_of::<dbrushside_t>()];
        lumps[LUMP_DRAWVERTS] = vec![0; 9 * size_of::<drawVert_t>()];
        lumps[LUMP_SURFACES] = surface;
        lumps[LUMP_VISIBILITY] = [int(&[1, 1]), vec![1]].concat();

        let mut d = vec![0u8; size_of::<dheader_t>()];
        d[4..8].copy_from_slice(&BSP_VERSION.to_le_bytes());
        let mut ofs = [0; 17];
        for (n, l) in lumps.iter().enumerate() {
            ofs[n] = d.len();
            let at = offset_of!(dheader_t, lumps) + n * size_of::<lump_t>();
            let entry = int(&[d.len() as i32, l.len() as i32]);
            d[at..at + 8].copy_from_slice(&entry);
            d.extend_from_slice(l);
        }
        (d, ofs)
    }

    #[test]
    fn check_bsp_bounds() {
        let (good, ofs) = bsp();
        assert_eq!(check_bsp(&good), Ok(()));
        assert!(check_bsp(&good[..good.len() - 1]).is_err());
        assert!(check_bsp(&good[..size_of::<dheader_t>() - 1]).is_err());

        let bad = |at: usize, v: i32| {
            let mut d = good.clone();
            d[at..at + 4].copy_from_slice(&v.to_le_bytes());
            check_bsp(&d)
        };
        let lump = |n: usize| offset_of!(dheader_t, lumps) + n * size_of::<lump_t>();
        assert!(bad(lump(LUMP_PLANES) + 4, 5).is_err()); // funny size
        assert!(bad(lump(LUMP_NODES), -4).is_err());
        assert!(bad(ofs[LUMP_NODES], 1).is_err()); // planeNum
        assert!(bad(ofs[LUMP_NODES] + 4, 1).is_err()); // a child node
        assert!(bad(ofs[LUMP_NODES] + 8, -3).is_err()); // a child leaf
        assert!(bad(ofs[LUMP_LEAFS], 1).is_err()); // cluster past the visibility
        assert!(bad(ofs[LUMP_LEAFS] + 4, -2).is_err()); // area
        assert!(bad(ofs[LUMP_LEAFS] + offset_of!(dleaf_t, numLeafBrushes), 2).is_err());
        assert!(bad(ofs[LUMP_LEAFS] + offset_of!(dleaf_t, firstLeafSurface), i32::MAX).is_err());
        assert!(bad(ofs[LUMP_LEAFBRUSHES], 1).is_err());
        assert!(bad(ofs[LUMP_LEAFSURFACES], -1).is_err());
        assert!(bad(ofs[LUMP_MODELS] + offset_of!(dmodel_t, numBrushes), 2).is_err());
        assert!(bad(ofs[LUMP_BRUSHES] + 4, 5).is_err()); // five sides
        assert!(bad(ofs[LUMP_BRUSHES], 1).is_err()); // sides past the lump
        assert!(bad(ofs[LUMP_BRUSHSIDES], 1).is_err()); // planeNum
        assert!(bad(ofs[LUMP_SURFACES] + offset_of!(dsurface_t, firstVert), 1).is_err());
        assert!(bad(ofs[LUMP_SURFACES] + offset_of!(dsurface_t, shaderNum), 1).is_err());
        assert!(bad(ofs[LUMP_VISIBILITY], 9).is_err()); // more clusters than bits
        assert!(bad(ofs[LUMP_VISIBILITY] + 4, 2).is_err()); // rows past the lump
        let mut d = good.clone();
        d[ofs[LUMP_ENTITIES] + 2] = b'x';
        assert!(check_bsp(&d).is_err());
    }
}
