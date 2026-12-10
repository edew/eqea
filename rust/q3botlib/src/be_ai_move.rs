//! be_ai_move.c: the bot movement AI. Picks the reachability towards a goal
//! (avoiding recently used links and avoid spots), and turns each travel
//! type (walk, crouch, barrier jump, ladder, ledge, jump, swim, water jump,
//! teleport, elevator, func_bobbing, grapple, rocket/BFG jump, jump pad)
//! into elementary actions (be_ea.c). Built as the engine builds it: no
//! DEBUG, DEBUG_AI_MOVE, DEBUG_ELEVATOR, DEBUG_GRAPPLE or DEBUG_FUNCBOB;
//! AVOIDREACH on.
//!
//! Found in the C, and what the port does instead:
//! - `BotSetBrushModelTypes` accepts a model number equal to MAX_MODELS and
//!   writes `modeltypes[MAX_MODELS]`, one past the array; the port skips
//!   that entity (as out of range, without the message the C does not
//!   print). `BotReachabilityArea` indexes `modeltypes` with an entity's
//!   model index unchecked; the port reads 0 (no type) outside the array.
//! - `BotTravel_BFGJump` compares `result.ideal_viewangles` before setting
//!   it (BotClearMoveResult leaves the angles, `movedir` and `weapon`
//!   unset, and several travel functions return them so). The port's
//!   results start zeroed, as do
//!   `BotPredictVisiblePosition`'s avoid times and tries, which the C leaves
//!   uninitialised (never read: its avoid numbers are all 0).
//! - Kept as the C has them: `BotTravel_Elevator` takes `abs()` of a float
//!   difference (through int); `BotFinishTravel_FuncBobbing` moves along
//!   the bobber's offset rather than towards the end; `BotMoveToGoal` tests
//!   MOVERESULT_ONTOPOF_FUNCBOB twice (never the elevator flag);
//!   `BotWalkInDirection`'s jump prediction gets `3 / 0.1` = 29 frames;
//!   `BotAvoidSpots` throws a distance away in its last branch.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

// the C's loops and its doubled flag test, kept
#![allow(clippy::needless_range_loop, clippy::eq_op, clippy::needless_late_init)]

use std::ffi::{c_char, c_int};
use std::mem::zeroed;

use crate::l_libvar::LibVar;
use crate::l_memory::{FreeMemory, GetClearedMemory};
use crate::shared::*;
use q3shared::c_ftoi;

// defined in other botlib files
use crate::be_aas_bspq3::{
    AAS_BSPModelMinsMaxsOrigin, AAS_NextBSPEntity, AAS_PointContents, AAS_Trace, AAS_ValueForBSPEpairKey,
};
use crate::be_aas_entity::{
    AAS_EntityInfo, AAS_EntityModelNum, AAS_EntityModelindex, AAS_EntityType, AAS_NextEntity,
    AAS_OriginOfMoverWithModelNum,
};
use crate::be_aas_main::{AAS_ProjectPointOntoVector, AAS_Time};
use crate::be_aas_move::{
    AAS_AgainstLadder, AAS_HorizontalVelocityForJump, AAS_JumpReachRunStart, AAS_OnGround, AAS_PredictClientMovement,
    AAS_Swimming,
};
use crate::be_aas_reach::{AAS_AreaDoNotEnter, AAS_AreaJumpPad, AAS_AreaReachability};
use crate::be_aas_route::{
    AAS_AreaContentsTravelFlags, AAS_AreaTravelTimeToGoalArea, AAS_NextAreaReachability, AAS_NextModelReachability,
    AAS_ReachabilityFromNum, AAS_TravelFlagForType,
};
use crate::be_aas_sample::{
    AAS_AreaPresenceType, AAS_PointAreaNum, AAS_PresenceTypeBoundingBox, AAS_TraceAreas, AAS_TraceClientBBox,
};
use crate::be_ea::{
    EA_Attack, EA_Command, EA_Crouch, EA_DelayedJump, EA_Jump, EA_Move, EA_MoveForward, EA_MoveUp, EA_SelectWeapon,
    EA_View, EA_Walk,
};

// q_shared.h / surfaceflags.h
const MAX_CLIENTS: usize = 64;
const MAX_MODELS: usize = 256;
const ENTITYNUM_NONE: c_int = 1023;
const ENTITYNUM_WORLD: c_int = 1022;
const CONTENTS_SOLID: c_int = 1;
const CONTENTS_LAVA: c_int = 8;
const CONTENTS_SLIME: c_int = 16;
const CONTENTS_WATER: c_int = 32;
const CONTENTS_PLAYERCLIP: c_int = 0x10000;
const CONTENTS_BODY: c_int = 0x2000000;
const PITCH: usize = 0;

const MAX_AVOIDREACH_U: usize = MAX_AVOIDREACH as usize;

//used to avoid reachability links for some time after being used
const AVOIDREACH_TIME: f32 = 6.0; //avoid links for 6 seconds after use
const AVOIDREACH_TRIES: c_int = 4;
//prediction times
const PREDICTIONTIME_JUMP: c_int = 3; //in seconds

const MODELTYPE_FUNC_PLAT: c_int = 1;
const MODELTYPE_FUNC_BOB: c_int = 2;
const MODELTYPE_FUNC_DOOR: c_int = 3;
const MODELTYPE_FUNC_STATIC: c_int = 4;

/// be_ai_move.c's globals: the subsystem's state, taken from
/// [`MOVEAI`] by its entry points and passed down as the last parameter.
pub struct MoveState {
    pub sv_maxstep: *mut libvar_t,
    pub sv_maxbarrier: *mut libvar_t,
    pub sv_gravity: *mut libvar_t,
    pub weapindex_rocketlauncher: *mut libvar_t,
    pub weapindex_bfg10k: *mut libvar_t,
    pub weapindex_grapple: *mut libvar_t,
    pub entitytypemissile: *mut libvar_t,
    pub offhandgrapple: *mut libvar_t,
    pub cmd_grappleoff: *mut libvar_t,
    pub cmd_grappleon: *mut libvar_t,
    /// type of model, func_plat or func_bobbing
    pub modeltypes: [c_int; MAX_MODELS],
    pub botmovestates: [*mut bot_movestate_t; MAX_CLIENTS + 1],
}

impl MoveState {
    pub const fn new() -> Self {
        MoveState {
            sv_maxstep: null_mut(),
            sv_maxbarrier: null_mut(),
            sv_gravity: null_mut(),
            weapindex_rocketlauncher: null_mut(),
            weapindex_bfg10k: null_mut(),
            weapindex_grapple: null_mut(),
            entitytypemissile: null_mut(),
            offhandgrapple: null_mut(),
            cmd_grappleoff: null_mut(),
            cmd_grappleon: null_mut(),
            modeltypes: [0; MAX_MODELS],
            botmovestates: [null_mut(); MAX_CLIENTS + 1],
        }
    }
}

pub static MOVEAI: q3shared::global::Global<MoveState> = q3shared::global::Global::new(MoveState::new());

/// q_shared.h's random(): a float in [0, 1]
#[inline]
unsafe fn random() -> f32 {
    (rand() & 0x7fff) as f32 / 0x7fff as f32
}

/// q_shared.h's crandom(): a double in [-1, 1]
#[inline]
unsafe fn crandom() -> f64 {
    2.0 * (random() as f64 - 0.5)
}

/// `modeltypes[modelnum]`, 0 outside the array (see the module doc)
#[inline]
fn modeltype_of(modelnum: c_int, moveai: &mut MoveState) -> c_int {
    if modelnum >= 0 && (modelnum as usize) < MAX_MODELS {
        moveai.modeltypes[modelnum as usize]
    } else {
        0
    }
}

#[inline]
unsafe fn lv(v: *mut libvar_t) -> f32 {
    (*v).value
}

pub(crate) unsafe fn bot_alloc_move_state(moveai: &mut MoveState) -> c_int {
    for i in 1..=MAX_CLIENTS {
        if moveai.botmovestates[i].is_null() {
            moveai.botmovestates[i] =
                GetClearedMemory(std::mem::size_of::<bot_movestate_t>() as _) as *mut bot_movestate_t;
            return i as c_int;
        }
    }
    0
}

/// `bot_alloc_move_state` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotAllocMoveState() -> c_int {
    bot_alloc_move_state(crate::be_ai_move::MOVEAI.get())
}

pub(crate) unsafe fn bot_free_move_state(handle: c_int, moveai: &mut MoveState) {
    if handle <= 0 || handle > MAX_CLIENTS as c_int {
        bprint!(PRT_FATAL, "move state handle %d out of range\n", handle);
        return;
    }
    if moveai.botmovestates[handle as usize].is_null() {
        bprint!(PRT_FATAL, "invalid move state %d\n", handle);
        return;
    }
    FreeMemory(moveai.botmovestates[handle as usize] as *mut _);
    moveai.botmovestates[handle as usize] = null_mut();
}

/// `bot_free_move_state` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotFreeMoveState(handle: c_int) {
    bot_free_move_state(handle, crate::be_ai_move::MOVEAI.get())
}

pub(crate) unsafe fn BotMoveStateFromHandle(handle: c_int, moveai: &mut MoveState) -> *mut bot_movestate_t {
    if handle <= 0 || handle > MAX_CLIENTS as c_int {
        bprint!(PRT_FATAL, "move state handle %d out of range\n", handle);
        return null_mut();
    }
    if moveai.botmovestates[handle as usize].is_null() {
        bprint!(PRT_FATAL, "invalid move state %d\n", handle);
        return null_mut();
    }
    moveai.botmovestates[handle as usize]
}

pub(crate) unsafe fn bot_init_move_state(handle: c_int, initmove: *mut bot_initmove_t, moveai: &mut MoveState) {
    let ms = BotMoveStateFromHandle(handle, moveai);
    if ms.is_null() {
        return;
    }
    VectorCopy((*initmove).origin.as_ptr(), (*ms).origin.as_mut_ptr());
    VectorCopy((*initmove).velocity.as_ptr(), (*ms).velocity.as_mut_ptr());
    VectorCopy((*initmove).viewoffset.as_ptr(), (*ms).viewoffset.as_mut_ptr());
    (*ms).entitynum = (*initmove).entitynum;
    (*ms).client = (*initmove).client;
    (*ms).thinktime = (*initmove).thinktime;
    (*ms).presencetype = (*initmove).presencetype;
    VectorCopy((*initmove).viewangles.as_ptr(), (*ms).viewangles.as_mut_ptr());
    //
    (*ms).moveflags &= !MFL_ONGROUND;
    if (*initmove).or_moveflags & MFL_ONGROUND != 0 {
        (*ms).moveflags |= MFL_ONGROUND;
    }
    (*ms).moveflags &= !MFL_TELEPORTED;
    if (*initmove).or_moveflags & MFL_TELEPORTED != 0 {
        (*ms).moveflags |= MFL_TELEPORTED;
    }
    (*ms).moveflags &= !MFL_WATERJUMP;
    if (*initmove).or_moveflags & MFL_WATERJUMP != 0 {
        (*ms).moveflags |= MFL_WATERJUMP;
    }
    (*ms).moveflags &= !MFL_WALK;
    if (*initmove).or_moveflags & MFL_WALK != 0 {
        (*ms).moveflags |= MFL_WALK;
    }
    (*ms).moveflags &= !MFL_GRAPPLEPULL;
    if (*initmove).or_moveflags & MFL_GRAPPLEPULL != 0 {
        (*ms).moveflags |= MFL_GRAPPLEPULL;
    }
}

/// `bot_init_move_state` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotInitMoveState(handle: c_int, initmove: *mut bot_initmove_t) {
    bot_init_move_state(handle, initmove, crate::be_ai_move::MOVEAI.get())
}

pub(crate) fn AngleDiff(ang1: f32, ang2: f32) -> f32 {
    let mut diff = ang1 - ang2;
    if ang1 > ang2 {
        if diff > 180.0 {
            diff -= 360.0;
        }
    } else if diff < -180.0 {
        diff += 360.0;
    }
    diff
}

pub(crate) unsafe fn BotFuzzyPointReachabilityArea(origin: *mut f32) -> c_int {
    let mut areas = [0 as c_int; 10];
    let mut points: [vec3_t; 10] = [[0.0; 3]; 10];
    let mut v: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];

    let mut firstareanum = 0;
    let areanum = AAS_PointAreaNum(origin);
    if areanum != 0 {
        firstareanum = areanum;
        if AAS_AreaReachability(areanum) != 0 {
            return areanum;
        }
    }
    VectorCopy(origin, end.as_mut_ptr());
    end[2] += 4.0;
    let mut numareas = AAS_TraceAreas(origin, end.as_mut_ptr(), areas.as_mut_ptr(), points.as_mut_ptr(), 10);
    for j in 0..numareas.max(0) as usize {
        if AAS_AreaReachability(areas[j]) != 0 {
            return areas[j];
        }
    }
    let mut bestdist: f32 = 999999.0;
    let mut bestareanum = 0;
    let mut z = 1;
    while z >= -1 {
        let mut x = 1;
        while x >= -1 {
            let mut y = 1;
            while y >= -1 {
                VectorCopy(origin, end.as_mut_ptr());
                end[0] += (x * 8) as f32;
                end[1] += (y * 8) as f32;
                end[2] += (z * 12) as f32;
                numareas = AAS_TraceAreas(origin, end.as_mut_ptr(), areas.as_mut_ptr(), points.as_mut_ptr(), 10);
                for j in 0..numareas.max(0) as usize {
                    if AAS_AreaReachability(areas[j]) != 0 {
                        VectorSubtract(points[j].as_ptr(), origin, v.as_mut_ptr());
                        let dist = VectorLength(v.as_ptr());
                        if dist < bestdist {
                            bestareanum = areas[j];
                            bestdist = dist;
                        }
                    }
                    if firstareanum == 0 {
                        firstareanum = areas[j];
                    }
                }
                y -= 1;
            }
            x -= 1;
        }
        if bestareanum != 0 {
            return bestareanum;
        }
        z -= 1;
    }
    firstareanum
}

pub(crate) unsafe fn bot_reachability_area(origin: *mut f32, client: c_int, moveai: &mut MoveState) -> c_int {
    let mut reach: aas_reachability_t = zeroed();
    let mut org: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let up: vec3_t = [0.0, 0.0, 1.0];

    //check if the bot is standing on something
    AAS_PresenceTypeBoundingBox(PRESENCE_CROUCH, mins.as_mut_ptr(), maxs.as_mut_ptr());
    VectorMA(origin, -3.0, up.as_ptr(), end.as_mut_ptr());
    let bsptrace = AAS_Trace(
        origin,
        mins.as_mut_ptr(),
        maxs.as_mut_ptr(),
        end.as_mut_ptr(),
        client,
        CONTENTS_SOLID | CONTENTS_PLAYERCLIP,
    );
    if bsptrace.startsolid == 0 && bsptrace.fraction < 1.0 && bsptrace.ent != ENTITYNUM_NONE {
        //if standing on the world the bot should be in a valid area
        if bsptrace.ent == ENTITYNUM_WORLD {
            return BotFuzzyPointReachabilityArea(origin);
        }

        let modelnum = AAS_EntityModelindex(bsptrace.ent);
        let modeltype = modeltype_of(modelnum, moveai);

        //if standing on a func_plat or func_bobbing then the bot is assumed to be
        //in the area the reachability points to
        if modeltype == MODELTYPE_FUNC_PLAT || modeltype == MODELTYPE_FUNC_BOB {
            let reachnum = AAS_NextModelReachability(0, modelnum);
            if reachnum != 0 {
                AAS_ReachabilityFromNum(reachnum, &mut reach);
                return reach.areanum;
            }
        }

        //if the bot is swimming the bot should be in a valid area
        if AAS_Swimming(origin) != 0 {
            return BotFuzzyPointReachabilityArea(origin);
        }
        //
        let areanum = BotFuzzyPointReachabilityArea(origin);
        //if the bot is in an area with reachabilities
        if areanum != 0 && AAS_AreaReachability(areanum) != 0 {
            return areanum;
        }
        //trace down till the ground is hit because the bot is standing on some other entity
        VectorCopy(origin, org.as_mut_ptr());
        VectorCopy(org.as_ptr(), end.as_mut_ptr());
        end[2] -= 800.0;
        let trace = AAS_TraceClientBBox(org.as_mut_ptr(), end.as_mut_ptr(), PRESENCE_CROUCH, -1);
        if trace.startsolid == 0 {
            VectorCopy(trace.endpos.as_ptr(), org.as_mut_ptr());
        }
        //
        return BotFuzzyPointReachabilityArea(org.as_mut_ptr());
    }
    //
    BotFuzzyPointReachabilityArea(origin)
}

/// `bot_reachability_area` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotReachabilityArea(origin: *mut f32, client: c_int) -> c_int {
    bot_reachability_area(origin, client, crate::be_ai_move::MOVEAI.get())
}

pub(crate) unsafe fn BotOnMover(origin: *mut f32, entnum: c_int, reach: *mut aas_reachability_t) -> c_int {
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut modelorigin: vec3_t = [0.0; 3];
    let mut org: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0, 0.0, 0.0];
    let mut boxmins: vec3_t = [-16.0, -16.0, -8.0];
    let mut boxmaxs: vec3_t = [16.0, 16.0, 8.0];

    let modelnum = (*reach).facenum & 0x0000FFFF;
    //get some bsp model info
    AAS_BSPModelMinsMaxsOrigin(modelnum, angles.as_mut_ptr(), mins.as_mut_ptr(), maxs.as_mut_ptr(), null_mut());
    //
    if AAS_OriginOfMoverWithModelNum(modelnum, modelorigin.as_mut_ptr()) == 0 {
        bprint!(PRT_MESSAGE, "no entity with model %d\n", modelnum);
        return qfalse;
    }
    //
    for i in 0..2 {
        if *origin.add(i) > modelorigin[i] + maxs[i] + 16.0 {
            return qfalse;
        }
        if *origin.add(i) < modelorigin[i] + mins[i] - 16.0 {
            return qfalse;
        }
    }
    //
    VectorCopy(origin, org.as_mut_ptr());
    org[2] += 24.0;
    VectorCopy(origin, end.as_mut_ptr());
    end[2] -= 48.0;
    //
    let trace = AAS_Trace(
        org.as_mut_ptr(),
        boxmins.as_mut_ptr(),
        boxmaxs.as_mut_ptr(),
        end.as_mut_ptr(),
        entnum,
        CONTENTS_SOLID | CONTENTS_PLAYERCLIP,
    );
    if trace.startsolid == 0 && trace.allsolid == 0 {
        //NOTE: the reachability face number is the model number of the elevator
        if trace.ent != ENTITYNUM_NONE && AAS_EntityModelNum(trace.ent) == modelnum {
            return qtrue;
        }
    }
    qfalse
}

pub(crate) unsafe fn MoverDown(reach: *mut aas_reachability_t) -> c_int {
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0, 0.0, 0.0];

    let modelnum = (*reach).facenum & 0x0000FFFF;
    //get some bsp model info
    AAS_BSPModelMinsMaxsOrigin(
        modelnum,
        angles.as_mut_ptr(),
        mins.as_mut_ptr(),
        maxs.as_mut_ptr(),
        origin.as_mut_ptr(),
    );
    //
    if AAS_OriginOfMoverWithModelNum(modelnum, origin.as_mut_ptr()) == 0 {
        bprint!(PRT_MESSAGE, "no entity with model %d\n", modelnum);
        return qfalse;
    }
    //if the top of the plat is below the reachability start point
    if origin[2] + maxs[2] < (*reach).start[2] {
        return qtrue;
    }
    qfalse
}

pub(crate) unsafe fn bot_set_brush_model_types(moveai: &mut MoveState) {
    let mut classname = [0 as c_char; MAX_EPAIRKEY as usize];
    let mut model = [0 as c_char; MAX_EPAIRKEY as usize];

    std::ptr::write_bytes(addr_of_mut!(moveai.modeltypes) as *mut c_int, 0, MAX_MODELS);
    //
    let mut ent = AAS_NextBSPEntity(0);
    while ent != 0 {
        if AAS_ValueForBSPEpairKey(ent, cs!("classname"), classname.as_mut_ptr(), MAX_EPAIRKEY) == 0
            || AAS_ValueForBSPEpairKey(ent, cs!("model"), model.as_mut_ptr(), MAX_EPAIRKEY) == 0
        {
            ent = AAS_NextBSPEntity(ent);
            continue;
        }
        let modelnum = if model[0] != 0 { atoi(model.as_ptr().add(1)) } else { 0 };

        if modelnum < 0 || modelnum > MAX_MODELS as c_int {
            bprint!(PRT_MESSAGE, "entity %s model number out of range\n", classname.as_ptr());
            ent = AAS_NextBSPEntity(ent);
            continue;
        }
        // one past the array in the C (see the module doc)
        if modelnum == MAX_MODELS as c_int {
            ent = AAS_NextBSPEntity(ent);
            continue;
        }

        let m = modelnum as usize;
        if Q_stricmp(classname.as_ptr(), c"func_bobbing".as_ptr()) == 0 {
            moveai.modeltypes[m] = MODELTYPE_FUNC_BOB;
        } else if Q_stricmp(classname.as_ptr(), c"func_plat".as_ptr()) == 0 {
            moveai.modeltypes[m] = MODELTYPE_FUNC_PLAT;
        } else if Q_stricmp(classname.as_ptr(), c"func_door".as_ptr()) == 0 {
            moveai.modeltypes[m] = MODELTYPE_FUNC_DOOR;
        } else if Q_stricmp(classname.as_ptr(), c"func_static".as_ptr()) == 0 {
            moveai.modeltypes[m] = MODELTYPE_FUNC_STATIC;
        }
        ent = AAS_NextBSPEntity(ent);
    }
}

/// `bot_set_brush_model_types` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotSetBrushModelTypes() {
    bot_set_brush_model_types(crate::be_ai_move::MOVEAI.get())
}

pub(crate) unsafe fn BotOnTopOfEntity(ms: *mut bot_movestate_t) -> c_int {
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let up: vec3_t = [0.0, 0.0, 1.0];

    AAS_PresenceTypeBoundingBox((*ms).presencetype, mins.as_mut_ptr(), maxs.as_mut_ptr());
    VectorMA((*ms).origin.as_ptr(), -3.0, up.as_ptr(), end.as_mut_ptr());
    let trace = AAS_Trace(
        (*ms).origin.as_mut_ptr(),
        mins.as_mut_ptr(),
        maxs.as_mut_ptr(),
        end.as_mut_ptr(),
        (*ms).entitynum,
        CONTENTS_SOLID | CONTENTS_PLAYERCLIP,
    );
    if trace.startsolid == 0 && (trace.ent != ENTITYNUM_WORLD && trace.ent != ENTITYNUM_NONE) {
        return trace.ent;
    }
    -1
}

pub(crate) unsafe fn BotValidTravel(_origin: *mut f32, reach: *mut aas_reachability_t, travelflags: c_int) -> c_int {
    //if the reachability uses an unwanted travel type
    if AAS_TravelFlagForType((*reach).traveltype) & !travelflags != 0 {
        return qfalse;
    }
    //don't go into areas with bad travel types
    if AAS_AreaContentsTravelFlags((*reach).areanum) & !travelflags != 0 {
        return qfalse;
    }
    qtrue
}

pub(crate) unsafe fn BotAddToAvoidReach(ms: *mut bot_movestate_t, number: c_int, avoidtime: f32) {
    for i in 0..MAX_AVOIDREACH_U {
        if (*ms).avoidreach[i] == number {
            if (*ms).avoidreachtimes[i] > AAS_Time() {
                (*ms).avoidreachtries[i] = (*ms).avoidreachtries[i].wrapping_add(1);
            } else {
                (*ms).avoidreachtries[i] = 1;
            }
            (*ms).avoidreachtimes[i] = AAS_Time() + avoidtime;
            return;
        }
    }
    //add the reachability to the reachabilities to avoid for a while
    for i in 0..MAX_AVOIDREACH_U {
        if (*ms).avoidreachtimes[i] < AAS_Time() {
            (*ms).avoidreach[i] = number;
            (*ms).avoidreachtimes[i] = AAS_Time() + avoidtime;
            (*ms).avoidreachtries[i] = 1;
            return;
        }
    }
}

pub(crate) unsafe fn DistanceFromLineSquared(p: *mut f32, lp1: *mut f32, lp2: *mut f32) -> f32 {
    let mut proj: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];

    AAS_ProjectPointOntoVector(p, lp1, lp2, proj.as_mut_ptr());
    let mut j = 0;
    while j < 3 {
        if (proj[j] > *lp1.add(j) && proj[j] > *lp2.add(j)) || (proj[j] < *lp1.add(j) && proj[j] < *lp2.add(j)) {
            break;
        }
        j += 1;
    }
    if j < 3 {
        if ((proj[j] - *lp1.add(j)) as f64).abs() < ((proj[j] - *lp2.add(j)) as f64).abs() {
            VectorSubtract(p, lp1, dir.as_mut_ptr());
        } else {
            VectorSubtract(p, lp2, dir.as_mut_ptr());
        }
        return VectorLengthSquared(dir.as_ptr());
    }
    VectorSubtract(p, proj.as_ptr(), dir.as_mut_ptr());
    VectorLengthSquared(dir.as_ptr())
}

pub(crate) unsafe fn VectorDistanceSquared(p1: *mut f32, p2: *mut f32) -> f32 {
    let mut dir: vec3_t = [0.0; 3];
    VectorSubtract(p2, p1, dir.as_mut_ptr());
    VectorLengthSquared(dir.as_ptr())
}

pub(crate) unsafe fn BotAvoidSpots(
    origin: *mut f32,
    reach: *mut aas_reachability_t,
    avoidspots: *mut bot_avoidspot_t,
    numavoidspots: c_int,
) -> c_int {
    let checkbetween = match (*reach).traveltype & TRAVELTYPE_MASK {
        TRAVEL_WALK => qtrue,
        TRAVEL_CROUCH => qtrue,
        TRAVEL_BARRIERJUMP => qtrue,
        TRAVEL_LADDER => qtrue,
        TRAVEL_WALKOFFLEDGE => qfalse,
        TRAVEL_JUMP => qfalse,
        TRAVEL_SWIM => qtrue,
        TRAVEL_WATERJUMP => qtrue,
        TRAVEL_TELEPORT => qfalse,
        TRAVEL_ELEVATOR => qfalse,
        TRAVEL_GRAPPLEHOOK => qfalse,
        TRAVEL_ROCKETJUMP => qfalse,
        TRAVEL_BFGJUMP => qfalse,
        TRAVEL_JUMPPAD => qfalse,
        TRAVEL_FUNCBOB => qfalse,
        _ => qtrue,
    };

    let mut type_ = AVOID_CLEAR;
    for i in 0..numavoidspots.max(0) as usize {
        let spot = avoidspots.add(i);
        let squaredradius = (*spot).radius * (*spot).radius;
        let mut squareddist = DistanceFromLineSquared((*spot).origin.as_mut_ptr(), origin, (*reach).start.as_mut_ptr());
        // if moving towards the avoid spot
        if squareddist < squaredradius && VectorDistanceSquared((*spot).origin.as_mut_ptr(), origin) > squareddist {
            type_ = (*spot).type_;
        } else if checkbetween != 0 {
            squareddist = DistanceFromLineSquared(
                (*spot).origin.as_mut_ptr(),
                (*reach).start.as_mut_ptr(),
                (*reach).end.as_mut_ptr(),
            );
            // if moving towards the avoid spot
            if squareddist < squaredradius
                && VectorDistanceSquared((*spot).origin.as_mut_ptr(), (*reach).start.as_mut_ptr()) > squareddist
            {
                type_ = (*spot).type_;
            }
        } else {
            VectorDistanceSquared((*spot).origin.as_mut_ptr(), (*reach).end.as_mut_ptr());
            // if the reachability leads closer to the avoid spot
            if squareddist < squaredradius
                && VectorDistanceSquared((*spot).origin.as_mut_ptr(), (*reach).start.as_mut_ptr()) > squareddist
            {
                type_ = (*spot).type_;
            }
        }
        if type_ == AVOID_ALWAYS {
            return type_;
        }
    }
    type_
}

pub(crate) unsafe fn bot_add_avoid_spot(
    movestate: c_int,
    origin: *mut f32,
    radius: f32,
    type_: c_int,
    moveai: &mut MoveState,
) {
    let ms = BotMoveStateFromHandle(movestate, moveai);
    if ms.is_null() {
        return;
    }
    if type_ == AVOID_CLEAR {
        (*ms).numavoidspots = 0;
        return;
    }

    if (*ms).numavoidspots >= MAX_AVOIDSPOTS {
        return;
    }
    let n = (*ms).numavoidspots as usize;
    VectorCopy(origin, (*ms).avoidspots[n].origin.as_mut_ptr());
    (*ms).avoidspots[n].radius = radius;
    (*ms).avoidspots[n].type_ = type_;
    (*ms).numavoidspots += 1;
}

/// `bot_add_avoid_spot` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotAddAvoidSpot(movestate: c_int, origin: *mut f32, radius: f32, type_: c_int) {
    bot_add_avoid_spot(movestate, origin, radius, type_, crate::be_ai_move::MOVEAI.get())
}

pub(crate) unsafe fn BotGetReachabilityToGoal(
    origin: *mut f32,
    areanum: c_int,
    lastgoalareanum: c_int,
    lastareanum: c_int,
    avoidreach: *mut c_int,
    avoidreachtimes: *mut f32,
    avoidreachtries: *mut c_int,
    goal: *mut bot_goal_t,
    mut travelflags: c_int,
    mut movetravelflags: c_int,
    avoidspots: *mut bot_avoidspot_t,
    numavoidspots: c_int,
    flags: *mut c_int,
) -> c_int {
    let mut reach: aas_reachability_t = zeroed();

    //if not in a valid area
    if areanum == 0 {
        return 0;
    }
    //
    if AAS_AreaDoNotEnter(areanum) != 0 || AAS_AreaDoNotEnter((*goal).areanum) != 0 {
        travelflags |= TFL_DONOTENTER;
        movetravelflags |= TFL_DONOTENTER;
    }
    //use the routing to find the next area to go to
    let mut besttime = 0;
    let mut bestreachnum = 0;
    //
    let mut reachnum = AAS_NextAreaReachability(areanum, 0);
    while reachnum != 0 {
        //check if it isn't an reachability to avoid
        let mut i = 0usize;
        while i < MAX_AVOIDREACH_U {
            if *avoidreach.add(i) == reachnum && *avoidreachtimes.add(i) >= AAS_Time() {
                break;
            }
            i += 1;
        }
        if i != MAX_AVOIDREACH_U && *avoidreachtries.add(i) > AVOIDREACH_TRIES {
            reachnum = AAS_NextAreaReachability(areanum, reachnum);
            continue;
        }
        //get the reachability from the number
        AAS_ReachabilityFromNum(reachnum, &mut reach);
        //NOTE: do not go back to the previous area if the goal didn't change
        //NOTE: is this actually avoidance of local routing minima between two areas???
        if lastgoalareanum == (*goal).areanum && reach.areanum == lastareanum {
            reachnum = AAS_NextAreaReachability(areanum, reachnum);
            continue;
        }
        //if the travel isn't valid
        if BotValidTravel(origin, &mut reach, movetravelflags) == 0 {
            reachnum = AAS_NextAreaReachability(areanum, reachnum);
            continue;
        }
        //get the travel time
        let mut t = AAS_AreaTravelTimeToGoalArea(reach.areanum, reach.end.as_mut_ptr(), (*goal).areanum, travelflags);
        //if the goal area isn't reachable from the reachable area
        if t == 0 {
            reachnum = AAS_NextAreaReachability(areanum, reachnum);
            continue;
        }
        //if the bot should not use this reachability to avoid bad spots
        if BotAvoidSpots(origin, &mut reach, avoidspots, numavoidspots) != 0 {
            if !flags.is_null() {
                *flags |= MOVERESULT_BLOCKEDBYAVOIDSPOT;
            }
            reachnum = AAS_NextAreaReachability(areanum, reachnum);
            continue;
        }
        //add the travel time towards the area
        t = t.wrapping_add(reach.traveltime as c_int);
        //if the travel time is better than the ones already found
        if besttime == 0 || t < besttime {
            besttime = t;
            bestreachnum = reachnum;
        }
        reachnum = AAS_NextAreaReachability(areanum, reachnum);
    }
    //
    bestreachnum
}

pub(crate) unsafe fn BotAddToTarget(
    start: *mut f32,
    end: *mut f32,
    maxdist: f32,
    dist: *mut f32,
    target: *mut f32,
) -> c_int {
    let mut dir: vec3_t = [0.0; 3];

    VectorSubtract(end, start, dir.as_mut_ptr());
    let curdist = VectorNormalize(dir.as_mut_ptr());
    if *dist + curdist < maxdist {
        VectorCopy(end, target);
        *dist += curdist;
        qfalse
    } else {
        VectorMA(start, maxdist - *dist, dir.as_ptr(), target);
        *dist = maxdist;
        qtrue
    }
}

pub(crate) unsafe fn bot_movement_view_target(
    movestate: c_int,
    goal: *mut bot_goal_t,
    travelflags: c_int,
    lookahead: f32,
    target: *mut f32,
    moveai: &mut MoveState,
) -> c_int {
    let mut reach: aas_reachability_t = zeroed();
    let mut end: vec3_t = [0.0; 3];

    let ms = BotMoveStateFromHandle(movestate, moveai);
    if ms.is_null() {
        return qfalse;
    }
    //if the bot has no goal or no last reachability
    if (*ms).lastreachnum == 0 || goal.is_null() {
        return qfalse;
    }

    let mut reachnum = (*ms).lastreachnum;
    VectorCopy((*ms).origin.as_ptr(), end.as_mut_ptr());
    let mut lastareanum = (*ms).lastareanum;
    let mut dist: f32 = 0.0;
    while reachnum != 0 && dist < lookahead {
        AAS_ReachabilityFromNum(reachnum, &mut reach);
        if BotAddToTarget(end.as_mut_ptr(), reach.start.as_mut_ptr(), lookahead, &mut dist, target) != 0 {
            return qtrue;
        }
        //never look beyond teleporters
        if (reach.traveltype & TRAVELTYPE_MASK) == TRAVEL_TELEPORT {
            return qtrue;
        }
        //never look beyond the weapon jump point
        if (reach.traveltype & TRAVELTYPE_MASK) == TRAVEL_ROCKETJUMP {
            return qtrue;
        }
        if (reach.traveltype & TRAVELTYPE_MASK) == TRAVEL_BFGJUMP {
            return qtrue;
        }
        //don't add jump pad distances
        if (reach.traveltype & TRAVELTYPE_MASK) != TRAVEL_JUMPPAD
            && (reach.traveltype & TRAVELTYPE_MASK) != TRAVEL_ELEVATOR
            && (reach.traveltype & TRAVELTYPE_MASK) != TRAVEL_FUNCBOB
            && BotAddToTarget(reach.start.as_mut_ptr(), reach.end.as_mut_ptr(), lookahead, &mut dist, target) != 0
        {
            return qtrue;
        }
        reachnum = BotGetReachabilityToGoal(
            reach.end.as_mut_ptr(),
            reach.areanum,
            (*ms).lastgoalareanum,
            lastareanum,
            (*ms).avoidreach.as_mut_ptr(),
            (*ms).avoidreachtimes.as_mut_ptr(),
            (*ms).avoidreachtries.as_mut_ptr(),
            goal,
            travelflags,
            travelflags,
            null_mut(),
            0,
            null_mut(),
        );
        VectorCopy(reach.end.as_ptr(), end.as_mut_ptr());
        lastareanum = reach.areanum;
        if lastareanum == (*goal).areanum {
            BotAddToTarget(reach.end.as_mut_ptr(), (*goal).origin.as_mut_ptr(), lookahead, &mut dist, target);
            return qtrue;
        }
    }
    //
    qfalse
}

/// `bot_movement_view_target` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotMovementViewTarget(
    movestate: c_int,
    goal: *mut bot_goal_t,
    travelflags: c_int,
    lookahead: f32,
    target: *mut f32,
) -> c_int {
    bot_movement_view_target(movestate, goal, travelflags, lookahead, target, unsafe {
        crate::be_ai_move::MOVEAI.get()
    })
}

pub(crate) unsafe fn BotVisible(ent: c_int, eye: *mut f32, target: *mut f32) -> c_int {
    let trace = AAS_Trace(eye, null_mut(), null_mut(), target, ent, CONTENTS_SOLID | CONTENTS_PLAYERCLIP);
    if trace.fraction >= 1.0 {
        return qtrue;
    }
    qfalse
}

pub(crate) unsafe fn BotPredictVisiblePosition(
    origin: *mut f32,
    mut areanum: c_int,
    goal: *mut bot_goal_t,
    travelflags: c_int,
    target: *mut f32,
) -> c_int {
    let mut reach: aas_reachability_t = zeroed();
    let mut avoidreach = [0 as c_int; MAX_AVOIDREACH_U];
    // uninitialised in the C (see the module doc)
    let mut avoidreachtimes = [0f32; MAX_AVOIDREACH_U];
    let mut avoidreachtries = [0 as c_int; MAX_AVOIDREACH_U];
    let mut end: vec3_t = [0.0; 3];

    //if the bot has no goal or no last reachability
    if goal.is_null() {
        return qfalse;
    }
    //if the areanum is not valid
    if areanum == 0 {
        return qfalse;
    }
    //if the goal areanum is not valid
    if (*goal).areanum == 0 {
        return qfalse;
    }

    avoidreach.fill(0);
    let lastgoalareanum = (*goal).areanum;
    let mut lastareanum = areanum;
    VectorCopy(origin, end.as_mut_ptr());
    //only do 20 hops
    let mut i = 0;
    while i < 20 && (areanum != (*goal).areanum) {
        //
        let reachnum = BotGetReachabilityToGoal(
            end.as_mut_ptr(),
            areanum,
            lastgoalareanum,
            lastareanum,
            avoidreach.as_mut_ptr(),
            avoidreachtimes.as_mut_ptr(),
            avoidreachtries.as_mut_ptr(),
            goal,
            travelflags,
            travelflags,
            null_mut(),
            0,
            null_mut(),
        );
        if reachnum == 0 {
            return qfalse;
        }
        AAS_ReachabilityFromNum(reachnum, &mut reach);
        //
        if BotVisible((*goal).entitynum, (*goal).origin.as_mut_ptr(), reach.start.as_mut_ptr()) != 0 {
            VectorCopy(reach.start.as_ptr(), target);
            return qtrue;
        }
        //
        if BotVisible((*goal).entitynum, (*goal).origin.as_mut_ptr(), reach.end.as_mut_ptr()) != 0 {
            VectorCopy(reach.end.as_ptr(), target);
            return qtrue;
        }
        //
        if reach.areanum == (*goal).areanum {
            VectorCopy(reach.end.as_ptr(), target);
            return qtrue;
        }
        //
        lastareanum = areanum;
        areanum = reach.areanum;
        VectorCopy(reach.end.as_ptr(), end.as_mut_ptr());
        //
        i += 1;
    }
    //
    qfalse
}

pub(crate) unsafe fn MoverBottomCenter(reach: *mut aas_reachability_t, bottomcenter: *mut f32) {
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let mut mids: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0, 0.0, 0.0];

    let modelnum = (*reach).facenum & 0x0000FFFF;
    //get some bsp model info
    AAS_BSPModelMinsMaxsOrigin(
        modelnum,
        angles.as_mut_ptr(),
        mins.as_mut_ptr(),
        maxs.as_mut_ptr(),
        origin.as_mut_ptr(),
    );
    //
    if AAS_OriginOfMoverWithModelNum(modelnum, origin.as_mut_ptr()) == 0 {
        bprint!(PRT_MESSAGE, "no entity with model %d\n", modelnum);
    }
    //get a point just above the plat in the bottom position
    VectorAdd(mins.as_ptr(), maxs.as_ptr(), mids.as_mut_ptr());
    VectorMA_d(origin.as_ptr(), 0.5, mids.as_ptr(), bottomcenter);
    *bottomcenter.add(2) = (*reach).start[2];
}

pub(crate) unsafe fn BotGapDistance(origin: *mut f32, hordir: *mut f32, entnum: c_int, moveai: &mut MoveState) -> f32 {
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];

    //do gap checking
    //this enables walking down stairs more fluidly
    VectorCopy(origin, start.as_mut_ptr());
    VectorCopy(origin, end.as_mut_ptr());
    end[2] -= 60.0;
    let trace = AAS_TraceClientBBox(start.as_mut_ptr(), end.as_mut_ptr(), PRESENCE_CROUCH, entnum);
    if trace.fraction >= 1.0 {
        return 1.0;
    }
    let mut startz = trace.endpos[2] + 1.0;
    //
    let mut dist: f32 = 8.0;
    while dist <= 100.0 {
        VectorMA(origin, dist, hordir, start.as_mut_ptr());
        start[2] = startz + 24.0;
        VectorCopy(start.as_ptr(), end.as_mut_ptr());
        end[2] -= 48.0 + lv(moveai.sv_maxbarrier);
        let trace = AAS_TraceClientBBox(start.as_mut_ptr(), end.as_mut_ptr(), PRESENCE_CROUCH, entnum);
        //if solid is found the bot can't walk any further and fall into a gap
        if trace.startsolid == 0 {
            //if it is a gap
            if trace.endpos[2] < startz - lv(moveai.sv_maxstep) - 8.0 {
                VectorCopy(trace.endpos.as_ptr(), end.as_mut_ptr());
                end[2] -= 20.0;
                if AAS_PointContents(end.as_mut_ptr()) & CONTENTS_WATER != 0 {
                    break;
                }
                //if a gap is found slow down
                return dist;
            }
            startz = trace.endpos[2];
        }
        dist += 8.0;
    }
    0.0
}

pub(crate) unsafe fn BotCheckBarrierJump(
    ms: *mut bot_movestate_t,
    dir: *mut f32,
    speed: f32,
    moveai: &mut MoveState,
) -> c_int {
    let mut start: vec3_t = [0.0; 3];
    let mut hordir: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];

    VectorCopy((*ms).origin.as_ptr(), end.as_mut_ptr());
    end[2] += lv(moveai.sv_maxbarrier);
    //trace right up
    let mut trace = AAS_TraceClientBBox((*ms).origin.as_mut_ptr(), end.as_mut_ptr(), PRESENCE_NORMAL, (*ms).entitynum);
    //this shouldn't happen... but we check anyway
    if trace.startsolid != 0 {
        return qfalse;
    }
    //if very low ceiling it isn't possible to jump up to a barrier
    if trace.endpos[2] - (*ms).origin[2] < lv(moveai.sv_maxstep) {
        return qfalse;
    }
    //
    hordir[0] = *dir;
    hordir[1] = *dir.add(1);
    hordir[2] = 0.0;
    VectorNormalize(hordir.as_mut_ptr());
    VectorMA_d((*ms).origin.as_ptr(), ((*ms).thinktime * speed) as f64 * 0.5, hordir.as_ptr(), end.as_mut_ptr());
    VectorCopy(trace.endpos.as_ptr(), start.as_mut_ptr());
    end[2] = trace.endpos[2];
    //trace from previous trace end pos horizontally in the move direction
    trace = AAS_TraceClientBBox(start.as_mut_ptr(), end.as_mut_ptr(), PRESENCE_NORMAL, (*ms).entitynum);
    //again this shouldn't happen
    if trace.startsolid != 0 {
        return qfalse;
    }
    //
    VectorCopy(trace.endpos.as_ptr(), start.as_mut_ptr());
    VectorCopy(trace.endpos.as_ptr(), end.as_mut_ptr());
    end[2] = (*ms).origin[2];
    //trace down from the previous trace end pos
    trace = AAS_TraceClientBBox(start.as_mut_ptr(), end.as_mut_ptr(), PRESENCE_NORMAL, (*ms).entitynum);
    //if solid
    if trace.startsolid != 0 {
        return qfalse;
    }
    //if no obstacle at all
    if trace.fraction as f64 >= 1.0 {
        return qfalse;
    }
    //if less than the maximum step height
    if trace.endpos[2] - (*ms).origin[2] < lv(moveai.sv_maxstep) {
        return qfalse;
    }
    //
    EA_Jump((*ms).client);
    EA_Move((*ms).client, hordir.as_mut_ptr(), speed);
    (*ms).moveflags |= MFL_BARRIERJUMP;
    //there is a barrier
    qtrue
}

pub(crate) unsafe fn BotSwimInDirection(ms: *mut bot_movestate_t, dir: *mut f32, speed: f32, _type: c_int) -> c_int {
    let mut normdir: vec3_t = [0.0; 3];

    VectorCopy(dir, normdir.as_mut_ptr());
    VectorNormalize(normdir.as_mut_ptr());
    EA_Move((*ms).client, normdir.as_mut_ptr(), speed);
    qtrue
}

pub(crate) unsafe fn BotWalkInDirection(
    ms: *mut bot_movestate_t,
    dir: *mut f32,
    speed: f32,
    mut type_: c_int,
    moveai: &mut MoveState,
) -> c_int {
    let mut hordir: vec3_t = [0.0; 3];
    let mut cmdmove: vec3_t = [0.0; 3];
    let mut velocity: vec3_t = [0.0; 3];
    let mut tmpdir: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let mut move_: aas_clientmove_t = zeroed();

    if AAS_OnGround((*ms).origin.as_mut_ptr(), (*ms).presencetype, (*ms).entitynum) != 0 {
        (*ms).moveflags |= MFL_ONGROUND;
    }
    //if the bot is on the ground
    if (*ms).moveflags & MFL_ONGROUND != 0 {
        //if there is a barrier the bot can jump on
        if BotCheckBarrierJump(ms, dir, speed, moveai) != 0 {
            return qtrue;
        }
        //remove barrier jump flag
        (*ms).moveflags &= !MFL_BARRIERJUMP;
        //get the presence type for the movement
        let presencetype =
            if (type_ & MOVE_CROUCH) != 0 && (type_ & MOVE_JUMP) == 0 { PRESENCE_CROUCH } else { PRESENCE_NORMAL };
        //horizontal direction
        hordir[0] = *dir;
        hordir[1] = *dir.add(1);
        hordir[2] = 0.0;
        VectorNormalize(hordir.as_mut_ptr());
        //if the bot is not supposed to jump
        //if there is a gap, try to jump over it
        if (type_ & MOVE_JUMP) == 0
            && BotGapDistance((*ms).origin.as_mut_ptr(), hordir.as_mut_ptr(), (*ms).entitynum, moveai) > 0.0
        {
            type_ |= MOVE_JUMP;
        }
        //get command movement
        VectorScale(hordir.as_ptr(), speed, cmdmove.as_mut_ptr());
        VectorCopy((*ms).velocity.as_ptr(), velocity.as_mut_ptr());
        //
        let maxframes;
        let cmdframes;
        let stopevent;
        if type_ & MOVE_JUMP != 0 {
            cmdmove[2] = 400.0;
            maxframes = (PREDICTIONTIME_JUMP as f64 / 0.1) as c_int;
            cmdframes = 1;
            stopevent = SE_HITGROUND | SE_HITGROUNDDAMAGE | SE_ENTERWATER | SE_ENTERSLIME | SE_ENTERLAVA;
        } else {
            maxframes = 2;
            cmdframes = 2;
            stopevent = SE_HITGROUNDDAMAGE | SE_ENTERWATER | SE_ENTERSLIME | SE_ENTERLAVA;
        }
        //
        VectorCopy((*ms).origin.as_ptr(), origin.as_mut_ptr());
        origin[2] = (origin[2] as f64 + 0.5) as f32;
        AAS_PredictClientMovement(
            &mut move_,
            (*ms).entitynum,
            origin.as_mut_ptr(),
            presencetype,
            qtrue,
            velocity.as_mut_ptr(),
            cmdmove.as_mut_ptr(),
            cmdframes,
            maxframes,
            0.1f32,
            stopevent,
            0,
            qfalse,
        );
        //if prediction time wasn't enough to fully predict the movement
        if move_.frames >= maxframes && (type_ & MOVE_JUMP) != 0 {
            return qfalse;
        }
        //don't enter slime or lava and don't fall from too high
        if move_.stopevent & (SE_ENTERSLIME | SE_ENTERLAVA | SE_HITGROUNDDAMAGE) != 0 {
            return qfalse;
        }
        //if ground was hit
        if move_.stopevent & SE_HITGROUND != 0 {
            //check for nearby gap
            VectorNormalize2(move_.velocity.as_ptr(), tmpdir.as_mut_ptr());
            let dist = BotGapDistance(move_.endpos.as_mut_ptr(), tmpdir.as_mut_ptr(), (*ms).entitynum, moveai);
            if dist > 0.0 {
                return qfalse;
            }
            //
            let dist = BotGapDistance(move_.endpos.as_mut_ptr(), hordir.as_mut_ptr(), (*ms).entitynum, moveai);
            if dist > 0.0 {
                return qfalse;
            }
        }
        //get horizontal movement
        tmpdir[0] = move_.endpos[0] - (*ms).origin[0];
        tmpdir[1] = move_.endpos[1] - (*ms).origin[1];
        tmpdir[2] = 0.0;
        //
        //the bot is blocked by something
        if (VectorLength(tmpdir.as_ptr()) as f64) < (speed * (*ms).thinktime) as f64 * 0.5 {
            return qfalse;
        }
        //perform the movement
        if type_ & MOVE_JUMP != 0 {
            EA_Jump((*ms).client);
        }
        if type_ & MOVE_CROUCH != 0 {
            EA_Crouch((*ms).client);
        }
        EA_Move((*ms).client, hordir.as_mut_ptr(), speed);
        //movement was succesfull
        qtrue
    } else {
        //if near the top or going down
        if (*ms).moveflags & MFL_BARRIERJUMP != 0 && (*ms).velocity[2] < 50.0 {
            EA_Move((*ms).client, dir, speed);
        }
        //FIXME: do air control to avoid hazards
        qtrue
    }
}

pub(crate) unsafe fn bot_move_in_direction(
    movestate: c_int,
    dir: *mut f32,
    speed: f32,
    type_: c_int,
    moveai: &mut MoveState,
) -> c_int {
    let ms = BotMoveStateFromHandle(movestate, moveai);
    if ms.is_null() {
        return qfalse;
    }
    //if swimming
    if AAS_Swimming((*ms).origin.as_mut_ptr()) != 0 {
        BotSwimInDirection(ms, dir, speed, type_)
    } else {
        BotWalkInDirection(ms, dir, speed, type_, moveai)
    }
}

/// `bot_move_in_direction` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotMoveInDirection(movestate: c_int, dir: *mut f32, speed: f32, type_: c_int) -> c_int {
    bot_move_in_direction(movestate, dir, speed, type_, crate::be_ai_move::MOVEAI.get())
}

pub(crate) unsafe fn BotCheckBlocked(
    ms: *mut bot_movestate_t,
    dir: *mut f32,
    checkbottom: c_int,
    result: *mut bot_moveresult_t,
    moveai: &mut MoveState,
) {
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let up: vec3_t = [0.0, 0.0, 1.0];

    //test for entities obstructing the bot's path
    AAS_PresenceTypeBoundingBox((*ms).presencetype, mins.as_mut_ptr(), maxs.as_mut_ptr());
    //
    if (DotProduct(dir, up.as_ptr()) as f64).abs() < 0.7 {
        mins[2] += lv(moveai.sv_maxstep); //if the bot can step on
        maxs[2] -= 10.0; //a little lower to avoid low ceiling
    }
    VectorMA((*ms).origin.as_ptr(), 3.0, dir, end.as_mut_ptr());
    let mut trace = AAS_Trace(
        (*ms).origin.as_mut_ptr(),
        mins.as_mut_ptr(),
        maxs.as_mut_ptr(),
        end.as_mut_ptr(),
        (*ms).entitynum,
        CONTENTS_SOLID | CONTENTS_PLAYERCLIP | CONTENTS_BODY,
    );
    //if not started in solid and not hitting the world entity
    if trace.startsolid == 0 && (trace.ent != ENTITYNUM_WORLD && trace.ent != ENTITYNUM_NONE) {
        (*result).blocked = qtrue;
        (*result).blockentity = trace.ent;
    }
    //if not in an area with reachability
    else if checkbottom != 0 && AAS_AreaReachability((*ms).areanum) == 0 {
        //check if the bot is standing on something
        AAS_PresenceTypeBoundingBox((*ms).presencetype, mins.as_mut_ptr(), maxs.as_mut_ptr());
        VectorMA((*ms).origin.as_ptr(), -3.0, up.as_ptr(), end.as_mut_ptr());
        trace = AAS_Trace(
            (*ms).origin.as_mut_ptr(),
            mins.as_mut_ptr(),
            maxs.as_mut_ptr(),
            end.as_mut_ptr(),
            (*ms).entitynum,
            CONTENTS_SOLID | CONTENTS_PLAYERCLIP,
        );
        if trace.startsolid == 0 && (trace.ent != ENTITYNUM_WORLD && trace.ent != ENTITYNUM_NONE) {
            (*result).blocked = qtrue;
            (*result).blockentity = trace.ent;
            (*result).flags |= MOVERESULT_ONTOPOFOBSTACLE;
        }
    }
}

pub(crate) unsafe fn BotClearMoveResult(moveresult: *mut bot_moveresult_t) {
    (*moveresult).failure = qfalse;
    (*moveresult).type_ = 0;
    (*moveresult).blocked = qfalse;
    (*moveresult).blockentity = 0;
    (*moveresult).traveltype = 0;
    (*moveresult).flags = 0;
}

/// A result as the C's travel functions start one: zeroed, then
/// BotClearMoveResult.
#[inline]
unsafe fn new_result() -> bot_moveresult_t {
    let mut result: bot_moveresult_t = zeroed();
    BotClearMoveResult(&mut result);
    result
}

pub(crate) unsafe fn BotTravel_Walk(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
    moveai: &mut MoveState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //first walk straight to the reachability start
    hordir[0] = (*reach).start[0] - (*ms).origin[0];
    hordir[1] = (*reach).start[1] - (*ms).origin[1];
    hordir[2] = 0.0;
    let mut dist = VectorNormalize(hordir.as_mut_ptr());
    //
    BotCheckBlocked(ms, hordir.as_mut_ptr(), qtrue, &mut result, moveai);
    //
    if dist < 10.0 {
        //walk straight to the reachability end
        hordir[0] = (*reach).end[0] - (*ms).origin[0];
        hordir[1] = (*reach).end[1] - (*ms).origin[1];
        hordir[2] = 0.0;
        dist = VectorNormalize(hordir.as_mut_ptr());
    }
    //if going towards a crouch area
    //if pretty close to the reachable area
    if AAS_AreaPresenceType((*reach).areanum) & PRESENCE_NORMAL == 0 && dist < 20.0 {
        EA_Crouch((*ms).client);
    }
    //
    dist = BotGapDistance((*ms).origin.as_mut_ptr(), hordir.as_mut_ptr(), (*ms).entitynum, moveai);
    //
    let speed: f32;
    if (*ms).moveflags & MFL_WALK != 0 {
        if dist > 0.0 {
            speed = 200.0 - (180.0 - 1.0 * dist);
        } else {
            speed = 200.0;
        }
        EA_Walk((*ms).client);
    } else if dist > 0.0 {
        speed = 400.0 - (360.0 - 2.0 * dist);
    } else {
        speed = 400.0;
    }
    //elemantary action move in direction
    EA_Move((*ms).client, hordir.as_mut_ptr(), speed);
    VectorCopy(hordir.as_ptr(), result.movedir.as_mut_ptr());
    //
    result
}

pub(crate) unsafe fn BotTravel_Crouch(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
    moveai: &mut MoveState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //
    let speed: f32 = 400.0;
    //walk straight to reachability end
    hordir[0] = (*reach).end[0] - (*ms).origin[0];
    hordir[1] = (*reach).end[1] - (*ms).origin[1];
    hordir[2] = 0.0;
    VectorNormalize(hordir.as_mut_ptr());
    //
    BotCheckBlocked(ms, hordir.as_mut_ptr(), qtrue, &mut result, moveai);
    //elemantary actions
    EA_Crouch((*ms).client);
    EA_Move((*ms).client, hordir.as_mut_ptr(), speed);
    //
    VectorCopy(hordir.as_ptr(), result.movedir.as_mut_ptr());
    //
    result
}

pub(crate) unsafe fn BotTravel_BarrierJump(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
    moveai: &mut MoveState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //walk straight to reachability start
    hordir[0] = (*reach).start[0] - (*ms).origin[0];
    hordir[1] = (*reach).start[1] - (*ms).origin[1];
    hordir[2] = 0.0;
    let mut dist = VectorNormalize(hordir.as_mut_ptr());
    //
    BotCheckBlocked(ms, hordir.as_mut_ptr(), qtrue, &mut result, moveai);
    //if pretty close to the barrier
    if dist < 9.0 {
        EA_Jump((*ms).client);
    } else {
        if dist > 60.0 {
            dist = 60.0;
        }
        let speed = 360.0 - (360.0 - 6.0 * dist);
        EA_Move((*ms).client, hordir.as_mut_ptr(), speed);
    }
    VectorCopy(hordir.as_ptr(), result.movedir.as_mut_ptr());
    //
    result
}

pub(crate) unsafe fn BotFinishTravel_BarrierJump(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
    moveai: &mut MoveState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //if near the top or going down
    if (*ms).velocity[2] < 250.0 {
        hordir[0] = (*reach).end[0] - (*ms).origin[0];
        hordir[1] = (*reach).end[1] - (*ms).origin[1];
        hordir[2] = 0.0;
        VectorNormalize(hordir.as_mut_ptr());
        //
        BotCheckBlocked(ms, hordir.as_mut_ptr(), qtrue, &mut result, moveai);
        //
        EA_Move((*ms).client, hordir.as_mut_ptr(), 400.0);
        VectorCopy(hordir.as_ptr(), result.movedir.as_mut_ptr());
    }
    //
    result
}

pub(crate) unsafe fn BotTravel_Swim(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
    moveai: &mut MoveState,
) -> bot_moveresult_t {
    let mut dir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //swim straight to reachability end
    VectorSubtract((*reach).start.as_ptr(), (*ms).origin.as_ptr(), dir.as_mut_ptr());
    VectorNormalize(dir.as_mut_ptr());
    //
    BotCheckBlocked(ms, dir.as_mut_ptr(), qtrue, &mut result, moveai);
    //elemantary actions
    EA_Move((*ms).client, dir.as_mut_ptr(), 400.0);
    //
    VectorCopy(dir.as_ptr(), result.movedir.as_mut_ptr());
    vectoangles(dir.as_ptr(), result.ideal_viewangles.as_mut_ptr());
    result.flags |= MOVERESULT_SWIMVIEW;
    //
    result
}

pub(crate) unsafe fn BotTravel_WaterJump(ms: *mut bot_movestate_t, reach: *mut aas_reachability_t) -> bot_moveresult_t {
    let mut dir: vec3_t = [0.0; 3];
    let mut hordir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //swim straight to reachability end
    VectorSubtract((*reach).end.as_ptr(), (*ms).origin.as_ptr(), dir.as_mut_ptr());
    VectorCopy(dir.as_ptr(), hordir.as_mut_ptr());
    hordir[2] = 0.0;
    dir[2] = (dir[2] as f64 + (15.0 + crandom() * 40.0)) as f32;
    VectorNormalize(dir.as_mut_ptr());
    let dist = VectorNormalize(hordir.as_mut_ptr());
    //elemantary actions
    EA_MoveForward((*ms).client);
    //move up if close to the actual out of water jump spot
    if dist < 40.0 {
        EA_MoveUp((*ms).client);
    }
    //set the ideal view angles
    vectoangles(dir.as_ptr(), result.ideal_viewangles.as_mut_ptr());
    result.flags |= MOVERESULT_MOVEMENTVIEW;
    //
    VectorCopy(dir.as_ptr(), result.movedir.as_mut_ptr());
    //
    result
}

pub(crate) unsafe fn BotFinishTravel_WaterJump(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
) -> bot_moveresult_t {
    let mut dir: vec3_t = [0.0; 3];
    let mut pnt: vec3_t = [0.0; 3];
    let mut result = new_result();

    //if waterjumping there's nothing to do
    if (*ms).moveflags & MFL_WATERJUMP != 0 {
        return result;
    }
    //if not touching any water anymore don't do anything
    //otherwise the bot sometimes keeps jumping?
    VectorCopy((*ms).origin.as_ptr(), pnt.as_mut_ptr());
    pnt[2] -= 32.0; //extra for q2dm4 near red armor/mega health
    if AAS_PointContents(pnt.as_mut_ptr()) & (CONTENTS_LAVA | CONTENTS_SLIME | CONTENTS_WATER) == 0 {
        return result;
    }
    //swim straight to reachability end
    VectorSubtract((*reach).end.as_ptr(), (*ms).origin.as_ptr(), dir.as_mut_ptr());
    dir[0] = (dir[0] as f64 + crandom() * 10.0) as f32;
    dir[1] = (dir[1] as f64 + crandom() * 10.0) as f32;
    dir[2] = (dir[2] as f64 + (70.0 + crandom() * 10.0)) as f32;
    VectorNormalize(dir.as_mut_ptr());
    //elemantary actions
    EA_Move((*ms).client, dir.as_mut_ptr(), 400.0);
    //set the ideal view angles
    vectoangles(dir.as_ptr(), result.ideal_viewangles.as_mut_ptr());
    result.flags |= MOVERESULT_MOVEMENTVIEW;
    //
    VectorCopy(dir.as_ptr(), result.movedir.as_mut_ptr());
    //
    result
}

pub(crate) unsafe fn BotTravel_WalkOffLedge(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
    moveai: &mut MoveState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut speed: f32 = 0.0;
    let mut result = new_result();

    //check if the bot is blocked by anything
    VectorSubtract((*reach).start.as_ptr(), (*ms).origin.as_ptr(), dir.as_mut_ptr());
    VectorNormalize(dir.as_mut_ptr());
    BotCheckBlocked(ms, dir.as_mut_ptr(), qtrue, &mut result, moveai);
    //if the reachability start and end are practially above each other
    VectorSubtract((*reach).end.as_ptr(), (*reach).start.as_ptr(), dir.as_mut_ptr());
    dir[2] = 0.0;
    let reachhordist = VectorLength(dir.as_ptr());
    //walk straight to the reachability start
    hordir[0] = (*reach).start[0] - (*ms).origin[0];
    hordir[1] = (*reach).start[1] - (*ms).origin[1];
    hordir[2] = 0.0;
    let mut dist = VectorNormalize(hordir.as_mut_ptr());
    //if pretty close to the start focus on the reachability end
    if dist < 48.0 {
        hordir[0] = (*reach).end[0] - (*ms).origin[0];
        hordir[1] = (*reach).end[1] - (*ms).origin[1];
        hordir[2] = 0.0;
        VectorNormalize(hordir.as_mut_ptr());
        //
        if reachhordist < 20.0 {
            speed = 100.0;
        } else if AAS_HorizontalVelocityForJump(0.0, (*reach).start.as_mut_ptr(), (*reach).end.as_mut_ptr(), &mut speed)
            == 0
        {
            speed = 400.0;
        }
    } else if reachhordist < 20.0 {
        if dist > 64.0 {
            dist = 64.0;
        }
        speed = 400.0 - (256.0 - 4.0 * dist);
    } else {
        speed = 400.0;
    }
    //
    BotCheckBlocked(ms, hordir.as_mut_ptr(), qtrue, &mut result, moveai);
    //elemantary action
    EA_Move((*ms).client, hordir.as_mut_ptr(), speed);
    VectorCopy(hordir.as_ptr(), result.movedir.as_mut_ptr());
    //
    result
}

pub(crate) unsafe fn BotAirControl(
    origin: *mut f32,
    velocity: *mut f32,
    goal: *mut f32,
    dir: *mut f32,
    speed: *mut f32,
    moveai: &mut MoveState,
) -> c_int {
    let mut org: vec3_t = [0.0; 3];
    let mut vel: vec3_t = [0.0; 3];

    VectorCopy(origin, org.as_mut_ptr());
    VectorScale_d(velocity, 0.1, vel.as_mut_ptr());
    for _ in 0..50 {
        vel[2] = (vel[2] as f64 - lv(moveai.sv_gravity) as f64 * 0.01) as f32;
        //if going down and next position would be below the goal
        if vel[2] < 0.0 && org[2] + vel[2] < *goal.add(2) {
            let s = (*goal.add(2) - org[2]) / vel[2];
            VectorScale(vel.as_ptr(), s, vel.as_mut_ptr());
            VectorAdd(org.as_ptr(), vel.as_ptr(), org.as_mut_ptr());
            VectorSubtract(goal, org.as_ptr(), dir);
            let mut dist = VectorNormalize(dir);
            if dist > 32.0 {
                dist = 32.0;
            }
            *speed = 400.0 - (400.0 - 13.0 * dist);
            return qtrue;
        } else {
            VectorAdd(org.as_ptr(), vel.as_ptr(), org.as_mut_ptr());
        }
    }
    VectorSet(dir, 0.0, 0.0, 0.0);
    *speed = 400.0;
    qfalse
}

pub(crate) unsafe fn BotFinishTravel_WalkOffLedge(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
    moveai: &mut MoveState,
) -> bot_moveresult_t {
    let mut dir: vec3_t = [0.0; 3];
    let mut hordir: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut v: vec3_t = [0.0; 3];
    let mut speed: f32 = 0.0;
    let mut result = new_result();

    //
    VectorSubtract((*reach).end.as_ptr(), (*ms).origin.as_ptr(), dir.as_mut_ptr());
    BotCheckBlocked(ms, dir.as_mut_ptr(), qtrue, &mut result, moveai);
    //
    VectorSubtract((*reach).end.as_ptr(), (*ms).origin.as_ptr(), v.as_mut_ptr());
    v[2] = 0.0;
    let dist = VectorNormalize(v.as_mut_ptr());
    if dist > 16.0 {
        VectorMA((*reach).end.as_ptr(), 16.0, v.as_ptr(), end.as_mut_ptr());
    } else {
        VectorCopy((*reach).end.as_ptr(), end.as_mut_ptr());
    }
    //
    if BotAirControl(
        (*ms).origin.as_mut_ptr(),
        (*ms).velocity.as_mut_ptr(),
        end.as_mut_ptr(),
        hordir.as_mut_ptr(),
        &mut speed,
        moveai,
    ) == 0
    {
        //go straight to the reachability end
        VectorCopy(dir.as_ptr(), hordir.as_mut_ptr());
        hordir[2] = 0.0;
        //
        VectorNormalize(hordir.as_mut_ptr());
        speed = 400.0;
    }
    //
    EA_Move((*ms).client, hordir.as_mut_ptr(), speed);
    VectorCopy(hordir.as_ptr(), result.movedir.as_mut_ptr());
    //
    result
}

pub(crate) unsafe fn BotTravel_Jump(ms: *mut bot_movestate_t, reach: *mut aas_reachability_t) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut dir1: vec3_t = [0.0; 3];
    let mut dir2: vec3_t = [0.0; 3];
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut runstart: vec3_t = [0.0; 3];
    let mut result = new_result();

    //
    AAS_JumpReachRunStart(reach, runstart.as_mut_ptr());
    //
    hordir[0] = runstart[0] - (*reach).start[0];
    hordir[1] = runstart[1] - (*reach).start[1];
    hordir[2] = 0.0;
    VectorNormalize(hordir.as_mut_ptr());
    //
    VectorCopy((*reach).start.as_ptr(), start.as_mut_ptr());
    start[2] += 1.0;
    VectorMA((*reach).start.as_ptr(), 80.0, hordir.as_ptr(), runstart.as_mut_ptr());
    //check for a gap
    let mut dist1: f32 = 0.0;
    while dist1 < 80.0 {
        VectorMA(start.as_ptr(), dist1 + 10.0, hordir.as_ptr(), end.as_mut_ptr());
        end[2] += 1.0;
        if AAS_PointAreaNum(end.as_mut_ptr()) != (*ms).reachareanum {
            break;
        }
        dist1 += 10.0;
    }
    if dist1 < 80.0 {
        VectorMA((*reach).start.as_ptr(), dist1, hordir.as_ptr(), runstart.as_mut_ptr());
    }
    //
    VectorSubtract((*ms).origin.as_ptr(), (*reach).start.as_ptr(), dir1.as_mut_ptr());
    dir1[2] = 0.0;
    dist1 = VectorNormalize(dir1.as_mut_ptr());
    VectorSubtract((*ms).origin.as_ptr(), runstart.as_ptr(), dir2.as_mut_ptr());
    dir2[2] = 0.0;
    let mut dist2 = VectorNormalize(dir2.as_mut_ptr());
    //if just before the reachability start
    if (DotProduct(dir1.as_ptr(), dir2.as_ptr()) as f64) < -0.8 || dist2 < 5.0 {
        hordir[0] = (*reach).end[0] - (*ms).origin[0];
        hordir[1] = (*reach).end[1] - (*ms).origin[1];
        hordir[2] = 0.0;
        VectorNormalize(hordir.as_mut_ptr());
        //elemantary action jump
        if dist1 < 24.0 {
            EA_Jump((*ms).client);
        } else if dist1 < 32.0 {
            EA_DelayedJump((*ms).client);
        }
        EA_Move((*ms).client, hordir.as_mut_ptr(), 600.0);
        //
        (*ms).jumpreach = (*ms).lastreachnum;
    } else {
        hordir[0] = runstart[0] - (*ms).origin[0];
        hordir[1] = runstart[1] - (*ms).origin[1];
        hordir[2] = 0.0;
        VectorNormalize(hordir.as_mut_ptr());
        //
        if dist2 > 80.0 {
            dist2 = 80.0;
        }
        let speed = 400.0 - (400.0 - 5.0 * dist2);
        EA_Move((*ms).client, hordir.as_mut_ptr(), speed);
    }
    VectorCopy(hordir.as_ptr(), result.movedir.as_mut_ptr());
    //
    result
}

pub(crate) unsafe fn BotFinishTravel_Jump(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut hordir2: vec3_t = [0.0; 3];
    let mut result = new_result();

    //if not jumped yet
    if (*ms).jumpreach == 0 {
        return result;
    }
    //go straight to the reachability end
    hordir[0] = (*reach).end[0] - (*ms).origin[0];
    hordir[1] = (*reach).end[1] - (*ms).origin[1];
    hordir[2] = 0.0;
    let dist = VectorNormalize(hordir.as_mut_ptr());
    //
    hordir2[0] = (*reach).end[0] - (*reach).start[0];
    hordir2[1] = (*reach).end[1] - (*reach).start[1];
    hordir2[2] = 0.0;
    VectorNormalize(hordir2.as_mut_ptr());
    //
    if (DotProduct(hordir.as_ptr(), hordir2.as_ptr()) as f64) < -0.5 && dist < 24.0 {
        return result;
    }
    //always use max speed when traveling through the air
    let speed: f32 = 800.0;
    //
    EA_Move((*ms).client, hordir.as_mut_ptr(), speed);
    VectorCopy(hordir.as_ptr(), result.movedir.as_mut_ptr());
    //
    result
}

pub(crate) unsafe fn BotTravel_Ladder(ms: *mut bot_movestate_t, reach: *mut aas_reachability_t) -> bot_moveresult_t {
    let mut dir: vec3_t = [0.0; 3];
    let mut viewdir: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0, 0.0, 0.0];
    let mut result = new_result();

    //
    VectorSubtract((*reach).end.as_ptr(), (*ms).origin.as_ptr(), dir.as_mut_ptr());
    VectorNormalize(dir.as_mut_ptr());
    //set the ideal view angles, facing the ladder up or down
    viewdir[0] = dir[0];
    viewdir[1] = dir[1];
    viewdir[2] = 3.0 * dir[2];
    vectoangles(viewdir.as_ptr(), result.ideal_viewangles.as_mut_ptr());
    //elemantary action
    EA_Move((*ms).client, origin.as_mut_ptr(), 0.0);
    EA_MoveForward((*ms).client);
    //set movement view flag so the AI can see the view is focussed
    result.flags |= MOVERESULT_MOVEMENTVIEW;
    //save the movement direction
    VectorCopy(dir.as_ptr(), result.movedir.as_mut_ptr());
    //
    result
}

pub(crate) unsafe fn BotTravel_Teleport(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
    moveai: &mut MoveState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //if the bot is being teleported
    if (*ms).moveflags & MFL_TELEPORTED != 0 {
        return result;
    }

    //walk straight to center of the teleporter
    VectorSubtract((*reach).start.as_ptr(), (*ms).origin.as_ptr(), hordir.as_mut_ptr());
    if (*ms).moveflags & MFL_SWIMMING == 0 {
        hordir[2] = 0.0;
    }
    let dist = VectorNormalize(hordir.as_mut_ptr());
    //
    BotCheckBlocked(ms, hordir.as_mut_ptr(), qtrue, &mut result, moveai);

    if dist < 30.0 {
        EA_Move((*ms).client, hordir.as_mut_ptr(), 200.0);
    } else {
        EA_Move((*ms).client, hordir.as_mut_ptr(), 400.0);
    }

    if (*ms).moveflags & MFL_SWIMMING != 0 {
        result.flags |= MOVERESULT_SWIMVIEW;
    }

    VectorCopy(hordir.as_ptr(), result.movedir.as_mut_ptr());
    result
}

pub(crate) unsafe fn BotTravel_Elevator(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
    moveai: &mut MoveState,
) -> bot_moveresult_t {
    let mut dir: vec3_t = [0.0; 3];
    let mut dir1: vec3_t = [0.0; 3];
    let mut dir2: vec3_t = [0.0; 3];
    let mut hordir: vec3_t = [0.0; 3];
    let mut bottomcenter: vec3_t = [0.0; 3];
    let mut result = new_result();

    //if standing on the plat
    if BotOnMover((*ms).origin.as_mut_ptr(), (*ms).entitynum, reach) != 0 {
        //if vertically not too far from the end point
        // abs() of the float difference, through int, as the C
        if (c_ftoi((*ms).origin[2] - (*reach).end[2]).wrapping_abs() as f32) < lv(moveai.sv_maxbarrier) {
            //move to the end point
            VectorSubtract((*reach).end.as_ptr(), (*ms).origin.as_ptr(), hordir.as_mut_ptr());
            hordir[2] = 0.0;
            VectorNormalize(hordir.as_mut_ptr());
            if BotCheckBarrierJump(ms, hordir.as_mut_ptr(), 100.0, moveai) == 0 {
                EA_Move((*ms).client, hordir.as_mut_ptr(), 400.0);
            }
            VectorCopy(hordir.as_ptr(), result.movedir.as_mut_ptr());
        }
        //if not really close to the center of the elevator
        else {
            MoverBottomCenter(reach, bottomcenter.as_mut_ptr());
            VectorSubtract(bottomcenter.as_ptr(), (*ms).origin.as_ptr(), hordir.as_mut_ptr());
            hordir[2] = 0.0;
            let mut dist = VectorNormalize(hordir.as_mut_ptr());
            //
            if dist > 10.0 {
                //move to the center of the plat
                if dist > 100.0 {
                    dist = 100.0;
                }
                let speed = 400.0 - (400.0 - 4.0 * dist);
                //
                EA_Move((*ms).client, hordir.as_mut_ptr(), speed);
                VectorCopy(hordir.as_ptr(), result.movedir.as_mut_ptr());
            }
        }
    } else {
        //if very near the reachability end
        VectorSubtract((*reach).end.as_ptr(), (*ms).origin.as_ptr(), dir.as_mut_ptr());
        let mut dist = VectorLength(dir.as_ptr());
        if dist < 64.0 {
            if dist > 60.0 {
                dist = 60.0;
            }
            let speed = 360.0 - (360.0 - 6.0 * dist);
            //
            if ((*ms).moveflags & MFL_SWIMMING != 0 || BotCheckBarrierJump(ms, dir.as_mut_ptr(), 50.0, moveai) == 0)
                && speed > 5.0
            {
                EA_Move((*ms).client, dir.as_mut_ptr(), speed);
            }
            VectorCopy(dir.as_ptr(), result.movedir.as_mut_ptr());
            //
            if (*ms).moveflags & MFL_SWIMMING != 0 {
                result.flags |= MOVERESULT_SWIMVIEW;
            }
            //stop using this reachability
            (*ms).reachability_time = 0.0;
            return result;
        }
        //get direction and distance to reachability start
        VectorSubtract((*reach).start.as_ptr(), (*ms).origin.as_ptr(), dir1.as_mut_ptr());
        if (*ms).moveflags & MFL_SWIMMING == 0 {
            dir1[2] = 0.0;
        }
        let dist1 = VectorNormalize(dir1.as_mut_ptr());
        //if the elevator isn't down
        if MoverDown(reach) == 0 {
            dist = dist1;
            VectorCopy(dir1.as_ptr(), dir.as_mut_ptr());
            //
            BotCheckBlocked(ms, dir.as_mut_ptr(), qfalse, &mut result, moveai);
            //
            if dist > 60.0 {
                dist = 60.0;
            }
            let speed = 360.0 - (360.0 - 6.0 * dist);
            //
            if (*ms).moveflags & MFL_SWIMMING == 0
                && BotCheckBarrierJump(ms, dir.as_mut_ptr(), 50.0, moveai) == 0
                && speed > 5.0
            {
                EA_Move((*ms).client, dir.as_mut_ptr(), speed);
            }
            VectorCopy(dir.as_ptr(), result.movedir.as_mut_ptr());
            //
            if (*ms).moveflags & MFL_SWIMMING != 0 {
                result.flags |= MOVERESULT_SWIMVIEW;
            }
            //this isn't a failure... just wait till the elevator comes down
            result.type_ = RESULTTYPE_ELEVATORUP;
            result.flags |= MOVERESULT_WAITING;
            return result;
        }
        //get direction and distance to elevator bottom center
        MoverBottomCenter(reach, bottomcenter.as_mut_ptr());
        VectorSubtract(bottomcenter.as_ptr(), (*ms).origin.as_ptr(), dir2.as_mut_ptr());
        if (*ms).moveflags & MFL_SWIMMING == 0 {
            dir2[2] = 0.0;
        }
        let dist2 = VectorNormalize(dir2.as_mut_ptr());
        //if very close to the reachability start or
        //closer to the elevator center or
        //between reachability start and elevator center
        if dist1 < 20.0 || dist2 < dist1 || DotProduct(dir1.as_ptr(), dir2.as_ptr()) < 0.0 {
            dist = dist2;
            VectorCopy(dir2.as_ptr(), dir.as_mut_ptr());
        } else {
            //closer to the reachability start
            dist = dist1;
            VectorCopy(dir1.as_ptr(), dir.as_mut_ptr());
        }
        //
        BotCheckBlocked(ms, dir.as_mut_ptr(), qfalse, &mut result, moveai);
        //
        if dist > 60.0 {
            dist = 60.0;
        }
        let speed = 400.0 - (400.0 - 6.0 * dist);
        //
        if (*ms).moveflags & MFL_SWIMMING == 0 && BotCheckBarrierJump(ms, dir.as_mut_ptr(), 50.0, moveai) == 0 {
            EA_Move((*ms).client, dir.as_mut_ptr(), speed);
        }
        VectorCopy(dir.as_ptr(), result.movedir.as_mut_ptr());
        //
        if (*ms).moveflags & MFL_SWIMMING != 0 {
            result.flags |= MOVERESULT_SWIMVIEW;
        }
    }
    result
}

pub(crate) unsafe fn BotFinishTravel_Elevator(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
) -> bot_moveresult_t {
    let mut bottomcenter: vec3_t = [0.0; 3];
    let mut bottomdir: vec3_t = [0.0; 3];
    let mut topdir: vec3_t = [0.0; 3];
    let result = new_result();

    //
    MoverBottomCenter(reach, bottomcenter.as_mut_ptr());
    VectorSubtract(bottomcenter.as_ptr(), (*ms).origin.as_ptr(), bottomdir.as_mut_ptr());
    //
    VectorSubtract((*reach).end.as_ptr(), (*ms).origin.as_ptr(), topdir.as_mut_ptr());
    //
    if (bottomdir[2] as f64).abs() < (topdir[2] as f64).abs() {
        VectorNormalize(bottomdir.as_mut_ptr());
        EA_Move((*ms).client, bottomdir.as_mut_ptr(), 300.0);
    } else {
        VectorNormalize(topdir.as_mut_ptr());
        EA_Move((*ms).client, topdir.as_mut_ptr(), 300.0);
    }
    result
}

pub(crate) unsafe fn BotFuncBobStartEnd(
    reach: *mut aas_reachability_t,
    start: *mut f32,
    end: *mut f32,
    origin: *mut f32,
) {
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut mid: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0, 0.0, 0.0];

    let modelnum = (*reach).facenum & 0x0000FFFF;
    if AAS_OriginOfMoverWithModelNum(modelnum, origin) == 0 {
        bprint!(PRT_MESSAGE, "BotFuncBobStartEnd: no entity with model %d\n", modelnum);
        VectorSet(start, 0.0, 0.0, 0.0);
        VectorSet(end, 0.0, 0.0, 0.0);
        return;
    }
    AAS_BSPModelMinsMaxsOrigin(modelnum, angles.as_mut_ptr(), mins.as_mut_ptr(), maxs.as_mut_ptr(), null_mut());
    VectorAdd(mins.as_ptr(), maxs.as_ptr(), mid.as_mut_ptr());
    VectorScale_d(mid.as_ptr(), 0.5, mid.as_mut_ptr());
    VectorCopy(mid.as_ptr(), start);
    VectorCopy(mid.as_ptr(), end);
    let spawnflags = (*reach).facenum >> 16;
    let mut num0 = (*reach).edgenum >> 16;
    if num0 > 0x00007FFF {
        num0 = (num0 as u32 | 0xFFFF0000) as c_int;
    }
    let mut num1 = (*reach).edgenum & 0x0000FFFF;
    if num1 > 0x00007FFF {
        num1 = (num1 as u32 | 0xFFFF0000) as c_int;
    }
    if spawnflags & 1 != 0 {
        *start = num0 as f32;
        *end = num1 as f32;
        //
        *origin += mid[0];
        *origin.add(1) = mid[1];
        *origin.add(2) = mid[2];
    } else if spawnflags & 2 != 0 {
        *start.add(1) = num0 as f32;
        *end.add(1) = num1 as f32;
        //
        *origin = mid[0];
        *origin.add(1) += mid[1];
        *origin.add(2) = mid[2];
    } else {
        *start.add(2) = num0 as f32;
        *end.add(2) = num1 as f32;
        //
        *origin = mid[0];
        *origin.add(1) = mid[1];
        *origin.add(2) += mid[2];
    }
}

pub(crate) unsafe fn BotTravel_FuncBobbing(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
    moveai: &mut MoveState,
) -> bot_moveresult_t {
    let mut dir: vec3_t = [0.0; 3];
    let mut dir1: vec3_t = [0.0; 3];
    let mut dir2: vec3_t = [0.0; 3];
    let mut hordir: vec3_t = [0.0; 3];
    let mut bottomcenter: vec3_t = [0.0; 3];
    let mut bob_start: vec3_t = [0.0; 3];
    let mut bob_end: vec3_t = [0.0; 3];
    let mut bob_origin: vec3_t = [0.0; 3];
    let mut result = new_result();

    //
    BotFuncBobStartEnd(reach, bob_start.as_mut_ptr(), bob_end.as_mut_ptr(), bob_origin.as_mut_ptr());
    //if standing ontop of the func_bobbing
    if BotOnMover((*ms).origin.as_mut_ptr(), (*ms).entitynum, reach) != 0 {
        //if near end point of reachability
        VectorSubtract(bob_origin.as_ptr(), bob_end.as_ptr(), dir.as_mut_ptr());
        if VectorLength(dir.as_ptr()) < 24.0 {
            //move to the end point
            VectorSubtract((*reach).end.as_ptr(), (*ms).origin.as_ptr(), hordir.as_mut_ptr());
            hordir[2] = 0.0;
            VectorNormalize(hordir.as_mut_ptr());
            if BotCheckBarrierJump(ms, hordir.as_mut_ptr(), 100.0, moveai) == 0 {
                EA_Move((*ms).client, hordir.as_mut_ptr(), 400.0);
            }
            VectorCopy(hordir.as_ptr(), result.movedir.as_mut_ptr());
        }
        //if not really close to the center of the elevator
        else {
            MoverBottomCenter(reach, bottomcenter.as_mut_ptr());
            VectorSubtract(bottomcenter.as_ptr(), (*ms).origin.as_ptr(), hordir.as_mut_ptr());
            hordir[2] = 0.0;
            let mut dist = VectorNormalize(hordir.as_mut_ptr());
            //
            if dist > 10.0 {
                //move to the center of the plat
                if dist > 100.0 {
                    dist = 100.0;
                }
                let speed = 400.0 - (400.0 - 4.0 * dist);
                //
                EA_Move((*ms).client, hordir.as_mut_ptr(), speed);
                VectorCopy(hordir.as_ptr(), result.movedir.as_mut_ptr());
            }
        }
    } else {
        //if very near the reachability end
        VectorSubtract((*reach).end.as_ptr(), (*ms).origin.as_ptr(), dir.as_mut_ptr());
        let mut dist = VectorLength(dir.as_ptr());
        if dist < 64.0 {
            if dist > 60.0 {
                dist = 60.0;
            }
            let speed = 360.0 - (360.0 - 6.0 * dist);
            //if swimming or no barrier jump
            if ((*ms).moveflags & MFL_SWIMMING != 0 || BotCheckBarrierJump(ms, dir.as_mut_ptr(), 50.0, moveai) == 0)
                && speed > 5.0
            {
                EA_Move((*ms).client, dir.as_mut_ptr(), speed);
            }
            VectorCopy(dir.as_ptr(), result.movedir.as_mut_ptr());
            //
            if (*ms).moveflags & MFL_SWIMMING != 0 {
                result.flags |= MOVERESULT_SWIMVIEW;
            }
            //stop using this reachability
            (*ms).reachability_time = 0.0;
            return result;
        }
        //get direction and distance to reachability start
        VectorSubtract((*reach).start.as_ptr(), (*ms).origin.as_ptr(), dir1.as_mut_ptr());
        if (*ms).moveflags & MFL_SWIMMING == 0 {
            dir1[2] = 0.0;
        }
        let dist1 = VectorNormalize(dir1.as_mut_ptr());
        //if func_bobbing is Not it's start position
        VectorSubtract(bob_origin.as_ptr(), bob_start.as_ptr(), dir.as_mut_ptr());
        if VectorLength(dir.as_ptr()) > 16.0 {
            dist = dist1;
            VectorCopy(dir1.as_ptr(), dir.as_mut_ptr());
            //
            BotCheckBlocked(ms, dir.as_mut_ptr(), qfalse, &mut result, moveai);
            //
            if dist > 60.0 {
                dist = 60.0;
            }
            let speed = 360.0 - (360.0 - 6.0 * dist);
            //
            if (*ms).moveflags & MFL_SWIMMING == 0
                && BotCheckBarrierJump(ms, dir.as_mut_ptr(), 50.0, moveai) == 0
                && speed > 5.0
            {
                EA_Move((*ms).client, dir.as_mut_ptr(), speed);
            }
            VectorCopy(dir.as_ptr(), result.movedir.as_mut_ptr());
            //
            if (*ms).moveflags & MFL_SWIMMING != 0 {
                result.flags |= MOVERESULT_SWIMVIEW;
            }
            //this isn't a failure... just wait till the func_bobbing arrives
            result.type_ = RESULTTYPE_WAITFORFUNCBOBBING;
            result.flags |= MOVERESULT_WAITING;
            return result;
        }
        //get direction and distance to func_bob bottom center
        MoverBottomCenter(reach, bottomcenter.as_mut_ptr());
        VectorSubtract(bottomcenter.as_ptr(), (*ms).origin.as_ptr(), dir2.as_mut_ptr());
        if (*ms).moveflags & MFL_SWIMMING == 0 {
            dir2[2] = 0.0;
        }
        let dist2 = VectorNormalize(dir2.as_mut_ptr());
        //if very close to the reachability start or
        //closer to the elevator center or
        //between reachability start and func_bobbing center
        if dist1 < 20.0 || dist2 < dist1 || DotProduct(dir1.as_ptr(), dir2.as_ptr()) < 0.0 {
            dist = dist2;
            VectorCopy(dir2.as_ptr(), dir.as_mut_ptr());
        } else {
            //closer to the reachability start
            dist = dist1;
            VectorCopy(dir1.as_ptr(), dir.as_mut_ptr());
        }
        //
        BotCheckBlocked(ms, dir.as_mut_ptr(), qfalse, &mut result, moveai);
        //
        if dist > 60.0 {
            dist = 60.0;
        }
        let speed = 400.0 - (400.0 - 6.0 * dist);
        //
        if (*ms).moveflags & MFL_SWIMMING == 0 && BotCheckBarrierJump(ms, dir.as_mut_ptr(), 50.0, moveai) == 0 {
            EA_Move((*ms).client, dir.as_mut_ptr(), speed);
        }
        VectorCopy(dir.as_ptr(), result.movedir.as_mut_ptr());
        //
        if (*ms).moveflags & MFL_SWIMMING != 0 {
            result.flags |= MOVERESULT_SWIMVIEW;
        }
    }
    result
}

pub(crate) unsafe fn BotFinishTravel_FuncBobbing(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
) -> bot_moveresult_t {
    let mut bob_origin: vec3_t = [0.0; 3];
    let mut bob_start: vec3_t = [0.0; 3];
    let mut bob_end: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut hordir: vec3_t = [0.0; 3];
    let mut bottomcenter: vec3_t = [0.0; 3];
    let mut result = new_result();

    //
    BotFuncBobStartEnd(reach, bob_start.as_mut_ptr(), bob_end.as_mut_ptr(), bob_origin.as_mut_ptr());
    //
    VectorSubtract(bob_origin.as_ptr(), bob_end.as_ptr(), dir.as_mut_ptr());
    let mut dist = VectorLength(dir.as_ptr());
    //if the func_bobbing is near the end
    if dist < 16.0 {
        VectorSubtract((*reach).end.as_ptr(), (*ms).origin.as_ptr(), hordir.as_mut_ptr());
        if (*ms).moveflags & MFL_SWIMMING == 0 {
            hordir[2] = 0.0;
        }
        dist = VectorNormalize(hordir.as_mut_ptr());
        //
        if dist > 60.0 {
            dist = 60.0;
        }
        let speed = 360.0 - (360.0 - 6.0 * dist);
        //
        // `dir`, the bobber's offset, as the C (see the module doc)
        if speed > 5.0 {
            EA_Move((*ms).client, dir.as_mut_ptr(), speed);
        }
        VectorCopy(dir.as_ptr(), result.movedir.as_mut_ptr());
        //
        if (*ms).moveflags & MFL_SWIMMING != 0 {
            result.flags |= MOVERESULT_SWIMVIEW;
        }
    } else {
        MoverBottomCenter(reach, bottomcenter.as_mut_ptr());
        VectorSubtract(bottomcenter.as_ptr(), (*ms).origin.as_ptr(), hordir.as_mut_ptr());
        if (*ms).moveflags & MFL_SWIMMING == 0 {
            hordir[2] = 0.0;
        }
        dist = VectorNormalize(hordir.as_mut_ptr());
        //
        if dist > 5.0 {
            //move to the center of the plat
            if dist > 100.0 {
                dist = 100.0;
            }
            let speed = 400.0 - (400.0 - 4.0 * dist);
            //
            EA_Move((*ms).client, hordir.as_mut_ptr(), speed);
            VectorCopy(hordir.as_ptr(), result.movedir.as_mut_ptr());
        }
    }
    result
}

// 0  no valid grapple hook visible
// 1  the grapple hook is still flying
// 2  the grapple hooked into a wall
pub(crate) unsafe fn GrappleState(
    ms: *mut bot_movestate_t,
    _reach: *mut aas_reachability_t,
    moveai: &mut MoveState,
) -> c_int {
    let mut entinfo: aas_entityinfo_t = zeroed();

    //if the grapple hook is pulling
    if (*ms).moveflags & MFL_GRAPPLEPULL != 0 {
        return 2;
    }
    //check for a visible grapple missile entity
    //or visible grapple entity
    let mut i = AAS_NextEntity(0);
    while i != 0 {
        if AAS_EntityType(i) == c_ftoi(lv(moveai.entitytypemissile)) {
            AAS_EntityInfo(i, &mut entinfo);
            if entinfo.weapon == c_ftoi(lv(moveai.weapindex_grapple)) {
                return 1;
            }
        }
        i = AAS_NextEntity(i);
    }
    //no valid grapple at all
    0
}

pub(crate) unsafe fn BotResetGrapple(ms: *mut bot_movestate_t, moveai: &mut MoveState) {
    let mut reach: aas_reachability_t = zeroed();

    AAS_ReachabilityFromNum((*ms).lastreachnum, &mut reach);
    //if not using the grapple hook reachability anymore
    if (reach.traveltype & TRAVELTYPE_MASK) != TRAVEL_GRAPPLEHOOK
        && ((*ms).moveflags & MFL_ACTIVEGRAPPLE != 0 || (*ms).grapplevisible_time != 0.0)
    {
        if lv(moveai.offhandgrapple) != 0.0 {
            EA_Command((*ms).client, (*moveai.cmd_grappleoff).string);
        }
        (*ms).moveflags &= !MFL_ACTIVEGRAPPLE;
        (*ms).grapplevisible_time = 0.0;
    }
}

pub(crate) unsafe fn BotTravel_Grapple(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
    moveai: &mut MoveState,
) -> bot_moveresult_t {
    let mut dir: vec3_t = [0.0; 3];
    let mut viewdir: vec3_t = [0.0; 3];
    let mut org: vec3_t = [0.0; 3];
    let mut result = new_result();

    //
    if (*ms).moveflags & MFL_GRAPPLERESET != 0 {
        if lv(moveai.offhandgrapple) != 0.0 {
            EA_Command((*ms).client, (*moveai.cmd_grappleoff).string);
        }
        (*ms).moveflags &= !MFL_ACTIVEGRAPPLE;
        return result;
    }
    //
    if c_ftoi(lv(moveai.offhandgrapple)) == 0 {
        result.weapon = c_ftoi(lv(moveai.weapindex_grapple));
        result.flags |= MOVERESULT_MOVEMENTWEAPON;
    }
    //
    if (*ms).moveflags & MFL_ACTIVEGRAPPLE != 0 {
        //
        let state = GrappleState(ms, reach, moveai);
        //
        VectorSubtract((*reach).end.as_ptr(), (*ms).origin.as_ptr(), dir.as_mut_ptr());
        dir[2] = 0.0;
        let dist = VectorLength(dir.as_ptr());
        //if very close to the grapple end or the grappled is hooked and
        //the bot doesn't get any closer
        if state != 0 && dist < 48.0 {
            if (*ms).lastgrappledist - dist < 1.0 {
                if lv(moveai.offhandgrapple) != 0.0 {
                    EA_Command((*ms).client, (*moveai.cmd_grappleoff).string);
                }
                (*ms).moveflags &= !MFL_ACTIVEGRAPPLE;
                (*ms).moveflags |= MFL_GRAPPLERESET;
                (*ms).reachability_time = 0.0; //end the reachability
                return result;
            }
        }
        //if no valid grapple at all, or the grapple hooked and the bot
        //isn't moving anymore
        else if state == 0 || (state == 2 && dist > (*ms).lastgrappledist - 2.0) {
            if ((*ms).grapplevisible_time as f64) < AAS_Time() as f64 - 0.4 {
                if lv(moveai.offhandgrapple) != 0.0 {
                    EA_Command((*ms).client, (*moveai.cmd_grappleoff).string);
                }
                (*ms).moveflags &= !MFL_ACTIVEGRAPPLE;
                (*ms).moveflags |= MFL_GRAPPLERESET;
                (*ms).reachability_time = 0.0; //end the reachability
                return result;
            }
        } else {
            (*ms).grapplevisible_time = AAS_Time();
        }
        //
        if c_ftoi(lv(moveai.offhandgrapple)) == 0 {
            EA_Attack((*ms).client);
        }
        //remember the current grapple distance
        (*ms).lastgrappledist = dist;
    } else {
        //
        (*ms).grapplevisible_time = AAS_Time();
        //
        VectorSubtract((*reach).start.as_ptr(), (*ms).origin.as_ptr(), dir.as_mut_ptr());
        if (*ms).moveflags & MFL_SWIMMING == 0 {
            dir[2] = 0.0;
        }
        VectorAdd((*ms).origin.as_ptr(), (*ms).viewoffset.as_ptr(), org.as_mut_ptr());
        VectorSubtract((*reach).end.as_ptr(), org.as_ptr(), viewdir.as_mut_ptr());
        //
        let dist = VectorNormalize(dir.as_mut_ptr());
        vectoangles(viewdir.as_ptr(), result.ideal_viewangles.as_mut_ptr());
        result.flags |= MOVERESULT_MOVEMENTVIEW;
        //
        if dist < 5.0
            && (AngleDiff(result.ideal_viewangles[0], (*ms).viewangles[0]) as f64).abs() < 2.0
            && (AngleDiff(result.ideal_viewangles[1], (*ms).viewangles[1]) as f64).abs() < 2.0
        {
            //check if the grapple missile path is clear
            VectorAdd((*ms).origin.as_ptr(), (*ms).viewoffset.as_ptr(), org.as_mut_ptr());
            let trace = AAS_Trace(
                org.as_mut_ptr(),
                null_mut(),
                null_mut(),
                (*reach).end.as_mut_ptr(),
                (*ms).entitynum,
                CONTENTS_SOLID,
            );
            VectorSubtract((*reach).end.as_ptr(), trace.endpos.as_ptr(), dir.as_mut_ptr());
            if VectorLength(dir.as_ptr()) > 16.0 {
                result.failure = qtrue;
                return result;
            }
            //activate the grapple
            if lv(moveai.offhandgrapple) != 0.0 {
                EA_Command((*ms).client, (*moveai.cmd_grappleon).string);
            } else {
                EA_Attack((*ms).client);
            }
            (*ms).moveflags |= MFL_ACTIVEGRAPPLE;
            (*ms).lastgrappledist = 999999.0;
        } else {
            let speed = if dist < 70.0 { 300.0 - (300.0 - 4.0 * dist) } else { 400.0 };
            //
            BotCheckBlocked(ms, dir.as_mut_ptr(), qtrue, &mut result, moveai);
            //elemantary action move in direction
            EA_Move((*ms).client, dir.as_mut_ptr(), speed);
            VectorCopy(dir.as_ptr(), result.movedir.as_mut_ptr());
        }
        //if in another area before actually grappling
        let areanum = AAS_PointAreaNum((*ms).origin.as_mut_ptr());
        if areanum != 0 && areanum != (*ms).reachareanum {
            (*ms).reachability_time = 0.0;
        }
    }
    result
}

/// BotTravel_RocketJump and BotTravel_BFGJump, the same but for the
/// weapon and for the rocket jump's view angles set before the test.
unsafe fn weapon_jump(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
    weapindex: *mut libvar_t,
    rocket: bool,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //
    hordir[0] = (*reach).start[0] - (*ms).origin[0];
    hordir[1] = (*reach).start[1] - (*ms).origin[1];
    hordir[2] = 0.0;
    //
    let mut dist = VectorNormalize(hordir.as_mut_ptr());
    if rocket {
        //look in the movement direction
        vectoangles(hordir.as_ptr(), result.ideal_viewangles.as_mut_ptr());
        //look straight down
        result.ideal_viewangles[PITCH] = 90.0;
    }
    //
    if dist < 5.0
        && (AngleDiff(result.ideal_viewangles[0], (*ms).viewangles[0]) as f64).abs() < 5.0
        && (AngleDiff(result.ideal_viewangles[1], (*ms).viewangles[1]) as f64).abs() < 5.0
    {
        hordir[0] = (*reach).end[0] - (*ms).origin[0];
        hordir[1] = (*reach).end[1] - (*ms).origin[1];
        hordir[2] = 0.0;
        VectorNormalize(hordir.as_mut_ptr());
        //elemantary action jump
        EA_Jump((*ms).client);
        EA_Attack((*ms).client);
        EA_Move((*ms).client, hordir.as_mut_ptr(), 800.0);
        //
        (*ms).jumpreach = (*ms).lastreachnum;
    } else {
        if dist > 80.0 {
            dist = 80.0;
        }
        let speed = 400.0 - (400.0 - 5.0 * dist);
        EA_Move((*ms).client, hordir.as_mut_ptr(), speed);
    }
    //look in the movement direction
    vectoangles(hordir.as_ptr(), result.ideal_viewangles.as_mut_ptr());
    //look straight down
    result.ideal_viewangles[PITCH] = 90.0;
    //set the view angles directly
    EA_View((*ms).client, result.ideal_viewangles.as_mut_ptr());
    //view is important for the movment
    result.flags |= MOVERESULT_MOVEMENTVIEWSET;
    //select the rocket launcher
    EA_SelectWeapon((*ms).client, c_ftoi(lv(weapindex)));
    //weapon is used for movement
    result.weapon = c_ftoi(lv(weapindex));
    result.flags |= MOVERESULT_MOVEMENTWEAPON;
    //
    VectorCopy(hordir.as_ptr(), result.movedir.as_mut_ptr());
    //
    result
}

pub(crate) unsafe fn BotTravel_RocketJump(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
    moveai: &mut MoveState,
) -> bot_moveresult_t {
    weapon_jump(ms, reach, moveai.weapindex_rocketlauncher, true)
}

/// Tests the view angles before setting them (zero, see the module doc).
pub(crate) unsafe fn BotTravel_BFGJump(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
    moveai: &mut MoveState,
) -> bot_moveresult_t {
    weapon_jump(ms, reach, moveai.weapindex_bfg10k, false)
}

pub(crate) unsafe fn BotFinishTravel_WeaponJump(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
    moveai: &mut MoveState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut speed: f32 = 0.0;
    let mut result = new_result();

    //if not jumped yet
    if (*ms).jumpreach == 0 {
        return result;
    }
    //
    if BotAirControl(
        (*ms).origin.as_mut_ptr(),
        (*ms).velocity.as_mut_ptr(),
        (*reach).end.as_mut_ptr(),
        hordir.as_mut_ptr(),
        &mut speed,
        moveai,
    ) == 0
    {
        //go straight to the reachability end
        VectorSubtract((*reach).end.as_ptr(), (*ms).origin.as_ptr(), hordir.as_mut_ptr());
        hordir[2] = 0.0;
        VectorNormalize(hordir.as_mut_ptr());
        speed = 400.0;
    }
    //
    EA_Move((*ms).client, hordir.as_mut_ptr(), speed);
    VectorCopy(hordir.as_ptr(), result.movedir.as_mut_ptr());
    //
    result
}

pub(crate) unsafe fn BotTravel_JumpPad(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
    moveai: &mut MoveState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //first walk straight to the reachability start
    hordir[0] = (*reach).start[0] - (*ms).origin[0];
    hordir[1] = (*reach).start[1] - (*ms).origin[1];
    hordir[2] = 0.0;
    VectorNormalize(hordir.as_mut_ptr());
    //
    BotCheckBlocked(ms, hordir.as_mut_ptr(), qtrue, &mut result, moveai);
    let speed: f32 = 400.0;
    //elemantary action move in direction
    EA_Move((*ms).client, hordir.as_mut_ptr(), speed);
    VectorCopy(hordir.as_ptr(), result.movedir.as_mut_ptr());
    //
    result
}

pub(crate) unsafe fn BotFinishTravel_JumpPad(
    ms: *mut bot_movestate_t,
    reach: *mut aas_reachability_t,
    moveai: &mut MoveState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut speed: f32 = 0.0;
    let mut result = new_result();

    if BotAirControl(
        (*ms).origin.as_mut_ptr(),
        (*ms).velocity.as_mut_ptr(),
        (*reach).end.as_mut_ptr(),
        hordir.as_mut_ptr(),
        &mut speed,
        moveai,
    ) == 0
    {
        hordir[0] = (*reach).end[0] - (*ms).origin[0];
        hordir[1] = (*reach).end[1] - (*ms).origin[1];
        hordir[2] = 0.0;
        VectorNormalize(hordir.as_mut_ptr());
        speed = 400.0;
    }
    BotCheckBlocked(ms, hordir.as_mut_ptr(), qtrue, &mut result, moveai);
    //elemantary action move in direction
    EA_Move((*ms).client, hordir.as_mut_ptr(), speed);
    VectorCopy(hordir.as_ptr(), result.movedir.as_mut_ptr());
    //
    result
}

// time before the reachability times out
pub(crate) unsafe fn BotReachabilityTime(reach: *mut aas_reachability_t) -> c_int {
    match (*reach).traveltype & TRAVELTYPE_MASK {
        TRAVEL_WALK => 5,
        TRAVEL_CROUCH => 5,
        TRAVEL_BARRIERJUMP => 5,
        TRAVEL_LADDER => 6,
        TRAVEL_WALKOFFLEDGE => 5,
        TRAVEL_JUMP => 5,
        TRAVEL_SWIM => 5,
        TRAVEL_WATERJUMP => 5,
        TRAVEL_TELEPORT => 5,
        TRAVEL_ELEVATOR => 10,
        TRAVEL_GRAPPLEHOOK => 8,
        TRAVEL_ROCKETJUMP => 6,
        TRAVEL_BFGJUMP => 6,
        TRAVEL_JUMPPAD => 10,
        TRAVEL_FUNCBOB => 10,
        _ => {
            bprint!(PRT_ERROR, "travel type %d not implemented yet\n", (*reach).traveltype);
            8
        }
    }
}

pub(crate) unsafe fn BotMoveInGoalArea(
    ms: *mut bot_movestate_t,
    goal: *mut bot_goal_t,
    moveai: &mut MoveState,
) -> bot_moveresult_t {
    let mut dir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //walk straight to the goal origin
    dir[0] = (*goal).origin[0] - (*ms).origin[0];
    dir[1] = (*goal).origin[1] - (*ms).origin[1];
    if (*ms).moveflags & MFL_SWIMMING != 0 {
        dir[2] = (*goal).origin[2] - (*ms).origin[2];
        result.traveltype = TRAVEL_SWIM;
    } else {
        dir[2] = 0.0;
        result.traveltype = TRAVEL_WALK;
    }
    //
    let mut dist = VectorNormalize(dir.as_mut_ptr());
    if dist > 100.0 {
        dist = 100.0;
    }
    let mut speed = 400.0 - (400.0 - 4.0 * dist);
    if speed < 10.0 {
        speed = 0.0;
    }
    //
    BotCheckBlocked(ms, dir.as_mut_ptr(), qtrue, &mut result, moveai);
    //elemantary action move in direction
    EA_Move((*ms).client, dir.as_mut_ptr(), speed);
    VectorCopy(dir.as_ptr(), result.movedir.as_mut_ptr());
    //
    if (*ms).moveflags & MFL_SWIMMING != 0 {
        vectoangles(dir.as_ptr(), result.ideal_viewangles.as_mut_ptr());
        result.flags |= MOVERESULT_SWIMVIEW;
    }
    //
    (*ms).lastreachnum = 0;
    (*ms).lastareanum = 0;
    (*ms).lastgoalareanum = (*goal).areanum;
    VectorCopy((*ms).origin.as_ptr(), (*ms).lastorigin.as_mut_ptr());
    //
    result
}

pub(crate) unsafe fn bot_move_to_goal(
    result: *mut bot_moveresult_t,
    movestate: c_int,
    goal: *mut bot_goal_t,
    travelflags: c_int,
    moveai: &mut MoveState,
) {
    let mut reach: aas_reachability_t = zeroed();
    let mut lastreach: aas_reachability_t = zeroed();

    BotClearMoveResult(result);
    //
    let ms = BotMoveStateFromHandle(movestate, moveai);
    if ms.is_null() {
        return;
    }
    //reset the grapple before testing if the bot has a valid goal
    //because the bot could loose all it's goals when stuck to a wall
    BotResetGrapple(ms, moveai);
    //
    if goal.is_null() {
        (*result).failure = qtrue;
        return;
    }
    //remove some of the move flags
    (*ms).moveflags &= !(MFL_SWIMMING | MFL_AGAINSTLADDER);
    //set some of the move flags
    //NOTE: the MFL_ONGROUND flag is also set in the higher AI
    if AAS_OnGround((*ms).origin.as_mut_ptr(), (*ms).presencetype, (*ms).entitynum) != 0 {
        (*ms).moveflags |= MFL_ONGROUND;
    }
    //
    if (*ms).moveflags & MFL_ONGROUND != 0 {
        let ent = BotOnTopOfEntity(ms);

        if ent != -1 {
            let modelnum = AAS_EntityModelindex(ent);
            if modelnum >= 0 && modelnum < MAX_MODELS as c_int {
                let modeltype = moveai.modeltypes[modelnum as usize];

                if modeltype == MODELTYPE_FUNC_PLAT {
                    AAS_ReachabilityFromNum((*ms).lastreachnum, &mut reach);
                    //if the bot is Not using the elevator
                    if (reach.traveltype & TRAVELTYPE_MASK) != TRAVEL_ELEVATOR ||
                        //NOTE: the face number is the plat model number
                        (reach.facenum & 0x0000FFFF) != modelnum
                    {
                        let reachnum = AAS_NextModelReachability(0, modelnum);
                        if reachnum != 0 {
                            AAS_ReachabilityFromNum(reachnum, &mut reach);
                            (*ms).lastreachnum = reachnum;
                            (*ms).reachability_time = AAS_Time() + BotReachabilityTime(&mut reach) as f32;
                        } else {
                            if bot_developer() != 0 {
                                bprint!(PRT_MESSAGE, "client %d: on func_plat without reachability\n", (*ms).client);
                            }
                            (*result).blocked = qtrue;
                            (*result).blockentity = ent;
                            (*result).flags |= MOVERESULT_ONTOPOFOBSTACLE;
                            return;
                        }
                    }
                    (*result).flags |= MOVERESULT_ONTOPOF_ELEVATOR;
                } else if modeltype == MODELTYPE_FUNC_BOB {
                    AAS_ReachabilityFromNum((*ms).lastreachnum, &mut reach);
                    //if the bot is Not using the func bobbing
                    if (reach.traveltype & TRAVELTYPE_MASK) != TRAVEL_FUNCBOB ||
                        //NOTE: the face number is the func_bobbing model number
                        (reach.facenum & 0x0000FFFF) != modelnum
                    {
                        let reachnum = AAS_NextModelReachability(0, modelnum);
                        if reachnum != 0 {
                            AAS_ReachabilityFromNum(reachnum, &mut reach);
                            (*ms).lastreachnum = reachnum;
                            (*ms).reachability_time = AAS_Time() + BotReachabilityTime(&mut reach) as f32;
                        } else {
                            if bot_developer() != 0 {
                                bprint!(PRT_MESSAGE, "client %d: on func_bobbing without reachability\n", (*ms).client);
                            }
                            (*result).blocked = qtrue;
                            (*result).blockentity = ent;
                            (*result).flags |= MOVERESULT_ONTOPOFOBSTACLE;
                            return;
                        }
                    }
                    (*result).flags |= MOVERESULT_ONTOPOF_FUNCBOB;
                } else if modeltype == MODELTYPE_FUNC_STATIC || modeltype == MODELTYPE_FUNC_DOOR {
                    // check if ontop of a door bridge ?
                    (*ms).areanum = BotFuzzyPointReachabilityArea((*ms).origin.as_mut_ptr());
                    // if not in a reachability area
                    if AAS_AreaReachability((*ms).areanum) == 0 {
                        (*result).blocked = qtrue;
                        (*result).blockentity = ent;
                        (*result).flags |= MOVERESULT_ONTOPOFOBSTACLE;
                        return;
                    }
                } else {
                    (*result).blocked = qtrue;
                    (*result).blockentity = ent;
                    (*result).flags |= MOVERESULT_ONTOPOFOBSTACLE;
                    return;
                }
            }
        }
    }
    //if swimming
    if AAS_Swimming((*ms).origin.as_mut_ptr()) != 0 {
        (*ms).moveflags |= MFL_SWIMMING;
    }
    //if against a ladder
    if AAS_AgainstLadder((*ms).origin.as_mut_ptr()) != 0 {
        (*ms).moveflags |= MFL_AGAINSTLADDER;
    }
    //if the bot is on the ground, swimming or against a ladder
    if (*ms).moveflags & (MFL_ONGROUND | MFL_SWIMMING | MFL_AGAINSTLADDER) != 0 {
        //
        AAS_ReachabilityFromNum((*ms).lastreachnum, &mut lastreach);
        //reachability area the bot is in
        (*ms).areanum = BotFuzzyPointReachabilityArea((*ms).origin.as_mut_ptr());
        //
        if (*ms).areanum == 0 {
            (*result).failure = qtrue;
            (*result).blocked = qtrue;
            (*result).blockentity = 0;
            (*result).type_ = RESULTTYPE_INSOLIDAREA;
            return;
        }
        //if the bot is in the goal area
        if (*ms).areanum == (*goal).areanum {
            *result = BotMoveInGoalArea(ms, goal, moveai);
            return;
        }
        //assume we can use the reachability from the last frame
        let mut reachnum = (*ms).lastreachnum;
        //if there is a last reachability
        if reachnum != 0 {
            AAS_ReachabilityFromNum(reachnum, &mut reach);
            //check if the reachability is still valid
            if AAS_TravelFlagForType(reach.traveltype) & travelflags == 0 {
                reachnum = 0;
            }
            //special grapple hook case
            else if (reach.traveltype & TRAVELTYPE_MASK) == TRAVEL_GRAPPLEHOOK {
                if (*ms).reachability_time < AAS_Time() || (*ms).moveflags & MFL_GRAPPLERESET != 0 {
                    reachnum = 0;
                }
            }
            //special elevator case
            else if (reach.traveltype & TRAVELTYPE_MASK) == TRAVEL_ELEVATOR
                || (reach.traveltype & TRAVELTYPE_MASK) == TRAVEL_FUNCBOB
            {
                // the same flag twice, as the C (see the module doc)
                if (*result).flags & MOVERESULT_ONTOPOF_FUNCBOB != 0
                    || (*result).flags & MOVERESULT_ONTOPOF_FUNCBOB != 0
                {
                    (*ms).reachability_time = AAS_Time() + 5.0;
                }
                //if the bot was going for an elevator and reached the reachability area
                if (*ms).areanum == reach.areanum || (*ms).reachability_time < AAS_Time() {
                    reachnum = 0;
                }
            } else {
                //if the goal area changed or the reachability timed out
                //or the area changed
                if (*ms).lastgoalareanum != (*goal).areanum
                    || (*ms).reachability_time < AAS_Time()
                    || (*ms).lastareanum != (*ms).areanum
                {
                    reachnum = 0;
                }
            }
        }
        let mut resultflags: c_int = 0;
        //if the bot needs a new reachability
        if reachnum == 0 {
            //if the area has no reachability links (only reported with DEBUG)
            AAS_AreaReachability((*ms).areanum);
            //get a new reachability leading towards the goal
            reachnum = BotGetReachabilityToGoal(
                (*ms).origin.as_mut_ptr(),
                (*ms).areanum,
                (*ms).lastgoalareanum,
                (*ms).lastareanum,
                (*ms).avoidreach.as_mut_ptr(),
                (*ms).avoidreachtimes.as_mut_ptr(),
                (*ms).avoidreachtries.as_mut_ptr(),
                goal,
                travelflags,
                travelflags,
                (*ms).avoidspots.as_mut_ptr(),
                (*ms).numavoidspots,
                &mut resultflags,
            );
            //the area number the reachability starts in
            (*ms).reachareanum = (*ms).areanum;
            //reset some state variables
            (*ms).jumpreach = 0; //for TRAVEL_JUMP
            (*ms).moveflags &= !MFL_GRAPPLERESET; //for TRAVEL_GRAPPLEHOOK
                                                  //if there is a reachability to the goal
            if reachnum != 0 {
                AAS_ReachabilityFromNum(reachnum, &mut reach);
                //set a timeout for this reachability
                (*ms).reachability_time = AAS_Time() + BotReachabilityTime(&mut reach) as f32;
                //
                //add the reachability to the reachabilities to avoid for a while
                BotAddToAvoidReach(ms, reachnum, AVOIDREACH_TIME);
            }
        }
        //
        (*ms).lastreachnum = reachnum;
        (*ms).lastgoalareanum = (*goal).areanum;
        (*ms).lastareanum = (*ms).areanum;
        //if the bot has a reachability
        if reachnum != 0 {
            //get the reachability from the number
            AAS_ReachabilityFromNum(reachnum, &mut reach);
            (*result).traveltype = reach.traveltype;
            //
            let r = &mut reach as *mut aas_reachability_t;
            match reach.traveltype & TRAVELTYPE_MASK {
                TRAVEL_WALK => *result = BotTravel_Walk(ms, r, moveai),
                TRAVEL_CROUCH => *result = BotTravel_Crouch(ms, r, moveai),
                TRAVEL_BARRIERJUMP => *result = BotTravel_BarrierJump(ms, r, moveai),
                TRAVEL_LADDER => *result = BotTravel_Ladder(ms, r),
                TRAVEL_WALKOFFLEDGE => *result = BotTravel_WalkOffLedge(ms, r, moveai),
                TRAVEL_JUMP => *result = BotTravel_Jump(ms, r),
                TRAVEL_SWIM => *result = BotTravel_Swim(ms, r, moveai),
                TRAVEL_WATERJUMP => *result = BotTravel_WaterJump(ms, r),
                TRAVEL_TELEPORT => *result = BotTravel_Teleport(ms, r, moveai),
                TRAVEL_ELEVATOR => *result = BotTravel_Elevator(ms, r, moveai),
                TRAVEL_GRAPPLEHOOK => *result = BotTravel_Grapple(ms, r, moveai),
                TRAVEL_ROCKETJUMP => *result = BotTravel_RocketJump(ms, r, moveai),
                TRAVEL_BFGJUMP => *result = BotTravel_BFGJump(ms, r, moveai),
                TRAVEL_JUMPPAD => *result = BotTravel_JumpPad(ms, r, moveai),
                TRAVEL_FUNCBOB => *result = BotTravel_FuncBobbing(ms, r, moveai),
                _ => {
                    bprint!(PRT_FATAL, "travel type %d not implemented yet\n", reach.traveltype & TRAVELTYPE_MASK);
                }
            }
            (*result).traveltype = reach.traveltype;
            (*result).flags |= resultflags;
        } else {
            (*result).failure = qtrue;
            (*result).flags |= resultflags;
            // the C clears `reach` here for its DEBUG report only
        }
    } else {
        let mut areas = [0 as c_int; 16];
        let mut end: vec3_t = [0.0; 3];

        //special handling of jump pads when the bot uses a jump pad without knowing it
        let mut foundjumppad = qfalse;
        VectorMA((*ms).origin.as_ptr(), -2.0 * (*ms).thinktime, (*ms).velocity.as_ptr(), end.as_mut_ptr());
        let numareas = AAS_TraceAreas((*ms).origin.as_mut_ptr(), end.as_mut_ptr(), areas.as_mut_ptr(), null_mut(), 16);
        let mut i = numareas - 1;
        while i >= 0 {
            let area = areas[i as usize];
            if AAS_AreaJumpPad(area) != 0 {
                foundjumppad = qtrue;
                let mut lastreachnum = BotGetReachabilityToGoal(
                    end.as_mut_ptr(),
                    area,
                    (*ms).lastgoalareanum,
                    (*ms).lastareanum,
                    (*ms).avoidreach.as_mut_ptr(),
                    (*ms).avoidreachtimes.as_mut_ptr(),
                    (*ms).avoidreachtries.as_mut_ptr(),
                    goal,
                    travelflags,
                    TFL_JUMPPAD,
                    (*ms).avoidspots.as_mut_ptr(),
                    (*ms).numavoidspots,
                    null_mut(),
                );
                if lastreachnum != 0 {
                    (*ms).lastreachnum = lastreachnum;
                    (*ms).lastareanum = area;
                    break;
                } else {
                    lastreachnum = AAS_NextAreaReachability(area, 0);
                    while lastreachnum != 0 {
                        //get the reachability from the number
                        AAS_ReachabilityFromNum(lastreachnum, &mut reach);
                        if (reach.traveltype & TRAVELTYPE_MASK) == TRAVEL_JUMPPAD {
                            (*ms).lastreachnum = lastreachnum;
                            (*ms).lastareanum = area;
                            break;
                        }
                        lastreachnum = AAS_NextAreaReachability(area, lastreachnum);
                    }
                    if lastreachnum != 0 {
                        break;
                    }
                }
            }
            i -= 1;
        }
        //if a jumppad is found with the trace but no reachability is found
        if bot_developer() != 0 && foundjumppad != 0 && (*ms).lastreachnum == 0 {
            bprint!(PRT_MESSAGE, "client %d didn't find jumppad reachability\n", (*ms).client);
        }
        //
        if (*ms).lastreachnum != 0 {
            AAS_ReachabilityFromNum((*ms).lastreachnum, &mut reach);
            (*result).traveltype = reach.traveltype;
            //
            let r = &mut reach as *mut aas_reachability_t;
            match reach.traveltype & TRAVELTYPE_MASK {
                TRAVEL_WALK => *result = BotTravel_Walk(ms, r, moveai), //BotFinishTravel_Walk(ms, &reach); break;
                TRAVEL_CROUCH => { /*do nothing*/ }
                TRAVEL_BARRIERJUMP => *result = BotFinishTravel_BarrierJump(ms, r, moveai),
                TRAVEL_LADDER => *result = BotTravel_Ladder(ms, r),
                TRAVEL_WALKOFFLEDGE => *result = BotFinishTravel_WalkOffLedge(ms, r, moveai),
                TRAVEL_JUMP => *result = BotFinishTravel_Jump(ms, r),
                TRAVEL_SWIM => *result = BotTravel_Swim(ms, r, moveai),
                TRAVEL_WATERJUMP => *result = BotFinishTravel_WaterJump(ms, r),
                TRAVEL_TELEPORT => { /*do nothing*/ }
                TRAVEL_ELEVATOR => *result = BotFinishTravel_Elevator(ms, r),
                TRAVEL_GRAPPLEHOOK => *result = BotTravel_Grapple(ms, r, moveai),
                TRAVEL_ROCKETJUMP | TRAVEL_BFGJUMP => *result = BotFinishTravel_WeaponJump(ms, r, moveai),
                TRAVEL_JUMPPAD => *result = BotFinishTravel_JumpPad(ms, r, moveai),
                TRAVEL_FUNCBOB => *result = BotFinishTravel_FuncBobbing(ms, r),
                _ => {
                    bprint!(
                        PRT_FATAL,
                        "(last) travel type %d not implemented yet\n",
                        reach.traveltype & TRAVELTYPE_MASK
                    );
                }
            }
            (*result).traveltype = reach.traveltype;
        }
    }
    //FIXME: is it right to do this here?
    if (*result).blocked != 0 {
        (*ms).reachability_time -= 10.0 * (*ms).thinktime;
    }
    //copy the last origin
    VectorCopy((*ms).origin.as_ptr(), (*ms).lastorigin.as_mut_ptr());
}

/// `bot_move_to_goal` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotMoveToGoal(
    result: *mut bot_moveresult_t,
    movestate: c_int,
    goal: *mut bot_goal_t,
    travelflags: c_int,
) {
    bot_move_to_goal(result, movestate, goal, travelflags, crate::be_ai_move::MOVEAI.get())
}

pub(crate) unsafe fn bot_reset_avoid_reach(movestate: c_int, moveai: &mut MoveState) {
    let ms = BotMoveStateFromHandle(movestate, moveai);
    if ms.is_null() {
        return;
    }
    (*ms).avoidreach = [0; MAX_AVOIDREACH_U];
    (*ms).avoidreachtimes = [0.0; MAX_AVOIDREACH_U];
    (*ms).avoidreachtries = [0; MAX_AVOIDREACH_U];
}

/// `bot_reset_avoid_reach` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotResetAvoidReach(movestate: c_int) {
    bot_reset_avoid_reach(movestate, crate::be_ai_move::MOVEAI.get())
}

pub(crate) unsafe fn bot_reset_last_avoid_reach(movestate: c_int, moveai: &mut MoveState) {
    let ms = BotMoveStateFromHandle(movestate, moveai);
    if ms.is_null() {
        return;
    }
    let mut latesttime: f32 = 0.0;
    let mut latest = 0usize;
    for i in 0..MAX_AVOIDREACH_U {
        if (*ms).avoidreachtimes[i] > latesttime {
            latesttime = (*ms).avoidreachtimes[i];
            latest = i;
        }
    }
    if latesttime != 0.0 {
        (*ms).avoidreachtimes[latest] = 0.0;
        if (*ms).avoidreachtries[latest] > 0 {
            (*ms).avoidreachtries[latest] -= 1;
        }
    }
}

/// `bot_reset_last_avoid_reach` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotResetLastAvoidReach(movestate: c_int) {
    bot_reset_last_avoid_reach(movestate, crate::be_ai_move::MOVEAI.get())
}

pub(crate) unsafe fn bot_reset_move_state(movestate: c_int, moveai: &mut MoveState) {
    let ms = BotMoveStateFromHandle(movestate, moveai);
    if ms.is_null() {
        return;
    }
    memzero(ms);
}

/// `bot_reset_move_state` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotResetMoveState(movestate: c_int) {
    bot_reset_move_state(movestate, crate::be_ai_move::MOVEAI.get())
}

pub(crate) unsafe fn bot_setup_move_ai(moveai: &mut MoveState) -> c_int {
    bot_set_brush_model_types(moveai);
    moveai.sv_maxstep = LibVar(cs!("sv_step"), cs!("18"));
    moveai.sv_maxbarrier = LibVar(cs!("sv_maxbarrier"), cs!("32"));
    moveai.sv_gravity = LibVar(cs!("sv_gravity"), cs!("800"));
    moveai.weapindex_rocketlauncher = LibVar(cs!("weapindex_rocketlauncher"), cs!("5"));
    moveai.weapindex_bfg10k = LibVar(cs!("weapindex_bfg10k"), cs!("9"));
    moveai.weapindex_grapple = LibVar(cs!("weapindex_grapple"), cs!("10"));
    moveai.entitytypemissile = LibVar(cs!("entitytypemissile"), cs!("3"));
    moveai.offhandgrapple = LibVar(cs!("offhandgrapple"), cs!("0"));
    moveai.cmd_grappleon = LibVar(cs!("cmd_grappleon"), cs!("grappleon"));
    moveai.cmd_grappleoff = LibVar(cs!("cmd_grappleoff"), cs!("grappleoff"));
    BLERR_NOERROR
}

/// `bot_setup_move_ai` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotSetupMoveAI() -> c_int {
    bot_setup_move_ai(crate::be_ai_move::MOVEAI.get())
}

pub(crate) unsafe fn bot_shutdown_move_ai(moveai: &mut MoveState) {
    for i in 1..=MAX_CLIENTS {
        if !moveai.botmovestates[i].is_null() {
            FreeMemory(moveai.botmovestates[i] as *mut _);
            moveai.botmovestates[i] = null_mut();
        }
    }
}

/// `bot_shutdown_move_ai` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotShutdownMoveAI() {
    bot_shutdown_move_ai(crate::be_ai_move::MOVEAI.get())
}
