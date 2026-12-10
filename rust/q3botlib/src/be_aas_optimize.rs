//! be_aas_optimize.c: strips the AAS data down to what the bots use once
//! the file is loaded (ladder faces and their edges and vertexes), when the
//! "aasoptimize" libvar asks for it before the file is written.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::c_int;

use crate::shared::*;

// defined in other botlib files
use crate::be_aas_main::{zeroed_vec, AasWorld};

/// be_aas_optimize.c's optimized_t: the optimized lumps being built, and
/// the old numbers' new ones
#[derive(Default)]
pub(crate) struct Optimized {
    numvertexes: c_int,
    vertexes: Vec<aas_vertex_t>,
    numedges: c_int,
    edges: Vec<aas_edge_t>,
    edgeindexsize: c_int,
    edgeindex: Vec<aas_edgeindex_t>,
    numfaces: c_int,
    faces: Vec<aas_face_t>,
    faceindexsize: c_int,
    faceindex: Vec<aas_faceindex_t>,
    numareas: c_int,
    areas: Vec<aas_area_t>,
    vertexoptimizeindex: Vec<c_int>,
    edgeoptimizeindex: Vec<c_int>,
    faceoptimizeindex: Vec<c_int>,
}

pub(crate) fn AAS_KeepEdge(_edge: *mut aas_edge_t) -> c_int {
    1
}

pub(crate) unsafe fn AAS_OptimizeEdge(optimized: &mut Optimized, edgenum: c_int, aasworld: &mut AasWorld) -> c_int {
    let edge = &*aasworld.edges.as_mut_ptr().offset(edgenum.wrapping_abs() as isize);
    if AAS_KeepEdge(edge as *const _ as *mut _) == 0 {
        return 0;
    }

    let mut optedgenum = *optimized.edgeoptimizeindex.as_mut_ptr().offset(edgenum.wrapping_abs() as isize);
    if optedgenum != 0 {
        //keep the edge reversed sign
        return if edgenum > 0 { optedgenum } else { optedgenum.wrapping_neg() };
    }

    let optedge = &mut *optimized.edges.as_mut_ptr().offset(optimized.numedges as isize);

    for i in 0..2 {
        let v = edge.v[i] as isize;
        if *optimized.vertexoptimizeindex.as_mut_ptr().offset(v) != 0 {
            optedge.v[i] = *optimized.vertexoptimizeindex.as_mut_ptr().offset(v);
        } else {
            VectorCopy(
                (*aasworld.vertexes.as_mut_ptr().offset(v)).as_ptr(),
                (*optimized.vertexes.as_mut_ptr().offset(optimized.numvertexes as isize)).as_mut_ptr(),
            );
            optedge.v[i] = optimized.numvertexes;
            *optimized.vertexoptimizeindex.as_mut_ptr().offset(v) = optimized.numvertexes;
            optimized.numvertexes += 1;
        }
    }
    *optimized.edgeoptimizeindex.as_mut_ptr().offset(edgenum.wrapping_abs() as isize) = optimized.numedges;
    optedgenum = optimized.numedges;
    optimized.numedges += 1;
    //keep the edge reversed sign
    if edgenum > 0 {
        optedgenum
    } else {
        optedgenum.wrapping_neg()
    }
}

pub(crate) unsafe fn AAS_KeepFace(face: *mut aas_face_t) -> c_int {
    if (*face).faceflags & FACE_LADDER == 0 {
        0
    } else {
        1
    }
}

pub(crate) unsafe fn AAS_OptimizeFace(optimized: &mut Optimized, facenum: c_int, aasworld: &mut AasWorld) -> c_int {
    let face = aasworld.faces.as_mut_ptr().offset(facenum.wrapping_abs() as isize);
    if AAS_KeepFace(face) == 0 {
        return 0;
    }

    let mut optfacenum = *optimized.faceoptimizeindex.as_mut_ptr().offset(facenum.wrapping_abs() as isize);
    if optfacenum != 0 {
        //keep the face side sign
        return if facenum > 0 { optfacenum } else { optfacenum.wrapping_neg() };
    }

    let optface = optimized.faces.as_mut_ptr().offset(optimized.numfaces as isize);
    *optface = *face;

    (*optface).numedges = 0;
    (*optface).firstedge = optimized.edgeindexsize;
    for i in 0..(*face).numedges.max(0) {
        let edgenum = *aasworld.edgeindex.as_mut_ptr().offset((*face).firstedge.wrapping_add(i) as isize);
        let optedgenum = AAS_OptimizeEdge(optimized, edgenum, aasworld);
        if optedgenum != 0 {
            *(*optimized)
                .edgeindex
                .as_mut_ptr()
                .offset((*optface).firstedge.wrapping_add((*optface).numedges) as isize) = optedgenum;
            (*optface).numedges += 1;
            optimized.edgeindexsize += 1;
        }
    }
    *optimized.faceoptimizeindex.as_mut_ptr().offset(facenum.wrapping_abs() as isize) = optimized.numfaces;
    optfacenum = optimized.numfaces;
    optimized.numfaces += 1;
    //keep the face side sign
    if facenum > 0 {
        optfacenum
    } else {
        optfacenum.wrapping_neg()
    }
}

pub(crate) unsafe fn AAS_OptimizeArea(optimized: &mut Optimized, areanum: c_int, aasworld: &mut AasWorld) {
    let area = aasworld.areas.as_mut_ptr().offset(areanum as isize);
    let optarea = optimized.areas.as_mut_ptr().offset(areanum as isize);
    *optarea = *area;

    (*optarea).numfaces = 0;
    (*optarea).firstface = optimized.faceindexsize;
    for i in 0..(*area).numfaces.max(0) {
        let facenum = *aasworld.faceindex.as_mut_ptr().offset((*area).firstface.wrapping_add(i) as isize);
        let optfacenum = AAS_OptimizeFace(optimized, facenum, aasworld);
        if optfacenum != 0 {
            *(*optimized)
                .faceindex
                .as_mut_ptr()
                .offset((*optarea).firstface.wrapping_add((*optarea).numfaces) as isize) = optfacenum;
            (*optarea).numfaces += 1;
            optimized.faceindexsize += 1;
        }
    }
}

pub(crate) unsafe fn AAS_OptimizeAlloc(optimized: &mut Optimized, aasworld: &mut AasWorld) {
    let o = optimized;
    o.vertexes = zeroed_vec(aasworld.numvertexes as usize);
    o.numvertexes = 0;
    o.edges = zeroed_vec(aasworld.numedges as usize);
    o.numedges = 1; //edge zero is a dummy
    o.edgeindex = zeroed_vec(aasworld.edgeindexsize as usize);
    o.edgeindexsize = 0;
    o.faces = zeroed_vec(aasworld.numfaces as usize);
    o.numfaces = 1; //face zero is a dummy
    o.faceindex = zeroed_vec(aasworld.faceindexsize as usize);
    o.faceindexsize = 0;
    o.areas = zeroed_vec(aasworld.numareas as usize);
    o.numareas = aasworld.numareas;
    //
    o.vertexoptimizeindex = zeroed_vec(aasworld.numvertexes as usize);
    o.edgeoptimizeindex = zeroed_vec(aasworld.numedges as usize);
    o.faceoptimizeindex = zeroed_vec(aasworld.numfaces as usize);
}

pub(crate) unsafe fn AAS_OptimizeStore(optimized: &mut Optimized, aasworld: &mut AasWorld) {
    let o = optimized;
    macro_rules! store {
        ($p:ident, $n:ident) => {
            aasworld.$p = std::mem::take(&mut o.$p);
            aasworld.$n = o.$n;
        };
    }
    //store the optimized vertexes
    store!(vertexes, numvertexes);
    //store the optimized edges
    store!(edges, numedges);
    //store the optimized edge index
    store!(edgeindex, edgeindexsize);
    //store the optimized faces
    store!(faces, numfaces);
    //store the optimized face index
    store!(faceindex, faceindexsize);
    //store the optimized areas
    store!(areas, numareas);
    //free optimize indexes
}

pub(crate) unsafe fn AAS_Optimize(aasworld: &mut AasWorld) {
    let mut optimized = Optimized::default();

    AAS_OptimizeAlloc(&mut optimized, aasworld);
    for i in 1..aasworld.numareas.max(1) {
        AAS_OptimizeArea(&mut optimized, i, aasworld);
    }
    //reset the reachability face pointers
    for i in 0..aasworld.reachabilitysize.max(0) as usize {
        let r = &mut *aasworld.reachability.as_mut_ptr().add(i);
        //NOTE: for TRAVEL_ELEVATOR the facenum is the model number of
        //		the elevator
        if (r.traveltype & TRAVELTYPE_MASK) == TRAVEL_ELEVATOR {
            continue;
        }
        //NOTE: for TRAVEL_JUMPPAD the facenum is the Z velocity and the edgenum is the hor velocity
        if (r.traveltype & TRAVELTYPE_MASK) == TRAVEL_JUMPPAD {
            continue;
        }
        //NOTE: for TRAVEL_FUNCBOB the facenum and edgenum contain other coded information
        if (r.traveltype & TRAVELTYPE_MASK) == TRAVEL_FUNCBOB {
            continue;
        }
        //
        let sign = r.facenum;
        r.facenum = *optimized.faceoptimizeindex.as_mut_ptr().offset(r.facenum.wrapping_abs() as isize);
        if sign < 0 {
            r.facenum = r.facenum.wrapping_neg();
        }
        let sign = r.edgenum;
        r.edgenum = *optimized.edgeoptimizeindex.as_mut_ptr().offset(r.edgenum.wrapping_abs() as isize);
        if sign < 0 {
            r.edgenum = r.edgenum.wrapping_neg();
        }
    }
    //store the optimized AAS data into aasworld
    AAS_OptimizeStore(&mut optimized, aasworld);
    //print some nice stuff :)
    bprint!(PRT_MESSAGE, "AAS data optimized.\n");
}
