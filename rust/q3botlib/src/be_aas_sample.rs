//! be_aas_sample.c: sampling the AAS world: the area a point is in, traces
//! of a client bounding box and of a line through the AAS BSP tree, the
//! areas faces and planes, and linking entities into the areas they touch
//! (the link heap).
//!
//! Found in the C, and what the port does instead:
//! - `AAS_PointReachabilityAreaIndex` for a point in a cluster portal area
//!   replaces `cluster` by the portal's front cluster and then reads
//!   `aasworld.portals.as_mut_ptr()[-cluster]` with that (positive) cluster, an index
//!   before the portal array. The port reads the portal it meant,
//!   `portals[-(original cluster)]`.
//! - `AAS_InitAASLinkHeap` with "max_aaslinks" below 1 writes
//!   `linkheap[0]` and `linkheap[-1]` of an empty heap. The port leaves an
//!   empty heap without free links (with 1 the C only forms the pointer
//!   `&linkheap[-1]`, which the port forms too, wrapping, never read).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::index::Idx;
use std::ffi::c_int;
use std::mem::size_of;

use crate::l_libvar::LibVarValue;
use crate::shared::*;
use q3shared::c_ftoi;

// defined in other botlib files
use crate::be_aas_bspq3::AAS_EntityCollision;
use crate::be_aas_main::{zeroed_vec, AasWorld};
use crate::be_aas_reach::AAS_AreaReachability;

const ON_EPSILON: c_int = 0; //0.0005
const TRACEPLANE_EPSILON: f64 = 0.125;

// surfaceflags.h
const CONTENTS_SOLID: c_int = 1;
const CONTENTS_PLAYERCLIP: c_int = 0x10000;

pub(crate) fn AAS_PresenceTypeBoundingBox(
    presencetype: c_int,
    mins: &mut vec3_t,
    maxs: &mut vec3_t,
    _aasworld: &mut AasWorld,
) {
    let index;
    //bounding box size for each presence type
    let boxmins: [vec3_t; 3] = [[0.0, 0.0, 0.0], [-15.0, -15.0, -24.0], [-15.0, -15.0, -24.0]];
    let boxmaxs: [vec3_t; 3] = [[0.0, 0.0, 0.0], [15.0, 15.0, 32.0], [15.0, 15.0, 8.0]];

    if presencetype == PRESENCE_NORMAL {
        index = 1;
    } else if presencetype == PRESENCE_CROUCH {
        index = 2;
    } else {
        bprint!(PRT_FATAL, c"AAS_PresenceTypeBoundingBox: unknown presence type\n");
        index = 2;
    }
    VectorCopy(&boxmins[index], mins);
    VectorCopy(&boxmaxs[index], maxs);
}

pub(crate) fn AAS_InitAASLinkHeap(aasworld: &mut AasWorld) {
    let mut max_aaslinks = aasworld.linkheapsize;
    //if there's no link heap present
    if aasworld.linkheap.is_empty() {
        max_aaslinks = c_ftoi(LibVarValue(c"max_aaslinks", c"6144"));
        if max_aaslinks < 0 {
            max_aaslinks = 0;
        }
        aasworld.linkheapsize = max_aaslinks;
        aasworld.linkheap = zeroed_vec(max_aaslinks as usize);
    }
    if max_aaslinks < 1 {
        // an empty heap: the C writes linkheap[0] and linkheap[-1]
        aasworld.freelinks = Idx::NONE;
        aasworld.numaaslinks = max_aaslinks;
        return;
    }
    //link the links on the heap
    let n = max_aaslinks as usize;
    for (i, l) in aasworld.linkheap.iter_mut().enumerate() {
        l.prev_ent = if i == 0 { Idx::NONE } else { Idx::some(i - 1) };
        l.next_ent = if i + 1 == n { Idx::NONE } else { Idx::some(i + 1) };
    }
    //the first free link
    aasworld.freelinks = Idx::some(0);
    //
    aasworld.numaaslinks = max_aaslinks;
}

pub(crate) fn AAS_FreeAASLinkHeap(aasworld: &mut AasWorld) {
    aasworld.linkheap = Vec::new();
    aasworld.linkheapsize = 0;
}

pub(crate) fn AAS_AllocAASLink(aasworld: &mut AasWorld) -> Option<usize> {
    let Some(link) = aasworld.freelinks.get() else {
        if bot_developer() != 0 {
            bprint!(PRT_FATAL, c"empty aas link heap\n");
        }
        return None;
    };
    aasworld.freelinks = aasworld.linkheap[link].next_ent;
    if let Some(f) = aasworld.freelinks.get() {
        aasworld.linkheap[f].prev_ent = Idx::NONE;
    }
    aasworld.numaaslinks = aasworld.numaaslinks.wrapping_sub(1);
    Some(link)
}

pub(crate) fn AAS_DeAllocAASLink(link: usize, aasworld: &mut AasWorld) {
    if let Some(f) = aasworld.freelinks.get() {
        aasworld.linkheap[f].prev_ent = Idx::some(link);
    }
    let l = &mut aasworld.linkheap[link];
    l.prev_ent = Idx::NONE;
    l.next_ent = aasworld.freelinks;
    l.next_area = Idx::NONE;
    aasworld.freelinks = Idx::some(link);
    aasworld.numaaslinks = aasworld.numaaslinks.wrapping_add(1);
}

pub(crate) fn AAS_InitAASLinkedEntities(aasworld: &mut AasWorld) {
    if aasworld.loaded == 0 {
        return;
    }
    aasworld.arealinkedentities = vec![Idx::NONE; aasworld.numareas.max(0) as usize];
}

pub(crate) fn AAS_FreeAASLinkedEntities(aasworld: &mut AasWorld) {
    aasworld.arealinkedentities = Vec::new();
}


/// returns the AAS area the point is in
pub(crate) fn AAS_PointAreaNum(point: &vec3_t, aasworld: &mut AasWorld) -> c_int {
    if aasworld.loaded == 0 {
        bprint!(PRT_ERROR, c"AAS_PointAreaNum: aas not loaded\n");
        return 0;
    }

    //start with node 1 because node zero is a dummy used for solid leafs
    let mut nodenum: c_int = 1;
    while nodenum > 0 {
        let node = &aasworld.nodes[nodenum as usize];
        let plane = &aasworld.planes[node.planenum as usize];
        let dist = DotProduct(point, &plane.normal) - plane.dist;
        if dist > 0.0 {
            nodenum = node.children[0];
        } else {
            nodenum = node.children[1];
        }
    }
    if nodenum == 0 {
        return 0;
    }
    nodenum.wrapping_neg()
}

/// `origin` NULL in the C: the number of reachability areas
pub(crate) fn AAS_PointReachabilityAreaIndex(origin: Option<&vec3_t>, aasworld: &mut AasWorld) -> c_int {
    if aasworld.initialized == 0 {
        return 0;
    }

    let Some(origin) = origin else {
        let mut index: c_int = 0;
        for i in 0..aasworld.numclusters.max(0) as usize {
            index = index.wrapping_add(aasworld.clusters[i].numreachabilityareas);
        }
        return index;
    };

    let mut areanum = AAS_PointAreaNum(origin, aasworld);
    if areanum == 0 || AAS_AreaReachability(areanum, aasworld) == 0 {
        return 0;
    }
    let mut cluster = aasworld.areasettings[areanum as usize].cluster;
    areanum = aasworld.areasettings[areanum as usize].clusterareanum;
    if cluster < 0 {
        // the C indexes the portals with the front cluster here (see the
        // module doc)
        let portal = aasworld.portals[(-(cluster as isize)) as usize];
        cluster = portal.frontcluster;
        areanum = portal.clusterareanum[0];
    }

    let mut index: c_int = 0;
    for i in 0..cluster.max(0) as usize {
        index = index.wrapping_add(aasworld.clusters[i].numreachabilityareas);
    }
    index = index.wrapping_add(areanum);
    index
}

/// returns the presence types of the given area
pub(crate) fn AAS_AreaPresenceType(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    if aasworld.loaded == 0 {
        return 0;
    }
    if areanum <= 0 || areanum >= aasworld.numareas {
        bprint!(PRT_ERROR, c"AAS_AreaPresenceType: invalid area number\n");
        return 0;
    }
    aasworld.areasettings[areanum as usize].presencetype
}

/// returns the presence type at the given point
pub(crate) fn AAS_PointPresenceType(point: &vec3_t, aasworld: &mut AasWorld) -> c_int {
    if aasworld.loaded == 0 {
        return 0;
    }

    let areanum = AAS_PointAreaNum(point, aasworld);
    if areanum == 0 {
        return PRESENCE_NONE;
    }
    aasworld.areasettings[areanum as usize].presencetype
}

pub(crate) fn AAS_AreaEntityCollision(
    areanum: c_int,
    start: &vec3_t,
    end: &vec3_t,
    presencetype: c_int,
    passent: c_int,
    trace: &mut aas_trace_t,
    aasworld: &mut AasWorld,
) -> qboolean {
    let mut boxmins: vec3_t = [0.0; 3];
    let mut boxmaxs: vec3_t = [0.0; 3];
    let mut bsptrace = bsp_trace_t::default(); //make compiler happy

    AAS_PresenceTypeBoundingBox(presencetype, &mut boxmins, &mut boxmaxs, aasworld);

    //assume no collision
    bsptrace.fraction = 1.0;
    let mut collision = qfalse;
    let mut link = aasworld.arealinkedentities[areanum as usize];
    while let Some(l) = link.get() {
        let entnum = aasworld.linkheap[l].entnum;
        //ignore the pass entity
        if entnum != passent
            && AAS_EntityCollision(
                entnum,
                start,
                &boxmins,
                &boxmaxs,
                end,
                CONTENTS_SOLID | CONTENTS_PLAYERCLIP,
                &mut bsptrace,
            ) != 0
        {
            collision = qtrue;
        }
        link = aasworld.linkheap[l].next_ent;
    }
    if collision != 0 {
        trace.startsolid = bsptrace.startsolid;
        trace.ent = bsptrace.ent;
        VectorCopy(&bsptrace.endpos, &mut trace.endpos);
        trace.area = 0;
        trace.planenum = 0;
        return qtrue as qboolean;
    }
    qfalse as qboolean
}

const TRACESTACK: usize = 127;

/// recursive subdivision of the line by the BSP tree.
pub(crate) fn AAS_TraceClientBBox(
    start: &vec3_t,
    end: &vec3_t,
    presencetype: c_int,
    passent: c_int,
    aasworld: &mut AasWorld,
) -> aas_trace_t {
    let mut front: f32;
    let mut back: f32;
    let mut frac: f32;
    let mut cur_start: vec3_t = [0.0; 3];
    let mut cur_end: vec3_t = [0.0; 3];
    let mut cur_mid: vec3_t = [0.0; 3];
    let mut v1: vec3_t = [0.0; 3];
    let mut v2: vec3_t = [0.0; 3];
    let mut tracestack = [aas_tracestack_t::default(); TRACESTACK];

    //clear the trace structure
    let mut trace = aas_trace_t::default();

    if aasworld.loaded == 0 {
        return trace;
    }

    // tstack_p as an index into tracestack
    let mut sp: usize = 0;
    //we start with the whole line on the stack
    VectorCopy(start, &mut tracestack[sp].start);
    VectorCopy(end, &mut tracestack[sp].end);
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
            VectorCopy(end, &mut trace.endpos);
            //nothing hit
            trace.ent = 0;
            trace.area = 0;
            trace.planenum = 0;
            return trace;
        }
        sp -= 1;
        let mut ts = tracestack[sp];
        //number of the current node to test the line against
        let nodenum = ts.nodenum;
        //if it is an area
        if nodenum < 0 {
            //if can't enter the area because it hasn't got the right presence type
            if aasworld.areasettings[(-(nodenum as isize)) as usize].presencetype & presencetype == 0 {
                //if the start point is still the initial start point
                //NOTE: no need for epsilons because the points will be
                //exactly the same when they're both the start point
                if ts.start[0] == start[0] && ts.start[1] == start[1] && ts.start[2] == start[2] {
                    trace.startsolid = qtrue as qboolean;
                    trace.fraction = 0.0;
                    VectorClear(&mut v1);
                } else {
                    trace.startsolid = qfalse as qboolean;
                    VectorSubtract(end, start, &mut v1);
                    VectorSubtract(&ts.start, start, &mut v2);
                    trace.fraction = VectorLength(&v2) / VectorNormalize(&mut v1);
                    let s = ts.start;
                    VectorMA_d(&s, -0.125, &v1, &mut ts.start);
                }
                VectorCopy(&ts.start, &mut trace.endpos);
                trace.ent = 0;
                trace.area = nodenum.wrapping_neg();
                trace.planenum = ts.planenum;
                //always take the plane with normal facing towards the trace start
                let plane = &aasworld.planes[trace.planenum as usize];
                if DotProduct(&v1, &plane.normal) > 0.0 {
                    trace.planenum ^= 1;
                }
                return trace;
            } else if passent >= 0
                && AAS_AreaEntityCollision(
                    nodenum.wrapping_neg(),
                    &ts.start,
                    &ts.end,
                    presencetype,
                    passent,
                    &mut trace,
                    aasworld,
                ) != 0
            {
                if trace.startsolid == 0 {
                    VectorSubtract(end, start, &mut v1);
                    VectorSubtract(&trace.endpos, start, &mut v2);
                    trace.fraction = VectorLength(&v2) / VectorLength(&v1);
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
            if ts.start[0] == start[0] && ts.start[1] == start[1] && ts.start[2] == start[2] {
                trace.startsolid = qtrue as qboolean;
                trace.fraction = 0.0;
                VectorClear(&mut v1);
            } else {
                trace.startsolid = qfalse as qboolean;
                VectorSubtract(end, start, &mut v1);
                VectorSubtract(&ts.start, start, &mut v2);
                trace.fraction = VectorLength(&v2) / VectorNormalize(&mut v1);
                let s = ts.start;
                VectorMA_d(&s, -0.125, &v1, &mut ts.start);
            }
            VectorCopy(&ts.start, &mut trace.endpos);
            trace.ent = 0;
            trace.area = 0; //hit solid leaf
            trace.planenum = ts.planenum;
            //always take the plane with normal facing towards the trace start
            let plane = &aasworld.planes[trace.planenum as usize];
            if DotProduct(&v1, &plane.normal) > 0.0 {
                trace.planenum ^= 1;
            }
            return trace;
        }
        //the node to test against
        let aasnode = aasworld.nodes[nodenum as usize];
        //start point of current line to test against node
        VectorCopy(&ts.start, &mut cur_start);
        //end point of the current line to test against node
        VectorCopy(&ts.end, &mut cur_end);
        //the current node plane
        let plane = aasworld.planes[aasnode.planenum as usize];

        // (the C's axial plane cases are commented out)
        front = DotProduct(&cur_start, &plane.normal) - plane.dist;
        back = DotProduct(&cur_end, &plane.normal) - plane.dist;
        //if the whole to be traced line is totally at the front of this node
        //only go down the tree with the front child
        if front >= -ON_EPSILON as f32 && back >= -ON_EPSILON as f32 {
            //keep the current start and end point on the stack
            //and go down the tree with the front child
            ts.nodenum = aasnode.children[0];
            tracestack[sp] = ts;
            sp += 1;
            if sp >= TRACESTACK {
                bprint!(PRT_ERROR, c"AAS_TraceBoundingBox: stack overflow\n");
                return trace;
            }
        }
        //if the whole to be traced line is totally at the back of this node
        //only go down the tree with the back child
        else if front < ON_EPSILON as f32 && back < ON_EPSILON as f32 {
            //keep the current start and end point on the stack
            //and go down the tree with the back child
            ts.nodenum = aasnode.children[1];
            tracestack[sp] = ts;
            sp += 1;
            if sp >= TRACESTACK {
                bprint!(PRT_ERROR, c"AAS_TraceBoundingBox: stack overflow\n");
                return trace;
            }
        }
        //go down the tree both at the front and back of the node
        else {
            let tmpplanenum = ts.planenum;
            // bk010221 - new location of divide by zero (see above)
            if front == back {
                front -= 0.001f32; // bk0101022 - hack/FPE
            }
            //calculate the hitpoint with the node (split point of the line)
            //put the crosspoint TRACEPLANE_EPSILON pixels on the near side
            if front < 0.0 {
                frac = ((front as f64 + TRACEPLANE_EPSILON) / (front - back) as f64) as f32;
            } else {
                frac = ((front as f64 - TRACEPLANE_EPSILON) / (front - back) as f64) as f32;
                // bk010221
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
            //(ts, the entry at sp, keeps its start and end)
            VectorCopy(&cur_mid, &mut ts.start);
            //not necesary to store because still on stack
            ts.planenum = aasnode.planenum;
            ts.nodenum = aasnode.children[1 - side];
            tracestack[sp] = ts;
            sp += 1;
            if sp >= TRACESTACK {
                bprint!(PRT_ERROR, c"AAS_TraceBoundingBox: stack overflow\n");
                return trace;
            }
            //now put the part near the start of the line on the stack so we will
            //continue with thats part first. This way we'll find the first
            //hit of the bbox
            VectorCopy(&cur_start, &mut tracestack[sp].start);
            VectorCopy(&cur_mid, &mut tracestack[sp].end);
            tracestack[sp].planenum = tmpplanenum;
            tracestack[sp].nodenum = aasnode.children[side];
            sp += 1;
            if sp >= TRACESTACK {
                bprint!(PRT_ERROR, c"AAS_TraceBoundingBox: stack overflow\n");
                return trace;
            }
        }
    }
}

/// recursive subdivision of the line by the BSP tree. `maxareas` is
/// `areas.len()`; `points` NULL in the C: None
pub(crate) fn AAS_TraceAreas(
    start: &vec3_t,
    end: &vec3_t,
    areas: &mut [c_int],
    mut points: Option<&mut [vec3_t]>,
    aasworld: &mut AasWorld,
) -> c_int {
    let mut front: f32;
    let mut back: f32;
    let mut frac: f32;
    let mut cur_start: vec3_t = [0.0; 3];
    let mut cur_end: vec3_t = [0.0; 3];
    let mut cur_mid: vec3_t = [0.0; 3];
    let mut tracestack = [aas_tracestack_t::default(); TRACESTACK];
    let maxareas = areas.len() as c_int;

    let mut numareas: c_int = 0;
    if let Some(a) = areas.first_mut() {
        *a = 0;
    }
    if aasworld.loaded == 0 {
        return numareas;
    }

    let mut sp: usize = 0;
    //we start with the whole line on the stack
    VectorCopy(start, &mut tracestack[sp].start);
    VectorCopy(end, &mut tracestack[sp].end);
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
        let mut ts = tracestack[sp];
        //number of the current node to test the line against
        let nodenum = ts.nodenum;
        //if it is an area
        if nodenum < 0 {
            areas[numareas as usize] = nodenum.wrapping_neg();
            if let Some(points) = points.as_deref_mut() {
                VectorCopy(&ts.start, &mut points[numareas as usize]);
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
        let aasnode = aasworld.nodes[nodenum as usize];
        //start point of current line to test against node
        VectorCopy(&ts.start, &mut cur_start);
        //end point of the current line to test against node
        VectorCopy(&ts.end, &mut cur_end);
        //the current node plane
        let plane = aasworld.planes[aasnode.planenum as usize];

        // (the C's axial plane cases are commented out)
        front = DotProduct(&cur_start, &plane.normal) - plane.dist;
        back = DotProduct(&cur_end, &plane.normal) - plane.dist;

        //if the whole to be traced line is totally at the front of this node
        //only go down the tree with the front child
        if front > 0.0 && back > 0.0 {
            //keep the current start and end point on the stack
            //and go down the tree with the front child
            ts.nodenum = aasnode.children[0];
            tracestack[sp] = ts;
            sp += 1;
            if sp >= TRACESTACK {
                bprint!(PRT_ERROR, c"AAS_TraceAreas: stack overflow\n");
                return numareas;
            }
        }
        //if the whole to be traced line is totally at the back of this node
        //only go down the tree with the back child
        else if front <= 0.0 && back <= 0.0 {
            //keep the current start and end point on the stack
            //and go down the tree with the back child
            ts.nodenum = aasnode.children[1];
            tracestack[sp] = ts;
            sp += 1;
            if sp >= TRACESTACK {
                bprint!(PRT_ERROR, c"AAS_TraceAreas: stack overflow\n");
                return numareas;
            }
        }
        //go down the tree both at the front and back of the node
        else {
            let tmpplanenum = ts.planenum;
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
            VectorCopy(&cur_mid, &mut ts.start);
            //not necesary to store because still on stack
            ts.planenum = aasnode.planenum;
            ts.nodenum = aasnode.children[1 - side];
            tracestack[sp] = ts;
            sp += 1;
            if sp >= TRACESTACK {
                bprint!(PRT_ERROR, c"AAS_TraceAreas: stack overflow\n");
                return numareas;
            }
            //now put the part near the start of the line on the stack so we will
            //continue with thats part first. This way we'll find the first
            //hit of the bbox
            VectorCopy(&cur_start, &mut tracestack[sp].start);
            VectorCopy(&cur_mid, &mut tracestack[sp].end);
            tracestack[sp].planenum = tmpplanenum;
            tracestack[sp].nodenum = aasnode.children[side];
            sp += 1;
            if sp >= TRACESTACK {
                bprint!(PRT_ERROR, c"AAS_TraceAreas: stack overflow\n");
                return numareas;
            }
        }
    }
}

pub(crate) fn AAS_PointInsideFace(facenum: c_int, point: &vec3_t, epsilon: f32, aasworld: &mut AasWorld) -> qboolean {
    let mut edgevec: vec3_t = [0.0; 3];
    let mut pointvec: vec3_t = [0.0; 3];
    let mut sepnormal: vec3_t = [0.0; 3];

    if aasworld.loaded == 0 {
        return qfalse as qboolean;
    }

    let face = aasworld.faces[facenum as usize];
    let plane = aasworld.planes[face.planenum as usize];
    //
    for i in 0..face.numedges.max(0) {
        let edgenum = aasworld.edgeindex[face.firstedge.wrapping_add(i) as usize];
        let edge = aasworld.edges[edgenum.wrapping_abs() as usize];
        //get the first vertex of the edge
        let firstvertex = (edgenum < 0) as usize;
        let v1 = &aasworld.vertexes[edge.v[firstvertex] as usize];
        let v2 = &aasworld.vertexes[edge.v[1 - firstvertex] as usize];
        //edge vector
        VectorSubtract(v2, v1, &mut edgevec);
        //vector from first edge point to point possible in face
        VectorSubtract(point, v1, &mut pointvec);
        //
        CrossProduct(&edgevec, &plane.normal, &mut sepnormal);
        //
        if DotProduct(&pointvec, &sepnormal) < -epsilon {
            return qfalse as qboolean;
        }
    }
    qtrue as qboolean
}

pub(crate) fn AAS_BoxOnPlaneSide2(absmins: &vec3_t, absmaxs: &vec3_t, p: &aas_plane_t) -> c_int {
    let mut corners: [vec3_t; 2] = [[0.0; 3]; 2];

    for i in 0..3 {
        if p.normal[i] < 0.0 {
            corners[0][i] = absmins[i];
            corners[1][i] = absmaxs[i];
        } else {
            corners[1][i] = absmins[i];
            corners[0][i] = absmaxs[i];
        }
    }
    let dist1 = DotProduct(&p.normal, &corners[0]) - p.dist;
    let dist2 = DotProduct(&p.normal, &corners[1]) - p.dist;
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
pub(crate) fn AAS_UnlinkFromAreas(areas: LinkIdx, aasworld: &mut AasWorld) {
    let mut link = areas;
    while let Some(l) = link.get() {
        let aas_link_t { areanum, next_ent, prev_ent, next_area, .. } = aasworld.linkheap[l];
        //remove the entity from the linked list of this area
        match prev_ent.get() {
            Some(p) => aasworld.linkheap[p].next_ent = next_ent,
            None => aasworld.arealinkedentities[areanum as usize] = next_ent,
        }
        if let Some(n) = next_ent.get() {
            aasworld.linkheap[n].prev_ent = prev_ent;
        }
        //deallocate the link structure
        AAS_DeAllocAASLink(l, aasworld);
        //next area the entity is linked in
        link = next_area;
    }
}

/// link the entity to the areas the bounding box is totally or partly
/// situated in. This is done with recursion down the tree using the
/// bounding box to test for plane sides
pub(crate) fn AAS_AASLinkEntity(absmins: &vec3_t, absmaxs: &vec3_t, entnum: c_int, aasworld: &mut AasWorld) -> LinkIdx {
    let mut linkstack = [aas_linkstack_t::default(); 128];

    if aasworld.loaded == 0 {
        bprint!(PRT_ERROR, c"AAS_LinkEntity: aas not loaded\n");
        return Idx::NONE;
    }

    let mut areas = Idx::NONE;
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
            let areanum = nodenum.wrapping_neg();
            //NOTE: the entity might have already been linked into this area
            // because several node children can point to the same area
            let mut link = aasworld.arealinkedentities[areanum as usize];
            while let Some(l) = link.get() {
                if aasworld.linkheap[l].entnum == entnum {
                    break;
                }
                link = aasworld.linkheap[l].next_ent;
            }
            if link.is_some() {
                continue;
            }
            //
            let Some(l) = AAS_AllocAASLink(aasworld) else { return areas };
            let first = aasworld.arealinkedentities[areanum as usize];
            aasworld.linkheap[l] = aas_link_t {
                entnum,
                areanum,
                //put the link into the entity's list of areas (the C's
                //prev_area was never read)
                next_area: areas,
                //put the link into the double linked entity list of the area
                prev_ent: Idx::NONE,
                next_ent: first,
            };
            areas = Idx::some(l);
            if let Some(f) = first.get() {
                aasworld.linkheap[f].prev_ent = Idx::some(l);
            }
            aasworld.arealinkedentities[areanum as usize] = Idx::some(l);
            //
            continue;
        }
        //if solid leaf
        if nodenum == 0 {
            continue;
        }
        //the node to test against
        let aasnode = aasworld.nodes[nodenum as usize];
        //the current node plane
        let plane = aasworld.planes[aasnode.planenum as usize];
        //get the side(s) the box is situated relative to the plane
        let side = AAS_BoxOnPlaneSide2(absmins, absmaxs, &plane);
        //if on the front side of the node
        if side & 1 != 0 {
            linkstack[sp].nodenum = aasnode.children[0];
            sp += 1;
        }
        if sp >= 127 {
            bprint!(PRT_ERROR, c"AAS_LinkEntity: stack overflow\n");
            break;
        }
        //if on the back side of the node
        if side & 2 != 0 {
            linkstack[sp].nodenum = aasnode.children[1];
            sp += 1;
        }
        if sp >= 127 {
            bprint!(PRT_ERROR, c"AAS_LinkEntity: stack overflow\n");
            break;
        }
    }
    areas
}

pub(crate) fn AAS_LinkEntityClientBBox(
    absmins: &vec3_t,
    absmaxs: &vec3_t,
    entnum: c_int,
    presencetype: c_int,
    aasworld: &mut AasWorld,
) -> LinkIdx {
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut newabsmins: vec3_t = [0.0; 3];
    let mut newabsmaxs: vec3_t = [0.0; 3];

    AAS_PresenceTypeBoundingBox(presencetype, &mut mins, &mut maxs, aasworld);
    VectorSubtract(absmins, &maxs, &mut newabsmins);
    VectorSubtract(absmaxs, &mins, &mut newabsmaxs);
    //relink the entity
    AAS_AASLinkEntity(&newabsmins, &newabsmaxs, entnum, aasworld)
}

/// `maxareas` is `areas.len()`
pub(crate) fn AAS_BBoxAreas(absmins: &vec3_t, absmaxs: &vec3_t, areas: &mut [c_int], aasworld: &mut AasWorld) -> c_int {
    let linkedareas = AAS_AASLinkEntity(absmins, absmaxs, -1, aasworld);
    let maxareas = areas.len() as c_int;
    let mut num: c_int = 0;
    let mut link = linkedareas;
    while let Some(l) = link.get() {
        areas[num as usize] = aasworld.linkheap[l].areanum;
        num += 1;
        if num >= maxareas {
            break;
        }
        link = aasworld.linkheap[l].next_area;
    }
    AAS_UnlinkFromAreas(linkedareas, aasworld);
    num
}

pub(crate) fn AAS_AreaInfo(areanum: c_int, info: &mut aas_areainfo_t, aasworld: &mut AasWorld) -> c_int {
    if areanum <= 0 || areanum >= aasworld.numareas {
        bprint!(PRT_ERROR, c"AAS_AreaInfo: areanum %d out of range\n", areanum);
        return 0;
    }
    let settings = aasworld.areasettings[areanum as usize];
    info.cluster = settings.cluster;
    info.contents = settings.contents;
    info.flags = settings.areaflags;
    info.presencetype = settings.presencetype;
    let area = &aasworld.areas[areanum as usize];
    VectorCopy(&area.mins, &mut info.mins);
    VectorCopy(&area.maxs, &mut info.maxs);
    VectorCopy(&area.center, &mut info.center);
    size_of::<aas_areainfo_t>() as c_int
}

/// None where the C's NULL (no AAS loaded); a copy of the plane
pub(crate) fn AAS_PlaneFromNum(planenum: c_int, aasworld: &mut AasWorld) -> Option<aas_plane_t> {
    if aasworld.loaded == 0 {
        return None;
    }

    Some(aasworld.planes[planenum as usize])
}
