//! cm_load.c: loading the collision map from a BSP into the clipMap_t's
//! Vecs, the box hull that boxes are traced against, and the map queries.

use q3shared::cvar::CvarCell;
use q3shared::error::ComResult;
use q3shared::global::{Entered, Global};
use q3shared::q_shared::Q_strncpyz;
use q3shared::{c, com_err, Shared};
use std::ffi::{c_char, c_int, c_uint, CStr, CString};
use std::mem::{offset_of, size_of};

use super::patch::{patchCollide_t, CM_ClearLevelPatches, CM_GeneratePatchCollide};
use super::test::CM_FloodAreaConnections;
use super::*;
use crate::common::ERR_DROP;
use crate::cvar::Cvar_Get;
use crate::files::FS_ReadFile;
use crate::md4::block_checksum;
use crate::sys::{
    byte, cArea_t, cLeaf_t, cmodel_t, cplane_t, dbrush_t, dbrushside_t, dheader_t, dleaf_t, dmodel_t, dnode_t, dplane_t,
    drawVert_t, dshader_t, dsurface_t, lump_t, MAX_MAP_AREAS,
};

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
#[derive(Clone)]
pub struct clipMap_t {
    pub name: [c_char; 64],
    pub shaders: Shared<dshader_t>,
    pub numBrushSides: c_int,
    pub brushsides: Shared<cbrushside_t>,
    pub numPlanes: c_int,
    pub planes: Shared<cplane_t>,
    pub nodes: Shared<cNode_t>,
    pub numLeafs: c_int,
    pub leafs: Shared<cLeaf_t>,
    pub numLeafBrushes: c_int,
    pub leafbrushes: Shared<c_int>,
    pub leafsurfaces: Shared<c_int>,
    pub cmodels: Shared<cmodel_t>,
    pub numBrushes: c_int,
    pub brushes: Vec<cbrush_t>,
    pub numClusters: c_int,
    pub clusterBytes: c_int,
    pub visibility: Shared<byte>,
    pub vised: c_int,
    /// the entity lump, with its NUL
    pub entityString: Shared<c_char>,
    pub numAreas: c_int,
    pub areas: Vec<cArea_t>,
    /// numAreas x numAreas
    pub areaPortals: Vec<c_int>,
    /// each surface's patch; None for the other kinds of surface
    pub surfaces: Vec<Option<cPatch_t>>,
    pub floodvalid: c_int,
    pub checkcount: c_int,
    /// the box hull's model (its planes and brush are past the map's own
    /// in the Vecs); the C's static `box_model`, which CM_ClearMap keeps
    pub box_model: cmodel_t,
}

/// cm_local.h's cPatch_t
#[derive(Clone)]
pub struct cPatch_t {
    pub checkcount: c_int,
    pub surfaceFlags: c_int,
    pub contents: c_int,
    pub pc: std::sync::Arc<patchCollide_t>,
}

const ZERO_MODEL: cmodel_t = cmodel_t {
    mins: [0.0; 3],
    maxs: [0.0; 3],
    leaf: cLeaf_t {
        cluster: 0,
        area: 0,
        firstLeafBrush: 0,
        numLeafBrushes: 0,
        firstLeafSurface: 0,
        numLeafSurfaces: 0,
    },
};

impl clipMap_t {
    fn empty() -> clipMap_t {
        clipMap_t {
            name: [0; 64],
            shaders: Default::default(),
            numBrushSides: 0,
            brushsides: Default::default(),
            numPlanes: 0,
            planes: Default::default(),
            nodes: Default::default(),
            numLeafs: 0,
            leafs: Default::default(),
            numLeafBrushes: 0,
            leafbrushes: Default::default(),
            leafsurfaces: Default::default(),
            cmodels: Default::default(),
            numBrushes: 0,
            brushes: Vec::new(),
            numClusters: 0,
            clusterBytes: 0,
            visibility: Default::default(),
            vised: 0,
            entityString: Default::default(),
            numAreas: 0,
            areas: Vec::new(),
            areaPortals: Vec::new(),
            surfaces: Vec::new(),
            floodvalid: 0,
            checkcount: 0,
            box_model: ZERO_MODEL,
        }
    }

    /// The brush's sides: `brushsides[firstSide..firstSide + numsides]`
    #[inline]
    pub fn brush_sides(&self, b: &cbrush_t) -> &[cbrushside_t] {
        &self.brushsides[b.firstSide as usize..(b.firstSide + b.numsides) as usize]
    }

    /// The side's plane
    #[inline]
    pub fn side_plane(&self, s: &cbrushside_t) -> &cplane_t {
        &self.planes[s.plane as usize]
    }

    /// The node's plane
    #[inline]
    pub fn node_plane(&self, n: &cNode_t) -> &cplane_t {
        &self.planes[n.plane as usize]
    }

    /// The index in `brushes` of the leaf's k'th brush:
    /// `leafbrushes[leaf.firstLeafBrush + k]`
    #[inline]
    pub fn leaf_brush_num(&self, leaf: &cLeaf_t, k: c_int) -> usize {
        self.leafbrushes[(leaf.firstLeafBrush + k) as usize] as usize
    }

    /// The index in `surfaces` of the leaf's k'th surface:
    /// `leafsurfaces[leaf.firstLeafSurface + k]`
    #[inline]
    pub fn leaf_surface_num(&self, leaf: &cLeaf_t, k: c_int) -> usize {
        self.leafsurfaces[(leaf.firstLeafSurface + k) as usize] as usize
    }
}

q3shared::global!(static CM: clipMap_t = clipMap_t::empty(););

/// The clip map: an entry point enters once and passes `&mut clipMap_t`
/// down (see mod.rs). Entering twice panics.
#[inline]
pub(crate) fn cm() -> Entered<'static, clipMap_t> {
    CM.enter()
}
pub static cm_noAreas: CvarCell = CvarCell::new();
pub static cm_noCurves: CvarCell = CvarCell::new();
pub static cm_playerCurveClip: CvarCell = CvarCell::new();

/// The collision code's state other than the clip map: the trace
/// counters (com_showtrace's) and the load's checksum.
#[derive(Clone)]
pub(crate) struct CmState {
    pub(crate) c_pointcontents: c_int,
    pub(crate) c_traces: c_int,
    pub(crate) c_brush_traces: c_int,
    pub(crate) c_patch_traces: c_int,
    /// cm_patch.c's c_totalPatchBlocks
    pub(crate) c_total_patch_blocks: c_int,
    last_checksum: c_uint,
}

q3shared::global!(static CMS: CmState = CmState {
    c_pointcontents: 0,
    c_traces: 0,
    c_brush_traces: 0,
    c_patch_traces: 0,
    c_total_patch_blocks: 0,
    last_checksum: 0,
};);

/// The counters, for one statement (nothing in the collision code calls
/// anything that comes back here but Com_Error).
#[inline]
pub(crate) fn cms() -> Entered<'static, CmState> {
    CMS.enter()
}

/// `l->filelen % sizeof(*in)` and `l->filelen / sizeof(*in)`: the lump's
/// record count, or the error of a funny size.
macro_rules! lump_count {
    ($data:expr, $t:ty, $msg:literal) => {{
        if $data.len() % size_of::<$t>() != 0 {
            return com_err!(ERR_DROP, c!($msg));
        }
        ($data.len() / size_of::<$t>()) as c_int
    }};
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

    for (at, n) in nodes.enumerate() {
        // a child node comes after its parent, so the walks down the tree
        // end (a node that is its own descendant would loop CM_PointLeafnum
        // forever; q3map writes parents first)
        let child = |c: i32| if c >= 0 { c as usize > at && index(c, n_nodes) } else { index(-1 - c, n_leafs) };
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

/// A cursor over one record's little-endian ints and floats (LittleLong,
/// LittleFloat), in the order of the record's fields.
struct Rd<'a> {
    d: &'a [u8],
    at: usize,
}

impl Rd<'_> {
    fn int(&mut self) -> c_int {
        let v = bsp_int(self.d, self.at);
        self.at += 4;
        v
    }
    fn float(&mut self) -> f32 {
        f32::from_bits(self.int() as u32)
    }
    fn vec3(&mut self) -> vec3_t {
        [self.float(), self.float(), self.float()]
    }
}

/// The lump's records
fn records(data: &[u8], size: usize) -> impl Iterator<Item = Rd<'_>> {
    data.chunks_exact(size).map(|d| Rd { d, at: 0 })
}

/// The bytes of lump `n` (check_bsp has checked that it lies in the file)
fn lump_data(file: &[u8], n: usize) -> &[u8] {
    let at = offset_of!(dheader_t, lumps) + n * size_of::<lump_t>();
    let ofs = bsp_int(file, at) as usize;
    let len = bsp_int(file, at + 4) as usize;
    &file[ofs..ofs + len]
}

fn CMod_LoadShaders(cm: &mut clipMap_t, data: &[u8]) -> ComResult<()> {
    let count = lump_count!(data, dshader_t, "CMod_LoadShaders: funny lump size");
    if count < 1 {
        return com_err!(ERR_DROP, c!("Map with no shaders"));
    }
    cm.shaders = records(data, size_of::<dshader_t>())
        .map(|mut r| {
            let mut s = dshader_t::default();
            for (o, b) in s.shader.iter_mut().zip(&r.d[..64]) {
                *o = *b as c_char;
            }
            r.at = 64;
            s.surfaceFlags = r.int();
            s.contentFlags = r.int();
            s
        })
        .collect();
    Ok(())
}

fn CMod_LoadSubmodels(cm: &mut clipMap_t, data: &[u8]) -> ComResult<()> {
    let count = lump_count!(data, dmodel_t, "CMod_LoadSubmodels: funny lump size");
    if count < 1 {
        return com_err!(ERR_DROP, c!("Map with no models"));
    }
    if count > MAX_SUBMODELS {
        return com_err!(ERR_DROP, c!("MAX_SUBMODELS exceeded"));
    }

    cm.cmodels = vec![cmodel_t::default(); count as usize].into();
    for (i, mut r) in records(data, size_of::<dmodel_t>()).enumerate() {
        let (mins, maxs) = (r.vec3(), r.vec3());
        let (first_surface, num_surfaces, first_brush, num_brushes) = (r.int(), r.int(), r.int(), r.int());
        let out = &mut cm.cmodels[i];
        for j in 0..3 {
            // spread the mins / maxs by a pixel
            out.mins[j] = mins[j] - 1.0;
            out.maxs[j] = maxs[j] + 1.0;
        }

        if i == 0 {
            continue; // world model doesn't need other info
        }

        // make a "leaf" just to hold the model's brushes and surfaces: its
        // indexes go after the map's (and the box hull's) own
        out.leaf.numLeafBrushes = num_brushes;
        out.leaf.firstLeafBrush = cm.leafbrushes.len() as c_int;
        cm.leafbrushes.extend((0..num_brushes).map(|j| first_brush + j));

        out.leaf.numLeafSurfaces = num_surfaces;
        out.leaf.firstLeafSurface = cm.leafsurfaces.len() as c_int;
        cm.leafsurfaces.extend((0..num_surfaces).map(|j| first_surface + j));
    }
    Ok(())
}

fn CMod_LoadNodes(cm: &mut clipMap_t, data: &[u8]) -> ComResult<()> {
    let count = lump_count!(data, dnode_t, "MOD_LoadBmodel: funny lump size");
    if count < 1 {
        return com_err!(ERR_DROP, c!("Map has no nodes"));
    }
    cm.nodes = records(data, size_of::<dnode_t>())
        .map(|mut r| {
            let plane = r.int();
            cNode_t { plane, children: [r.int(), r.int()] }
        })
        .collect();
    Ok(())
}

/// The brush's bounds from the distances of its first six sides' planes
pub fn CM_BoundBrush(b: &mut cbrush_t, brushsides: &[cbrushside_t], planes: &[cplane_t]) {
    let s = &brushsides[b.firstSide as usize..];
    let dist = |i: usize| planes[s[i].plane as usize].dist;
    b.bounds[0][0] = -dist(0);
    b.bounds[1][0] = dist(1);
    b.bounds[0][1] = -dist(2);
    b.bounds[1][1] = dist(3);
    b.bounds[0][2] = -dist(4);
    b.bounds[1][2] = dist(5);
}

fn CMod_LoadBrushes(cm: &mut clipMap_t, data: &[u8]) -> ComResult<()> {
    let count = lump_count!(data, dbrush_t, "MOD_LoadBmodel: funny lump size");
    cm.brushes = vec![cbrush_t::default(); (BOX_BRUSHES + count) as usize];
    cm.numBrushes = count;

    for (i, mut r) in records(data, size_of::<dbrush_t>()).enumerate() {
        let out = &mut cm.brushes[i];
        out.firstSide = r.int();
        out.numsides = r.int();
        out.shaderNum = r.int();
        if out.shaderNum < 0 || out.shaderNum as usize >= cm.shaders.len() {
            return com_err!(ERR_DROP, c!("CMod_LoadBrushes: bad shaderNum: %i"), out.shaderNum,);
        }
        out.contents = cm.shaders[out.shaderNum as usize].contentFlags;
        CM_BoundBrush(out, &cm.brushsides, &cm.planes);
    }
    Ok(())
}

fn CMod_LoadLeafs(cm: &mut clipMap_t, data: &[u8]) -> ComResult<()> {
    let count = lump_count!(data, dleaf_t, "MOD_LoadBmodel: funny lump size");
    if count < 1 {
        return com_err!(ERR_DROP, c!("Map with no leafs"));
    }
    cm.leafs = vec![cLeaf_t::default(); (BOX_LEAFS + count) as usize].into();
    cm.numLeafs = count;

    for (i, mut r) in records(data, size_of::<dleaf_t>()).enumerate() {
        let (cluster, area) = (r.int(), r.int());
        r.at += 24; // mins, maxs
        let (first_surface, num_surfaces, first_brush, num_brushes) = (r.int(), r.int(), r.int(), r.int());
        cm.leafs[i] = cLeaf_t {
            cluster,
            area,
            firstLeafBrush: first_brush,
            numLeafBrushes: num_brushes,
            firstLeafSurface: first_surface,
            numLeafSurfaces: num_surfaces,
        };
        cm.numClusters = cm.numClusters.max(cluster + 1);
        cm.numAreas = cm.numAreas.max(area + 1);
    }

    let areas = cm.numAreas as usize;
    cm.areas = vec![cArea_t::default(); areas];
    cm.areaPortals = vec![0; areas * areas];
    Ok(())
}

fn CMod_LoadPlanes(cm: &mut clipMap_t, data: &[u8]) -> ComResult<()> {
    let count = lump_count!(data, dplane_t, "MOD_LoadBmodel: funny lump size");
    if count < 1 {
        return com_err!(ERR_DROP, c!("Map with no planes"));
    }
    cm.planes = vec![cplane_t::default(); (BOX_PLANES + count) as usize].into();
    cm.numPlanes = count;

    for (i, mut r) in records(data, size_of::<dplane_t>()).enumerate() {
        let out = &mut cm.planes[i];
        let mut bits = 0;
        out.normal = r.vec3();
        for j in 0..3 {
            if out.normal[j] < 0.0 {
                bits |= 1 << j;
            }
        }
        out.dist = r.float();
        out.type_ = plane_type_for_normal(&out.normal);
        out.signbits = bits;
    }
    Ok(())
}

/// The lump's ints, with `extra` zeros after them.
fn load_ints(data: &[u8], extra: c_int) -> ComResult<Vec<c_int>> {
    let count = lump_count!(data, c_int, "MOD_LoadBmodel: funny lump size");
    let mut v: Vec<c_int> = records(data, 4).map(|mut r| r.int()).collect();
    debug_assert_eq!(v.len(), count as usize);
    v.resize(v.len() + extra as usize, 0);
    Ok(v)
}

fn CMod_LoadLeafBrushes(cm: &mut clipMap_t, data: &[u8]) -> ComResult<()> {
    cm.leafbrushes = load_ints(data, BOX_BRUSHES)?.into();
    cm.numLeafBrushes = cm.leafbrushes.len() as c_int - BOX_BRUSHES;
    Ok(())
}

fn CMod_LoadLeafSurfaces(cm: &mut clipMap_t, data: &[u8]) -> ComResult<()> {
    cm.leafsurfaces = load_ints(data, 0)?.into();
    Ok(())
}

fn CMod_LoadBrushSides(cm: &mut clipMap_t, data: &[u8]) -> ComResult<()> {
    let count = lump_count!(data, dbrushside_t, "MOD_LoadBmodel: funny lump size");
    cm.brushsides = vec![cbrushside_t::default(); (BOX_SIDES + count) as usize].into();
    cm.numBrushSides = count;

    for (i, mut r) in records(data, size_of::<dbrushside_t>()).enumerate() {
        let out = &mut cm.brushsides[i];
        out.plane = r.int();
        out.shaderNum = r.int();
        if out.shaderNum < 0 || out.shaderNum as usize >= cm.shaders.len() {
            return com_err!(ERR_DROP, c!("CMod_LoadBrushSides: bad shaderNum: %i"), out.shaderNum,);
        }
        out.surfaceFlags = cm.shaders[out.shaderNum as usize].surfaceFlags;
    }
    Ok(())
}

fn CMod_LoadEntityString(cm: &mut clipMap_t, data: &[u8]) -> ComResult<()> {
    cm.entityString = data.iter().map(|&b| b as c_char).collect();
    Ok(())
}

fn CMod_LoadVisibility(cm: &mut clipMap_t, data: &[u8]) -> ComResult<()> {
    if data.is_empty() {
        cm.clusterBytes = (cm.numClusters.wrapping_add(31)) & !31;
        cm.visibility = vec![255; cm.clusterBytes.max(0) as usize].into();
        return Ok(());
    }

    cm.vised = 1;
    // check_bsp has checked the header is there
    cm.numClusters = bsp_int(data, 0);
    cm.clusterBytes = bsp_int(data, 4);
    cm.visibility = data[VIS_HEADER as usize..].to_vec().into();
    Ok(())
}

fn CMod_LoadPatches(cm: &mut clipMap_t, surfs: &[u8], verts: &[u8]) -> ComResult<()> {
    let count = lump_count!(surfs, dsurface_t, "MOD_LoadBmodel: funny lump size");
    cm.surfaces = Vec::with_capacity(count as usize);

    lump_count!(verts, drawVert_t, "MOD_LoadBmodel: funny lump size");

    // scan through all the surfaces, but only load patches,
    // not planar faces
    for r in records(surfs, size_of::<dsurface_t>()) {
        let field = |f| bsp_int(r.d, f);
        if field(offset_of!(dsurface_t, surfaceType)) != MST_PATCH {
            cm.surfaces.push(None); // ignore other surfaces
            continue;
        }
        // FIXME: check for non-colliding patches

        // load the full drawverts
        let width = field(offset_of!(dsurface_t, patchWidth));
        let height = field(offset_of!(dsurface_t, patchHeight));
        let c = width.wrapping_mul(height);
        if c > MAX_PATCH_VERTS as c_int {
            return com_err!(ERR_DROP, c!("ParseMesh: MAX_PATCH_VERTS"));
        }

        let first = field(offset_of!(dsurface_t, firstVert)) as usize;
        let points: Vec<vec3_t> = (0..c.max(0) as usize)
            .map(|j| {
                let at = (first + j) * size_of::<drawVert_t>();
                Rd { d: &verts[at..], at: 0 }.vec3()
            })
            .collect();

        let shader = cm.shaders[field(offset_of!(dsurface_t, shaderNum)) as usize];
        // create the internal facet structure
        let pc = CM_GeneratePatchCollide(width, height, &points)?;
        cms().c_total_patch_blocks += pc.blocks;
        cm.surfaces.push(Some(cPatch_t {
            checkcount: 0,
            contents: shader.contentFlags,
            surfaceFlags: shader.surfaceFlags,
            pc: pc.into(),
        }));
    }
    Ok(())
}

/// Does the map's name (as Q_strncpyz'd into `name`) equal `name`?
fn name_is(cm: &clipMap_t, name: &CStr) -> bool {
    let n = cm.name.iter().take_while(|&&c| c != 0).map(|&c| c as u8);
    n.eq(name.to_bytes().iter().copied())
}

/// Loads in the map and all submodels. Returns the BSP's checksum.
pub fn CM_LoadMap(name: &CStr, clientload: c_int) -> ComResult<c_int> {
    if name.to_bytes().is_empty() {
        return com_err!(ERR_DROP, c!("CM_LoadMap: NULL name"));
    }

    cm_noAreas.set(Some(Cvar_Get(c"cm_noAreas", c"0", CVAR_CHEAT)?));
    cm_noCurves.set(Some(Cvar_Get(c"cm_noCurves", c"0", CVAR_CHEAT)?));
    cm_playerCurveClip.set(Some(Cvar_Get(c"cm_playerCurveClip", c"1", CVAR_ARCHIVE | CVAR_CHEAT)?));
    com_dprintf!(c!("CM_LoadMap( %s, %i )\n"), name, clientload);

    if clientload != 0 && name_is(&cm(), name) {
        return Ok(cms().last_checksum as c_int);
    }

    // free old stuff
    CM_ClearMap();

    // load the file
    let Some(file) = FS_ReadFile(name)? else {
        return com_err!(ERR_DROP, c!("Couldn't load %s"), name);
    };

    let checksum = block_checksum(&[&file]);
    cms().last_checksum = checksum;

    load_bsp(&mut cm(), &file, name, clientload)?;
    Ok(checksum as c_int)
}

/// CM_LoadMap from the BSP's bytes
fn load_bsp(cm: &mut clipMap_t, file: &[u8], name: &CStr, clientload: c_int) -> ComResult<()> {
    let version = file.get(..8).map_or(0, |h| bsp_int(h, offset_of!(dheader_t, version)));
    if version != BSP_VERSION {
        return com_err!(
            ERR_DROP,
            c!("CM_LoadMap: %s has wrong version number (%i should be %i)"),
            name,
            version,
            BSP_VERSION,
        );
    }
    if let Err(why) = check_bsp(file) {
        return com_err!(ERR_DROP, c!("CM_LoadMap: %s %s"), name, CString::new(why).unwrap());
    }

    // load into heap
    let l = |n| lump_data(file, n);
    CMod_LoadShaders(cm, l(LUMP_SHADERS))?;
    CMod_LoadLeafs(cm, l(LUMP_LEAFS))?;
    CMod_LoadLeafBrushes(cm, l(LUMP_LEAFBRUSHES))?;
    CMod_LoadLeafSurfaces(cm, l(LUMP_LEAFSURFACES))?;
    CMod_LoadPlanes(cm, l(LUMP_PLANES))?;
    CMod_LoadBrushSides(cm, l(LUMP_BRUSHSIDES))?;
    CMod_LoadBrushes(cm, l(LUMP_BRUSHES))?;
    CMod_LoadSubmodels(cm, l(LUMP_MODELS))?;
    CMod_LoadNodes(cm, l(LUMP_NODES))?;
    CMod_LoadEntityString(cm, l(LUMP_ENTITIES))?;
    CMod_LoadVisibility(cm, l(LUMP_VISIBILITY))?;
    CMod_LoadPatches(cm, l(LUMP_SURFACES), l(LUMP_DRAWVERTS))?;

    CM_InitBoxHull(cm);

    CM_FloodAreaConnections(cm)?;

    // allow this to be cached if it is loaded by the server
    if clientload == 0 {
        Q_strncpyz(&mut cm.name, name);
    }
    Ok(())
}

/// Frees the map; the box hull's model stays, as the C's static.
pub fn CM_ClearMap() {
    CM_ClearLevelPatches();
    let mut cm = cm();
    let box_model = cm.box_model;
    *cm = clipMap_t::empty();
    cm.box_model = box_model;
}

/// The model of a handle, copied out of the map
pub fn clip_handle_to_model(cm: &clipMap_t, handle: c_int) -> ComResult<cmodel_t> {
    if handle < 0 {
        return com_err!(ERR_DROP, c!("CM_ClipHandleToModel: bad handle %i"), handle);
    }
    if let Some(m) = cm.cmodels.get(handle as usize) {
        return Ok(*m);
    }
    if handle == BOX_MODEL_HANDLE {
        return Ok(cm.box_model);
    }
    if handle < MAX_SUBMODELS {
        return com_err!(
            ERR_DROP,
            c!("CM_ClipHandleToModel: bad handle %i < %i < %i"),
            cm.cmodels.len() as c_int,
            handle,
            MAX_SUBMODELS,
        );
    }
    com_err!(ERR_DROP, c!("CM_ClipHandleToModel: bad handle %i"), handle.wrapping_add(MAX_SUBMODELS),)
}

pub fn CM_ClipHandleToModel(handle: c_int) -> ComResult<cmodel_t> {
    clip_handle_to_model(&cm(), handle)
}

pub fn CM_InlineModel(index: c_int) -> ComResult<c_int> {
    if index < 0 || index >= CM_NumInlineModels() {
        return com_err!(ERR_DROP, c!("CM_InlineModel: bad number"));
    }
    Ok(index)
}

pub fn CM_NumInlineModels() -> c_int {
    cm().cmodels.len() as c_int
}

/// The map's entity string (up to its NUL)
pub fn CM_EntityString() -> CString {
    let cm = cm();
    let bytes: Vec<u8> = cm.entityString.iter().map(|&c| c as u8).take_while(|&b| b != 0).collect();
    CString::new(bytes).unwrap()
}

pub fn CM_LeafCluster(leafnum: c_int) -> ComResult<c_int> {
    let cm = cm();
    if leafnum < 0 || leafnum >= cm.numLeafs {
        return com_err!(ERR_DROP, c!("CM_LeafCluster: bad number"));
    }
    Ok(cm.leafs[leafnum as usize].cluster)
}

pub fn CM_LeafArea(leafnum: c_int) -> ComResult<c_int> {
    let cm = cm();
    if leafnum < 0 || leafnum >= cm.numLeafs {
        return com_err!(ERR_DROP, c!("CM_LeafArea: bad number"));
    }
    Ok(cm.leafs[leafnum as usize].area)
}

/// Set up the planes and nodes so that the six floats of a bounding box
/// can just be stored out and get a proper clipping hull structure.
pub fn CM_InitBoxHull(cm: &mut clipMap_t) {
    let (planes, sides, brushes) = (cm.numPlanes as usize, cm.numBrushSides as usize, cm.numBrushes as usize);
    let box_brush = &mut cm.brushes[brushes];
    box_brush.numsides = 6;
    box_brush.firstSide = sides as c_int;
    box_brush.contents = CONTENTS_BODY;

    cm.box_model.leaf.numLeafBrushes = 1;
    cm.box_model.leaf.firstLeafBrush = cm.numLeafBrushes;
    cm.leafbrushes[cm.numLeafBrushes as usize] = cm.numBrushes;

    for i in 0..6 {
        let side = i & 1;

        // brush sides
        let s = &mut cm.brushsides[sides + i];
        s.plane = (planes + i * 2 + side) as c_int;
        s.surfaceFlags = 0;

        // planes
        let p = &mut cm.planes[planes + i * 2];
        p.type_ = (i >> 1) as u8;
        p.signbits = 0;
        p.normal = [0.0; 3];
        p.normal[i >> 1] = 1.0;

        let p = &mut cm.planes[planes + i * 2 + 1];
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
pub fn temp_box_model(cm: &mut clipMap_t, mins: &vec3_t, maxs: &vec3_t, capsule: c_int) -> c_int {
    cm.box_model.mins = *mins;
    cm.box_model.maxs = *maxs;

    if capsule != 0 {
        return CAPSULE_MODEL_HANDLE;
    }

    let dists = [
        maxs[0], -maxs[0], mins[0], -mins[0], maxs[1], -maxs[1], mins[1], -mins[1], maxs[2], -maxs[2], mins[2],
        -mins[2],
    ];
    // (no map: no box hull to set)
    let num_planes = cm.numPlanes as usize;
    let Some(box_brush) = cm.brushes.get_mut(cm.numBrushes as usize) else {
        return BOX_MODEL_HANDLE;
    };
    box_brush.bounds[0] = *mins;
    box_brush.bounds[1] = *maxs;
    for (k, d) in dists.into_iter().enumerate() {
        cm.planes[num_planes + k].dist = d;
    }

    BOX_MODEL_HANDLE
}

pub fn CM_TempBoxModel(mins: &vec3_t, maxs: &vec3_t, capsule: c_int) -> c_int {
    temp_box_model(&mut cm(), mins, maxs, capsule)
}

/// The bounds of a model
pub fn model_bounds(cm: &clipMap_t, model: c_int) -> ComResult<(vec3_t, vec3_t)> {
    let cmod = clip_handle_to_model(cm, model)?;
    Ok((cmod.mins, cmod.maxs))
}

pub fn CM_ModelBounds(model: c_int) -> ComResult<(vec3_t, vec3_t)> {
    model_bounds(&cm(), model)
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

#[cfg(test)]
#[path = "fuzz_bsp.rs"]
mod fuzz_bsp;
