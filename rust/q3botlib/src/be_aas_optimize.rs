//! be_aas_optimize.c: strips the AAS data down to what the bots use once
//! the file is loaded (ladder faces and their edges and vertexes), when the
//! "aasoptimize" libvar asks for it before the file is written.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_int, c_void};
use std::mem::size_of;

use crate::l_memory::{FreeMemory, GetClearedMemory};
use crate::shared::*;

// defined in other botlib files
use crate::be_aas_main::{aasworld};

/// GetClearedMemory(n * sizeof(T)) with the C's int count
unsafe fn alloc<T>(n: c_int) -> *mut T {
    GetClearedMemory((n as i64 as u64).wrapping_mul(size_of::<T>() as u64) as _) as *mut T
}

#[no_mangle]
pub extern "C" fn AAS_KeepEdge(_edge: *mut aas_edge_t) -> c_int {
    1
}

#[no_mangle]
pub unsafe extern "C" fn AAS_OptimizeEdge(optimized: *mut optimized_t, edgenum: c_int) -> c_int {
    let optimized = &mut *optimized;
    let edge = &*aasworld.edges.offset(edgenum.wrapping_abs() as isize);
    if AAS_KeepEdge(edge as *const _ as *mut _) == 0 {
        return 0;
    }

    let mut optedgenum = *optimized.edgeoptimizeindex.offset(edgenum.wrapping_abs() as isize);
    if optedgenum != 0 {
        //keep the edge reversed sign
        return if edgenum > 0 { optedgenum } else { optedgenum.wrapping_neg() };
    }

    let optedge = &mut *optimized.edges.offset(optimized.numedges as isize);

    for i in 0..2 {
        let v = edge.v[i] as isize;
        if *optimized.vertexoptimizeindex.offset(v) != 0 {
            optedge.v[i] = *optimized.vertexoptimizeindex.offset(v);
        } else {
            VectorCopy(
                (*aasworld.vertexes.offset(v)).as_ptr(),
                (*optimized.vertexes.offset(optimized.numvertexes as isize)).as_mut_ptr(),
            );
            optedge.v[i] = optimized.numvertexes;
            *optimized.vertexoptimizeindex.offset(v) = optimized.numvertexes;
            optimized.numvertexes += 1;
        }
    }
    *optimized.edgeoptimizeindex.offset(edgenum.wrapping_abs() as isize) = optimized.numedges;
    optedgenum = optimized.numedges;
    optimized.numedges += 1;
    //keep the edge reversed sign
    if edgenum > 0 {
        optedgenum
    } else {
        optedgenum.wrapping_neg()
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_KeepFace(face: *mut aas_face_t) -> c_int {
    if (*face).faceflags & FACE_LADDER == 0 {
        0
    } else {
        1
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_OptimizeFace(optimized: *mut optimized_t, facenum: c_int) -> c_int {
    let face = aasworld.faces.offset(facenum.wrapping_abs() as isize);
    if AAS_KeepFace(face) == 0 {
        return 0;
    }

    let mut optfacenum = *(*optimized).faceoptimizeindex.offset(facenum.wrapping_abs() as isize);
    if optfacenum != 0 {
        //keep the face side sign
        return if facenum > 0 { optfacenum } else { optfacenum.wrapping_neg() };
    }

    let optface = (*optimized).faces.offset((*optimized).numfaces as isize);
    *optface = *face;

    (*optface).numedges = 0;
    (*optface).firstedge = (*optimized).edgeindexsize;
    for i in 0..(*face).numedges.max(0) {
        let edgenum = *aasworld.edgeindex.offset((*face).firstedge.wrapping_add(i) as isize);
        let optedgenum = AAS_OptimizeEdge(optimized, edgenum);
        if optedgenum != 0 {
            *(*optimized)
                .edgeindex
                .offset((*optface).firstedge.wrapping_add((*optface).numedges) as isize) = optedgenum;
            (*optface).numedges += 1;
            (*optimized).edgeindexsize += 1;
        }
    }
    *(*optimized).faceoptimizeindex.offset(facenum.wrapping_abs() as isize) = (*optimized).numfaces;
    optfacenum = (*optimized).numfaces;
    (*optimized).numfaces += 1;
    //keep the face side sign
    if facenum > 0 {
        optfacenum
    } else {
        optfacenum.wrapping_neg()
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_OptimizeArea(optimized: *mut optimized_t, areanum: c_int) {
    let area = aasworld.areas.offset(areanum as isize);
    let optarea = (*optimized).areas.offset(areanum as isize);
    *optarea = *area;

    (*optarea).numfaces = 0;
    (*optarea).firstface = (*optimized).faceindexsize;
    for i in 0..(*area).numfaces.max(0) {
        let facenum = *aasworld.faceindex.offset((*area).firstface.wrapping_add(i) as isize);
        let optfacenum = AAS_OptimizeFace(optimized, facenum);
        if optfacenum != 0 {
            *(*optimized)
                .faceindex
                .offset((*optarea).firstface.wrapping_add((*optarea).numfaces) as isize) = optfacenum;
            (*optarea).numfaces += 1;
            (*optimized).faceindexsize += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_OptimizeAlloc(optimized: *mut optimized_t) {
    let o = &mut *optimized;
    o.vertexes = alloc::<aas_vertex_t>(aasworld.numvertexes);
    o.numvertexes = 0;
    o.edges = alloc::<aas_edge_t>(aasworld.numedges);
    o.numedges = 1; //edge zero is a dummy
    o.edgeindex = alloc::<aas_edgeindex_t>(aasworld.edgeindexsize);
    o.edgeindexsize = 0;
    o.faces = alloc::<aas_face_t>(aasworld.numfaces);
    o.numfaces = 1; //face zero is a dummy
    o.faceindex = alloc::<aas_faceindex_t>(aasworld.faceindexsize);
    o.faceindexsize = 0;
    o.areas = alloc::<aas_area_t>(aasworld.numareas);
    o.numareas = aasworld.numareas;
    //
    o.vertexoptimizeindex = alloc::<c_int>(aasworld.numvertexes);
    o.edgeoptimizeindex = alloc::<c_int>(aasworld.numedges);
    o.faceoptimizeindex = alloc::<c_int>(aasworld.numfaces);
}

#[no_mangle]
pub unsafe extern "C" fn AAS_OptimizeStore(optimized: *mut optimized_t) {
    let o = &mut *optimized;
    macro_rules! store {
        ($p:ident, $n:ident) => {
            if !aasworld.$p.is_null() {
                FreeMemory(aasworld.$p as *mut c_void);
            }
            aasworld.$p = o.$p;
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
    FreeMemory(o.vertexoptimizeindex as *mut c_void);
    FreeMemory(o.edgeoptimizeindex as *mut c_void);
    FreeMemory(o.faceoptimizeindex as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn AAS_Optimize() {
    let mut optimized: optimized_t = std::mem::zeroed();

    AAS_OptimizeAlloc(&mut optimized);
    for i in 1..aasworld.numareas.max(1) {
        AAS_OptimizeArea(&mut optimized, i);
    }
    //reset the reachability face pointers
    for i in 0..aasworld.reachabilitysize.max(0) as usize {
        let r = &mut *aasworld.reachability.add(i);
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
        r.facenum = *optimized.faceoptimizeindex.offset(r.facenum.wrapping_abs() as isize);
        if sign < 0 {
            r.facenum = r.facenum.wrapping_neg();
        }
        let sign = r.edgenum;
        r.edgenum = *optimized.edgeoptimizeindex.offset(r.edgenum.wrapping_abs() as isize);
        if sign < 0 {
            r.edgenum = r.edgenum.wrapping_neg();
        }
    }
    //store the optimized AAS data into aasworld
    AAS_OptimizeStore(&mut optimized);
    //print some nice stuff :)
    bprint!(PRT_MESSAGE, "AAS data optimized.\n");
}
