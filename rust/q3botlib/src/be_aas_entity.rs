//! be_aas_entity.c: the entities the game reports each frame, linked into
//! the AAS areas, and what the bots may ask about them.
//!
//! Found in the C: `AAS_NextEntity(INT_MAX)` increments past INT_MAX (to
//! INT_MIN with -fwrapv) and indexes before the entities; the port returns 0.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::index::Idx;
use std::ffi::c_int;

use crate::be_aas_main::AasWorld;
use crate::shared::*;

const MAX_GENTITIES: c_int = 1 << 10;
const ENTITYNUM_WORLD: c_int = MAX_GENTITIES - 2;
const SOLID_BBOX: c_int = q3types::SOLID_BBOX as c_int;
const SOLID_BSP: c_int = q3types::SOLID_BSP as c_int;
const ET_MOVER: c_int = 4;

// defined in other botlib files
use crate::be_aas_bspq3::AAS_BSPModelMinsMaxsOrigin;
use crate::be_aas_main::AAS_Time;
use crate::be_aas_sample::{AAS_LinkEntityClientBBox, AAS_UnlinkFromAreas};

pub(crate) fn AAS_UpdateEntity(entnum: c_int, state: Option<&bot_entitystate_t>, aasworld: &mut AasWorld) -> c_int {
    let mut absmins = [0f32; 3];
    let mut absmaxs = [0f32; 3];

    if aasworld.loaded == 0 {
        bprint!(PRT_MESSAGE, "AAS_UpdateEntity: not loaded\n");
        return BLERR_NOAASFILE;
    }

    let Some(state) = state else {
        //unlink the entity
        let areas = aasworld.entities[entnum as usize].areas;
        AAS_UnlinkFromAreas(areas, aasworld);
        aasworld.entities[entnum as usize].areas = Idx::NONE;
        return BLERR_NOERROR;
    };
    let time = AAS_Time(aasworld);
    let numframes = aasworld.numframes;
    let ent = &mut aasworld.entities[entnum as usize];
    let i = &mut ent.i;

    i.update_time = time - i.ltime;
    i.type_ = state.type_;
    i.flags = state.flags;
    i.ltime = time;
    VectorCopy(&i.origin, &mut i.lastvisorigin);
    VectorCopy(&state.old_origin, &mut i.old_origin);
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
    let mut relink = numframes == 1;
    //
    if i.solid == SOLID_BSP {
        //if the angles of the model changed
        if VectorCompare(&state.angles, &i.angles) == 0 {
            VectorCopy(&state.angles, &mut i.angles);
            relink = true;
        }
        //get the mins and maxs of the model
        //FIXME: rotate mins and maxs
        AAS_BSPModelMinsMaxsOrigin(i.modelindex, &i.angles, &mut i.mins, &mut i.maxs, None);
    } else if i.solid == SOLID_BBOX {
        //if the bounding box size changed
        if VectorCompare(&state.mins, &i.mins) == 0 || VectorCompare(&state.maxs, &i.maxs) == 0 {
            VectorCopy(&state.mins, &mut i.mins);
            VectorCopy(&state.maxs, &mut i.maxs);
            relink = true;
        }
        VectorCopy(&state.angles, &mut i.angles);
    }
    //if the origin changed
    if VectorCompare(&state.origin, &i.origin) == 0 {
        VectorCopy(&state.origin, &mut i.origin);
        relink = true;
    }
    //if the entity should be relinked
    if relink {
        //don't link the world model
        if entnum != ENTITYNUM_WORLD {
            //absolute mins and maxs
            VectorAdd(&i.mins, &i.origin, &mut absmins);
            VectorAdd(&i.maxs, &i.origin, &mut absmaxs);
            let areas = ent.areas;
            //unlink the entity
            AAS_UnlinkFromAreas(areas, aasworld);
            //relink the entity to the AAS areas (use the larges bbox)
            let areas = AAS_LinkEntityClientBBox(&absmins, &absmaxs, entnum, PRESENCE_NORMAL, aasworld);
            aasworld.entities[entnum as usize].areas = areas;
        }
    }
    BLERR_NOERROR
}

pub(crate) fn AAS_EntityInfo(entnum: c_int, info: &mut aas_entityinfo_t, aasworld: &mut AasWorld) {
    if aasworld.initialized == 0 {
        bprint!(PRT_FATAL, "AAS_EntityInfo: aasworld not initialized\n");
        *info = aas_entityinfo_t::default();
        return;
    }

    if entnum < 0 || entnum >= aasworld.maxentities {
        bprint!(PRT_FATAL, "AAS_EntityInfo: entnum %d out of range\n", entnum);
        *info = aas_entityinfo_t::default();
        return;
    }

    *info = aasworld.entities[entnum as usize].i;
}

pub(crate) fn AAS_EntityModelindex(entnum: c_int, aasworld: &mut AasWorld) -> c_int {
    if entnum < 0 || entnum >= aasworld.maxentities {
        bprint!(PRT_FATAL, "AAS_EntityModelindex: entnum %d out of range\n", entnum);
        return 0;
    }
    aasworld.entities[entnum as usize].i.modelindex
}

pub(crate) fn AAS_EntityType(entnum: c_int, aasworld: &mut AasWorld) -> c_int {
    if aasworld.initialized == 0 {
        return 0;
    }

    if entnum < 0 || entnum >= aasworld.maxentities {
        bprint!(PRT_FATAL, "AAS_EntityType: entnum %d out of range\n", entnum);
        return 0;
    }
    aasworld.entities[entnum as usize].i.type_
}

pub(crate) fn AAS_EntityModelNum(entnum: c_int, aasworld: &mut AasWorld) -> c_int {
    if aasworld.initialized == 0 {
        return 0;
    }

    if entnum < 0 || entnum >= aasworld.maxentities {
        bprint!(PRT_FATAL, "AAS_EntityModelNum: entnum %d out of range\n", entnum);
        return 0;
    }
    aasworld.entities[entnum as usize].i.modelindex
}

pub(crate) fn AAS_OriginOfMoverWithModelNum(modelnum: c_int, origin: &mut vec3_t, aasworld: &mut AasWorld) -> c_int {
    for i in 0..aasworld.maxentities.max(0) {
        let ent = &aasworld.entities[i as usize];
        if ent.i.type_ == ET_MOVER && ent.i.modelindex == modelnum {
            VectorCopy(&ent.i.origin, origin);
            return qtrue;
        }
    }
    qfalse
}

pub(crate) fn AAS_ResetEntityLinks(aasworld: &mut AasWorld) {
    for i in 0..aasworld.maxentities.max(0) as usize {
        aasworld.entities[i].areas = Idx::NONE;
    }
}

pub(crate) fn AAS_InvalidateEntities(aasworld: &mut AasWorld) {
    for i in 0..aasworld.maxentities.max(0) {
        aasworld.entities[i as usize].i.valid = qfalse;
        aasworld.entities[i as usize].i.number = i;
    }
}

pub(crate) fn AAS_UnlinkInvalidEntities(aasworld: &mut AasWorld) {
    for i in 0..aasworld.maxentities.max(0) as usize {
        if aasworld.entities[i].i.valid == 0 {
            let areas = aasworld.entities[i].areas;
            AAS_UnlinkFromAreas(areas, aasworld);
            aasworld.entities[i].areas = Idx::NONE;
        }
    }
}

pub(crate) fn AAS_NextEntity(mut entnum: c_int, aasworld: &mut AasWorld) -> c_int {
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
        if aasworld.entities[entnum as usize].i.valid != 0 {
            return entnum;
        }
    }
    0
}
