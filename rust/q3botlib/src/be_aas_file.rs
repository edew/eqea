//! be_aas_file.c: loading and writing the .aas file (the lumps of the AAS
//! world), and freeing it.
//!
//! The C reads the file lump by lump and trusts it: a lump past the end of
//! the file reads short, and the indexes in the lumps are followed unchecked.
//! The port reads the whole file, and [`check_aas`] refuses one that would
//! take the bot code out of its arrays.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_uchar, c_void, CStr};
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
            aasworld.$p = Vec::new();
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
    aasworld.savefile = qfalse;
}

/// A lump of the file as whole `T`s, in a `Vec` over the C's `length + 1`
/// bytes, or one zeroed `T` for an empty lump, as the C allocates it. None
/// when the lump leaves the file or is not whole records.
fn aas_lump<T: Copy>(file: &[u8], offset: c_int, length: c_int) -> Option<Vec<T>> {
    let (ofs, len) = (usize::try_from(offset).ok()?, usize::try_from(length).ok()?);
    let data = file.get(ofs..ofs.checked_add(len)?)?;
    if len % size_of::<T>() != 0 {
        return None;
    }
    let mut buf = zeroed_vec::<T>(if len == 0 { 1 } else { (len + 1).div_ceil(size_of::<T>()) });
    // SAFETY: buf holds at least len bytes, and T is one of the file's plain
    // structs, for which any bytes are a value
    unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), buf.as_mut_ptr() as *mut u8, len) };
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
            aasworld.$p = v;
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
pub(crate) unsafe fn AAS_LoadAASFile(filename: *mut c_char, aasworld: &mut AasWorld) -> c_int {
    let mut fp: fileHandle_t = 0;

    bprint!(PRT_MESSAGE, "trying to load %s\n", filename);
    //dump current loaded aas file
    AAS_DumpAASData(aasworld);
    //open the file
    let length = botimport().FS_FOpenFile(filename, &mut fp, FS_READ);
    if fp == 0 {
        AAS_Error!(c"can't open %s\n".as_ptr(), filename);
        return BLERR_CANNOTOPENAASFILE;
    }
    let mut file = vec![0u8; length.max(0) as usize];
    botimport().FS_Read(file.as_mut_ptr() as *mut c_void, length.max(0), fp);
    botimport().FS_FCloseFile(fp);
    //read the header (zeroed past a short file)
    let mut header: aas_header_t = std::mem::zeroed();
    let n = file.len().min(size_of::<aas_header_t>());
    std::ptr::copy_nonoverlapping(file.as_ptr(), &mut header as *mut _ as *mut u8, n);
    //check header identification
    if header.ident != AASID {
        AAS_Error!(c"%s is not an AAS file\n".as_ptr(), filename);
        return BLERR_WRONGAASFILEID;
    }
    //check the version
    //
    if header.version != AASVERSION_OLD && header.version != AASVERSION {
        AAS_Error!(c"aas file %s is version %i, not %i\n".as_ptr(), filename, header.version, AASVERSION);
        return BLERR_WRONGAASFILEVERSION;
    }
    //
    if header.version == AASVERSION {
        let bytes =
            std::slice::from_raw_parts_mut(&mut header as *mut aas_header_t as *mut u8, size_of::<aas_header_t>());
        AAS_DData(&mut bytes[8..]);
    }
    //
    aasworld.bspchecksum = atoi(LibVarGetString(cs!("sv_mapChecksum")));
    if header.bspchecksum != aasworld.bspchecksum {
        AAS_Error!(c"aas file %s is out of date\n".as_ptr(), filename);
        return BLERR_WRONGAASFILEVERSION;
    }
    //load the lumps
    if !load_lumps(&file, &header, aasworld) {
        AAS_Error!(c"aas file %s has a lump past the end of the file or of a funny size\n".as_ptr(), filename);
        AAS_DumpAASData(aasworld);
        return BLERR_CANNOTREADAASLUMP;
    }
    if let Err(e) = check_aas(aasworld) {
        AAS_Error!(c"aas file %s %s\n".as_ptr(), filename, e.as_ptr());
        AAS_DumpAASData(aasworld);
        return BLERR_CANNOTREADAASLUMP;
    }
    //aas file is loaded
    aasworld.loaded = qtrue;
    //
    BLERR_NOERROR
}

pub(crate) unsafe fn AAS_WriteAASLump(
    fp: fileHandle_t,
    h: *mut aas_header_t,
    lumpnum: c_int,
    data: *mut c_void,
    length: c_int,
    aasworld: &mut AasWorld,
) -> c_int {
    let lump = &mut (*h).lumps[lumpnum as usize];

    lump.fileofs = aasworld.AAS_WriteAASLump_offset; //LittleLong(ftell(fp));
    lump.filelen = length;

    if length > 0 {
        botimport().FS_Write(data, length, fp);
    }

    aasworld.AAS_WriteAASLump_offset = aasworld.AAS_WriteAASLump_offset.wrapping_add(length);

    qtrue
}

/// aas data is useless after writing to file because it is byte swapped
pub(crate) unsafe fn AAS_WriteAASFile(filename: *mut c_char, aasworld: &mut AasWorld) -> qboolean {
    let mut header: aas_header_t = std::mem::zeroed();
    let mut fp: fileHandle_t = 0;

    bprint!(PRT_MESSAGE, "writing %s\n", filename);
    //initialize the file header
    header.ident = AASID;
    header.version = AASVERSION;
    header.bspchecksum = aasworld.bspchecksum;
    //open a new file
    botimport().FS_FOpenFile(filename, &mut fp, FS_WRITE);
    if fp == 0 {
        bprint!(PRT_ERROR, "error opening %s\n", filename);
        return qfalse as qboolean;
    }
    //write the header
    botimport().FS_Write(&header as *const _ as *const c_void, size_of::<aas_header_t>() as c_int, fp);
    aasworld.AAS_WriteAASLump_offset = size_of::<aas_header_t>() as c_int;
    //add the data lumps to the file
    macro_rules! lump {
        ($lump:expr, $p:ident, $n:ident, $t:ty) => {
            if AAS_WriteAASLump(
                fp,
                &mut header,
                $lump,
                aasworld.$p.as_mut_ptr() as *mut c_void,
                (aasworld.$n as i64 as u64).wrapping_mul(size_of::<$t>() as u64) as c_int,
                aasworld,
            ) == 0
            {
                return qfalse as qboolean;
            }
        };
    }
    lump!(AASLUMP_BBOXES, bboxes, numbboxes, aas_bbox_t);
    lump!(AASLUMP_VERTEXES, vertexes, numvertexes, aas_vertex_t);
    lump!(AASLUMP_PLANES, planes, numplanes, aas_plane_t);
    lump!(AASLUMP_EDGES, edges, numedges, aas_edge_t);
    lump!(AASLUMP_EDGEINDEX, edgeindex, edgeindexsize, aas_edgeindex_t);
    lump!(AASLUMP_FACES, faces, numfaces, aas_face_t);
    lump!(AASLUMP_FACEINDEX, faceindex, faceindexsize, aas_faceindex_t);
    lump!(AASLUMP_AREAS, areas, numareas, aas_area_t);
    lump!(AASLUMP_AREASETTINGS, areasettings, numareasettings, aas_areasettings_t);
    lump!(AASLUMP_REACHABILITY, reachability, reachabilitysize, aas_reachability_t);
    lump!(AASLUMP_NODES, nodes, numnodes, aas_node_t);
    lump!(AASLUMP_PORTALS, portals, numportals, aas_portal_t);
    lump!(AASLUMP_PORTALINDEX, portalindex, portalindexsize, aas_portalindex_t);
    lump!(AASLUMP_CLUSTERS, clusters, numclusters, aas_cluster_t);
    //rewrite the header with the added lumps
    botimport().FS_Seek(fp, 0, FS_SEEK_SET);
    let bytes = std::slice::from_raw_parts_mut(&mut header as *mut aas_header_t as *mut u8, size_of::<aas_header_t>());
    AAS_DData(&mut bytes[8..]);
    botimport().FS_Write(&header as *const _ as *const c_void, size_of::<aas_header_t>() as c_int, fp);
    //close the file
    botimport().FS_FCloseFile(fp);
    qtrue as qboolean
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two areas in one cluster, one face between them over one edge, one
    /// node with both areas under it, and a reachability each way.
    fn world() -> AasWorld {
        let mut w = AasWorld::new();
        macro_rules! set {
            ($n:ident, $p:ident, $v:expr) => {
                w.$p = $v;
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
