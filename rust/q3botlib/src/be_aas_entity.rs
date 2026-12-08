//! be_aas_entity.c: the entities the game reports each frame, linked into
//! the AAS areas, and what the bots may ask about them.
//!
//! The C's `abs(dir[0])` in `AAS_NearestEntity` passes a float to the int
//! `abs`: the distance is cut to an int first (and `abs(INT_MIN)` stays
//! INT_MIN, as gcc's code gives). The port computes the same.
//!
//! Found in the C: `AAS_NextEntity(INT_MAX)` increments past INT_MAX (to
//! INT_MIN with -fwrapv) and indexes before the entities; the port returns 0.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::c_int;

use crate::shared::*;
use q3shared::c_ftoi;

const MAX_GENTITIES: c_int = 1 << 10;
const ENTITYNUM_WORLD: c_int = MAX_GENTITIES - 2;
const SOLID_BBOX: c_int = solid_t_SOLID_BBOX as c_int;
const SOLID_BSP: c_int = solid_t_SOLID_BSP as c_int;
const ET_MOVER: c_int = 4;

// defined in other botlib files
use crate::be_aas_bspq3::{AAS_BSPLinkEntity, AAS_BSPModelMinsMaxsOrigin, AAS_UnlinkFromBSPLeaves};
use crate::be_aas_main::{AAS_Time, aasworld};
use crate::be_aas_reach::{AAS_BestReachableLinkArea};
use crate::be_aas_sample::{AAS_LinkEntityClientBBox, AAS_UnlinkFromAreas};

#[no_mangle]
pub unsafe extern "C" fn AAS_UpdateEntity(entnum: c_int, state: *mut bot_entitystate_t) -> c_int {
    let mut absmins = [0f32; 3];
    let mut absmaxs = [0f32; 3];

    if aasworld.loaded == 0 {
        bprint!(PRT_MESSAGE, "AAS_UpdateEntity: not loaded\n");
        return BLERR_NOAASFILE;
    }

    let ent = aasworld.entities.offset(entnum as isize);

    if state.is_null() {
        //unlink the entity
        AAS_UnlinkFromAreas((*ent).areas);
        //unlink the entity from the BSP leaves
        AAS_UnlinkFromBSPLeaves((*ent).leaves);
        //
        (*ent).areas = null_mut();
        //
        (*ent).leaves = null_mut();
        return BLERR_NOERROR;
    }
    let i = &mut (*ent).i;
    let state = &mut *state;

    i.update_time = AAS_Time() - i.ltime;
    i.type_ = state.type_;
    i.flags = state.flags;
    i.ltime = AAS_Time();
    VectorCopy(i.origin.as_ptr(), i.lastvisorigin.as_mut_ptr());
    VectorCopy(state.old_origin.as_ptr(), i.old_origin.as_mut_ptr());
    i.solid = state.solid;
    i.groundent = state.groundent;
    i.modelindex = state.modelindex;
    i.modelindex2 = state.modelindex2;
    i.frame = state.frame;
    i.event = state.event;
    i.eventParm = state.eventParm;
    i.powerups = state.powerups;
    i.weapon = state.weapon;
    i.legsAnim = state.legsAnim;
    i.torsoAnim = state.torsoAnim;
    //number of the entity
    i.number = entnum;
    //updated so set valid flag
    i.valid = qtrue;
    //link everything the first frame
    let mut relink = aasworld.numframes == 1;
    //
    if i.solid == SOLID_BSP {
        //if the angles of the model changed
        if VectorCompare(state.angles.as_ptr(), i.angles.as_ptr()) == 0 {
            VectorCopy(state.angles.as_ptr(), i.angles.as_mut_ptr());
            relink = true;
        }
        //get the mins and maxs of the model
        //FIXME: rotate mins and maxs
        AAS_BSPModelMinsMaxsOrigin(
            i.modelindex,
            i.angles.as_mut_ptr(),
            i.mins.as_mut_ptr(),
            i.maxs.as_mut_ptr(),
            null_mut(),
        );
    } else if i.solid == SOLID_BBOX {
        //if the bounding box size changed
        if VectorCompare(state.mins.as_ptr(), i.mins.as_ptr()) == 0
            || VectorCompare(state.maxs.as_ptr(), i.maxs.as_ptr()) == 0
        {
            VectorCopy(state.mins.as_ptr(), i.mins.as_mut_ptr());
            VectorCopy(state.maxs.as_ptr(), i.maxs.as_mut_ptr());
            relink = true;
        }
        VectorCopy(state.angles.as_ptr(), i.angles.as_mut_ptr());
    }
    //if the origin changed
    if VectorCompare(state.origin.as_ptr(), i.origin.as_ptr()) == 0 {
        VectorCopy(state.origin.as_ptr(), i.origin.as_mut_ptr());
        relink = true;
    }
    //if the entity should be relinked
    if relink {
        //don't link the world model
        if entnum != ENTITYNUM_WORLD {
            //absolute mins and maxs
            VectorAdd(i.mins.as_ptr(), i.origin.as_ptr(), absmins.as_mut_ptr());
            VectorAdd(i.maxs.as_ptr(), i.origin.as_ptr(), absmaxs.as_mut_ptr());
            //unlink the entity
            AAS_UnlinkFromAreas((*ent).areas);
            //relink the entity to the AAS areas (use the larges bbox)
            (*ent).areas =
                AAS_LinkEntityClientBBox(absmins.as_mut_ptr(), absmaxs.as_mut_ptr(), entnum, PRESENCE_NORMAL);
            //unlink the entity from the BSP leaves
            AAS_UnlinkFromBSPLeaves((*ent).leaves);
            //link the entity to the world BSP tree
            (*ent).leaves = AAS_BSPLinkEntity(absmins.as_mut_ptr(), absmaxs.as_mut_ptr(), entnum, 0);
        }
    }
    BLERR_NOERROR
}

#[no_mangle]
pub unsafe extern "C" fn AAS_EntityInfo(entnum: c_int, info: *mut aas_entityinfo_t) {
    if aasworld.initialized == 0 {
        bprint!(PRT_FATAL, "AAS_EntityInfo: aasworld not initialized\n");
        memzero(info);
        return;
    }

    if entnum < 0 || entnum >= aasworld.maxentities {
        bprint!(PRT_FATAL, "AAS_EntityInfo: entnum %d out of range\n", entnum);
        memzero(info);
        return;
    }

    *info = (*aasworld.entities.add(entnum as usize)).i;
}

#[no_mangle]
pub unsafe extern "C" fn AAS_EntityOrigin(entnum: c_int, origin: *mut f32) {
    if entnum < 0 || entnum >= aasworld.maxentities {
        bprint!(PRT_FATAL, "AAS_EntityOrigin: entnum %d out of range\n", entnum);
        VectorClear(origin);
        return;
    }

    VectorCopy((*aasworld.entities.add(entnum as usize)).i.origin.as_ptr(), origin);
}

#[no_mangle]
pub unsafe extern "C" fn AAS_EntityModelindex(entnum: c_int) -> c_int {
    if entnum < 0 || entnum >= aasworld.maxentities {
        bprint!(PRT_FATAL, "AAS_EntityModelindex: entnum %d out of range\n", entnum);
        return 0;
    }
    (*aasworld.entities.add(entnum as usize)).i.modelindex
}

#[no_mangle]
pub unsafe extern "C" fn AAS_EntityType(entnum: c_int) -> c_int {
    if aasworld.initialized == 0 {
        return 0;
    }

    if entnum < 0 || entnum >= aasworld.maxentities {
        bprint!(PRT_FATAL, "AAS_EntityType: entnum %d out of range\n", entnum);
        return 0;
    }
    (*aasworld.entities.add(entnum as usize)).i.type_
}

#[no_mangle]
pub unsafe extern "C" fn AAS_EntityModelNum(entnum: c_int) -> c_int {
    if aasworld.initialized == 0 {
        return 0;
    }

    if entnum < 0 || entnum >= aasworld.maxentities {
        bprint!(PRT_FATAL, "AAS_EntityModelNum: entnum %d out of range\n", entnum);
        return 0;
    }
    (*aasworld.entities.add(entnum as usize)).i.modelindex
}

#[no_mangle]
pub unsafe extern "C" fn AAS_OriginOfMoverWithModelNum(modelnum: c_int, origin: *mut f32) -> c_int {
    for i in 0..aasworld.maxentities.max(0) {
        let ent = &*aasworld.entities.add(i as usize);
        if ent.i.type_ == ET_MOVER && ent.i.modelindex == modelnum {
            VectorCopy(ent.i.origin.as_ptr(), origin);
            return qtrue;
        }
    }
    qfalse
}

#[no_mangle]
pub unsafe extern "C" fn AAS_EntitySize(entnum: c_int, mins: *mut f32, maxs: *mut f32) {
    if aasworld.initialized == 0 {
        return;
    }

    if entnum < 0 || entnum >= aasworld.maxentities {
        bprint!(PRT_FATAL, "AAS_EntitySize: entnum %d out of range\n", entnum);
        return;
    }

    let ent = &*aasworld.entities.add(entnum as usize);
    VectorCopy(ent.i.mins.as_ptr(), mins);
    VectorCopy(ent.i.maxs.as_ptr(), maxs);
}

#[no_mangle]
pub unsafe extern "C" fn AAS_EntityBSPData(entnum: c_int, entdata: *mut bsp_entdata_t) {
    let ent = &*aasworld.entities.offset(entnum as isize);
    let entdata = &mut *entdata;
    VectorCopy(ent.i.origin.as_ptr(), entdata.origin.as_mut_ptr());
    VectorCopy(ent.i.angles.as_ptr(), entdata.angles.as_mut_ptr());
    VectorAdd(ent.i.origin.as_ptr(), ent.i.mins.as_ptr(), entdata.absmins.as_mut_ptr());
    VectorAdd(ent.i.origin.as_ptr(), ent.i.maxs.as_ptr(), entdata.absmaxs.as_mut_ptr());
    entdata.solid = ent.i.solid;
    entdata.modelnum = ent.i.modelindex.wrapping_sub(1);
}

#[no_mangle]
pub unsafe extern "C" fn AAS_ResetEntityLinks() {
    for i in 0..aasworld.maxentities.max(0) as usize {
        (*aasworld.entities.add(i)).areas = null_mut();
        (*aasworld.entities.add(i)).leaves = null_mut();
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_InvalidateEntities() {
    for i in 0..aasworld.maxentities.max(0) {
        (*aasworld.entities.add(i as usize)).i.valid = qfalse;
        (*aasworld.entities.add(i as usize)).i.number = i;
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_UnlinkInvalidEntities() {
    for i in 0..aasworld.maxentities.max(0) as usize {
        let ent = aasworld.entities.add(i);
        if (*ent).i.valid == 0 {
            AAS_UnlinkFromAreas((*ent).areas);
            (*ent).areas = null_mut();
            AAS_UnlinkFromBSPLeaves((*ent).leaves);
            (*ent).leaves = null_mut();
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_NearestEntity(origin: *mut f32, modelindex: c_int) -> c_int {
    let mut dir = [0f32; 3];

    let mut bestentnum = 0;
    let mut bestdist: f32 = 99999.0;
    for i in 0..aasworld.maxentities.max(0) {
        let ent = &*aasworld.entities.add(i as usize);
        if ent.i.modelindex != modelindex {
            continue;
        }
        VectorSubtract(ent.i.origin.as_ptr(), origin, dir.as_mut_ptr());
        if c_ftoi(dir[0]).wrapping_abs() < 40 && c_ftoi(dir[1]).wrapping_abs() < 40 {
            let dist = VectorLength(dir.as_ptr());
            if dist < bestdist {
                bestdist = dist;
                bestentnum = i;
            }
        }
    }
    bestentnum
}

#[no_mangle]
pub unsafe extern "C" fn AAS_BestReachableEntityArea(entnum: c_int) -> c_int {
    let ent = aasworld.entities.offset(entnum as isize);
    AAS_BestReachableLinkArea((*ent).areas)
}

#[no_mangle]
pub unsafe extern "C" fn AAS_NextEntity(mut entnum: c_int) -> c_int {
    if aasworld.loaded == 0 {
        return 0;
    }

    if entnum < 0 {
        entnum = -1;
    }
    loop {
        entnum = entnum.wrapping_add(1);
        // INT_MAX + 1 wraps to an index before the array in the C
        if entnum >= aasworld.maxentities || entnum < 0 {
            break;
        }
        if (*aasworld.entities.add(entnum as usize)).i.valid != 0 {
            return entnum;
        }
    }
    0
}
