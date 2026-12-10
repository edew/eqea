//! be_aas_entity.c: the entities the game reports each frame, linked into
//! the AAS areas, and what the bots may ask about them.
//!
//! Found in the C: `AAS_NextEntity(INT_MAX)` increments past INT_MAX (to
//! INT_MIN with -fwrapv) and indexes before the entities; the port returns 0.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::c_int;

use crate::shared::*;
use crate::be_aas_main::AasWorld;

const MAX_GENTITIES: c_int = 1 << 10;
const ENTITYNUM_WORLD: c_int = MAX_GENTITIES - 2;
const SOLID_BBOX: c_int = q3types::SOLID_BBOX as c_int;
const SOLID_BSP: c_int = q3types::SOLID_BSP as c_int;
const ET_MOVER: c_int = 4;

// defined in other botlib files
use crate::be_aas_bspq3::{AAS_BSPLinkEntity, AAS_BSPModelMinsMaxsOrigin, AAS_UnlinkFromBSPLeaves};
use crate::be_aas_main::{aas_time};
use crate::be_aas_sample::{AAS_LinkEntityClientBBox, AAS_UnlinkFromAreas};

pub(crate) unsafe fn aas_update_entity(entnum: c_int, state: *mut bot_entitystate_t, aasworld: &mut AasWorld) -> c_int {
    let mut absmins = [0f32; 3];
    let mut absmaxs = [0f32; 3];

    if aasworld.loaded == 0 {
        bprint!(PRT_MESSAGE, "AAS_UpdateEntity: not loaded\n");
        return BLERR_NOAASFILE;
    }

    let ent = aasworld.entities.as_mut_ptr().offset(entnum as isize);

    if state.is_null() {
        //unlink the entity
        AAS_UnlinkFromAreas((*ent).areas, aasworld);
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

    i.update_time = aas_time(aasworld) - i.ltime;
    i.type_ = state.type_;
    i.flags = state.flags;
    i.ltime = aas_time(aasworld);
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
            AAS_UnlinkFromAreas((*ent).areas, aasworld);
            //relink the entity to the AAS areas (use the larges bbox)
            (*ent).areas =
                AAS_LinkEntityClientBBox(absmins.as_mut_ptr(), absmaxs.as_mut_ptr(), entnum, PRESENCE_NORMAL, aasworld);
            //unlink the entity from the BSP leaves
            AAS_UnlinkFromBSPLeaves((*ent).leaves);
            //link the entity to the world BSP tree
            (*ent).leaves = AAS_BSPLinkEntity(absmins.as_mut_ptr(), absmaxs.as_mut_ptr(), entnum, 0);
        }
    }
    BLERR_NOERROR
}

/// `aas_update_entity` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn AAS_UpdateEntity(entnum: c_int, state: *mut bot_entitystate_t) -> c_int {
    aas_update_entity(entnum, state, unsafe { crate::be_aas_main::AASWORLD.get() })
}

pub(crate) unsafe fn aas_entity_info(entnum: c_int, info: *mut aas_entityinfo_t, aasworld: &mut AasWorld) {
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

    *info = (*aasworld.entities.as_mut_ptr().add(entnum as usize)).i;
}

/// `aas_entity_info` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn AAS_EntityInfo(entnum: c_int, info: *mut aas_entityinfo_t)  {
    aas_entity_info(entnum, info, unsafe { crate::be_aas_main::AASWORLD.get() })
}

pub(crate) unsafe fn aas_entity_modelindex(entnum: c_int, aasworld: &mut AasWorld) -> c_int {
    if entnum < 0 || entnum >= aasworld.maxentities {
        bprint!(PRT_FATAL, "AAS_EntityModelindex: entnum %d out of range\n", entnum);
        return 0;
    }
    (*aasworld.entities.as_mut_ptr().add(entnum as usize)).i.modelindex
}

/// `aas_entity_modelindex` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn AAS_EntityModelindex(entnum: c_int) -> c_int {
    aas_entity_modelindex(entnum, unsafe { crate::be_aas_main::AASWORLD.get() })
}

pub(crate) unsafe fn aas_entity_type(entnum: c_int, aasworld: &mut AasWorld) -> c_int {
    if aasworld.initialized == 0 {
        return 0;
    }

    if entnum < 0 || entnum >= aasworld.maxentities {
        bprint!(PRT_FATAL, "AAS_EntityType: entnum %d out of range\n", entnum);
        return 0;
    }
    (*aasworld.entities.as_mut_ptr().add(entnum as usize)).i.type_
}

/// `aas_entity_type` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn AAS_EntityType(entnum: c_int) -> c_int {
    aas_entity_type(entnum, unsafe { crate::be_aas_main::AASWORLD.get() })
}

pub(crate) unsafe fn aas_entity_model_num(entnum: c_int, aasworld: &mut AasWorld) -> c_int {
    if aasworld.initialized == 0 {
        return 0;
    }

    if entnum < 0 || entnum >= aasworld.maxentities {
        bprint!(PRT_FATAL, "AAS_EntityModelNum: entnum %d out of range\n", entnum);
        return 0;
    }
    (*aasworld.entities.as_mut_ptr().add(entnum as usize)).i.modelindex
}

/// `aas_entity_model_num` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn AAS_EntityModelNum(entnum: c_int) -> c_int {
    aas_entity_model_num(entnum, unsafe { crate::be_aas_main::AASWORLD.get() })
}

pub(crate) unsafe fn aas_origin_of_mover_with_model_num(modelnum: c_int, origin: *mut f32, aasworld: &mut AasWorld) -> c_int {
    for i in 0..aasworld.maxentities.max(0) {
        let ent = &*aasworld.entities.as_mut_ptr().add(i as usize);
        if ent.i.type_ == ET_MOVER && ent.i.modelindex == modelnum {
            VectorCopy(ent.i.origin.as_ptr(), origin);
            return qtrue;
        }
    }
    qfalse
}

/// `aas_origin_of_mover_with_model_num` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn AAS_OriginOfMoverWithModelNum(modelnum: c_int, origin: *mut f32) -> c_int {
    aas_origin_of_mover_with_model_num(modelnum, origin, unsafe { crate::be_aas_main::AASWORLD.get() })
}

pub(crate) unsafe fn AAS_ResetEntityLinks(aasworld: &mut AasWorld) {
    for i in 0..aasworld.maxentities.max(0) as usize {
        (*aasworld.entities.as_mut_ptr().add(i)).areas = null_mut();
        (*aasworld.entities.as_mut_ptr().add(i)).leaves = null_mut();
    }
}

pub(crate) unsafe fn AAS_InvalidateEntities(aasworld: &mut AasWorld) {
    for i in 0..aasworld.maxentities.max(0) {
        (*aasworld.entities.as_mut_ptr().add(i as usize)).i.valid = qfalse;
        (*aasworld.entities.as_mut_ptr().add(i as usize)).i.number = i;
    }
}

pub(crate) unsafe fn AAS_UnlinkInvalidEntities(aasworld: &mut AasWorld) {
    for i in 0..aasworld.maxentities.max(0) as usize {
        let ent = aasworld.entities.as_mut_ptr().add(i);
        if (*ent).i.valid == 0 {
            AAS_UnlinkFromAreas((*ent).areas, aasworld);
            (*ent).areas = null_mut();
            AAS_UnlinkFromBSPLeaves((*ent).leaves);
            (*ent).leaves = null_mut();
        }
    }
}

pub(crate) unsafe fn aas_next_entity(mut entnum: c_int, aasworld: &mut AasWorld) -> c_int {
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
        if (*aasworld.entities.as_mut_ptr().add(entnum as usize)).i.valid != 0 {
            return entnum;
        }
    }
    0
}

/// `aas_next_entity` with the state from the Global: an entry to the subsystem
pub(crate) unsafe fn AAS_NextEntity(entnum: c_int) -> c_int {
    aas_next_entity(entnum, unsafe { crate::be_aas_main::AASWORLD.get() })
}
