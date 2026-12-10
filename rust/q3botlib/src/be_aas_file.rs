//! be_aas_file.c: loading and writing the .aas file (the lumps of the AAS
//! world), and freeing it.
//!
//! On Linux `LittleLong`, `LittleShort` and `LittleFloat` are empty macros,
//! so `AAS_SwapAASData` assigns every field to itself: the port does
//! nothing there.
//!
//! Found in the C, and what the port does instead:
//! - A lump's element count is `length / sizeof(...)` with `length` an int:
//!   a negative length is converted to an unsigned long first and the
//!   quotient cut back to an int. The port computes the same.
//! - A header shorter than `aas_header_t` leaves the rest of the local
//!   uninitialised; the port's header is zeroed (the oracle is built with
//!   -ftrivial-auto-var-init=zero to match).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_uchar, c_void};
use std::mem::size_of;

use crate::l_libvar::LibVarGetString;
use crate::shared::*;

/// (('S'<<24)+('A'<<16)+('A'<<8)+'E')
const AASID: c_int = ((b'S' as c_int) << 24) + ((b'A' as c_int) << 16) + ((b'A' as c_int) << 8) + b'E' as c_int;

// defined in other botlib files
use crate::be_aas_main::{zeroed_vec, AasWorld};

/// LittleLong & co. are empty macros on Linux: every assignment of the C's
/// is `x = x`.
pub(crate) fn AAS_SwapAASData() {}

/// dump the current loaded aas file
pub(crate) unsafe fn AAS_DumpAASData(aasworld: &mut AasWorld) {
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

/// allocate memory and read a lump of a AAS file: a `Vec` of whole `T`s
/// over the C's `length + 1` bytes (a dummy of one `T` for an empty lump),
/// None where the C returns NULL (the seek failed) and for a negative
/// length (which the C hands to the hunk allocator as a huge size: the
/// engine stops with an error there)
pub(crate) unsafe fn AAS_LoadAASLump<T: Copy>(
    fp: fileHandle_t,
    offset: c_int,
    length: c_int,
    lastoffset: &mut c_int,
    aasworld: &mut AasWorld,
) -> Option<Vec<T>> {
    //
    if length == 0 {
        //just alloc a dummy
        return Some(zeroed_vec(1));
    }
    if length < 0 {
        return None;
    }
    //seek to the data
    if offset != *lastoffset {
        bprint!(PRT_WARNING, "AAS file not sequentially read\n");
        if botimport().FS_Seek(fp, offset as _, FS_SEEK_SET) != 0 {
            AAS_Error!(c"can't seek to aas lump\n".as_ptr());
            AAS_DumpAASData(aasworld);
            botimport().FS_FCloseFile(fp);
            return None;
        }
    }
    //allocate memory
    let mut buf = zeroed_vec::<T>((length as usize + 1).div_ceil(size_of::<T>()));
    //read the data
    botimport().FS_Read(buf.as_mut_ptr() as *mut c_void, length, fp);
    *lastoffset = (*lastoffset).wrapping_add(length);
    Some(buf)
}

pub(crate) unsafe fn AAS_DData(data: *mut c_uchar, size: c_int) {
    for i in 0..size.max(0) {
        *data.add(i as usize) ^= ((i as c_uchar) as c_int).wrapping_mul(119) as c_uchar;
    }
}

/// `length / sizeof(T)` as the C computes it (unsigned long), cut to an int
#[inline]
fn count(length: c_int, size: usize) -> c_int {
    ((length as i64 as u64) / size as u64) as c_int
}

/// load an aas file
pub(crate) unsafe fn AAS_LoadAASFile(filename: *mut c_char, aasworld: &mut AasWorld) -> c_int {
    let mut fp: fileHandle_t = 0;
    let mut header: aas_header_t = std::mem::zeroed();

    bprint!(PRT_MESSAGE, "trying to load %s\n", filename);
    //dump current loaded aas file
    AAS_DumpAASData(aasworld);
    //open the file
    botimport().FS_FOpenFile(filename, &mut fp, FS_READ);
    if fp == 0 {
        AAS_Error!(c"can't open %s\n".as_ptr(), filename);
        return BLERR_CANNOTOPENAASFILE;
    }
    //read the header
    botimport().FS_Read(&mut header as *mut _ as *mut c_void, size_of::<aas_header_t>() as c_int, fp);
    let mut lastoffset = size_of::<aas_header_t>() as c_int;
    //check header identification
    if header.ident != AASID {
        AAS_Error!(c"%s is not an AAS file\n".as_ptr(), filename);
        botimport().FS_FCloseFile(fp);
        return BLERR_WRONGAASFILEID;
    }
    //check the version
    //
    if header.version != AASVERSION_OLD && header.version != AASVERSION {
        AAS_Error!(c"aas file %s is version %i, not %i\n".as_ptr(), filename, header.version, AASVERSION);
        botimport().FS_FCloseFile(fp);
        return BLERR_WRONGAASFILEVERSION;
    }
    //
    if header.version == AASVERSION {
        AAS_DData((&mut header as *mut aas_header_t as *mut c_uchar).add(8), (size_of::<aas_header_t>() - 8) as c_int);
    }
    //
    aasworld.bspchecksum = atoi(LibVarGetString(cs!("sv_mapChecksum")));
    if header.bspchecksum != aasworld.bspchecksum {
        AAS_Error!(c"aas file %s is out of date\n".as_ptr(), filename);
        botimport().FS_FCloseFile(fp);
        return BLERR_WRONGAASFILEVERSION;
    }
    //load the lumps:
    macro_rules! lump {
        ($lump:expr, $p:ident, $n:ident, $t:ty) => {
            let offset = header.lumps[$lump as usize].fileofs;
            let length = header.lumps[$lump as usize].filelen;
            let lump = AAS_LoadAASLump::<$t>(fp, offset, length, &mut lastoffset, aasworld);
            aasworld.$n = count(length, size_of::<$t>());
            match lump {
                Some(v) => aasworld.$p = v,
                None => {
                    aasworld.$p = Vec::new();
                    if aasworld.$n != 0 {
                        return BLERR_CANNOTREADAASLUMP;
                    }
                }
            }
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
    //swap everything
    AAS_SwapAASData();
    //aas file is loaded
    aasworld.loaded = qtrue;
    //close the file
    botimport().FS_FCloseFile(fp);
    //
    BLERR_NOERROR
}


pub(crate) unsafe fn AAS_WriteAASLump(
    fp: fileHandle_t,
    h: *mut aas_header_t,
    lumpnum: c_int,
    data: *mut c_void,
    length: c_int, aasworld: &mut AasWorld,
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
    //swap the aas data
    AAS_SwapAASData();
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
                (aasworld.$n as i64 as u64).wrapping_mul(size_of::<$t>() as u64) as c_int, aasworld,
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
    AAS_DData((&mut header as *mut aas_header_t as *mut c_uchar).add(8), (size_of::<aas_header_t>() - 8) as c_int);
    botimport().FS_Write(&header as *const _ as *const c_void, size_of::<aas_header_t>() as c_int, fp);
    //close the file
    botimport().FS_FCloseFile(fp);
    qtrue as qboolean
}
