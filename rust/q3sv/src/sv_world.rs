//! sv_world.c: world query functions. The entities are kept in an evenly
//! spaced, axially aligned tree of world sectors (`ServerState::world`)
//! so that area queries, traces and point contents only look at the
//! entities near them; the clipping itself is the collision map's
//! (qcommon::cm).
//!
//! The tree and each sector's chain of entities are indices (a sector's
//! children, its first entity, an entity's next one: see crate::state)
//! where the C has pointers. The public functions under the C's names are
//! entry points (the game's system calls, the tests); the server's own
//! code calls the ones that take the state.
//!
//! Ported line for line; nothing here is undefined in the C for the inputs
//! it gets (an entity's number is checked by SV_SvEntityForGentity, and the
//! sector tree is built before anything is linked).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::error::ComResult;
use std::ffi::c_int;
use std::ptr::{addr_of_mut, write_bytes};

use q3shared::c;
use q3shared::c_ftoi;
use q3shared::q_math::{vec3_origin, RadiusFromBounds};
use qcommon::cm::load::{CM_InlineModel, CM_ModelBounds, CM_TempBoxModel};
use qcommon::cm::load::{CM_LeafArea, CM_LeafCluster};
use qcommon::cm::test::{CM_BoxLeafnums, CM_PointContents, CM_TransformedPointContents};
use qcommon::cm::trace::{CM_BoxTrace, CM_TransformedBoxTrace};

use crate::state::{state, ServerState, SvState, WorldSector};
use crate::sv_game::{sv_entity_num, SV_GentityNum};
use q3types::*;

/// Returns a headnode that can be used for testing or clipping to a given
/// entity. If the entity is a bsp model, the headnode will be returned,
/// otherwise a custom box tree will be constructed.
pub(crate) unsafe fn SV_ClipHandleForEntity(ent: *const sharedEntity_t) -> ComResult<clipHandle_t> {
    let ent = &*ent;
    if ent.r.bmodel != 0 {
        // explicit hulls in the BSP model
        return Ok(CM_InlineModel(ent.s.modelindex)?);
    }
    if ent.r.svFlags & SVF_CAPSULE != 0 {
        // create a temp capsule from bounding box sizes
        return Ok(CM_TempBoxModel(ent.r.mins.as_ptr(), ent.r.maxs.as_ptr(), 1));
    }

    // create a temp tree from bounding box sizes
    Ok(CM_TempBoxModel(ent.r.mins.as_ptr(), ent.r.maxs.as_ptr(), 0))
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

pub(crate) const AREA_DEPTH: c_int = 4;
pub(crate) const AREA_NODES: usize = 64;

pub unsafe fn SV_SectorList_f() -> ComResult<()> {
    let st = state();
    for i in 0..AREA_NODES {
        // (sectors past the tree are the C's zeroed ones: no entities)
        let mut c: c_int = 0;
        let mut ent = st.world.get(i).and_then(|s| s.entities);
        while let Some(e) = ent {
            c += 1;
            ent = st.sv.svEntities[e].nextEntityInWorldSector;
        }
        com_printf!(c!("sector %i: %i entities\n"), i as c_int, c);
    }
    Ok(())
}

/// Builds a uniformly subdivided tree for the given world size
pub(crate) fn SV_CreateworldSector(
    world: &mut Vec<WorldSector>,
    depth: c_int,
    mins: &[f32; 3],
    maxs: &[f32; 3],
) -> usize {
    let anode = world.len();
    world.push(WorldSector::default());

    if depth == AREA_DEPTH {
        world[anode].axis = -1;
        return anode;
    }

    let size = [maxs[0] - mins[0], maxs[1] - mins[1], maxs[2] - mins[2]];
    let axis = if size[0] > size[1] { 0 } else { 1 };
    let dist = (0.5 * (maxs[axis] + mins[axis]) as f64) as f32;
    world[anode].axis = axis as c_int;
    world[anode].dist = dist;

    let mins1 = *mins;
    let mut mins2 = *mins;
    let mut maxs1 = *maxs;
    let maxs2 = *maxs;

    maxs1[axis] = dist;
    mins2[axis] = dist;

    let c0 = SV_CreateworldSector(world, depth + 1, &mins2, &maxs2);
    let c1 = SV_CreateworldSector(world, depth + 1, &mins1, &maxs1);
    world[anode].children = [c0, c1];

    anode
}

pub unsafe fn SV_ClearWorld() -> ComResult<()> {
    clear_world(state())
}

pub(crate) unsafe fn clear_world(st: &mut ServerState) -> ComResult<()> {
    let mut mins = [0f32; 3];
    let mut maxs = [0f32; 3];

    st.world.clear();

    // get world map bounds
    let h = CM_InlineModel(0)?;
    CM_ModelBounds(h, mins.as_mut_ptr(), maxs.as_mut_ptr())?;
    SV_CreateworldSector(&mut st.world, 0, &mins, &maxs);
    Ok(())
}

pub unsafe fn SV_UnlinkEntity(gEnt: *mut sharedEntity_t) -> ComResult<()> {
    unlink_entity(state(), gEnt)
}

pub(crate) unsafe fn unlink_entity(st: &mut ServerState, gEnt: *mut sharedEntity_t) -> ComResult<()> {
    let ent = sv_entity_num(gEnt)?;
    let ServerState { sv, world, .. } = st;
    let ents = &mut sv.svEntities;

    (*gEnt).r.linked = 0;

    let Some(ws) = ents[ent].worldSector else {
        return Ok(()); // not linked in anywhere
    };
    ents[ent].worldSector = None;

    if world[ws].entities == Some(ent) {
        world[ws].entities = ents[ent].nextEntityInWorldSector;
        return Ok(());
    }

    let mut scan = world[ws].entities;
    while let Some(s) = scan {
        if ents[s].nextEntityInWorldSector == Some(ent) {
            ents[s].nextEntityInWorldSector = ents[ent].nextEntityInWorldSector;
            return Ok(());
        }
        scan = ents[s].nextEntityInWorldSector;
    }

    com_printf!(c!("WARNING: SV_UnlinkEntity: not found in worldSector\n"));
    Ok(())
}

const MAX_TOTAL_ENT_LEAFS: usize = 128;

pub unsafe fn SV_LinkEntity(gEnt: *mut sharedEntity_t) -> ComResult<()> {
    link_entity(state(), gEnt)
}

pub(crate) unsafe fn link_entity(st: &mut ServerState, gEnt: *mut sharedEntity_t) -> ComResult<()> {
    let mut leafs = [0 as c_int; MAX_TOTAL_ENT_LEAFS];
    let mut lastLeaf: c_int = 0;

    let num = sv_entity_num(gEnt)?;

    if st.sv.svEntities[num].worldSector.is_some() {
        unlink_entity(st, gEnt)?; // unlink from old position
    }

    let loading = st.sv.state == SvState::Loading;
    let ServerState { sv, world, .. } = st;
    let ent = &mut sv.svEntities[num];
    let g = &mut *gEnt;

    // encode the size into the entityState_t for client prediction
    if g.r.bmodel != 0 {
        g.s.solid = SOLID_BMODEL; // a solid_box will never create this value
    } else if g.r.contents & (CONTENTS_SOLID | CONTENTS_BODY) != 0 {
        // assume that x/y are equal and symetric
        let i = c_ftoi(g.r.maxs[0]).clamp(1, 255);

        // z is not symetric
        let j = c_ftoi(-g.r.mins[2]).clamp(1, 255);

        // and z maxs can be negative...
        let k = c_ftoi(g.r.maxs[2] + 32.0).clamp(1, 255);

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
    ent.numClusters = 0;
    ent.lastCluster = 0;
    ent.areanum = -1;
    ent.areanum2 = -1;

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
        return Ok(());
    }

    // set areas, even from clusters that don't fit in the entity array
    for &leaf in &leafs[..num_leafs as usize] {
        let area = CM_LeafArea(leaf)?;
        if area != -1 {
            // doors may legally straggle two areas,
            // but nothing should evern need more than that
            if ent.areanum != -1 && ent.areanum != area {
                if ent.areanum2 != -1 && ent.areanum2 != area && loading {
                    com_dprintf!(
                        c!("Object %i touching 3 areas at %f %f %f\n"),
                        g.s.number,
                        g.r.absmin[0] as f64,
                        g.r.absmin[1] as f64,
                        g.r.absmin[2] as f64,
                    );
                }
                ent.areanum2 = area;
            } else {
                ent.areanum = area;
            }
        }
    }

    // store as many explicit clusters as we can
    ent.numClusters = 0;
    let mut i = 0;
    while i < num_leafs {
        let cluster = CM_LeafCluster(leafs[i as usize])?;
        if cluster != -1 {
            ent.clusternums[ent.numClusters as usize] = cluster;
            ent.numClusters += 1;
            if ent.numClusters == MAX_ENT_CLUSTERS {
                break;
            }
        }
        i += 1;
    }

    // store off a last cluster if we need to
    if i != num_leafs {
        ent.lastCluster = CM_LeafCluster(lastLeaf)?;
    }

    g.r.linkcount = g.r.linkcount.wrapping_add(1);

    // find the first world sector node that the ent's box crosses
    let mut node = 0;
    loop {
        let n = &world[node];
        if n.axis == -1 {
            break;
        }
        let axis = n.axis as usize;
        if g.r.absmin[axis] > n.dist {
            node = n.children[0];
        } else if g.r.absmax[axis] < n.dist {
            node = n.children[1];
        } else {
            break; // crosses the node
        }
    }

    // link it in
    ent.worldSector = Some(node);
    ent.nextEntityInWorldSector = world[node].entities;
    world[node].entities = Some(num);

    g.r.linked = 1;
    Ok(())
}

/*
============================================================================

AREA QUERY

Fills in a list of all entities who's absmin / absmax intersects the given
bounds.  This does NOT mean that they actually touch in the case of bmodels.
============================================================================
*/

pub struct areaParms_t<'a> {
    pub mins: &'a [f32; 3],
    pub maxs: &'a [f32; 3],
    pub list: *mut c_int,
    pub count: c_int,
    pub maxcount: c_int,
}

pub(crate) unsafe fn SV_AreaEntities_r(st: &ServerState, node: usize, ap: &mut areaParms_t) {
    let amins = ap.mins;
    let amaxs = ap.maxs;
    let n = &st.world[node];

    let mut check = n.entities;
    while let Some(e) = check {
        let next = st.sv.svEntities[e].nextEntityInWorldSector;

        let gcheck = &*SV_GentityNum(&st.sv, e as c_int);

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
            com_printf!(c!("SV_AreaEntities: MAXCOUNT\n"));
            return;
        }

        *ap.list.add(ap.count as usize) = e as c_int;
        ap.count += 1;
        check = next;
    }

    if n.axis == -1 {
        return; // terminal node
    }

    // recurse down both sides
    let axis = n.axis as usize;
    if amaxs[axis] > n.dist {
        SV_AreaEntities_r(st, n.children[0], ap);
    }
    if amins[axis] < n.dist {
        SV_AreaEntities_r(st, n.children[1], ap);
    }
}

pub unsafe fn SV_AreaEntities(mins: *const f32, maxs: *const f32, entityList: *mut c_int, maxcount: c_int) -> c_int {
    area_entities(state(), mins, maxs, entityList, maxcount)
}

pub(crate) unsafe fn area_entities(
    st: &ServerState,
    mins: *const f32,
    maxs: *const f32,
    entityList: *mut c_int,
    maxcount: c_int,
) -> c_int {
    let mut ap = areaParms_t {
        mins: &*(mins as *const [f32; 3]),
        maxs: &*(maxs as *const [f32; 3]),
        list: entityList,
        count: 0,
        maxcount,
    };

    SV_AreaEntities_r(st, 0, &mut ap);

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

pub(crate) unsafe fn SV_ClipToEntity(
    st: &ServerState,
    trace: *mut trace_t,
    start: *const f32,
    mins: *const f32,
    maxs: *const f32,
    end: *const f32,
    entityNum: c_int,
    contentmask: c_int,
    capsule: c_int,
) -> ComResult<()> {
    let touch = SV_GentityNum(&st.sv, entityNum);

    write_bytes(trace, 0, 1);

    // if it doesn't have any brushes of a type we
    // are looking for, ignore it
    if contentmask & (*touch).r.contents == 0 {
        (*trace).fraction = 1.0;
        return Ok(());
    }

    // might intersect, so do an exact clip
    let clipHandle = SV_ClipHandleForEntity(touch)?;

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
    )?;

    if (*trace).fraction < 1.0 {
        (*trace).entityNum = (*touch).s.number;
    }
    Ok(())
}

pub(crate) unsafe fn SV_ClipMoveToEntities(st: &ServerState, clip: &mut moveclip_t) -> ComResult<()> {
    let mut touchlist = [0 as c_int; MAX_GENTITIES as usize];
    let mut trace: trace_t = std::mem::zeroed();

    let num = area_entities(st, clip.boxmins.as_ptr(), clip.boxmaxs.as_ptr(), touchlist.as_mut_ptr(), MAX_GENTITIES);

    // Found in the C: botlib traces with passEntityNum -1 (BotInitLevelItems,
    // through BotImport_Trace), and the C reads SV_GentityNum(-1)'s ownerNum,
    // one gentity before the game's array (inside a QVM's memory; with a
    // native module, whatever global precedes g_entities). The port stops at
    // the bound: a pass entity outside the array has no owner.
    let mut passOwnerNum;
    if clip.passEntityNum != ENTITYNUM_NONE && (clip.passEntityNum < 0 || clip.passEntityNum >= MAX_GENTITIES as c_int)
    {
        passOwnerNum = -1;
    } else if clip.passEntityNum != ENTITYNUM_NONE {
        passOwnerNum = (*SV_GentityNum(&st.sv, clip.passEntityNum)).r.ownerNum;
        if passOwnerNum == ENTITYNUM_NONE {
            passOwnerNum = -1;
        }
    } else {
        passOwnerNum = -1;
    }

    for &t in &touchlist[..num as usize] {
        if clip.trace.allsolid != 0 {
            return Ok(());
        }
        let touch = SV_GentityNum(&st.sv, t);

        // see if we should ignore this entity
        if clip.passEntityNum != ENTITYNUM_NONE {
            if t == clip.passEntityNum {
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
        let clipHandle = SV_ClipHandleForEntity(touch)?;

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
        )?;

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
    Ok(())
}

/// Moves the given mins/maxs volume through the world from start to end.
/// passEntityNum and entities owned by passEntityNum are explicitly not
/// checked.
pub unsafe fn SV_Trace(
    results: *mut trace_t,
    start: *const f32,
    mins: *mut f32,
    maxs: *mut f32,
    end: *const f32,
    passEntityNum: c_int,
    contentmask: c_int,
    capsule: c_int,
) -> ComResult<()> {
    trace(state(), results, start, mins, maxs, end, passEntityNum, contentmask, capsule)
}

pub(crate) unsafe fn trace(
    st: &ServerState,
    results: *mut trace_t,
    start: *const f32,
    mut mins: *mut f32,
    mut maxs: *mut f32,
    end: *const f32,
    passEntityNum: c_int,
    contentmask: c_int,
    capsule: c_int,
) -> ComResult<()> {
    if mins.is_null() {
        mins = addr_of_mut!(vec3_origin) as *mut f32;
    }
    if maxs.is_null() {
        maxs = addr_of_mut!(vec3_origin) as *mut f32;
    }

    let mut clip: moveclip_t = std::mem::zeroed();

    // clip to world
    CM_BoxTrace(&mut clip.trace, start, end, mins, maxs, 0, contentmask, capsule)?;
    clip.trace.entityNum = if clip.trace.fraction != 1.0 { ENTITYNUM_WORLD } else { ENTITYNUM_NONE };
    if clip.trace.fraction == 0.0 {
        *results = clip.trace;
        return Ok(()); // blocked immediately by the world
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
    SV_ClipMoveToEntities(st, &mut clip)?;

    *results = clip.trace;
    Ok(())
}

pub unsafe fn SV_PointContents(p: *const f32, passEntityNum: c_int) -> ComResult<c_int> {
    Ok(point_contents(state(), p, passEntityNum)?)
}

pub(crate) unsafe fn point_contents(st: &ServerState, p: *const f32, passEntityNum: c_int) -> ComResult<c_int> {
    let mut touch = [0 as c_int; MAX_GENTITIES as usize];

    // get base contents from world
    let mut contents = CM_PointContents(p, 0)?;

    // or in contents from all the other entities
    let num = area_entities(st, p, p, touch.as_mut_ptr(), MAX_GENTITIES);

    for &t in &touch[..num as usize] {
        if t == passEntityNum {
            continue;
        }
        let hit = SV_GentityNum(&st.sv, t);
        // might intersect, so do an exact clip
        let clipHandle = SV_ClipHandleForEntity(hit)?;
        // (the C picks angles here, vec3_origin for boxes, then passes
        // hit->s.angles regardless)

        let c2 = CM_TransformedPointContents(p, clipHandle, (*hit).s.origin.as_ptr(), (*hit).s.angles.as_ptr())?;

        contents |= c2;
    }

    Ok(contents)
}
