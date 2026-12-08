//! be_aas_sample.c: sampling the AAS world: the area a point is in, traces
//! of a client bounding box and of a line through the AAS BSP tree, the
//! areas faces and planes, and linking entities into the areas they touch
//! (the link heap).
//!
//! Found in the C, and what the port does instead:
//! - `AAS_PointReachabilityAreaIndex` for a point in a cluster portal area
//!   replaces `cluster` by the portal's front cluster and then reads
//!   `aasworld.portals[-cluster]` with that (positive) cluster, an index
//!   before the portal array. The port reads the portal it meant,
//!   `portals[-(original cluster)]`.
//! - `AAS_InitAASLinkHeap` with "max_aaslinks" below 1 writes
//!   `linkheap[0]` and `linkheap[-1]` of an empty heap. The port leaves an
//!   empty heap without free links (with 1 the C only forms the pointer
//!   `&linkheap[-1]`, which the port forms too, wrapping, never read).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_int, c_ulong};
use std::mem::size_of;

use crate::l_libvar::LibVarValue;
use crate::l_memory::{FreeMemory, GetClearedHunkMemory, GetHunkMemory};
use crate::shared::*;
use q3shared::c_ftoi;

// defined in other botlib files
use crate::be_aas_bspq3::{AAS_EntityCollision};
use crate::be_aas_main::{aasworld};
use crate::be_aas_reach::{AAS_AreaReachability};

const BBOX_NORMAL_EPSILON: f64 = 0.001;
const ON_EPSILON: c_int = 0; //0.0005
const TRACEPLANE_EPSILON: f64 = 0.125;

// surfaceflags.h
const CONTENTS_SOLID: c_int = 1;
const CONTENTS_PLAYERCLIP: c_int = 0x10000;

#[no_mangle]
pub static mut numaaslinks: c_int = 0;

#[no_mangle]
pub unsafe extern "C" fn AAS_PresenceTypeBoundingBox(presencetype: c_int, mins: *mut f32, maxs: *mut f32) {
    let index;
    //bounding box size for each presence type
    let boxmins: [vec3_t; 3] = [[0.0, 0.0, 0.0], [-15.0, -15.0, -24.0], [-15.0, -15.0, -24.0]];
    let boxmaxs: [vec3_t; 3] = [[0.0, 0.0, 0.0], [15.0, 15.0, 32.0], [15.0, 15.0, 8.0]];

    if presencetype == PRESENCE_NORMAL {
        index = 1;
    } else if presencetype == PRESENCE_CROUCH {
        index = 2;
    } else {
        bprint!(PRT_FATAL, "AAS_PresenceTypeBoundingBox: unknown presence type\n");
        index = 2;
    }
    VectorCopy(boxmins[index].as_ptr(), mins);
    VectorCopy(boxmaxs[index].as_ptr(), maxs);
}

#[no_mangle]
pub unsafe extern "C" fn AAS_InitAASLinkHeap() {
    let mut max_aaslinks = aasworld.linkheapsize;
    //if there's no link heap present
    if aasworld.linkheap.is_null() {
        max_aaslinks = c_ftoi(LibVarValue(cs!("max_aaslinks"), cs!("6144")));
        if max_aaslinks < 0 {
            max_aaslinks = 0;
        }
        aasworld.linkheapsize = max_aaslinks;
        aasworld.linkheap =
            GetHunkMemory((max_aaslinks as c_ulong).wrapping_mul(size_of::<aas_link_t>() as c_ulong)) as *mut aas_link_t;
    }
    let heap = aasworld.linkheap;
    if max_aaslinks < 1 {
        // an empty heap: the C writes linkheap[0] and linkheap[-1]
        aasworld.freelinks = null_mut();
        numaaslinks = max_aaslinks;
        return;
    }
    //link the links on the heap
    (*heap).prev_ent = null_mut();
    (*heap).next_ent = heap.wrapping_add(1);
    for i in 1..(max_aaslinks - 1) as usize {
        (*heap.add(i)).prev_ent = heap.add(i - 1);
        (*heap.add(i)).next_ent = heap.add(i + 1);
    }
    let last = (max_aaslinks - 1) as isize;
    (*heap.offset(last)).prev_ent = heap.wrapping_offset(last - 1);
    (*heap.offset(last)).next_ent = null_mut();
    //pointer to the first free link
    aasworld.freelinks = heap;
    //
    numaaslinks = max_aaslinks;
}

#[no_mangle]
pub unsafe extern "C" fn AAS_FreeAASLinkHeap() {
    if !aasworld.linkheap.is_null() {
        FreeMemory(aasworld.linkheap as _);
    }
    aasworld.linkheap = null_mut();
    aasworld.linkheapsize = 0;
}

#[no_mangle]
pub unsafe extern "C" fn AAS_AllocAASLink() -> *mut aas_link_t {
    let link = aasworld.freelinks;
    if link.is_null() {
        if bot_developer != 0 {
            bprint!(PRT_FATAL, "empty aas link heap\n");
        }
        return null_mut();
    }
    if !aasworld.freelinks.is_null() {
        aasworld.freelinks = (*aasworld.freelinks).next_ent;
    }
    if !aasworld.freelinks.is_null() {
        (*aasworld.freelinks).prev_ent = null_mut();
    }
    numaaslinks = numaaslinks.wrapping_sub(1);
    link
}

#[no_mangle]
pub unsafe extern "C" fn AAS_DeAllocAASLink(link: *mut aas_link_t) {
    if !aasworld.freelinks.is_null() {
        (*aasworld.freelinks).prev_ent = link;
    }
    (*link).prev_ent = null_mut();
    (*link).next_ent = aasworld.freelinks;
    (*link).prev_area = null_mut();
    (*link).next_area = null_mut();
    aasworld.freelinks = link;
    numaaslinks = numaaslinks.wrapping_add(1);
}

#[no_mangle]
pub unsafe extern "C" fn AAS_InitAASLinkedEntities() {
    if aasworld.loaded == 0 {
        return;
    }
    if !aasworld.arealinkedentities.is_null() {
        FreeMemory(aasworld.arealinkedentities as _);
    }
    aasworld.arealinkedentities = GetClearedHunkMemory(
        (aasworld.numareas as c_ulong).wrapping_mul(size_of::<*mut aas_link_t>() as c_ulong),
    ) as *mut *mut aas_link_t;
}

#[no_mangle]
pub unsafe extern "C" fn AAS_FreeAASLinkedEntities() {
    if !aasworld.arealinkedentities.is_null() {
        FreeMemory(aasworld.arealinkedentities as _);
    }
    aasworld.arealinkedentities = null_mut();
}

/// returns the AAS area the point is in
#[no_mangle]
pub unsafe extern "C" fn AAS_PointAreaNum(point: *mut f32) -> c_int {
    if aasworld.loaded == 0 {
        bprint!(PRT_ERROR, "AAS_PointAreaNum: aas not loaded\n");
        return 0;
    }

    //start with node 1 because node zero is a dummy used for solid leafs
    let mut nodenum: c_int = 1;
    while nodenum > 0 {
        let node = aasworld.nodes.add(nodenum as usize);
        let plane = aasworld.planes.offset((*node).planenum as isize);
        let dist = DotProduct(point, (*plane).normal.as_ptr()) - (*plane).dist;
        if dist > 0.0 {
            nodenum = (*node).children[0];
        } else {
            nodenum = (*node).children[1];
        }
    }
    if nodenum == 0 {
        return 0;
    }
    nodenum.wrapping_neg()
}

#[no_mangle]
pub unsafe extern "C" fn AAS_PointReachabilityAreaIndex(origin: *mut f32) -> c_int {
    if aasworld.initialized == 0 {
        return 0;
    }

    if origin.is_null() {
        let mut index: c_int = 0;
        for i in 0..aasworld.numclusters.max(0) as usize {
            index = index.wrapping_add((*aasworld.clusters.add(i)).numreachabilityareas);
        }
        return index;
    }

    let mut areanum = AAS_PointAreaNum(origin);
    if areanum == 0 || AAS_AreaReachability(areanum) == 0 {
        return 0;
    }
    let mut cluster = (*aasworld.areasettings.offset(areanum as isize)).cluster;
    areanum = (*aasworld.areasettings.offset(areanum as isize)).clusterareanum;
    if cluster < 0 {
        // the C indexes the portals with the front cluster here (see the
        // module doc)
        let portal = aasworld.portals.offset(-(cluster as isize));
        cluster = (*portal).frontcluster;
        areanum = (*portal).clusterareanum[0];
    }

    let mut index: c_int = 0;
    for i in 0..cluster.max(0) as usize {
        index = index.wrapping_add((*aasworld.clusters.add(i)).numreachabilityareas);
    }
    index = index.wrapping_add(areanum);
    index
}

#[no_mangle]
pub unsafe extern "C" fn AAS_AreaCluster(areanum: c_int) -> c_int {
    if areanum <= 0 || areanum >= aasworld.numareas {
        bprint!(PRT_ERROR, "AAS_AreaCluster: invalid area number\n");
        return 0;
    }
    (*aasworld.areasettings.add(areanum as usize)).cluster
}

/// returns the presence types of the given area
#[no_mangle]
pub unsafe extern "C" fn AAS_AreaPresenceType(areanum: c_int) -> c_int {
    if aasworld.loaded == 0 {
        return 0;
    }
    if areanum <= 0 || areanum >= aasworld.numareas {
        bprint!(PRT_ERROR, "AAS_AreaPresenceType: invalid area number\n");
        return 0;
    }
    (*aasworld.areasettings.add(areanum as usize)).presencetype
}

/// returns the presence type at the given point
#[no_mangle]
pub unsafe extern "C" fn AAS_PointPresenceType(point: *mut f32) -> c_int {
    if aasworld.loaded == 0 {
        return 0;
    }

    let areanum = AAS_PointAreaNum(point);
    if areanum == 0 {
        return PRESENCE_NONE;
    }
    (*aasworld.areasettings.offset(areanum as isize)).presencetype
}

/// calculates the minimum distance between the origin of the box and the
/// given plane when both will collide on the given side of the plane
#[no_mangle]
pub unsafe extern "C" fn AAS_BoxOriginDistanceFromPlane(normal: *mut f32, mins: *mut f32, maxs: *mut f32, side: c_int) -> vec_t {
    let mut v1: vec3_t = [0.0; 3];
    let mut v2: vec3_t = [0.0; 3];

    //swap maxs and mins when on the other side of the plane
    if side != 0 {
        //get a point of the box that would be one of the first
        //to collide with the plane
        for i in 0..3 {
            if *normal.add(i) as f64 > BBOX_NORMAL_EPSILON {
                v1[i] = *maxs.add(i);
            } else if (*normal.add(i) as f64) < -BBOX_NORMAL_EPSILON {
                v1[i] = *mins.add(i);
            } else {
                v1[i] = 0.0;
            }
        }
    } else {
        //get a point of the box that would be one of the first
        //to collide with the plane
        for i in 0..3 {
            if *normal.add(i) as f64 > BBOX_NORMAL_EPSILON {
                v1[i] = *mins.add(i);
            } else if (*normal.add(i) as f64) < -BBOX_NORMAL_EPSILON {
                v1[i] = *maxs.add(i);
            } else {
                v1[i] = 0.0;
            }
        }
    }
    //
    VectorCopy(normal, v2.as_mut_ptr());
    VectorInverse(v2.as_mut_ptr());
    DotProduct(v1.as_ptr(), v2.as_ptr())
}

#[no_mangle]
pub unsafe extern "C" fn AAS_AreaEntityCollision(
    areanum: c_int,
    start: *mut f32,
    end: *mut f32,
    presencetype: c_int,
    passent: c_int,
    trace: *mut aas_trace_t,
) -> qboolean {
    let mut boxmins: vec3_t = [0.0; 3];
    let mut boxmaxs: vec3_t = [0.0; 3];
    let mut bsptrace: bsp_trace_t;

    AAS_PresenceTypeBoundingBox(presencetype, boxmins.as_mut_ptr(), boxmaxs.as_mut_ptr());

    bsptrace = std::mem::zeroed(); //make compiler happy
    //assume no collision
    bsptrace.fraction = 1.0;
    let mut collision = qfalse;
    let mut link = *aasworld.arealinkedentities.offset(areanum as isize);
    while !link.is_null() {
        //ignore the pass entity
        if (*link).entnum != passent
            && AAS_EntityCollision(
                (*link).entnum,
                start,
                boxmins.as_mut_ptr(),
                boxmaxs.as_mut_ptr(),
                end,
                CONTENTS_SOLID | CONTENTS_PLAYERCLIP,
                &mut bsptrace,
            ) != 0
        {
            collision = qtrue;
        }
        link = (*link).next_ent;
    }
    if collision != 0 {
        (*trace).startsolid = bsptrace.startsolid;
        (*trace).ent = bsptrace.ent;
        VectorCopy(bsptrace.endpos.as_ptr(), (*trace).endpos.as_mut_ptr());
        (*trace).area = 0;
        (*trace).planenum = 0;
        return qtrue as qboolean;
    }
    qfalse as qboolean
}

const TRACESTACK: usize = 127;

/// recursive subdivision of the line by the BSP tree.
#[no_mangle]
pub unsafe extern "C" fn AAS_TraceClientBBox(start: *mut f32, end: *mut f32, presencetype: c_int, passent: c_int) -> aas_trace_t {
    let mut front: f32;
    let mut back: f32;
    let mut frac: f32;
    let mut cur_start: vec3_t = [0.0; 3];
    let mut cur_end: vec3_t = [0.0; 3];
    let mut cur_mid: vec3_t = [0.0; 3];
    let mut v1: vec3_t = [0.0; 3];
    let mut v2: vec3_t = [0.0; 3];
    let mut tracestack: [aas_tracestack_t; TRACESTACK] = std::mem::zeroed();
    let mut trace: aas_trace_t;

    //clear the trace structure
    trace = std::mem::zeroed();

    if aasworld.loaded == 0 {
        return trace;
    }

    // tstack_p as an index into tracestack
    let mut sp: usize = 0;
    //we start with the whole line on the stack
    VectorCopy(start, tracestack[sp].start.as_mut_ptr());
    VectorCopy(end, tracestack[sp].end.as_mut_ptr());
    tracestack[sp].planenum = 0;
    //start with node 1 because node zero is a dummy for a solid leaf
    tracestack[sp].nodenum = 1; //starting at the root of the tree
    sp += 1;

    loop {
        //pop up the stack
        //if the trace stack is empty (ended up with a piece of the
        //line to be traced in an area)
        if sp == 0 {
            //nothing was hit
            trace.startsolid = qfalse as qboolean;
            trace.fraction = 1.0;
            //endpos is the end of the line
            VectorCopy(end, trace.endpos.as_mut_ptr());
            //nothing hit
            trace.ent = 0;
            trace.area = 0;
            trace.planenum = 0;
            return trace;
        }
        sp -= 1;
        let ts = tracestack.as_mut_ptr().add(sp);
        //number of the current node to test the line against
        let nodenum = (*ts).nodenum;
        //if it is an area
        if nodenum < 0 {
            //if can't enter the area because it hasn't got the right presence type
            if (*aasworld.areasettings.offset(-(nodenum as isize))).presencetype & presencetype == 0 {
                //if the start point is still the initial start point
                //NOTE: no need for epsilons because the points will be
                //exactly the same when they're both the start point
                if (*ts).start[0] == *start && (*ts).start[1] == *start.add(1) && (*ts).start[2] == *start.add(2) {
                    trace.startsolid = qtrue as qboolean;
                    trace.fraction = 0.0;
                    VectorClear(v1.as_mut_ptr());
                } else {
                    trace.startsolid = qfalse as qboolean;
                    VectorSubtract(end, start, v1.as_mut_ptr());
                    VectorSubtract((*ts).start.as_ptr(), start, v2.as_mut_ptr());
                    trace.fraction = VectorLength(v2.as_ptr()) / VectorNormalize(v1.as_mut_ptr());
                    VectorMA_d((*ts).start.as_ptr(), -0.125, v1.as_ptr(), (*ts).start.as_mut_ptr());
                }
                VectorCopy((*ts).start.as_ptr(), trace.endpos.as_mut_ptr());
                trace.ent = 0;
                trace.area = nodenum.wrapping_neg();
                trace.planenum = (*ts).planenum;
                //always take the plane with normal facing towards the trace start
                let plane = aasworld.planes.offset(trace.planenum as isize);
                if DotProduct(v1.as_ptr(), (*plane).normal.as_ptr()) > 0.0 {
                    trace.planenum ^= 1;
                }
                return trace;
            } else if passent >= 0
                && AAS_AreaEntityCollision(
                    nodenum.wrapping_neg(),
                    (*ts).start.as_mut_ptr(),
                    (*ts).end.as_mut_ptr(),
                    presencetype,
                    passent,
                    &mut trace,
                ) != 0
            {
                if trace.startsolid == 0 {
                    VectorSubtract(end, start, v1.as_mut_ptr());
                    VectorSubtract(trace.endpos.as_ptr(), start, v2.as_mut_ptr());
                    trace.fraction = VectorLength(v2.as_ptr()) / VectorLength(v1.as_ptr());
                }
                return trace;
            }
            trace.lastarea = nodenum.wrapping_neg();
            continue;
        }
        //if it is a solid leaf
        if nodenum == 0 {
            //if the start point is still the initial start point
            //NOTE: no need for epsilons because the points will be
            //exactly the same when they're both the start point
            if (*ts).start[0] == *start && (*ts).start[1] == *start.add(1) && (*ts).start[2] == *start.add(2) {
                trace.startsolid = qtrue as qboolean;
                trace.fraction = 0.0;
                VectorClear(v1.as_mut_ptr());
            } else {
                trace.startsolid = qfalse as qboolean;
                VectorSubtract(end, start, v1.as_mut_ptr());
                VectorSubtract((*ts).start.as_ptr(), start, v2.as_mut_ptr());
                trace.fraction = VectorLength(v2.as_ptr()) / VectorNormalize(v1.as_mut_ptr());
                VectorMA_d((*ts).start.as_ptr(), -0.125, v1.as_ptr(), (*ts).start.as_mut_ptr());
            }
            VectorCopy((*ts).start.as_ptr(), trace.endpos.as_mut_ptr());
            trace.ent = 0;
            trace.area = 0; //hit solid leaf
            trace.planenum = (*ts).planenum;
            //always take the plane with normal facing towards the trace start
            let plane = aasworld.planes.offset(trace.planenum as isize);
            if DotProduct(v1.as_ptr(), (*plane).normal.as_ptr()) > 0.0 {
                trace.planenum ^= 1;
            }
            return trace;
        }
        //the node to test against
        let aasnode = aasworld.nodes.offset(nodenum as isize);
        //start point of current line to test against node
        VectorCopy((*ts).start.as_ptr(), cur_start.as_mut_ptr());
        //end point of the current line to test against node
        VectorCopy((*ts).end.as_ptr(), cur_end.as_mut_ptr());
        //the current node plane
        let plane = aasworld.planes.offset((*aasnode).planenum as isize);

        // (the C's axial plane cases are commented out)
        front = DotProduct(cur_start.as_ptr(), (*plane).normal.as_ptr()) - (*plane).dist;
        back = DotProduct(cur_end.as_ptr(), (*plane).normal.as_ptr()) - (*plane).dist;
        //if the whole to be traced line is totally at the front of this node
        //only go down the tree with the front child
        if front >= -ON_EPSILON as f32 && back >= -ON_EPSILON as f32 {
            //keep the current start and end point on the stack
            //and go down the tree with the front child
            (*ts).nodenum = (*aasnode).children[0];
            sp += 1;
            if sp >= TRACESTACK {
                bprint!(PRT_ERROR, "AAS_TraceBoundingBox: stack overflow\n");
                return trace;
            }
        }
        //if the whole to be traced line is totally at the back of this node
        //only go down the tree with the back child
        else if front < ON_EPSILON as f32 && back < ON_EPSILON as f32 {
            //keep the current start and end point on the stack
            //and go down the tree with the back child
            (*ts).nodenum = (*aasnode).children[1];
            sp += 1;
            if sp >= TRACESTACK {
                bprint!(PRT_ERROR, "AAS_TraceBoundingBox: stack overflow\n");
                return trace;
            }
        }
        //go down the tree both at the front and back of the node
        else {
            let tmpplanenum = (*ts).planenum;
            // bk010221 - new location of divide by zero (see above)
            if front == back {
                front -= 0.001f32; // bk0101022 - hack/FPE
            }
            //calculate the hitpoint with the node (split point of the line)
            //put the crosspoint TRACEPLANE_EPSILON pixels on the near side
            if front < 0.0 {
                frac = ((front as f64 + TRACEPLANE_EPSILON) / (front - back) as f64) as f32;
            } else {
                frac = ((front as f64 - TRACEPLANE_EPSILON) / (front - back) as f64) as f32; // bk010221
            }
            //
            if frac < 0.0 {
                frac = 0.001f32; //0
            } else if frac > 1.0 {
                frac = 0.999f32; //1
            }
            //
            cur_mid[0] = cur_start[0] + (cur_end[0] - cur_start[0]) * frac;
            cur_mid[1] = cur_start[1] + (cur_end[1] - cur_start[1]) * frac;
            cur_mid[2] = cur_start[2] + (cur_end[2] - cur_start[2]) * frac;

            //side the front part of the line is on
            let side = (front < 0.0) as usize;
            //first put the end part of the line on the stack (back side)
            VectorCopy(cur_mid.as_ptr(), tracestack[sp].start.as_mut_ptr());
            //not necesary to store because still on stack
            tracestack[sp].planenum = (*aasnode).planenum;
            tracestack[sp].nodenum = (*aasnode).children[1 - side];
            sp += 1;
            if sp >= TRACESTACK {
                bprint!(PRT_ERROR, "AAS_TraceBoundingBox: stack overflow\n");
                return trace;
            }
            //now put the part near the start of the line on the stack so we will
            //continue with thats part first. This way we'll find the first
            //hit of the bbox
            VectorCopy(cur_start.as_ptr(), tracestack[sp].start.as_mut_ptr());
            VectorCopy(cur_mid.as_ptr(), tracestack[sp].end.as_mut_ptr());
            tracestack[sp].planenum = tmpplanenum;
            tracestack[sp].nodenum = (*aasnode).children[side];
            sp += 1;
            if sp >= TRACESTACK {
                bprint!(PRT_ERROR, "AAS_TraceBoundingBox: stack overflow\n");
                return trace;
            }
        }
    }
}

/// recursive subdivision of the line by the BSP tree.
#[no_mangle]
pub unsafe extern "C" fn AAS_TraceAreas(
    start: *mut f32,
    end: *mut f32,
    areas: *mut c_int,
    points: *mut vec3_t,
    maxareas: c_int,
) -> c_int {
    let mut front: f32;
    let mut back: f32;
    let mut frac: f32;
    let mut cur_start: vec3_t = [0.0; 3];
    let mut cur_end: vec3_t = [0.0; 3];
    let mut cur_mid: vec3_t = [0.0; 3];
    let mut tracestack: [aas_tracestack_t; TRACESTACK] = std::mem::zeroed();

    let mut numareas: c_int = 0;
    *areas = 0;
    if aasworld.loaded == 0 {
        return numareas;
    }

    let mut sp: usize = 0;
    //we start with the whole line on the stack
    VectorCopy(start, tracestack[sp].start.as_mut_ptr());
    VectorCopy(end, tracestack[sp].end.as_mut_ptr());
    tracestack[sp].planenum = 0;
    //start with node 1 because node zero is a dummy for a solid leaf
    tracestack[sp].nodenum = 1; //starting at the root of the tree
    sp += 1;

    loop {
        //pop up the stack
        //if the trace stack is empty (ended up with a piece of the
        //line to be traced in an area)
        if sp == 0 {
            return numareas;
        }
        sp -= 1;
        let ts = tracestack.as_mut_ptr().add(sp);
        //number of the current node to test the line against
        let nodenum = (*ts).nodenum;
        //if it is an area
        if nodenum < 0 {
            *areas.offset(numareas as isize) = nodenum.wrapping_neg();
            if !points.is_null() {
                VectorCopy((*ts).start.as_ptr(), (*points.offset(numareas as isize)).as_mut_ptr());
            }
            numareas += 1;
            if numareas >= maxareas {
                return numareas;
            }
            continue;
        }
        //if it is a solid leaf
        if nodenum == 0 {
            continue;
        }
        //the node to test against
        let aasnode = aasworld.nodes.offset(nodenum as isize);
        //start point of current line to test against node
        VectorCopy((*ts).start.as_ptr(), cur_start.as_mut_ptr());
        //end point of the current line to test against node
        VectorCopy((*ts).end.as_ptr(), cur_end.as_mut_ptr());
        //the current node plane
        let plane = aasworld.planes.offset((*aasnode).planenum as isize);

        // (the C's axial plane cases are commented out)
        front = DotProduct(cur_start.as_ptr(), (*plane).normal.as_ptr()) - (*plane).dist;
        back = DotProduct(cur_end.as_ptr(), (*plane).normal.as_ptr()) - (*plane).dist;

        //if the whole to be traced line is totally at the front of this node
        //only go down the tree with the front child
        if front > 0.0 && back > 0.0 {
            //keep the current start and end point on the stack
            //and go down the tree with the front child
            (*ts).nodenum = (*aasnode).children[0];
            sp += 1;
            if sp >= TRACESTACK {
                bprint!(PRT_ERROR, "AAS_TraceAreas: stack overflow\n");
                return numareas;
            }
        }
        //if the whole to be traced line is totally at the back of this node
        //only go down the tree with the back child
        else if front <= 0.0 && back <= 0.0 {
            //keep the current start and end point on the stack
            //and go down the tree with the back child
            (*ts).nodenum = (*aasnode).children[1];
            sp += 1;
            if sp >= TRACESTACK {
                bprint!(PRT_ERROR, "AAS_TraceAreas: stack overflow\n");
                return numareas;
            }
        }
        //go down the tree both at the front and back of the node
        else {
            let tmpplanenum = (*ts).planenum;
            //calculate the hitpoint with the node (split point of the line)
            //put the crosspoint TRACEPLANE_EPSILON pixels on the near side
            if front < 0.0 {
                frac = front / (front - back);
            } else {
                frac = front / (front - back);
            }
            if frac < 0.0 {
                frac = 0.0;
            } else if frac > 1.0 {
                frac = 1.0;
            }
            //
            cur_mid[0] = cur_start[0] + (cur_end[0] - cur_start[0]) * frac;
            cur_mid[1] = cur_start[1] + (cur_end[1] - cur_start[1]) * frac;
            cur_mid[2] = cur_start[2] + (cur_end[2] - cur_start[2]) * frac;

            //side the front part of the line is on
            let side = (front < 0.0) as usize;
            //first put the end part of the line on the stack (back side)
            VectorCopy(cur_mid.as_ptr(), tracestack[sp].start.as_mut_ptr());
            //not necesary to store because still on stack
            tracestack[sp].planenum = (*aasnode).planenum;
            tracestack[sp].nodenum = (*aasnode).children[1 - side];
            sp += 1;
            if sp >= TRACESTACK {
                bprint!(PRT_ERROR, "AAS_TraceAreas: stack overflow\n");
                return numareas;
            }
            //now put the part near the start of the line on the stack so we will
            //continue with thats part first. This way we'll find the first
            //hit of the bbox
            VectorCopy(cur_start.as_ptr(), tracestack[sp].start.as_mut_ptr());
            VectorCopy(cur_mid.as_ptr(), tracestack[sp].end.as_mut_ptr());
            tracestack[sp].planenum = tmpplanenum;
            tracestack[sp].nodenum = (*aasnode).children[side];
            sp += 1;
            if sp >= TRACESTACK {
                bprint!(PRT_ERROR, "AAS_TraceAreas: stack overflow\n");
                return numareas;
            }
        }
    }
}

/// AAS_OrthogonalToVectors: a simple cross product (a macro in the C)
#[inline]
unsafe fn AAS_OrthogonalToVectors(v1: *const f32, v2: *const f32, res: *mut f32) {
    *res = (*v1.add(1) * *v2.add(2)) - (*v1.add(2) * *v2.add(1));
    *res.add(1) = (*v1.add(2) * *v2) - (*v1 * *v2.add(2));
    *res.add(2) = (*v1 * *v2.add(1)) - (*v1.add(1) * *v2);
}

/// tests if the given point is within the face boundaries
#[no_mangle]
pub unsafe extern "C" fn AAS_InsideFace(face: *mut aas_face_t, pnormal: *mut f32, point: *mut f32, epsilon: f32) -> qboolean {
    let mut v0: vec3_t = [0.0; 3];
    let mut edgevec: vec3_t = [0.0; 3];
    let mut pointvec: vec3_t = [0.0; 3];
    let mut sepnormal: vec3_t = [0.0; 3];

    if aasworld.loaded == 0 {
        return qfalse as qboolean;
    }

    for i in 0..(*face).numedges.max(0) {
        let edgenum = *aasworld.edgeindex.offset((*face).firstedge.wrapping_add(i) as isize);
        let edge = aasworld.edges.offset(edgenum.wrapping_abs() as isize);
        //get the first vertex of the edge
        let firstvertex = (edgenum < 0) as usize;
        VectorCopy((*aasworld.vertexes.offset((*edge).v[firstvertex] as isize)).as_ptr(), v0.as_mut_ptr());
        //edge vector
        VectorSubtract(
            (*aasworld.vertexes.offset((*edge).v[1 - firstvertex] as isize)).as_ptr(),
            v0.as_ptr(),
            edgevec.as_mut_ptr(),
        );
        //vector from first edge point to point possible in face
        VectorSubtract(point, v0.as_ptr(), pointvec.as_mut_ptr());
        //get a vector pointing inside the face orthogonal to both the
        //edge vector and the normal vector of the plane the face is in
        AAS_OrthogonalToVectors(edgevec.as_ptr(), pnormal, sepnormal.as_mut_ptr());
        //if the dotproduct is smaller than zero the point is outside the face
        if DotProduct(pointvec.as_ptr(), sepnormal.as_ptr()) < -epsilon {
            return qfalse as qboolean;
        }
    }
    qtrue as qboolean
}

#[no_mangle]
pub unsafe extern "C" fn AAS_PointInsideFace(facenum: c_int, point: *mut f32, epsilon: f32) -> qboolean {
    let mut edgevec: vec3_t = [0.0; 3];
    let mut pointvec: vec3_t = [0.0; 3];
    let mut sepnormal: vec3_t = [0.0; 3];

    if aasworld.loaded == 0 {
        return qfalse as qboolean;
    }

    let face = aasworld.faces.offset(facenum as isize);
    let plane = aasworld.planes.offset((*face).planenum as isize);
    //
    for i in 0..(*face).numedges.max(0) {
        let edgenum = *aasworld.edgeindex.offset((*face).firstedge.wrapping_add(i) as isize);
        let edge = aasworld.edges.offset(edgenum.wrapping_abs() as isize);
        //get the first vertex of the edge
        let firstvertex = (edgenum < 0) as usize;
        let v1 = (*aasworld.vertexes.offset((*edge).v[firstvertex] as isize)).as_ptr();
        let v2 = (*aasworld.vertexes.offset((*edge).v[1 - firstvertex] as isize)).as_ptr();
        //edge vector
        VectorSubtract(v2, v1, edgevec.as_mut_ptr());
        //vector from first edge point to point possible in face
        VectorSubtract(point, v1, pointvec.as_mut_ptr());
        //
        CrossProduct(edgevec.as_ptr(), (*plane).normal.as_ptr(), sepnormal.as_mut_ptr());
        //
        if DotProduct(pointvec.as_ptr(), sepnormal.as_ptr()) < -epsilon {
            return qfalse as qboolean;
        }
    }
    qtrue as qboolean
}

/// returns the ground face the given point is above in the given area
#[no_mangle]
pub unsafe extern "C" fn AAS_AreaGroundFace(areanum: c_int, point: *mut f32) -> *mut aas_face_t {
    let up: vec3_t = [0.0, 0.0, 1.0];
    let mut normal: vec3_t = [0.0; 3];

    if aasworld.loaded == 0 {
        return null_mut();
    }

    let area = aasworld.areas.offset(areanum as isize);
    for i in 0..(*area).numfaces.max(0) {
        let facenum = *aasworld.faceindex.offset((*area).firstface.wrapping_add(i) as isize);
        let face = aasworld.faces.offset(facenum.wrapping_abs() as isize);
        //if this is a ground face
        if (*face).faceflags & FACE_GROUND != 0 {
            //get the up or down normal
            if (*aasworld.planes.offset((*face).planenum as isize)).normal[2] < 0.0 {
                VectorNegate(up.as_ptr(), normal.as_mut_ptr());
            } else {
                VectorCopy(up.as_ptr(), normal.as_mut_ptr());
            }
            //check if the point is in the face
            if AAS_InsideFace(face, normal.as_mut_ptr(), point, 0.01f32) != 0 {
                return face;
            }
        }
    }
    null_mut()
}

/// returns the face the trace end position is situated in
#[no_mangle]
pub unsafe extern "C" fn AAS_FacePlane(facenum: c_int, normal: *mut f32, dist: *mut f32) {
    let plane = aasworld.planes.offset((*aasworld.faces.offset(facenum as isize)).planenum as isize);
    VectorCopy((*plane).normal.as_ptr(), normal);
    *dist = (*plane).dist;
}

/// returns the face the trace end position is situated in
#[no_mangle]
pub unsafe extern "C" fn AAS_TraceEndFace(trace: *mut aas_trace_t) -> *mut aas_face_t {
    let firstface: *mut aas_face_t = null_mut();

    if aasworld.loaded == 0 {
        return null_mut();
    }

    //if started in solid no face was hit
    if (*trace).startsolid != 0 {
        return null_mut();
    }
    //trace->lastarea is the last area the trace was in
    let area = aasworld.areas.offset((*trace).lastarea as isize);
    //check which face the trace.endpos was in
    for i in 0..(*area).numfaces.max(0) {
        let facenum = *aasworld.faceindex.offset((*area).firstface.wrapping_add(i) as isize);
        let face = aasworld.faces.offset(facenum.wrapping_abs() as isize);
        //if the face is in the same plane as the trace end point
        if ((*face).planenum & !1) == ((*trace).planenum & !1)
            && AAS_InsideFace(
                face,
                (*aasworld.planes.offset((*face).planenum as isize)).normal.as_mut_ptr(),
                (*trace).endpos.as_mut_ptr(),
                0.01f32,
            ) != 0
        {
            return face;
        }
    }
    firstface
}

#[no_mangle]
pub unsafe extern "C" fn AAS_BoxOnPlaneSide2(absmins: *mut f32, absmaxs: *mut f32, p: *mut aas_plane_t) -> c_int {
    let mut corners: [vec3_t; 2] = [[0.0; 3]; 2];

    for i in 0..3 {
        if (*p).normal[i] < 0.0 {
            corners[0][i] = *absmins.add(i);
            corners[1][i] = *absmaxs.add(i);
        } else {
            corners[1][i] = *absmins.add(i);
            corners[0][i] = *absmaxs.add(i);
        }
    }
    let dist1 = DotProduct((*p).normal.as_ptr(), corners[0].as_ptr()) - (*p).dist;
    let dist2 = DotProduct((*p).normal.as_ptr(), corners[1].as_ptr()) - (*p).dist;
    let mut sides = 0;
    if dist1 >= 0.0 {
        sides = 1;
    }
    if dist2 < 0.0 {
        sides |= 2;
    }

    sides
}

/// remove the links to this entity from all areas
#[no_mangle]
pub unsafe extern "C" fn AAS_UnlinkFromAreas(areas: *mut aas_link_t) {
    let mut link = areas;
    while !link.is_null() {
        //next area the entity is linked in
        let nextlink = (*link).next_area;
        //remove the entity from the linked list of this area
        if !(*link).prev_ent.is_null() {
            (*(*link).prev_ent).next_ent = (*link).next_ent;
        } else {
            *aasworld.arealinkedentities.offset((*link).areanum as isize) = (*link).next_ent;
        }
        if !(*link).next_ent.is_null() {
            (*(*link).next_ent).prev_ent = (*link).prev_ent;
        }
        //deallocate the link structure
        AAS_DeAllocAASLink(link);
        link = nextlink;
    }
}

/// link the entity to the areas the bounding box is totally or partly
/// situated in. This is done with recursion down the tree using the
/// bounding box to test for plane sides
#[no_mangle]
pub unsafe extern "C" fn AAS_AASLinkEntity(absmins: *mut f32, absmaxs: *mut f32, entnum: c_int) -> *mut aas_link_t {
    let mut linkstack: [aas_linkstack_t; 128] = std::mem::zeroed();

    if aasworld.loaded == 0 {
        bprint!(PRT_ERROR, "AAS_LinkEntity: aas not loaded\n");
        return null_mut();
    }

    let mut areas: *mut aas_link_t = null_mut();
    //
    let mut sp: usize = 0;
    //we start with the whole line on the stack
    //start with node 1 because node zero is a dummy used for solid leafs
    linkstack[sp].nodenum = 1; //starting at the root of the tree
    sp += 1;

    loop {
        //pop up the stack
        //if the trace stack is empty (ended up with a piece of the
        //line to be traced in an area)
        if sp == 0 {
            break;
        }
        sp -= 1;
        //number of the current node to test the line against
        let nodenum = linkstack[sp].nodenum;
        //if it is an area
        if nodenum < 0 {
            let ent = aasworld.arealinkedentities.offset(-(nodenum as isize));
            //NOTE: the entity might have already been linked into this area
            // because several node children can point to the same area
            let mut link = *ent;
            while !link.is_null() {
                if (*link).entnum == entnum {
                    break;
                }
                link = (*link).next_ent;
            }
            if !link.is_null() {
                continue;
            }
            //
            link = AAS_AllocAASLink();
            if link.is_null() {
                return areas;
            }
            (*link).entnum = entnum;
            (*link).areanum = nodenum.wrapping_neg();
            //put the link into the double linked area list of the entity
            (*link).prev_area = null_mut();
            (*link).next_area = areas;
            if !areas.is_null() {
                (*areas).prev_area = link;
            }
            areas = link;
            //put the link into the double linked entity list of the area
            (*link).prev_ent = null_mut();
            (*link).next_ent = *ent;
            if !(*ent).is_null() {
                (**ent).prev_ent = link;
            }
            *ent = link;
            //
            continue;
        }
        //if solid leaf
        if nodenum == 0 {
            continue;
        }
        //the node to test against
        let aasnode = aasworld.nodes.offset(nodenum as isize);
        //the current node plane
        let plane = aasworld.planes.offset((*aasnode).planenum as isize);
        //get the side(s) the box is situated relative to the plane
        let side = AAS_BoxOnPlaneSide2(absmins, absmaxs, plane);
        //if on the front side of the node
        if side & 1 != 0 {
            linkstack[sp].nodenum = (*aasnode).children[0];
            sp += 1;
        }
        if sp >= 127 {
            bprint!(PRT_ERROR, "AAS_LinkEntity: stack overflow\n");
            break;
        }
        //if on the back side of the node
        if side & 2 != 0 {
            linkstack[sp].nodenum = (*aasnode).children[1];
            sp += 1;
        }
        if sp >= 127 {
            bprint!(PRT_ERROR, "AAS_LinkEntity: stack overflow\n");
            break;
        }
    }
    areas
}

#[no_mangle]
pub unsafe extern "C" fn AAS_LinkEntityClientBBox(
    absmins: *mut f32,
    absmaxs: *mut f32,
    entnum: c_int,
    presencetype: c_int,
) -> *mut aas_link_t {
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut newabsmins: vec3_t = [0.0; 3];
    let mut newabsmaxs: vec3_t = [0.0; 3];

    AAS_PresenceTypeBoundingBox(presencetype, mins.as_mut_ptr(), maxs.as_mut_ptr());
    VectorSubtract(absmins, maxs.as_ptr(), newabsmins.as_mut_ptr());
    VectorSubtract(absmaxs, mins.as_ptr(), newabsmaxs.as_mut_ptr());
    //relink the entity
    AAS_AASLinkEntity(newabsmins.as_mut_ptr(), newabsmaxs.as_mut_ptr(), entnum)
}

#[no_mangle]
pub unsafe extern "C" fn AAS_BBoxAreas(absmins: *mut f32, absmaxs: *mut f32, areas: *mut c_int, maxareas: c_int) -> c_int {
    let linkedareas = AAS_AASLinkEntity(absmins, absmaxs, -1);
    let mut num: c_int = 0;
    let mut link = linkedareas;
    while !link.is_null() {
        *areas.offset(num as isize) = (*link).areanum;
        num += 1;
        if num >= maxareas {
            break;
        }
        link = (*link).next_area;
    }
    AAS_UnlinkFromAreas(linkedareas);
    num
}

#[no_mangle]
pub unsafe extern "C" fn AAS_AreaInfo(areanum: c_int, info: *mut aas_areainfo_t) -> c_int {
    if info.is_null() {
        return 0;
    }
    if areanum <= 0 || areanum >= aasworld.numareas {
        bprint!(PRT_ERROR, "AAS_AreaInfo: areanum %d out of range\n", areanum);
        return 0;
    }
    let settings = aasworld.areasettings.add(areanum as usize);
    (*info).cluster = (*settings).cluster;
    (*info).contents = (*settings).contents;
    (*info).flags = (*settings).areaflags;
    (*info).presencetype = (*settings).presencetype;
    let area = aasworld.areas.add(areanum as usize);
    VectorCopy((*area).mins.as_ptr(), (*info).mins.as_mut_ptr());
    VectorCopy((*area).maxs.as_ptr(), (*info).maxs.as_mut_ptr());
    VectorCopy((*area).center.as_ptr(), (*info).center.as_mut_ptr());
    size_of::<aas_areainfo_t>() as c_int
}

#[no_mangle]
pub unsafe extern "C" fn AAS_PlaneFromNum(planenum: c_int) -> *mut aas_plane_t {
    if aasworld.loaded == 0 {
        return null_mut();
    }

    aasworld.planes.offset(planenum as isize)
}
