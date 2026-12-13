//! be_aas_file.c: loading the .aas file (the lumps of the AAS world), and
//! freeing it. The game does not write .aas files: bspc does.
//!
//! The C reads the file lump by lump and trusts it: a lump past the end of
//! the file reads short, and the indexes in the lumps are followed unchecked.
//! The port reads the whole file, and [`check_aas`] refuses one that would
//! take the bot code out of its arrays.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_int, c_uchar, CStr};
use std::mem::size_of;

use crate::l_libvar::LibVarGetString;
use crate::shared::*;

/// (('S'<<24)+('A'<<16)+('A'<<8)+'E')
const AASID: c_int = ((b'S' as c_int) << 24) + ((b'A' as c_int) << 16) + ((b'A' as c_int) << 8) + b'E' as c_int;

// defined in other botlib files
use crate::be_aas_main::{zeroed_vec, AasWorld};

/// dump the current loaded aas file
pub(crate) fn AAS_DumpAASData(aasworld: &mut AasWorld) {
    macro_rules! dump {
        ($n:ident, $p:ident) => {
            aasworld.$n = 0;
            aasworld.$p = Default::default();
        };
    }
    dump!(numbboxes, bboxes);
    dump!(numvertexes, vertexes);
    dump!(numplanes, planes);
    dump!(numedges, edges);
    dump!(edgeindexsize, edgeindex);
    dump!(numfaces, faces);
    dump!(faceindexsize, faceindex);
    dump!(numareas, areas);
    dump!(numareasettings, areasettings);
    dump!(reachabilitysize, reachability);
    dump!(numnodes, nodes);
    dump!(numportals, portals);
    // (the C clears numportals again here, then portalindexsize after)
    dump!(portalindexsize, portalindex);
    dump!(numclusters, clusters);
    //
    aasworld.loaded = qfalse;
    aasworld.initialized = qfalse;
}

/// One of the file's records, read from its bytes as x86 has them
/// (little-endian, the C struct's layout).
trait Record: Default {
    fn read(r: &mut Reader) -> Self;
}

/// The next fields of a record, in order (zero past its end)
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> [u8; N] {
        let (head, rest) = self.0.split_at(N.min(self.0.len()));
        self.0 = rest;
        let mut b = [0u8; N];
        b[..head.len()].copy_from_slice(head);
        b
    }
    fn i(&mut self) -> c_int {
        c_int::from_le_bytes(self.take())
    }
    fn f(&mut self) -> f32 {
        f32::from_le_bytes(self.take())
    }
    fn u16(&mut self) -> u16 {
        u16::from_le_bytes(self.take())
    }
    fn v(&mut self) -> vec3_t {
        [self.f(), self.f(), self.f()]
    }
}

impl Record for c_int {
    fn read(r: &mut Reader) -> Self {
        r.i()
    }
}
impl Record for vec3_t {
    fn read(r: &mut Reader) -> Self {
        r.v()
    }
}
impl Record for aas_bbox_t {
    fn read(r: &mut Reader) -> Self {
        aas_bbox_t { presencetype: r.i(), flags: r.i(), mins: r.v(), maxs: r.v() }
    }
}
impl Record for aas_plane_t {
    fn read(r: &mut Reader) -> Self {
        aas_plane_t { normal: r.v(), dist: r.f(), type_: r.i() }
    }
}
impl Record for aas_edge_t {
    fn read(r: &mut Reader) -> Self {
        aas_edge_t { v: [r.i(), r.i()] }
    }
}
impl Record for aas_face_t {
    fn read(r: &mut Reader) -> Self {
        aas_face_t {
            planenum: r.i(),
            faceflags: r.i(),
            numedges: r.i(),
            firstedge: r.i(),
            frontarea: r.i(),
            backarea: r.i(),
        }
    }
}
impl Record for aas_area_t {
    fn read(r: &mut Reader) -> Self {
        aas_area_t {
            areanum: r.i(),
            numfaces: r.i(),
            firstface: r.i(),
            mins: r.v(),
            maxs: r.v(),
            center: r.v(),
        }
    }
}
impl Record for aas_areasettings_t {
    fn read(r: &mut Reader) -> Self {
        aas_areasettings_t {
            contents: r.i(),
            areaflags: r.i(),
            presencetype: r.i(),
            cluster: r.i(),
            clusterareanum: r.i(),
            numreachableareas: r.i(),
            firstreachablearea: r.i(),
        }
    }
}
impl Record for aas_reachability_t {
    fn read(r: &mut Reader) -> Self {
        aas_reachability_t {
            areanum: r.i(),
            facenum: r.i(),
            edgenum: r.i(),
            start: r.v(),
            end: r.v(),
            traveltype: r.i(),
            traveltime: r.u16(),
        }
    }
}
impl Record for aas_node_t {
    fn read(r: &mut Reader) -> Self {
        aas_node_t { planenum: r.i(), children: [r.i(), r.i()] }
    }
}
impl Record for aas_portal_t {
    fn read(r: &mut Reader) -> Self {
        aas_portal_t { areanum: r.i(), frontcluster: r.i(), backcluster: r.i(), clusterareanum: [r.i(), r.i()] }
    }
}
impl Record for aas_cluster_t {
    fn read(r: &mut Reader) -> Self {
        aas_cluster_t { numareas: r.i(), numreachabilityareas: r.i(), numportals: r.i(), firstportal: r.i() }
    }
}
impl Record for aas_header_t {
    fn read(r: &mut Reader) -> Self {
        let (ident, version, bspchecksum) = (r.i(), r.i(), r.i());
        let lumps = std::array::from_fn(|_| aas_lump_t { fileofs: r.i(), filelen: r.i() });
        aas_header_t { ident, version, bspchecksum, lumps }
    }
}

/// A lump of the file as whole `T`s, in a `Vec` over the C's `length + 1`
/// bytes, or one zeroed `T` for an empty lump, as the C allocates it. None
/// when the lump leaves the file or is not whole records.
fn aas_lump<T: Record + Clone>(file: &[u8], offset: c_int, length: c_int) -> Option<Vec<T>> {
    let (ofs, len) = (usize::try_from(offset).ok()?, usize::try_from(length).ok()?);
    let data = file.get(ofs..ofs.checked_add(len)?)?;
    if len % size_of::<T>() != 0 {
        return None;
    }
    let mut buf: Vec<T> = data.chunks_exact(size_of::<T>()).map(|c| T::read(&mut Reader(c))).collect();
    buf.resize(if len == 0 { 1 } else { (len + 1).div_ceil(size_of::<T>()) }, T::default());
    Some(buf)
}

pub(crate) fn AAS_DData(data: &mut [u8]) {
    for (i, b) in data.iter_mut().enumerate() {
        *b ^= (i as c_uchar).wrapping_mul(119);
    }
}

/// Whether every index the bot code follows lands in what it indexes:
/// edge vertexes, edge and face indexes, face planes, edges and areas, area
/// faces, area reachabilities, clusters and portals, reachability areas,
/// node planes and children, portal areas and clusters, the portal index and
/// cluster portals. An index may land on the zeroed record an empty lump
/// gets (id's optimized files have no vertexes, edges or faces). A child
/// node comes after its parent, so the walks down the tree end. The
/// reversed reachability links AAS_CreateReversedReachability allocates
/// hold every area's reachabilities. All of id's files pass.
pub(crate) fn check_aas(w: &AasWorld) -> Result<(), &'static CStr> {
    const RANGE: &CStr = c"has an index out of range";
    // `first..first + num` inside the lump of `total`
    let span =
        |first: c_int, num: c_int, total: c_int| first >= 0 && num >= 0 && first as i64 + num as i64 <= total as i64;
    // an index into a lump of `total`, or onto the dummy of an empty one
    let index = |i: c_int, total: c_int| i >= 0 && i < total.max(1);
    let signed = |i: c_int, total: c_int| i != c_int::MIN && index(i.abs(), total);
    let ok = |b: bool| if b { Ok(()) } else { Err(RANGE) };

    if w.numareasettings != w.numareas {
        return Err(c"has not one area settings for each area");
    }
    // 1.32 computes missing reachabilities and clusters in the game; here
    // that is bspc's job
    if w.reachabilitysize == 0 {
        return Err(c"has no reachabilities (rebuild it with bspc)");
    }
    if w.numclusters == 0 {
        return Err(c"has no clusters (rebuild it with bspc)");
    }
    for e in &w.edges[..w.numedges as usize] {
        ok(e.v.iter().all(|&v| index(v, w.numvertexes)))?;
    }
    for &e in &w.edgeindex[..w.edgeindexsize as usize] {
        ok(signed(e, w.numedges))?;
    }
    for f in &w.faces[..w.numfaces as usize] {
        ok(index(f.planenum, w.numplanes)
            && span(f.firstedge, f.numedges, w.edgeindexsize)
            && index(f.frontarea, w.numareas)
            && index(f.backarea, w.numareas))?;
    }
    for &f in &w.faceindex[..w.faceindexsize as usize] {
        ok(signed(f, w.numfaces))?;
    }
    for a in &w.areas[..w.numareas as usize] {
        ok(span(a.firstface, a.numfaces, w.faceindexsize))?;
    }
    let clusters = &w.clusters[..w.numclusters as usize];
    let mut links = 0i64;
    for s in &w.areasettings[..w.numareasettings as usize] {
        ok(span(s.firstreachablearea, s.numreachableareas, w.reachabilitysize))?;
        links += s.numreachableareas as i64;
        ok(match s.cluster {
            c if c > 0 => clusters.get(c as usize).is_some_and(|c| index(s.clusterareanum, c.numareas)),
            c => c == 0 || (c != c_int::MIN && c.abs() < w.numportals),
        })?;
    }
    if links > w.reachabilitysize as i64 {
        return Err(c"has more reachabilities from its areas than in its lump");
    }
    for r in &w.reachability[..w.reachabilitysize as usize] {
        ok(index(r.areanum, w.numareas))?;
    }
    for (i, n) in w.nodes[..w.numnodes as usize].iter().enumerate() {
        let child = |c: c_int| match c {
            c if c > 0 => c as usize > i && c < w.numnodes,
            c => c == 0 || signed(c, w.numareas),
        };
        ok(index(n.planenum, w.numplanes) && n.children.iter().all(|&c| child(c)))?;
    }
    // portal 0 is a dummy that nothing reaches
    for p in w.portals[..w.numportals as usize].iter().skip(1) {
        let side = |c: c_int, n: c_int| c > 0 && clusters.get(c as usize).is_some_and(|c| index(n, c.numareas));
        ok(index(p.areanum, w.numareas)
            && side(p.frontcluster, p.clusterareanum[0])
            && side(p.backcluster, p.clusterareanum[1]))?;
    }
    for &p in &w.portalindex[..w.portalindexsize as usize] {
        ok(p > 0 && p < w.numportals)?;
    }
    for c in clusters {
        ok(span(c.firstportal, c.numportals, w.portalindexsize)
            && c.numreachabilityareas >= 0
            && c.numreachabilityareas <= c.numareas)?;
    }
    Ok(())
}

/// Reads the header's lumps out of the file into the world; false when one
/// leaves the file or is not whole records.
fn load_lumps(file: &[u8], header: &aas_header_t, aasworld: &mut AasWorld) -> bool {
    macro_rules! lump {
        ($lump:expr, $p:ident, $n:ident, $t:ty) => {
            let l = header.lumps[$lump as usize];
            let Some(v) = aas_lump::<$t>(file, l.fileofs, l.filelen) else { return false };
            aasworld.$n = (l.filelen as usize / size_of::<$t>()) as c_int;
            aasworld.$p = v.into();
        };
    }
    //bounding boxes
    lump!(AASLUMP_BBOXES, bboxes, numbboxes, aas_bbox_t);
    //vertexes
    lump!(AASLUMP_VERTEXES, vertexes, numvertexes, aas_vertex_t);
    //planes
    lump!(AASLUMP_PLANES, planes, numplanes, aas_plane_t);
    //edges
    lump!(AASLUMP_EDGES, edges, numedges, aas_edge_t);
    //edgeindex
    lump!(AASLUMP_EDGEINDEX, edgeindex, edgeindexsize, aas_edgeindex_t);
    //faces
    lump!(AASLUMP_FACES, faces, numfaces, aas_face_t);
    //faceindex
    lump!(AASLUMP_FACEINDEX, faceindex, faceindexsize, aas_faceindex_t);
    //convex areas
    lump!(AASLUMP_AREAS, areas, numareas, aas_area_t);
    //area settings
    lump!(AASLUMP_AREASETTINGS, areasettings, numareasettings, aas_areasettings_t);
    //reachability list
    lump!(AASLUMP_REACHABILITY, reachability, reachabilitysize, aas_reachability_t);
    //nodes
    lump!(AASLUMP_NODES, nodes, numnodes, aas_node_t);
    //cluster portals
    lump!(AASLUMP_PORTALS, portals, numportals, aas_portal_t);
    //cluster portal index
    lump!(AASLUMP_PORTALINDEX, portalindex, portalindexsize, aas_portalindex_t);
    //clusters
    lump!(AASLUMP_CLUSTERS, clusters, numclusters, aas_cluster_t);
    true
}

/// load an aas file
pub(crate) fn AAS_LoadAASFile(filename: &CStr, aasworld: &mut AasWorld) -> c_int {
    let mut fp: fileHandle_t = 0;

    bprint!(PRT_MESSAGE, c"trying to load %s\n", filename);
    //dump current loaded aas file
    AAS_DumpAASData(aasworld);
    //open the file
    let length = botimport().FS_FOpenFile(filename, &mut fp, FS_READ);
    if fp == 0 {
        AAS_Error!(c"can't open %s\n", filename);
        return BLERR_CANNOTOPENAASFILE;
    }
    let mut file = vec![0u8; length.max(0) as usize];
    botimport().FS_Read(&mut file, fp);
    botimport().FS_FCloseFile(fp);
    //read the header (zeroed past a short file)
    let mut hbytes = [0u8; size_of::<aas_header_t>()];
    let n = file.len().min(hbytes.len());
    hbytes[..n].copy_from_slice(&file[..n]);
    let mut header = aas_header_t::read(&mut Reader(&hbytes));
    //check header identification
    if header.ident != AASID {
        AAS_Error!(c"%s is not an AAS file\n", filename);
        return BLERR_WRONGAASFILEID;
    }
    //check the version
    //
    if header.version != AASVERSION_OLD && header.version != AASVERSION {
        AAS_Error!(c"aas file %s is version %i, not %i\n", filename, header.version, AASVERSION);
        return BLERR_WRONGAASFILEVERSION;
    }
    //
    if header.version == AASVERSION {
        AAS_DData(&mut hbytes[8..]);
        header = aas_header_t::read(&mut Reader(&hbytes));
    }
    //
    aasworld.bspchecksum = c_atoi(&LibVarGetString(c"sv_mapChecksum"));
    if header.bspchecksum != aasworld.bspchecksum {
        AAS_Error!(c"aas file %s is out of date\n", filename);
        return BLERR_WRONGAASFILEVERSION;
    }
    //load the lumps
    if !load_lumps(&file, &header, aasworld) {
        AAS_Error!(c"aas file %s has a lump past the end of the file or of a funny size\n", filename);
        AAS_DumpAASData(aasworld);
        return BLERR_CANNOTREADAASLUMP;
    }
    if let Err(e) = check_aas(aasworld) {
        AAS_Error!(c"aas file %s %s\n", filename, e);
        AAS_DumpAASData(aasworld);
        return BLERR_CANNOTREADAASLUMP;
    }
    //aas file is loaded
    aasworld.loaded = qtrue;
    //
    BLERR_NOERROR
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two areas in one cluster, one face between them over one edge, one
    /// node with both areas under it, and a reachability each way.
    fn world() -> AasWorld {
        let mut w = AasWorld::default();
        macro_rules! set {
            ($n:ident, $p:ident, $v:expr) => {
                w.$p = ($v).into();
                w.$n = w.$p.len() as c_int;
            };
        }
        set!(numvertexes, vertexes, vec![[0.0; 3]; 2]);
        set!(numplanes, planes, vec![aas_plane_t::default(); 2]);
        set!(numedges, edges, vec![aas_edge_t { v: [0, 0] }, aas_edge_t { v: [0, 1] }]);
        set!(edgeindexsize, edgeindex, vec![1]);
        let face =
            aas_face_t { planenum: 0, numedges: 1, firstedge: 0, frontarea: 1, backarea: 2, ..Default::default() };
        set!(numfaces, faces, vec![aas_face_t::default(), face]);
        set!(faceindexsize, faceindex, vec![1, -1]);
        let area = |firstface| aas_area_t { numfaces: 1, firstface, ..Default::default() };
        set!(numareas, areas, vec![aas_area_t::default(), area(0), area(1)]);
        let settings = |clusterareanum, firstreachablearea| aas_areasettings_t {
            cluster: 1,
            clusterareanum,
            numreachableareas: 1,
            firstreachablearea,
            ..Default::default()
        };
        set!(numareasettings, areasettings, vec![aas_areasettings_t::default(), settings(0, 0), settings(1, 1)]);
        let reach = |areanum| aas_reachability_t { areanum, ..Default::default() };
        set!(reachabilitysize, reachability, vec![reach(2), reach(1)]);
        set!(numnodes, nodes, vec![aas_node_t::default(), aas_node_t { planenum: 1, children: [-1, -2] }]);
        set!(numportals, portals, vec![aas_portal_t::default()]);
        let cluster = aas_cluster_t { numareas: 2, numreachabilityareas: 2, ..Default::default() };
        set!(numclusters, clusters, vec![aas_cluster_t::default(), cluster]);
        w
    }

    #[test]
    fn check_aas_bounds() {
        assert_eq!(check_aas(&world()), Ok(()));
        let bad = |f: fn(&mut AasWorld)| {
            let mut w = world();
            f(&mut w);
            check_aas(&w).is_err()
        };
        assert!(bad(|w| w.edges[1].v[1] = 2));
        assert!(bad(|w| w.edgeindex[0] = -2));
        assert!(bad(|w| w.edgeindex[0] = c_int::MIN));
        assert!(bad(|w| w.faces[1].planenum = 2));
        assert!(bad(|w| w.faces[1].numedges = 2));
        assert!(bad(|w| w.faces[1].backarea = 3));
        assert!(bad(|w| w.faceindex[1] = 2));
        assert!(bad(|w| w.areas[2].firstface = 2));
        assert!(bad(|w| w.numareasettings = 2));
        assert!(bad(|w| w.areasettings[2].firstreachablearea = 2));
        assert!(bad(|w| (w.areasettings[2].firstreachablearea, w.areasettings[2].numreachableareas) = (0, 2)));
        assert!(bad(|w| w.areasettings[2].clusterareanum = 2));
        assert!(bad(|w| w.areasettings[2].cluster = 2));
        assert!(bad(|w| w.areasettings[2].cluster = -1)); // portal 0, the dummy
        assert!(bad(|w| w.reachability[0].areanum = 3));
        assert!(bad(|w| w.nodes[1].children[0] = 1)); // itself
        assert!(bad(|w| w.nodes[1].children[1] = -3));
        assert!(bad(|w| w.clusters[1].numreachabilityareas = 3));
        assert!(bad(|w| w.clusters[1].numportals = 1));
        assert!(bad(|w| (
            w.reachabilitysize,
            w.areasettings[1].numreachableareas,
            w.areasettings[2].numreachableareas
        ) = (0, 0, 0)));
        assert!(bad(|w| w.numclusters = 0));
    }

    /// An empty lump is one zeroed record, which index 0 may land on.
    #[test]
    fn aas_lump_bounds() {
        let file = [7u8; 16];
        assert_eq!(aas_lump::<c_int>(&file, 4, 8).map(|v| v.len()), Some(3)); // the C's length + 1 bytes
        assert_eq!(aas_lump::<c_int>(&file, 4, 0), Some(vec![0]));
        assert!(aas_lump::<c_int>(&file, 4, 6).is_none());
        assert!(aas_lump::<c_int>(&file, 12, 8).is_none());
        assert!(aas_lump::<c_int>(&file, -4, 8).is_none());
        assert!(aas_lump::<c_int>(&file, 4, -4).is_none());
    }
}

#[cfg(test)]
#[path = "fuzz_aas.rs"]
mod fuzz_aas;
