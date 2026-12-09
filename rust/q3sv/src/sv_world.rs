//! sv_world.c: world query functions. The entities are kept in an evenly
//! spaced, axially aligned tree of world sectors (`sv_worldSectors`) so
//! that area queries, traces and point contents only look at the entities
//! near them; the clipping itself is the collision map's (qcommon::cm).
//!
//! Ported line for line; nothing here is undefined in the C for the inputs
//! it gets (an entity's number is checked by SV_SvEntityForGentity, and the
//! sector tree is built before anything is linked).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::c_int;
use std::ptr::{addr_of_mut, null_mut, write_bytes};

use q3shared::c;
use q3shared::c_ftoi;
use q3shared::q_math::{vec3_origin, RadiusFromBounds};
use qcommon::cm::load::{CM_InlineModel, CM_ModelBounds, CM_TempBoxModel};
use qcommon::cm::load::{CM_LeafArea, CM_LeafCluster};
use qcommon::cm::test::{CM_BoxLeafnums, CM_PointContents, CM_TransformedPointContents};
use qcommon::cm::trace::{CM_BoxTrace, CM_TransformedBoxTrace};
use qcommon::common::{Com_DPrintf, Com_Printf};

use crate::sv_game::{SV_GEntityForSvEntity, SV_GentityNum, SV_SvEntityForGentity};
use crate::sv_main::sv;
use crate::types::*;

/// Returns a headnode that can be used for testing or clipping to a given
/// entity. If the entity is a bsp model, the headnode will be returned,
/// otherwise a custom box tree will be constructed.
#[no_mangle]
pub unsafe extern "C" fn SV_ClipHandleForEntity(ent: *const sharedEntity_t) -> clipHandle_t {
    let ent = &*ent;
    if ent.r.bmodel != 0 {
        // explicit hulls in the BSP model
        return CM_InlineModel(ent.s.modelindex);
    }
    if ent.r.svFlags & SVF_CAPSULE != 0 {
        // create a temp capsule from bounding box sizes
        return CM_TempBoxModel(ent.r.mins.as_ptr(), ent.r.maxs.as_ptr(), 1);
    }

    // create a temp tree from bounding box sizes
    CM_TempBoxModel(ent.r.mins.as_ptr(), ent.r.maxs.as_ptr(), 0)
}

/*
===============================================================================

ENTITY CHECKING

To avoid linearly searching through lists of entities during environment testing,
the world is carved up with an evenly spaced, axially aligned bsp tree.  Entities
are kept in chains either at the final leafs, or at the first node that splits
them, which prevents having to deal with multiple fragments of a single entity.

===============================================================================
*/

#[repr(C)]
#[derive(Clone, Copy)]
pub struct worldSector_t {
    /// -1 = leaf node
    pub axis: c_int,
    pub dist: f32,
    pub children: [*mut worldSector_t; 2],
    pub entities: *mut svEntity_t,
}

pub const AREA_DEPTH: c_int = 4;
pub const AREA_NODES: usize = 64;

#[no_mangle]
pub static mut sv_worldSectors: [worldSector_t; AREA_NODES] = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut sv_numworldSectors: c_int = 0;

#[no_mangle]
pub unsafe extern "C" fn SV_SectorList_f() {
    for i in 0..AREA_NODES {
        let sec = addr_of_mut!(sv_worldSectors[i]);

        let mut c: c_int = 0;
        let mut ent = (*sec).entities;
        while !ent.is_null() {
            c += 1;
            ent = (*ent).nextEntityInWorldSector;
        }
        Com_Printf(c!("sector %i: %i entities\n"), i as c_int, c);
    }
}

/// Builds a uniformly subdivided tree for the given world size
#[no_mangle]
pub unsafe extern "C" fn SV_CreateworldSector(depth: c_int, mins: *mut f32, maxs: *mut f32) -> *mut worldSector_t {
    let anode = addr_of_mut!(sv_worldSectors).cast::<worldSector_t>().add(sv_numworldSectors as usize);
    sv_numworldSectors += 1;

    if depth == AREA_DEPTH {
        (*anode).axis = -1;
        (*anode).children = [null_mut(); 2];
        return anode;
    }

    let mins = &*(mins as *const [f32; 3]);
    let maxs = &*(maxs as *const [f32; 3]);
    let size = [maxs[0] - mins[0], maxs[1] - mins[1], maxs[2] - mins[2]];
    if size[0] > size[1] {
        (*anode).axis = 0;
    } else {
        (*anode).axis = 1;
    }

    let axis = (*anode).axis as usize;
    (*anode).dist = (0.5 * (maxs[axis] + mins[axis]) as f64) as f32;
    let mut mins1 = *mins;
    let mut mins2 = *mins;
    let mut maxs1 = *maxs;
    let mut maxs2 = *maxs;

    maxs1[axis] = (*anode).dist;
    mins2[axis] = (*anode).dist;

    (*anode).children[0] = SV_CreateworldSector(depth + 1, mins2.as_mut_ptr(), maxs2.as_mut_ptr());
    (*anode).children[1] = SV_CreateworldSector(depth + 1, mins1.as_mut_ptr(), maxs1.as_mut_ptr());

    anode
}

#[no_mangle]
pub unsafe extern "C" fn SV_ClearWorld() {
    let mut mins = [0f32; 3];
    let mut maxs = [0f32; 3];

    write_bytes(addr_of_mut!(sv_worldSectors), 0, 1);
    sv_numworldSectors = 0;

    // get world map bounds
    let h = CM_InlineModel(0);
    CM_ModelBounds(h, mins.as_mut_ptr(), maxs.as_mut_ptr());
    SV_CreateworldSector(0, mins.as_mut_ptr(), maxs.as_mut_ptr());
}

#[no_mangle]
pub unsafe extern "C" fn SV_UnlinkEntity(gEnt: *mut sharedEntity_t) {
    let ent = SV_SvEntityForGentity(gEnt);

    (*gEnt).r.linked = 0;

    let ws = (*ent).worldSector as *mut worldSector_t;
    if ws.is_null() {
        return; // not linked in anywhere
    }
    (*ent).worldSector = null_mut();

    if (*ws).entities == ent {
        (*ws).entities = (*ent).nextEntityInWorldSector;
        return;
    }

    let mut scan = (*ws).entities;
    while !scan.is_null() {
        if (*scan).nextEntityInWorldSector == ent {
            (*scan).nextEntityInWorldSector = (*ent).nextEntityInWorldSector;
            return;
        }
        scan = (*scan).nextEntityInWorldSector;
    }

    Com_Printf(c!("WARNING: SV_UnlinkEntity: not found in worldSector\n"));
}

const MAX_TOTAL_ENT_LEAFS: usize = 128;

#[no_mangle]
pub unsafe extern "C" fn SV_LinkEntity(gEnt: *mut sharedEntity_t) {
    let mut leafs = [0 as c_int; MAX_TOTAL_ENT_LEAFS];
    let mut lastLeaf: c_int = 0;

    let ent = SV_SvEntityForGentity(gEnt);

    if !(*ent).worldSector.is_null() {
        SV_UnlinkEntity(gEnt); // unlink from old position
    }

    let g = &mut *gEnt;

    // encode the size into the entityState_t for client prediction
    if g.r.bmodel != 0 {
        g.s.solid = SOLID_BMODEL; // a solid_box will never create this value
    } else if g.r.contents & (CONTENTS_SOLID | CONTENTS_BODY) != 0 {
        // assume that x/y are equal and symetric
        let mut i = c_ftoi(g.r.maxs[0]);
        if i < 1 {
            i = 1;
        }
        if i > 255 {
            i = 255;
        }

        // z is not symetric
        let mut j = c_ftoi(-g.r.mins[2]);
        if j < 1 {
            j = 1;
        }
        if j > 255 {
            j = 255;
        }

        // and z maxs can be negative...
        let mut k = c_ftoi(g.r.maxs[2] + 32.0);
        if k < 1 {
            k = 1;
        }
        if k > 255 {
            k = 255;
        }

        g.s.solid = (k << 16) | (j << 8) | i;
    } else {
        g.s.solid = 0;
    }

    // get the position
    let origin = g.r.currentOrigin;
    let angles = g.r.currentAngles;

    // set the abs box
    if g.r.bmodel != 0 && (angles[0] != 0.0 || angles[1] != 0.0 || angles[2] != 0.0) {
        // expand for rotation
        let max = RadiusFromBounds(g.r.mins.as_ptr(), g.r.maxs.as_ptr());
        for i in 0..3 {
            g.r.absmin[i] = origin[i] - max;
            g.r.absmax[i] = origin[i] + max;
        }
    } else {
        // normal
        for i in 0..3 {
            g.r.absmin[i] = origin[i] + g.r.mins[i];
            g.r.absmax[i] = origin[i] + g.r.maxs[i];
        }
    }

    // because movement is clipped an epsilon away from an actual edge,
    // we must fully check even when bounding boxes don't quite touch
    g.r.absmin[0] -= 1.0;
    g.r.absmin[1] -= 1.0;
    g.r.absmin[2] -= 1.0;
    g.r.absmax[0] += 1.0;
    g.r.absmax[1] += 1.0;
    g.r.absmax[2] += 1.0;

    // link to PVS leafs
    (*ent).numClusters = 0;
    (*ent).lastCluster = 0;
    (*ent).areanum = -1;
    (*ent).areanum2 = -1;

    //get all leafs, including solids
    let num_leafs = CM_BoxLeafnums(
        g.r.absmin.as_ptr(),
        g.r.absmax.as_ptr(),
        leafs.as_mut_ptr(),
        MAX_TOTAL_ENT_LEAFS as c_int,
        &mut lastLeaf,
    );

    // if none of the leafs were inside the map, the
    // entity is outside the world and can be considered unlinked
    if num_leafs == 0 {
        return;
    }

    // set areas, even from clusters that don't fit in the entity array
    for i in 0..num_leafs as usize {
        let area = CM_LeafArea(leafs[i]);
        if area != -1 {
            // doors may legally straggle two areas,
            // but nothing should evern need more than that
            if (*ent).areanum != -1 && (*ent).areanum != area {
                if (*ent).areanum2 != -1 && (*ent).areanum2 != area && sv.state == SS_LOADING {
                    Com_DPrintf(
                        c!("Object %i touching 3 areas at %f %f %f\n"),
                        g.s.number,
                        g.r.absmin[0] as f64,
                        g.r.absmin[1] as f64,
                        g.r.absmin[2] as f64,
                    );
                }
                (*ent).areanum2 = area;
            } else {
                (*ent).areanum = area;
            }
        }
    }

    // store as many explicit clusters as we can
    (*ent).numClusters = 0;
    let mut i = 0;
    while i < num_leafs {
        let cluster = CM_LeafCluster(leafs[i as usize]);
        if cluster != -1 {
            (*ent).clusternums[(*ent).numClusters as usize] = cluster;
            (*ent).numClusters += 1;
            if (*ent).numClusters == MAX_ENT_CLUSTERS {
                break;
            }
        }
        i += 1;
    }

    // store off a last cluster if we need to
    if i != num_leafs {
        (*ent).lastCluster = CM_LeafCluster(lastLeaf);
    }

    g.r.linkcount = g.r.linkcount.wrapping_add(1);

    // find the first world sector node that the ent's box crosses
    let mut node = addr_of_mut!(sv_worldSectors).cast::<worldSector_t>();
    loop {
        if (*node).axis == -1 {
            break;
        }
        let axis = (*node).axis as usize;
        if g.r.absmin[axis] > (*node).dist {
            node = (*node).children[0];
        } else if g.r.absmax[axis] < (*node).dist {
            node = (*node).children[1];
        } else {
            break; // crosses the node
        }
    }

    // link it in
    (*ent).worldSector = node as *mut worldSector_s;
    (*ent).nextEntityInWorldSector = (*node).entities;
    (*node).entities = ent;

    g.r.linked = 1;
}

/*
============================================================================

AREA QUERY

Fills in a list of all entities who's absmin / absmax intersects the given
bounds.  This does NOT mean that they actually touch in the case of bmodels.
============================================================================
*/

#[repr(C)]
pub struct areaParms_t {
    pub mins: *const f32,
    pub maxs: *const f32,
    pub list: *mut c_int,
    pub count: c_int,
    pub maxcount: c_int,
}

#[no_mangle]
pub unsafe extern "C" fn SV_AreaEntities_r(node: *mut worldSector_t, ap: *mut areaParms_t) {
    let ap = &mut *ap;
    let amins = &*(ap.mins as *const [f32; 3]);
    let amaxs = &*(ap.maxs as *const [f32; 3]);

    let mut check = (*node).entities;
    while !check.is_null() {
        let next = (*check).nextEntityInWorldSector;

        let gcheck = &*SV_GEntityForSvEntity(check);

        if gcheck.r.absmin[0] > amaxs[0]
            || gcheck.r.absmin[1] > amaxs[1]
            || gcheck.r.absmin[2] > amaxs[2]
            || gcheck.r.absmax[0] < amins[0]
            || gcheck.r.absmax[1] < amins[1]
            || gcheck.r.absmax[2] < amins[2]
        {
            check = next;
            continue;
        }

        if ap.count == ap.maxcount {
            Com_Printf(c!("SV_AreaEntities: MAXCOUNT\n"));
            return;
        }

        *ap.list.add(ap.count as usize) = check.offset_from(addr_of_mut!(sv.svEntities).cast::<svEntity_t>()) as c_int;
        ap.count += 1;
        check = next;
    }

    if (*node).axis == -1 {
        return; // terminal node
    }

    // recurse down both sides
    let axis = (*node).axis as usize;
    if amaxs[axis] > (*node).dist {
        SV_AreaEntities_r((*node).children[0], ap);
    }
    if amins[axis] < (*node).dist {
        SV_AreaEntities_r((*node).children[1], ap);
    }
}

#[no_mangle]
pub unsafe extern "C" fn SV_AreaEntities(
    mins: *const f32,
    maxs: *const f32,
    entityList: *mut c_int,
    maxcount: c_int,
) -> c_int {
    let mut ap = areaParms_t { mins, maxs, list: entityList, count: 0, maxcount };

    SV_AreaEntities_r(addr_of_mut!(sv_worldSectors).cast(), &mut ap);

    ap.count
}

//===========================================================================

#[repr(C)]
pub struct moveclip_t {
    /// enclose the test object along entire move
    pub boxmins: vec3_t,
    pub boxmaxs: vec3_t,
    pub mins: *const f32,
    /// size of the moving object
    pub maxs: *const f32,
    pub start: *const f32,
    pub end: vec3_t,
    pub trace: trace_t,
    pub passEntityNum: c_int,
    pub contentmask: c_int,
    pub capsule: c_int,
}

#[no_mangle]
pub unsafe extern "C" fn SV_ClipToEntity(
    trace: *mut trace_t,
    start: *const f32,
    mins: *const f32,
    maxs: *const f32,
    end: *const f32,
    entityNum: c_int,
    contentmask: c_int,
    capsule: c_int,
) {
    let touch = SV_GentityNum(entityNum);

    write_bytes(trace, 0, 1);

    // if it doesn't have any brushes of a type we
    // are looking for, ignore it
    if contentmask & (*touch).r.contents == 0 {
        (*trace).fraction = 1.0;
        return;
    }

    // might intersect, so do an exact clip
    let clipHandle = SV_ClipHandleForEntity(touch);

    let origin = (*touch).r.currentOrigin.as_ptr();
    let mut angles = (*touch).r.currentAngles.as_ptr();

    if (*touch).r.bmodel == 0 {
        angles = addr_of_mut!(vec3_origin) as *const f32; // boxes don't rotate
    }

    CM_TransformedBoxTrace(
        trace,
        start,
        end,
        mins as *mut f32,
        maxs as *mut f32,
        clipHandle,
        contentmask,
        origin,
        angles,
        capsule,
    );

    if (*trace).fraction < 1.0 {
        (*trace).entityNum = (*touch).s.number;
    }
}

#[no_mangle]
pub unsafe extern "C" fn SV_ClipMoveToEntities(clip: *mut moveclip_t) {
    let clip = &mut *clip;
    let mut touchlist = [0 as c_int; MAX_GENTITIES as usize];
    let mut trace: trace_t = std::mem::zeroed();

    let num = SV_AreaEntities(clip.boxmins.as_ptr(), clip.boxmaxs.as_ptr(), touchlist.as_mut_ptr(), MAX_GENTITIES);

    // Found in the C: botlib traces with passEntityNum -1 (BotInitLevelItems,
    // through BotImport_Trace), and the C reads SV_GentityNum(-1)'s ownerNum,
    // one gentity before the game's array (inside a QVM's memory; with a
    // native module, whatever global precedes g_entities). The port stops at
    // the bound: a pass entity outside the array has no owner.
    let mut passOwnerNum;
    if clip.passEntityNum != ENTITYNUM_NONE
        && (clip.passEntityNum < 0 || clip.passEntityNum >= MAX_GENTITIES as c_int)
    {
        passOwnerNum = -1;
    } else if clip.passEntityNum != ENTITYNUM_NONE {
        passOwnerNum = (*SV_GentityNum(clip.passEntityNum)).r.ownerNum;
        if passOwnerNum == ENTITYNUM_NONE {
            passOwnerNum = -1;
        }
    } else {
        passOwnerNum = -1;
    }

    for i in 0..num as usize {
        if clip.trace.allsolid != 0 {
            return;
        }
        let touch = SV_GentityNum(touchlist[i]);

        // see if we should ignore this entity
        if clip.passEntityNum != ENTITYNUM_NONE {
            if touchlist[i] == clip.passEntityNum {
                continue; // don't clip against the pass entity
            }
            if (*touch).r.ownerNum == clip.passEntityNum {
                continue; // don't clip against own missiles
            }
            if (*touch).r.ownerNum == passOwnerNum {
                continue; // don't clip against other missiles from our owner
            }
        }

        // if it doesn't have any brushes of a type we
        // are looking for, ignore it
        if clip.contentmask & (*touch).r.contents == 0 {
            continue;
        }

        // might intersect, so do an exact clip
        let clipHandle = SV_ClipHandleForEntity(touch);

        let origin = (*touch).r.currentOrigin.as_ptr();
        let mut angles = (*touch).r.currentAngles.as_ptr();

        if (*touch).r.bmodel == 0 {
            angles = addr_of_mut!(vec3_origin) as *const f32; // boxes don't rotate
        }

        CM_TransformedBoxTrace(
            &mut trace,
            clip.start,
            clip.end.as_ptr(),
            clip.mins as *mut f32,
            clip.maxs as *mut f32,
            clipHandle,
            clip.contentmask,
            origin,
            angles,
            clip.capsule,
        );

        if trace.allsolid != 0 {
            clip.trace.allsolid = 1;
            trace.entityNum = (*touch).s.number;
        } else if trace.startsolid != 0 {
            clip.trace.startsolid = 1;
            trace.entityNum = (*touch).s.number;
        }

        if trace.fraction < clip.trace.fraction {
            // make sure we keep a startsolid from a previous trace
            let oldStart = clip.trace.startsolid;

            trace.entityNum = (*touch).s.number;
            clip.trace = trace;
            clip.trace.startsolid |= oldStart;
        }
    }
}

/// Moves the given mins/maxs volume through the world from start to end.
/// passEntityNum and entities owned by passEntityNum are explicitly not
/// checked.
#[no_mangle]
pub unsafe extern "C" fn SV_Trace(
    results: *mut trace_t,
    start: *const f32,
    mut mins: *mut f32,
    mut maxs: *mut f32,
    end: *const f32,
    passEntityNum: c_int,
    contentmask: c_int,
    capsule: c_int,
) {
    if mins.is_null() {
        mins = addr_of_mut!(vec3_origin) as *mut f32;
    }
    if maxs.is_null() {
        maxs = addr_of_mut!(vec3_origin) as *mut f32;
    }

    let mut clip: moveclip_t = std::mem::zeroed();

    // clip to world
    CM_BoxTrace(&mut clip.trace, start, end, mins, maxs, 0, contentmask, capsule);
    clip.trace.entityNum = if clip.trace.fraction != 1.0 { ENTITYNUM_WORLD } else { ENTITYNUM_NONE };
    if clip.trace.fraction == 0.0 {
        *results = clip.trace;
        return; // blocked immediately by the world
    }

    clip.contentmask = contentmask;
    clip.start = start;
    //	VectorCopy( clip.trace.endpos, clip.end );
    clip.end = *(end as *const [f32; 3]);
    clip.mins = mins;
    clip.maxs = maxs;
    clip.passEntityNum = passEntityNum;
    clip.capsule = capsule;

    // create the bounding box of the entire move
    // we can limit it to the part of the move not
    // already clipped off by the world, which can be
    // a significant savings for line of sight and shot traces
    let s = &*(start as *const [f32; 3]);
    let e = &*(end as *const [f32; 3]);
    let cmins = &*(clip.mins as *const [f32; 3]);
    let cmaxs = &*(clip.maxs as *const [f32; 3]);
    for i in 0..3 {
        if e[i] > s[i] {
            clip.boxmins[i] = s[i] + cmins[i] - 1.0;
            clip.boxmaxs[i] = clip.end[i] + cmaxs[i] + 1.0;
        } else {
            clip.boxmins[i] = clip.end[i] + cmins[i] - 1.0;
            clip.boxmaxs[i] = s[i] + cmaxs[i] + 1.0;
        }
    }

    // clip to other solid entities
    SV_ClipMoveToEntities(&mut clip);

    *results = clip.trace;
}

#[no_mangle]
pub unsafe extern "C" fn SV_PointContents(p: *const f32, passEntityNum: c_int) -> c_int {
    let mut touch = [0 as c_int; MAX_GENTITIES as usize];

    // get base contents from world
    let mut contents = CM_PointContents(p, 0);

    // or in contents from all the other entities
    let num = SV_AreaEntities(p, p, touch.as_mut_ptr(), MAX_GENTITIES);

    for i in 0..num as usize {
        if touch[i] == passEntityNum {
            continue;
        }
        let hit = SV_GentityNum(touch[i]);
        // might intersect, so do an exact clip
        let clipHandle = SV_ClipHandleForEntity(hit);
        // (the C picks angles here, vec3_origin for boxes, then passes
        // hit->s.angles regardless)

        let c2 = CM_TransformedPointContents(p, clipHandle, (*hit).s.origin.as_ptr(), (*hit).s.angles.as_ptr());

        contents |= c2;
    }

    contents
}
