//! be_ai_move.c: the bot movement AI. Picks the reachability towards a goal
//! (avoiding recently used links and avoid spots), and turns each travel
//! type (walk, crouch, barrier jump, ladder, ledge, jump, swim, water jump,
//! teleport, elevator, func_bobbing, grapple, rocket/BFG jump, jump pad)
//! into elementary actions (be_ea.c). Built as the engine builds it: no
//! DEBUG, DEBUG_AI_MOVE, DEBUG_ELEVATOR, DEBUG_GRAPPLE or DEBUG_FUNCBOB;
//! AVOIDREACH on.
//!
//! State: [`MoveState`] is `BotLibState::mv`; a bot's move state is a handle
//! (an index into `botmovestates`). A function that runs a bot's movement
//! takes its `bot_movestate_t` out of the slot for the duration
//! (`BotMoveStateFromHandle`, `BotMoveStatePutBack`) and gets the rest of the
//! state as `bl: &mut BotLibState`, the last parameter. The functions that
//! only touch the bot's own state take just `mv: &mut MoveState`.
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

use crate::be_interface::BotLibState;
use crate::l_libvar::LibVar;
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

/// be_ai_move.c's globals: the subsystem's state, `BotLibState::mv`.
pub struct MoveState {
    pub sv_maxstep: LibVarRef,
    pub sv_maxbarrier: LibVarRef,
    pub sv_gravity: LibVarRef,
    pub weapindex_rocketlauncher: LibVarRef,
    pub weapindex_bfg10k: LibVarRef,
    pub weapindex_grapple: LibVarRef,
    pub entitytypemissile: LibVarRef,
    pub offhandgrapple: LibVarRef,
    pub cmd_grappleoff: LibVarRef,
    pub cmd_grappleon: LibVarRef,
    /// type of model, func_plat or func_bobbing
    pub modeltypes: [c_int; MAX_MODELS],
    /// the bot move states: a handle is an index (0 is none)
    pub botmovestates: [Option<Box<bot_movestate_t>>; MAX_CLIENTS + 1],
}

impl MoveState {
    pub const fn new() -> Self {
        MoveState {
            sv_maxstep: LibVarRef(0),
            sv_maxbarrier: LibVarRef(0),
            sv_gravity: LibVarRef(0),
            weapindex_rocketlauncher: LibVarRef(0),
            weapindex_bfg10k: LibVarRef(0),
            weapindex_grapple: LibVarRef(0),
            entitytypemissile: LibVarRef(0),
            offhandgrapple: LibVarRef(0),
            cmd_grappleoff: LibVarRef(0),
            cmd_grappleon: LibVarRef(0),
            modeltypes: [0; MAX_MODELS],
            botmovestates: [const { None }; MAX_CLIENTS + 1],
        }
    }
}

/// q_shared.h's random(): a float in [0, 1]
#[inline]
fn random() -> f32 {
    (c_rand() & 0x7fff) as f32 / 0x7fff as f32
}

/// q_shared.h's crandom(): a double in [-1, 1]
#[inline]
fn crandom() -> f64 {
    2.0 * (random() as f64 - 0.5)
}

/// `modeltypes[modelnum]`, 0 outside the array (see the module doc)
#[inline]
fn modeltype_of(modelnum: c_int, mv: &MoveState) -> c_int {
    if modelnum >= 0 && (modelnum as usize) < MAX_MODELS {
        mv.modeltypes[modelnum as usize]
    } else {
        0
    }
}

const ZERO3: vec3_t = [0.0; 3];

pub(crate) fn BotAllocMoveState(mv: &mut MoveState) -> c_int {
    for i in 1..=MAX_CLIENTS {
        if mv.botmovestates[i].is_none() {
            mv.botmovestates[i] = Some(Box::default());
            return i as c_int;
        }
    }
    0
}

pub(crate) fn BotFreeMoveState(handle: c_int, mv: &mut MoveState) {
    if handle <= 0 || handle > MAX_CLIENTS as c_int {
        bprint!(PRT_FATAL, c"move state handle %d out of range\n", handle);
        return;
    }
    if mv.botmovestates[handle as usize].is_none() {
        bprint!(PRT_FATAL, c"invalid move state %d\n", handle);
        return;
    }
    mv.botmovestates[handle as usize] = None;
}

/// The move state of a handle, taken out of its slot (None with a message
/// for a bad handle); the caller puts it back with [`BotMoveStatePutBack`],
/// which lets it use the rest of the state meanwhile.
pub(crate) fn BotMoveStateFromHandle(handle: c_int, mv: &mut MoveState) -> Option<Box<bot_movestate_t>> {
    if handle <= 0 || handle > MAX_CLIENTS as c_int {
        bprint!(PRT_FATAL, c"move state handle %d out of range\n", handle);
        return None;
    }
    let ms = mv.botmovestates[handle as usize].take();
    if ms.is_none() {
        bprint!(PRT_FATAL, c"invalid move state %d\n", handle);
    }
    ms
}

pub(crate) fn BotMoveStatePutBack(handle: c_int, ms: Box<bot_movestate_t>, mv: &mut MoveState) {
    mv.botmovestates[handle as usize] = Some(ms);
}

pub(crate) fn BotInitMoveState(handle: c_int, initmove: &bot_initmove_t, mv: &mut MoveState) {
    let Some(mut ms) = BotMoveStateFromHandle(handle, mv) else { return };
    VectorCopy(&initmove.origin, &mut ms.origin);
    VectorCopy(&initmove.velocity, &mut ms.velocity);
    VectorCopy(&initmove.viewoffset, &mut ms.viewoffset);
    ms.entitynum = initmove.entitynum;
    ms.client = initmove.client;
    ms.thinktime = initmove.thinktime;
    ms.presencetype = initmove.presencetype;
    VectorCopy(&initmove.viewangles, &mut ms.viewangles);
    //
    ms.moveflags &= !MFL_ONGROUND;
    if initmove.or_moveflags & MFL_ONGROUND != 0 {
        ms.moveflags |= MFL_ONGROUND;
    }
    ms.moveflags &= !MFL_TELEPORTED;
    if initmove.or_moveflags & MFL_TELEPORTED != 0 {
        ms.moveflags |= MFL_TELEPORTED;
    }
    ms.moveflags &= !MFL_WATERJUMP;
    if initmove.or_moveflags & MFL_WATERJUMP != 0 {
        ms.moveflags |= MFL_WATERJUMP;
    }
    ms.moveflags &= !MFL_WALK;
    if initmove.or_moveflags & MFL_WALK != 0 {
        ms.moveflags |= MFL_WALK;
    }
    ms.moveflags &= !MFL_GRAPPLEPULL;
    if initmove.or_moveflags & MFL_GRAPPLEPULL != 0 {
        ms.moveflags |= MFL_GRAPPLEPULL;
    }
    BotMoveStatePutBack(handle, ms, mv);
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

pub(crate) fn BotFuzzyPointReachabilityArea(origin: &vec3_t, bl: &mut BotLibState) -> c_int {
    let mut areas = [0 as c_int; 10];
    let mut points: [vec3_t; 10] = [[0.0; 3]; 10];
    let mut v: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];

    let mut firstareanum = 0;
    let areanum = AAS_PointAreaNum(origin, &mut bl.aas);
    if areanum != 0 {
        firstareanum = areanum;
        if AAS_AreaReachability(areanum, &mut bl.aas) != 0 {
            return areanum;
        }
    }
    VectorCopy(origin, &mut end);
    end[2] += 4.0;
    let mut numareas = AAS_TraceAreas(origin, &end, &mut areas[..], Some(&mut points[..]), &mut bl.aas);
    for j in 0..numareas.max(0) as usize {
        if AAS_AreaReachability(areas[j], &mut bl.aas) != 0 {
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
                VectorCopy(origin, &mut end);
                end[0] += (x * 8) as f32;
                end[1] += (y * 8) as f32;
                end[2] += (z * 12) as f32;
                numareas = AAS_TraceAreas(origin, &end, &mut areas[..], Some(&mut points[..]), &mut bl.aas);
                for j in 0..numareas.max(0) as usize {
                    if AAS_AreaReachability(areas[j], &mut bl.aas) != 0 {
                        VectorSubtract(&points[j], origin, &mut v);
                        let dist = VectorLength(&v);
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

pub(crate) fn BotReachabilityArea(origin: &vec3_t, client: c_int, bl: &mut BotLibState) -> c_int {
    let mut reach = aas_reachability_t::default();
    let mut org: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let up: vec3_t = [0.0, 0.0, 1.0];

    //check if the bot is standing on something
    AAS_PresenceTypeBoundingBox(PRESENCE_CROUCH, &mut mins, &mut maxs, &mut bl.aas);
    VectorMA(origin, -3.0, &up, &mut end);
    let bsptrace = AAS_Trace(origin, &mins, &maxs, &end, client, CONTENTS_SOLID | CONTENTS_PLAYERCLIP);
    if bsptrace.startsolid == 0 && bsptrace.fraction < 1.0 && bsptrace.ent != ENTITYNUM_NONE {
        //if standing on the world the bot should be in a valid area
        if bsptrace.ent == ENTITYNUM_WORLD {
            return BotFuzzyPointReachabilityArea(origin, bl);
        }

        let modelnum = AAS_EntityModelindex(bsptrace.ent, &mut bl.aas);
        let modeltype = modeltype_of(modelnum, &bl.mv);

        //if standing on a func_plat or func_bobbing then the bot is assumed to be
        //in the area the reachability points to
        if modeltype == MODELTYPE_FUNC_PLAT || modeltype == MODELTYPE_FUNC_BOB {
            let reachnum = AAS_NextModelReachability(0, modelnum, &mut bl.aas);
            if reachnum != 0 {
                AAS_ReachabilityFromNum(reachnum, &mut reach, &mut bl.aas);
                return reach.areanum;
            }
        }

        //if the bot is swimming the bot should be in a valid area
        if AAS_Swimming(origin, &mut bl.aas) != 0 {
            return BotFuzzyPointReachabilityArea(origin, bl);
        }
        //
        let areanum = BotFuzzyPointReachabilityArea(origin, bl);
        //if the bot is in an area with reachabilities
        if areanum != 0 && AAS_AreaReachability(areanum, &mut bl.aas) != 0 {
            return areanum;
        }
        //trace down till the ground is hit because the bot is standing on some other entity
        VectorCopy(origin, &mut org);
        VectorCopy(&org, &mut end);
        end[2] -= 800.0;
        let trace = AAS_TraceClientBBox(&org, &end, PRESENCE_CROUCH, -1, &mut bl.aas);
        if trace.startsolid == 0 {
            VectorCopy(&trace.endpos, &mut org);
        }
        //
        return BotFuzzyPointReachabilityArea(&org, bl);
    }
    //
    BotFuzzyPointReachabilityArea(origin, bl)
}

pub(crate) fn BotOnMover(origin: &vec3_t, entnum: c_int, reach: &aas_reachability_t, bl: &mut BotLibState) -> c_int {
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut modelorigin: vec3_t = [0.0; 3];
    let mut org: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let angles: vec3_t = [0.0, 0.0, 0.0];
    let boxmins: vec3_t = [-16.0, -16.0, -8.0];
    let boxmaxs: vec3_t = [16.0, 16.0, 8.0];

    let modelnum = reach.facenum & 0x0000FFFF;
    //get some bsp model info
    AAS_BSPModelMinsMaxsOrigin(modelnum, &angles, &mut mins, &mut maxs, None);
    //
    if AAS_OriginOfMoverWithModelNum(modelnum, &mut modelorigin, &mut bl.aas) == 0 {
        bprint!(PRT_MESSAGE, c"no entity with model %d\n", modelnum);
        return qfalse;
    }
    //
    for i in 0..2 {
        if origin[i] > modelorigin[i] + maxs[i] + 16.0 {
            return qfalse;
        }
        if origin[i] < modelorigin[i] + mins[i] - 16.0 {
            return qfalse;
        }
    }
    //
    VectorCopy(origin, &mut org);
    org[2] += 24.0;
    VectorCopy(origin, &mut end);
    end[2] -= 48.0;
    //
    let trace = AAS_Trace(&org, &boxmins, &boxmaxs, &end, entnum, CONTENTS_SOLID | CONTENTS_PLAYERCLIP);
    if trace.startsolid == 0 && trace.allsolid == 0 {
        //NOTE: the reachability face number is the model number of the elevator
        if trace.ent != ENTITYNUM_NONE && AAS_EntityModelNum(trace.ent, &mut bl.aas) == modelnum {
            return qtrue;
        }
    }
    qfalse
}

pub(crate) fn MoverDown(reach: &aas_reachability_t, bl: &mut BotLibState) -> c_int {
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let angles: vec3_t = [0.0, 0.0, 0.0];

    let modelnum = reach.facenum & 0x0000FFFF;
    //get some bsp model info
    AAS_BSPModelMinsMaxsOrigin(modelnum, &angles, &mut mins, &mut maxs, Some(&mut origin));
    //
    if AAS_OriginOfMoverWithModelNum(modelnum, &mut origin, &mut bl.aas) == 0 {
        bprint!(PRT_MESSAGE, c"no entity with model %d\n", modelnum);
        return qfalse;
    }
    //if the top of the plat is below the reachability start point
    if origin[2] + maxs[2] < reach.start[2] {
        return qtrue;
    }
    qfalse
}

pub(crate) fn BotSetBrushModelTypes(bl: &mut BotLibState) {
    let mut classname = [0 as c_char; MAX_EPAIRKEY as usize];
    let mut model = [0 as c_char; MAX_EPAIRKEY as usize];

    bl.mv.modeltypes = [0; MAX_MODELS];
    //
    let mut ent = AAS_NextBSPEntity(0, &mut bl.aas);
    while ent != 0 {
        if AAS_ValueForBSPEpairKey(ent, c"classname", &mut classname, &mut bl.aas) == 0
            || AAS_ValueForBSPEpairKey(ent, c"model", &mut model, &mut bl.aas) == 0
        {
            ent = AAS_NextBSPEntity(ent, &mut bl.aas);
            continue;
        }
        let modelnum = if model[0] != 0 { c_atoi(&cstr(&model[1..])) } else { 0 };

        if modelnum < 0 || modelnum > MAX_MODELS as c_int {
            bprint!(PRT_MESSAGE, c"entity %s model number out of range\n", &classname);
            ent = AAS_NextBSPEntity(ent, &mut bl.aas);
            continue;
        }
        // one past the array in the C (see the module doc)
        if modelnum == MAX_MODELS as c_int {
            ent = AAS_NextBSPEntity(ent, &mut bl.aas);
            continue;
        }

        let m = modelnum as usize;
        let classname = cstr(&classname);
        if Q_stricmp(&classname, c"func_bobbing") == 0 {
            bl.mv.modeltypes[m] = MODELTYPE_FUNC_BOB;
        } else if Q_stricmp(&classname, c"func_plat") == 0 {
            bl.mv.modeltypes[m] = MODELTYPE_FUNC_PLAT;
        } else if Q_stricmp(&classname, c"func_door") == 0 {
            bl.mv.modeltypes[m] = MODELTYPE_FUNC_DOOR;
        } else if Q_stricmp(&classname, c"func_static") == 0 {
            bl.mv.modeltypes[m] = MODELTYPE_FUNC_STATIC;
        }
        ent = AAS_NextBSPEntity(ent, &mut bl.aas);
    }
}

pub(crate) fn BotOnTopOfEntity(ms: &mut bot_movestate_t, bl: &mut BotLibState) -> c_int {
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let up: vec3_t = [0.0, 0.0, 1.0];

    AAS_PresenceTypeBoundingBox(ms.presencetype, &mut mins, &mut maxs, &mut bl.aas);
    VectorMA(&ms.origin, -3.0, &up, &mut end);
    let trace =
        AAS_Trace(&mut ms.origin, &mut mins, &mut maxs, &mut end, ms.entitynum, CONTENTS_SOLID | CONTENTS_PLAYERCLIP);
    if trace.startsolid == 0 && (trace.ent != ENTITYNUM_WORLD && trace.ent != ENTITYNUM_NONE) {
        return trace.ent;
    }
    -1
}

pub(crate) fn BotValidTravel(
    _origin: &vec3_t,
    reach: &aas_reachability_t,
    travelflags: c_int,
    bl: &mut BotLibState,
) -> c_int {
    //if the reachability uses an unwanted travel type
    if AAS_TravelFlagForType(reach.traveltype, &mut bl.aas) & !travelflags != 0 {
        return qfalse;
    }
    //don't go into areas with bad travel types
    if AAS_AreaContentsTravelFlags(reach.areanum, &mut bl.aas) & !travelflags != 0 {
        return qfalse;
    }
    qtrue
}

pub(crate) fn BotAddToAvoidReach(ms: &mut bot_movestate_t, number: c_int, avoidtime: f32, bl: &mut BotLibState) {
    for i in 0..MAX_AVOIDREACH_U {
        if ms.avoidreach[i] == number {
            if ms.avoidreachtimes[i] > AAS_Time(&mut bl.aas) {
                ms.avoidreachtries[i] = ms.avoidreachtries[i].wrapping_add(1);
            } else {
                ms.avoidreachtries[i] = 1;
            }
            ms.avoidreachtimes[i] = AAS_Time(&mut bl.aas) + avoidtime;
            return;
        }
    }
    //add the reachability to the reachabilities to avoid for a while
    for i in 0..MAX_AVOIDREACH_U {
        if ms.avoidreachtimes[i] < AAS_Time(&mut bl.aas) {
            ms.avoidreach[i] = number;
            ms.avoidreachtimes[i] = AAS_Time(&mut bl.aas) + avoidtime;
            ms.avoidreachtries[i] = 1;
            return;
        }
    }
}

pub(crate) fn DistanceFromLineSquared(p: &vec3_t, lp1: &vec3_t, lp2: &vec3_t) -> f32 {
    let mut proj: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];

    AAS_ProjectPointOntoVector(p, lp1, lp2, &mut proj);
    let mut j = 0;
    while j < 3 {
        if (proj[j] > lp1[j] && proj[j] > lp2[j]) || (proj[j] < lp1[j] && proj[j] < lp2[j]) {
            break;
        }
        j += 1;
    }
    if j < 3 {
        if ((proj[j] - lp1[j]) as f64).abs() < ((proj[j] - lp2[j]) as f64).abs() {
            VectorSubtract(p, lp1, &mut dir);
        } else {
            VectorSubtract(p, lp2, &mut dir);
        }
        return VectorLengthSquared(&dir);
    }
    VectorSubtract(p, &proj, &mut dir);
    VectorLengthSquared(&dir)
}

pub(crate) fn VectorDistanceSquared(p1: &vec3_t, p2: &vec3_t) -> f32 {
    let mut dir: vec3_t = [0.0; 3];
    VectorSubtract(p2, p1, &mut dir);
    VectorLengthSquared(&dir)
}

pub(crate) fn BotAvoidSpots(origin: &vec3_t, reach: &aas_reachability_t, avoidspots: &[bot_avoidspot_t]) -> c_int {
    let checkbetween = match reach.traveltype & TRAVELTYPE_MASK {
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
    for spot in avoidspots {
        let squaredradius = spot.radius * spot.radius;
        let mut squareddist = DistanceFromLineSquared(&spot.origin, origin, &reach.start);
        // if moving towards the avoid spot
        if squareddist < squaredradius && VectorDistanceSquared(&spot.origin, origin) > squareddist {
            type_ = spot.type_;
        } else if checkbetween != 0 {
            squareddist = DistanceFromLineSquared(&spot.origin, &reach.start, &reach.end);
            // if moving towards the avoid spot
            if squareddist < squaredradius && VectorDistanceSquared(&spot.origin, &reach.start) > squareddist {
                type_ = spot.type_;
            }
        } else {
            VectorDistanceSquared(&spot.origin, &reach.end);
            // if the reachability leads closer to the avoid spot
            if squareddist < squaredradius && VectorDistanceSquared(&spot.origin, &reach.start) > squareddist {
                type_ = spot.type_;
            }
        }
        if type_ == AVOID_ALWAYS {
            return type_;
        }
    }
    type_
}

pub(crate) fn BotAddAvoidSpot(movestate: c_int, origin: &vec3_t, radius: f32, type_: c_int, mv: &mut MoveState) {
    let Some(mut ms) = BotMoveStateFromHandle(movestate, mv) else { return };
    if type_ == AVOID_CLEAR {
        ms.numavoidspots = 0;
    } else if ms.numavoidspots < MAX_AVOIDSPOTS {
        let n = ms.numavoidspots as usize;
        VectorCopy(origin, &mut ms.avoidspots[n].origin);
        ms.avoidspots[n].radius = radius;
        ms.avoidspots[n].type_ = type_;
        ms.numavoidspots += 1;
    }
    BotMoveStatePutBack(movestate, ms, mv);
}

pub(crate) fn BotGetReachabilityToGoal(
    origin: &vec3_t,
    areanum: c_int,
    lastgoalareanum: c_int,
    lastareanum: c_int,
    avoidreach: &[c_int; MAX_AVOIDREACH_U],
    avoidreachtimes: &[f32; MAX_AVOIDREACH_U],
    avoidreachtries: &[c_int; MAX_AVOIDREACH_U],
    goal: &bot_goal_t,
    mut travelflags: c_int,
    mut movetravelflags: c_int,
    avoidspots: &[bot_avoidspot_t],
    mut flags: Option<&mut c_int>,
    bl: &mut BotLibState,
) -> c_int {
    let mut reach: aas_reachability_t = Default::default();

    //if not in a valid area
    if areanum == 0 {
        return 0;
    }
    //
    if AAS_AreaDoNotEnter(areanum, &mut bl.aas) != 0 || AAS_AreaDoNotEnter(goal.areanum, &mut bl.aas) != 0 {
        travelflags |= TFL_DONOTENTER;
        movetravelflags |= TFL_DONOTENTER;
    }
    //use the routing to find the next area to go to
    let mut besttime = 0;
    let mut bestreachnum = 0;
    //
    let mut reachnum = AAS_NextAreaReachability(areanum, 0, &mut bl.aas);
    while reachnum != 0 {
        //check if it isn't an reachability to avoid
        let mut i = 0usize;
        while i < MAX_AVOIDREACH_U {
            if avoidreach[i] == reachnum && avoidreachtimes[i] >= AAS_Time(&mut bl.aas) {
                break;
            }
            i += 1;
        }
        if i != MAX_AVOIDREACH_U && avoidreachtries[i] > AVOIDREACH_TRIES {
            reachnum = AAS_NextAreaReachability(areanum, reachnum, &mut bl.aas);
            continue;
        }
        //get the reachability from the number
        AAS_ReachabilityFromNum(reachnum, &mut reach, &mut bl.aas);
        //NOTE: do not go back to the previous area if the goal didn't change
        //NOTE: is this actually avoidance of local routing minima between two areas???
        if lastgoalareanum == goal.areanum && reach.areanum == lastareanum {
            reachnum = AAS_NextAreaReachability(areanum, reachnum, &mut bl.aas);
            continue;
        }
        //if the travel isn't valid
        if BotValidTravel(origin, &reach, movetravelflags, bl) == 0 {
            reachnum = AAS_NextAreaReachability(areanum, reachnum, &mut bl.aas);
            continue;
        }
        //get the travel time
        let mut t = AAS_AreaTravelTimeToGoalArea(reach.areanum, &reach.end, goal.areanum, travelflags, &mut bl.aas);
        //if the goal area isn't reachable from the reachable area
        if t == 0 {
            reachnum = AAS_NextAreaReachability(areanum, reachnum, &mut bl.aas);
            continue;
        }
        //if the bot should not use this reachability to avoid bad spots
        if BotAvoidSpots(origin, &reach, avoidspots) != 0 {
            if let Some(flags) = flags.as_mut() {
                **flags |= MOVERESULT_BLOCKEDBYAVOIDSPOT;
            }
            reachnum = AAS_NextAreaReachability(areanum, reachnum, &mut bl.aas);
            continue;
        }
        //add the travel time towards the area
        t = t.wrapping_add(reach.traveltime as c_int);
        //if the travel time is better than the ones already found
        if besttime == 0 || t < besttime {
            besttime = t;
            bestreachnum = reachnum;
        }
        reachnum = AAS_NextAreaReachability(areanum, reachnum, &mut bl.aas);
    }
    //
    bestreachnum
}

pub(crate) fn BotAddToTarget(start: &vec3_t, end: &vec3_t, maxdist: f32, dist: &mut f32, target: &mut vec3_t) -> c_int {
    let mut dir: vec3_t = [0.0; 3];

    VectorSubtract(end, start, &mut dir);
    let curdist = VectorNormalize(&mut dir);
    if *dist + curdist < maxdist {
        VectorCopy(end, target);
        *dist += curdist;
        qfalse
    } else {
        VectorMA(start, maxdist - *dist, &dir, target);
        *dist = maxdist;
        qtrue
    }
}

pub(crate) fn BotMovementViewTarget(
    movestate: c_int,
    goal: &bot_goal_t,
    travelflags: c_int,
    lookahead: f32,
    target: &mut vec3_t,
    bl: &mut BotLibState,
) -> c_int {
    let Some(ms) = BotMoveStateFromHandle(movestate, &mut bl.mv) else { return qfalse };
    let r = movement_view_target(&ms, goal, travelflags, lookahead, target, bl);
    BotMoveStatePutBack(movestate, ms, &mut bl.mv);
    r
}

fn movement_view_target(
    ms: &bot_movestate_t,
    goal: &bot_goal_t,
    travelflags: c_int,
    lookahead: f32,
    target: &mut vec3_t,
    bl: &mut BotLibState,
) -> c_int {
    let mut reach: aas_reachability_t = Default::default();
    let mut end: vec3_t = [0.0; 3];

    //if the bot has no last reachability
    if ms.lastreachnum == 0 {
        return qfalse;
    }

    let mut reachnum = ms.lastreachnum;
    VectorCopy(&ms.origin, &mut end);
    let mut lastareanum = ms.lastareanum;
    let mut dist: f32 = 0.0;
    while reachnum != 0 && dist < lookahead {
        AAS_ReachabilityFromNum(reachnum, &mut reach, &mut bl.aas);
        if BotAddToTarget(&end, &reach.start, lookahead, &mut dist, target) != 0 {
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
            && BotAddToTarget(&reach.start, &reach.end, lookahead, &mut dist, target) != 0
        {
            return qtrue;
        }
        reachnum = BotGetReachabilityToGoal(
            &reach.end,
            reach.areanum,
            ms.lastgoalareanum,
            lastareanum,
            &ms.avoidreach,
            &ms.avoidreachtimes,
            &ms.avoidreachtries,
            goal,
            travelflags,
            travelflags,
            &[],
            None,
            bl,
        );
        VectorCopy(&reach.end, &mut end);
        lastareanum = reach.areanum;
        if lastareanum == goal.areanum {
            BotAddToTarget(&reach.end, &goal.origin, lookahead, &mut dist, target);
            return qtrue;
        }
    }
    //
    qfalse
}

pub(crate) fn BotVisible(ent: c_int, eye: &vec3_t, target: &vec3_t) -> c_int {
    let trace = AAS_Trace(eye, &ZERO3, &ZERO3, target, ent, CONTENTS_SOLID | CONTENTS_PLAYERCLIP);
    if trace.fraction >= 1.0 {
        return qtrue;
    }
    qfalse
}

pub(crate) fn BotPredictVisiblePosition(
    origin: &vec3_t,
    mut areanum: c_int,
    goal: &bot_goal_t,
    travelflags: c_int,
    target: &mut vec3_t,
    bl: &mut BotLibState,
) -> c_int {
    let mut reach: aas_reachability_t = Default::default();
    let avoidreach = [0 as c_int; MAX_AVOIDREACH_U];
    // uninitialised in the C (see the module doc)
    let avoidreachtimes = [0f32; MAX_AVOIDREACH_U];
    let avoidreachtries = [0 as c_int; MAX_AVOIDREACH_U];
    let mut end: vec3_t = [0.0; 3];

    //if the areanum is not valid
    if areanum == 0 {
        return qfalse;
    }
    //if the goal areanum is not valid
    if goal.areanum == 0 {
        return qfalse;
    }

    let lastgoalareanum = goal.areanum;
    let mut lastareanum = areanum;
    VectorCopy(origin, &mut end);
    //only do 20 hops
    let mut i = 0;
    while i < 20 && (areanum != goal.areanum) {
        //
        let reachnum = BotGetReachabilityToGoal(
            &end,
            areanum,
            lastgoalareanum,
            lastareanum,
            &avoidreach,
            &avoidreachtimes,
            &avoidreachtries,
            goal,
            travelflags,
            travelflags,
            &[],
            None,
            bl,
        );
        if reachnum == 0 {
            return qfalse;
        }
        AAS_ReachabilityFromNum(reachnum, &mut reach, &mut bl.aas);
        //
        if BotVisible(goal.entitynum, &goal.origin, &reach.start) != 0 {
            VectorCopy(&reach.start, target);
            return qtrue;
        }
        //
        if BotVisible(goal.entitynum, &goal.origin, &reach.end) != 0 {
            VectorCopy(&reach.end, target);
            return qtrue;
        }
        //
        if reach.areanum == goal.areanum {
            VectorCopy(&reach.end, target);
            return qtrue;
        }
        //
        lastareanum = areanum;
        areanum = reach.areanum;
        VectorCopy(&reach.end, &mut end);
        //
        i += 1;
    }
    //
    qfalse
}

pub(crate) fn MoverBottomCenter(reach: &aas_reachability_t, bottomcenter: &mut vec3_t, bl: &mut BotLibState) {
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let mut mids: vec3_t = [0.0; 3];
    let angles: vec3_t = [0.0, 0.0, 0.0];

    let modelnum = reach.facenum & 0x0000FFFF;
    //get some bsp model info
    AAS_BSPModelMinsMaxsOrigin(modelnum, &angles, &mut mins, &mut maxs, Some(&mut origin));
    //
    if AAS_OriginOfMoverWithModelNum(modelnum, &mut origin, &mut bl.aas) == 0 {
        bprint!(PRT_MESSAGE, c"no entity with model %d\n", modelnum);
    }
    //get a point just above the plat in the bottom position
    VectorAdd(&mins, &maxs, &mut mids);
    VectorMA_d(&origin, 0.5, &mids, bottomcenter);
    bottomcenter[2] = reach.start[2];
}

pub(crate) fn BotGapDistance(origin: &vec3_t, hordir: &vec3_t, entnum: c_int, bl: &mut BotLibState) -> f32 {
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];

    //do gap checking
    //this enables walking down stairs more fluidly
    VectorCopy(origin, &mut start);
    VectorCopy(origin, &mut end);
    end[2] -= 60.0;
    let trace = AAS_TraceClientBBox(&mut start, &mut end, PRESENCE_CROUCH, entnum, &mut bl.aas);
    if trace.fraction >= 1.0 {
        return 1.0;
    }
    let mut startz = trace.endpos[2] + 1.0;
    //
    let mut dist: f32 = 8.0;
    while dist <= 100.0 {
        VectorMA(origin, dist, hordir, &mut start);
        start[2] = startz + 24.0;
        VectorCopy(&start, &mut end);
        end[2] -= 48.0 + bl.mv.sv_maxbarrier.value();
        let trace = AAS_TraceClientBBox(&mut start, &mut end, PRESENCE_CROUCH, entnum, &mut bl.aas);
        //if solid is found the bot can't walk any further and fall into a gap
        if trace.startsolid == 0 {
            //if it is a gap
            if trace.endpos[2] < startz - bl.mv.sv_maxstep.value() - 8.0 {
                VectorCopy(&trace.endpos, &mut end);
                end[2] -= 20.0;
                if AAS_PointContents(&end, &mut bl.aas) & CONTENTS_WATER != 0 {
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

pub(crate) fn BotCheckBarrierJump(ms: &mut bot_movestate_t, dir: &vec3_t, speed: f32, bl: &mut BotLibState) -> c_int {
    let mut start: vec3_t = [0.0; 3];
    let mut hordir: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];

    VectorCopy(&ms.origin, &mut end);
    end[2] += bl.mv.sv_maxbarrier.value();
    //trace right up
    let mut trace = AAS_TraceClientBBox(&mut ms.origin, &mut end, PRESENCE_NORMAL, ms.entitynum, &mut bl.aas);
    //this shouldn't happen... but we check anyway
    if trace.startsolid != 0 {
        return qfalse;
    }
    //if very low ceiling it isn't possible to jump up to a barrier
    if trace.endpos[2] - ms.origin[2] < bl.mv.sv_maxstep.value() {
        return qfalse;
    }
    //
    hordir[0] = dir[0];
    hordir[1] = dir[1];
    hordir[2] = 0.0;
    VectorNormalize(&mut hordir);
    VectorMA_d(&ms.origin, (ms.thinktime * speed) as f64 * 0.5, &hordir, &mut end);
    VectorCopy(&trace.endpos, &mut start);
    end[2] = trace.endpos[2];
    //trace from previous trace end pos horizontally in the move direction
    trace = AAS_TraceClientBBox(&mut start, &mut end, PRESENCE_NORMAL, ms.entitynum, &mut bl.aas);
    //again this shouldn't happen
    if trace.startsolid != 0 {
        return qfalse;
    }
    //
    VectorCopy(&trace.endpos, &mut start);
    VectorCopy(&trace.endpos, &mut end);
    end[2] = ms.origin[2];
    //trace down from the previous trace end pos
    trace = AAS_TraceClientBBox(&mut start, &mut end, PRESENCE_NORMAL, ms.entitynum, &mut bl.aas);
    //if solid
    if trace.startsolid != 0 {
        return qfalse;
    }
    //if no obstacle at all
    if trace.fraction as f64 >= 1.0 {
        return qfalse;
    }
    //if less than the maximum step height
    if trace.endpos[2] - ms.origin[2] < bl.mv.sv_maxstep.value() {
        return qfalse;
    }
    //
    EA_Jump(ms.client, &mut bl.ea);
    EA_Move(ms.client, &mut hordir, speed, &mut bl.ea);
    ms.moveflags |= MFL_BARRIERJUMP;
    //there is a barrier
    qtrue
}

pub(crate) fn BotSwimInDirection(
    ms: &mut bot_movestate_t,
    dir: &vec3_t,
    speed: f32,
    _type: c_int,
    bl: &mut BotLibState,
) -> c_int {
    let mut normdir: vec3_t = [0.0; 3];

    VectorCopy(dir, &mut normdir);
    VectorNormalize(&mut normdir);
    EA_Move(ms.client, &mut normdir, speed, &mut bl.ea);
    qtrue
}

pub(crate) fn BotWalkInDirection(
    ms: &mut bot_movestate_t,
    dir: &vec3_t,
    speed: f32,
    mut type_: c_int,
    bl: &mut BotLibState,
) -> c_int {
    let mut hordir: vec3_t = [0.0; 3];
    let mut cmdmove: vec3_t = [0.0; 3];
    let mut velocity: vec3_t = [0.0; 3];
    let mut tmpdir: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let mut move_: aas_clientmove_t = Default::default();

    if AAS_OnGround(&mut ms.origin, ms.presencetype, ms.entitynum, &mut bl.aas) != 0 {
        ms.moveflags |= MFL_ONGROUND;
    }
    //if the bot is on the ground
    if ms.moveflags & MFL_ONGROUND != 0 {
        //if there is a barrier the bot can jump on
        if BotCheckBarrierJump(ms, dir, speed, bl) != 0 {
            return qtrue;
        }
        //remove barrier jump flag
        ms.moveflags &= !MFL_BARRIERJUMP;
        //get the presence type for the movement
        let presencetype =
            if (type_ & MOVE_CROUCH) != 0 && (type_ & MOVE_JUMP) == 0 { PRESENCE_CROUCH } else { PRESENCE_NORMAL };
        //horizontal direction
        hordir[0] = dir[0];
        hordir[1] = dir[1];
        hordir[2] = 0.0;
        VectorNormalize(&mut hordir);
        //if the bot is not supposed to jump
        //if there is a gap, try to jump over it
        if (type_ & MOVE_JUMP) == 0 && BotGapDistance(&mut ms.origin, &mut hordir, ms.entitynum, bl) > 0.0 {
            type_ |= MOVE_JUMP;
        }
        //get command movement
        VectorScale(&hordir, speed, &mut cmdmove);
        VectorCopy(&ms.velocity, &mut velocity);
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
        VectorCopy(&ms.origin, &mut origin);
        origin[2] = (origin[2] as f64 + 0.5) as f32;
        AAS_PredictClientMovement(
            &mut move_,
            ms.entitynum,
            &mut origin,
            presencetype,
            qtrue,
            &mut velocity,
            &mut cmdmove,
            cmdframes,
            maxframes,
            0.1f32,
            stopevent,
            0,
            qfalse,
            &mut bl.aas,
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
            VectorNormalize2(&move_.velocity, &mut tmpdir);
            let dist = BotGapDistance(&mut move_.endpos, &mut tmpdir, ms.entitynum, bl);
            if dist > 0.0 {
                return qfalse;
            }
            //
            let dist = BotGapDistance(&mut move_.endpos, &mut hordir, ms.entitynum, bl);
            if dist > 0.0 {
                return qfalse;
            }
        }
        //get horizontal movement
        tmpdir[0] = move_.endpos[0] - ms.origin[0];
        tmpdir[1] = move_.endpos[1] - ms.origin[1];
        tmpdir[2] = 0.0;
        //
        //the bot is blocked by something
        if (VectorLength(&tmpdir) as f64) < (speed * ms.thinktime) as f64 * 0.5 {
            return qfalse;
        }
        //perform the movement
        if type_ & MOVE_JUMP != 0 {
            EA_Jump(ms.client, &mut bl.ea);
        }
        if type_ & MOVE_CROUCH != 0 {
            EA_Crouch(ms.client, &mut bl.ea);
        }
        EA_Move(ms.client, &mut hordir, speed, &mut bl.ea);
        //movement was succesfull
        qtrue
    } else {
        //if near the top or going down
        if ms.moveflags & MFL_BARRIERJUMP != 0 && ms.velocity[2] < 50.0 {
            EA_Move(ms.client, dir, speed, &mut bl.ea);
        }
        //FIXME: do air control to avoid hazards
        qtrue
    }
}

pub(crate) fn BotMoveInDirection(
    movestate: c_int,
    dir: &vec3_t,
    speed: f32,
    type_: c_int,
    bl: &mut BotLibState,
) -> c_int {
    let Some(mut ms) = BotMoveStateFromHandle(movestate, &mut bl.mv) else { return qfalse };
    //if swimming
    let r = if AAS_Swimming(&ms.origin, &mut bl.aas) != 0 {
        BotSwimInDirection(&mut ms, dir, speed, type_, bl)
    } else {
        BotWalkInDirection(&mut ms, dir, speed, type_, bl)
    };
    BotMoveStatePutBack(movestate, ms, &mut bl.mv);
    r
}

pub(crate) fn BotCheckBlocked(
    ms: &mut bot_movestate_t,
    dir: &vec3_t,
    checkbottom: c_int,
    result: &mut bot_moveresult_t,
    bl: &mut BotLibState,
) {
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let up: vec3_t = [0.0, 0.0, 1.0];

    //test for entities obstructing the bot's path
    AAS_PresenceTypeBoundingBox(ms.presencetype, &mut mins, &mut maxs, &mut bl.aas);
    //
    if (DotProduct(dir, &up) as f64).abs() < 0.7 {
        mins[2] += bl.mv.sv_maxstep.value(); //if the bot can step on
        maxs[2] -= 10.0; //a little lower to avoid low ceiling
    }
    VectorMA(&ms.origin, 3.0, dir, &mut end);
    let mut trace = AAS_Trace(
        &mut ms.origin,
        &mut mins,
        &mut maxs,
        &mut end,
        ms.entitynum,
        CONTENTS_SOLID | CONTENTS_PLAYERCLIP | CONTENTS_BODY,
    );
    //if not started in solid and not hitting the world entity
    if trace.startsolid == 0 && (trace.ent != ENTITYNUM_WORLD && trace.ent != ENTITYNUM_NONE) {
        result.blocked = qtrue;
        result.blockentity = trace.ent;
    }
    //if not in an area with reachability
    else if checkbottom != 0 && AAS_AreaReachability(ms.areanum, &mut bl.aas) == 0 {
        //check if the bot is standing on something
        AAS_PresenceTypeBoundingBox(ms.presencetype, &mut mins, &mut maxs, &mut bl.aas);
        VectorMA(&ms.origin, -3.0, &up, &mut end);
        trace = AAS_Trace(
            &mut ms.origin,
            &mut mins,
            &mut maxs,
            &mut end,
            ms.entitynum,
            CONTENTS_SOLID | CONTENTS_PLAYERCLIP,
        );
        if trace.startsolid == 0 && (trace.ent != ENTITYNUM_WORLD && trace.ent != ENTITYNUM_NONE) {
            result.blocked = qtrue;
            result.blockentity = trace.ent;
            result.flags |= MOVERESULT_ONTOPOFOBSTACLE;
        }
    }
}

pub(crate) fn BotClearMoveResult(moveresult: &mut bot_moveresult_t) {
    moveresult.failure = qfalse;
    moveresult.type_ = 0;
    moveresult.blocked = qfalse;
    moveresult.blockentity = 0;
    moveresult.traveltype = 0;
    moveresult.flags = 0;
}

/// A result as the C's travel functions start one: zeroed, then
/// BotClearMoveResult.
#[inline]
fn new_result() -> bot_moveresult_t {
    let mut result: bot_moveresult_t = Default::default();
    BotClearMoveResult(&mut result);
    result
}

pub(crate) fn BotTravel_Walk(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //first walk straight to the reachability start
    hordir[0] = reach.start[0] - ms.origin[0];
    hordir[1] = reach.start[1] - ms.origin[1];
    hordir[2] = 0.0;
    let mut dist = VectorNormalize(&mut hordir);
    //
    BotCheckBlocked(ms, &mut hordir, qtrue, &mut result, bl);
    //
    if dist < 10.0 {
        //walk straight to the reachability end
        hordir[0] = reach.end[0] - ms.origin[0];
        hordir[1] = reach.end[1] - ms.origin[1];
        hordir[2] = 0.0;
        dist = VectorNormalize(&mut hordir);
    }
    //if going towards a crouch area
    //if pretty close to the reachable area
    if AAS_AreaPresenceType(reach.areanum, &mut bl.aas) & PRESENCE_NORMAL == 0 && dist < 20.0 {
        EA_Crouch(ms.client, &mut bl.ea);
    }
    //
    dist = BotGapDistance(&mut ms.origin, &mut hordir, ms.entitynum, bl);
    //
    let speed: f32;
    if ms.moveflags & MFL_WALK != 0 {
        if dist > 0.0 {
            speed = 200.0 - (180.0 - 1.0 * dist);
        } else {
            speed = 200.0;
        }
        EA_Walk(ms.client, &mut bl.ea);
    } else if dist > 0.0 {
        speed = 400.0 - (360.0 - 2.0 * dist);
    } else {
        speed = 400.0;
    }
    //elemantary action move in direction
    EA_Move(ms.client, &mut hordir, speed, &mut bl.ea);
    VectorCopy(&hordir, &mut result.movedir);
    //
    result
}

pub(crate) fn BotTravel_Crouch(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //
    let speed: f32 = 400.0;
    //walk straight to reachability end
    hordir[0] = reach.end[0] - ms.origin[0];
    hordir[1] = reach.end[1] - ms.origin[1];
    hordir[2] = 0.0;
    VectorNormalize(&mut hordir);
    //
    BotCheckBlocked(ms, &mut hordir, qtrue, &mut result, bl);
    //elemantary actions
    EA_Crouch(ms.client, &mut bl.ea);
    EA_Move(ms.client, &mut hordir, speed, &mut bl.ea);
    //
    VectorCopy(&hordir, &mut result.movedir);
    //
    result
}

pub(crate) fn BotTravel_BarrierJump(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //walk straight to reachability start
    hordir[0] = reach.start[0] - ms.origin[0];
    hordir[1] = reach.start[1] - ms.origin[1];
    hordir[2] = 0.0;
    let mut dist = VectorNormalize(&mut hordir);
    //
    BotCheckBlocked(ms, &mut hordir, qtrue, &mut result, bl);
    //if pretty close to the barrier
    if dist < 9.0 {
        EA_Jump(ms.client, &mut bl.ea);
    } else {
        if dist > 60.0 {
            dist = 60.0;
        }
        let speed = 360.0 - (360.0 - 6.0 * dist);
        EA_Move(ms.client, &mut hordir, speed, &mut bl.ea);
    }
    VectorCopy(&hordir, &mut result.movedir);
    //
    result
}

pub(crate) fn BotFinishTravel_BarrierJump(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //if near the top or going down
    if ms.velocity[2] < 250.0 {
        hordir[0] = reach.end[0] - ms.origin[0];
        hordir[1] = reach.end[1] - ms.origin[1];
        hordir[2] = 0.0;
        VectorNormalize(&mut hordir);
        //
        BotCheckBlocked(ms, &mut hordir, qtrue, &mut result, bl);
        //
        EA_Move(ms.client, &mut hordir, 400.0, &mut bl.ea);
        VectorCopy(&hordir, &mut result.movedir);
    }
    //
    result
}

pub(crate) fn BotTravel_Swim(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut dir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //swim straight to reachability end
    VectorSubtract(&reach.start, &ms.origin, &mut dir);
    VectorNormalize(&mut dir);
    //
    BotCheckBlocked(ms, &mut dir, qtrue, &mut result, bl);
    //elemantary actions
    EA_Move(ms.client, &mut dir, 400.0, &mut bl.ea);
    //
    VectorCopy(&dir, &mut result.movedir);
    vectoangles(&dir, &mut result.ideal_viewangles);
    result.flags |= MOVERESULT_SWIMVIEW;
    //
    result
}

pub(crate) fn BotTravel_WaterJump(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut dir: vec3_t = [0.0; 3];
    let mut hordir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //swim straight to reachability end
    VectorSubtract(&reach.end, &ms.origin, &mut dir);
    VectorCopy(&dir, &mut hordir);
    hordir[2] = 0.0;
    dir[2] = (dir[2] as f64 + (15.0 + crandom() * 40.0)) as f32;
    VectorNormalize(&mut dir);
    let dist = VectorNormalize(&mut hordir);
    //elemantary actions
    EA_MoveForward(ms.client, &mut bl.ea);
    //move up if close to the actual out of water jump spot
    if dist < 40.0 {
        EA_MoveUp(ms.client, &mut bl.ea);
    }
    //set the ideal view angles
    vectoangles(&dir, &mut result.ideal_viewangles);
    result.flags |= MOVERESULT_MOVEMENTVIEW;
    //
    VectorCopy(&dir, &mut result.movedir);
    //
    result
}

pub(crate) fn BotFinishTravel_WaterJump(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut dir: vec3_t = [0.0; 3];
    let mut pnt: vec3_t = [0.0; 3];
    let mut result = new_result();

    //if waterjumping there's nothing to do
    if ms.moveflags & MFL_WATERJUMP != 0 {
        return result;
    }
    //if not touching any water anymore don't do anything
    //otherwise the bot sometimes keeps jumping?
    VectorCopy(&ms.origin, &mut pnt);
    pnt[2] -= 32.0; //extra for q2dm4 near red armor/mega health
    if AAS_PointContents(&pnt, &mut bl.aas) & (CONTENTS_LAVA | CONTENTS_SLIME | CONTENTS_WATER) == 0 {
        return result;
    }
    //swim straight to reachability end
    VectorSubtract(&reach.end, &ms.origin, &mut dir);
    dir[0] = (dir[0] as f64 + crandom() * 10.0) as f32;
    dir[1] = (dir[1] as f64 + crandom() * 10.0) as f32;
    dir[2] = (dir[2] as f64 + (70.0 + crandom() * 10.0)) as f32;
    VectorNormalize(&mut dir);
    //elemantary actions
    EA_Move(ms.client, &mut dir, 400.0, &mut bl.ea);
    //set the ideal view angles
    vectoangles(&dir, &mut result.ideal_viewangles);
    result.flags |= MOVERESULT_MOVEMENTVIEW;
    //
    VectorCopy(&dir, &mut result.movedir);
    //
    result
}

pub(crate) fn BotTravel_WalkOffLedge(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut speed: f32 = 0.0;
    let mut result = new_result();

    //check if the bot is blocked by anything
    VectorSubtract(&reach.start, &ms.origin, &mut dir);
    VectorNormalize(&mut dir);
    BotCheckBlocked(ms, &mut dir, qtrue, &mut result, bl);
    //if the reachability start and end are practially above each other
    VectorSubtract(&reach.end, &reach.start, &mut dir);
    dir[2] = 0.0;
    let reachhordist = VectorLength(&dir);
    //walk straight to the reachability start
    hordir[0] = reach.start[0] - ms.origin[0];
    hordir[1] = reach.start[1] - ms.origin[1];
    hordir[2] = 0.0;
    let mut dist = VectorNormalize(&mut hordir);
    //if pretty close to the start focus on the reachability end
    if dist < 48.0 {
        hordir[0] = reach.end[0] - ms.origin[0];
        hordir[1] = reach.end[1] - ms.origin[1];
        hordir[2] = 0.0;
        VectorNormalize(&mut hordir);
        //
        if reachhordist < 20.0 {
            speed = 100.0;
        } else if AAS_HorizontalVelocityForJump(0.0, &reach.start, &reach.end, &mut speed, &mut bl.aas) == 0 {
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
    BotCheckBlocked(ms, &mut hordir, qtrue, &mut result, bl);
    //elemantary action
    EA_Move(ms.client, &mut hordir, speed, &mut bl.ea);
    VectorCopy(&hordir, &mut result.movedir);
    //
    result
}

pub(crate) fn BotAirControl(
    origin: &vec3_t,
    velocity: &vec3_t,
    goal: &vec3_t,
    dir: &mut vec3_t,
    speed: &mut f32,
    bl: &mut BotLibState,
) -> c_int {
    let mut org: vec3_t = [0.0; 3];
    let mut vel: vec3_t = [0.0; 3];

    VectorCopy(origin, &mut org);
    VectorScale_d(velocity, 0.1, &mut vel);
    for _ in 0..50 {
        vel[2] = (vel[2] as f64 - bl.mv.sv_gravity.value() as f64 * 0.01) as f32;
        //if going down and next position would be below the goal
        if vel[2] < 0.0 && org[2] + vel[2] < goal[2] {
            let s = (goal[2] - org[2]) / vel[2];
            let v = vel;
            VectorScale(&v, s, &mut vel);
            let o = org;
            VectorAdd(&o, &vel, &mut org);
            VectorSubtract(goal, &org, dir);
            let mut dist = VectorNormalize(dir);
            if dist > 32.0 {
                dist = 32.0;
            }
            *speed = 400.0 - (400.0 - 13.0 * dist);
            return qtrue;
        } else {
            let o = org;
            VectorAdd(&o, &vel, &mut org);
        }
    }
    VectorSet(dir, 0.0, 0.0, 0.0);
    *speed = 400.0;
    qfalse
}

pub(crate) fn BotFinishTravel_WalkOffLedge(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut dir: vec3_t = [0.0; 3];
    let mut hordir: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut v: vec3_t = [0.0; 3];
    let mut speed: f32 = 0.0;
    let mut result = new_result();

    //
    VectorSubtract(&reach.end, &ms.origin, &mut dir);
    BotCheckBlocked(ms, &mut dir, qtrue, &mut result, bl);
    //
    VectorSubtract(&reach.end, &ms.origin, &mut v);
    v[2] = 0.0;
    let dist = VectorNormalize(&mut v);
    if dist > 16.0 {
        VectorMA(&reach.end, 16.0, &v, &mut end);
    } else {
        VectorCopy(&reach.end, &mut end);
    }
    //
    if BotAirControl(&mut ms.origin, &mut ms.velocity, &mut end, &mut hordir, &mut speed, bl) == 0 {
        //go straight to the reachability end
        VectorCopy(&dir, &mut hordir);
        hordir[2] = 0.0;
        //
        VectorNormalize(&mut hordir);
        speed = 400.0;
    }
    //
    EA_Move(ms.client, &mut hordir, speed, &mut bl.ea);
    VectorCopy(&hordir, &mut result.movedir);
    //
    result
}

pub(crate) fn BotTravel_Jump(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut dir1: vec3_t = [0.0; 3];
    let mut dir2: vec3_t = [0.0; 3];
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut runstart: vec3_t = [0.0; 3];
    let mut result = new_result();

    //
    AAS_JumpReachRunStart(reach, &mut runstart, &mut bl.aas);
    //
    hordir[0] = runstart[0] - reach.start[0];
    hordir[1] = runstart[1] - reach.start[1];
    hordir[2] = 0.0;
    VectorNormalize(&mut hordir);
    //
    VectorCopy(&reach.start, &mut start);
    start[2] += 1.0;
    VectorMA(&reach.start, 80.0, &hordir, &mut runstart);
    //check for a gap
    let mut dist1: f32 = 0.0;
    while dist1 < 80.0 {
        VectorMA(&start, dist1 + 10.0, &hordir, &mut end);
        end[2] += 1.0;
        if AAS_PointAreaNum(&mut end, &mut bl.aas) != ms.reachareanum {
            break;
        }
        dist1 += 10.0;
    }
    if dist1 < 80.0 {
        VectorMA(&reach.start, dist1, &hordir, &mut runstart);
    }
    //
    VectorSubtract(&ms.origin, &reach.start, &mut dir1);
    dir1[2] = 0.0;
    dist1 = VectorNormalize(&mut dir1);
    VectorSubtract(&ms.origin, &runstart, &mut dir2);
    dir2[2] = 0.0;
    let mut dist2 = VectorNormalize(&mut dir2);
    //if just before the reachability start
    if (DotProduct(&dir1, &dir2) as f64) < -0.8 || dist2 < 5.0 {
        hordir[0] = reach.end[0] - ms.origin[0];
        hordir[1] = reach.end[1] - ms.origin[1];
        hordir[2] = 0.0;
        VectorNormalize(&mut hordir);
        //elemantary action jump
        if dist1 < 24.0 {
            EA_Jump(ms.client, &mut bl.ea);
        } else if dist1 < 32.0 {
            EA_DelayedJump(ms.client, &mut bl.ea);
        }
        EA_Move(ms.client, &mut hordir, 600.0, &mut bl.ea);
        //
        ms.jumpreach = ms.lastreachnum;
    } else {
        hordir[0] = runstart[0] - ms.origin[0];
        hordir[1] = runstart[1] - ms.origin[1];
        hordir[2] = 0.0;
        VectorNormalize(&mut hordir);
        //
        if dist2 > 80.0 {
            dist2 = 80.0;
        }
        let speed = 400.0 - (400.0 - 5.0 * dist2);
        EA_Move(ms.client, &mut hordir, speed, &mut bl.ea);
    }
    VectorCopy(&hordir, &mut result.movedir);
    //
    result
}

pub(crate) fn BotFinishTravel_Jump(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut hordir2: vec3_t = [0.0; 3];
    let mut result = new_result();

    //if not jumped yet
    if ms.jumpreach == 0 {
        return result;
    }
    //go straight to the reachability end
    hordir[0] = reach.end[0] - ms.origin[0];
    hordir[1] = reach.end[1] - ms.origin[1];
    hordir[2] = 0.0;
    let dist = VectorNormalize(&mut hordir);
    //
    hordir2[0] = reach.end[0] - reach.start[0];
    hordir2[1] = reach.end[1] - reach.start[1];
    hordir2[2] = 0.0;
    VectorNormalize(&mut hordir2);
    //
    if (DotProduct(&hordir, &hordir2) as f64) < -0.5 && dist < 24.0 {
        return result;
    }
    //always use max speed when traveling through the air
    let speed: f32 = 800.0;
    //
    EA_Move(ms.client, &mut hordir, speed, &mut bl.ea);
    VectorCopy(&hordir, &mut result.movedir);
    //
    result
}

pub(crate) fn BotTravel_Ladder(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut dir: vec3_t = [0.0; 3];
    let mut viewdir: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0, 0.0, 0.0];
    let mut result = new_result();

    //
    VectorSubtract(&reach.end, &ms.origin, &mut dir);
    VectorNormalize(&mut dir);
    //set the ideal view angles, facing the ladder up or down
    viewdir[0] = dir[0];
    viewdir[1] = dir[1];
    viewdir[2] = 3.0 * dir[2];
    vectoangles(&viewdir, &mut result.ideal_viewangles);
    //elemantary action
    EA_Move(ms.client, &mut origin, 0.0, &mut bl.ea);
    EA_MoveForward(ms.client, &mut bl.ea);
    //set movement view flag so the AI can see the view is focussed
    result.flags |= MOVERESULT_MOVEMENTVIEW;
    //save the movement direction
    VectorCopy(&dir, &mut result.movedir);
    //
    result
}

pub(crate) fn BotTravel_Teleport(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //if the bot is being teleported
    if ms.moveflags & MFL_TELEPORTED != 0 {
        return result;
    }

    //walk straight to center of the teleporter
    VectorSubtract(&reach.start, &ms.origin, &mut hordir);
    if ms.moveflags & MFL_SWIMMING == 0 {
        hordir[2] = 0.0;
    }
    let dist = VectorNormalize(&mut hordir);
    //
    BotCheckBlocked(ms, &mut hordir, qtrue, &mut result, bl);

    if dist < 30.0 {
        EA_Move(ms.client, &mut hordir, 200.0, &mut bl.ea);
    } else {
        EA_Move(ms.client, &mut hordir, 400.0, &mut bl.ea);
    }

    if ms.moveflags & MFL_SWIMMING != 0 {
        result.flags |= MOVERESULT_SWIMVIEW;
    }

    VectorCopy(&hordir, &mut result.movedir);
    result
}

pub(crate) fn BotTravel_Elevator(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut dir: vec3_t = [0.0; 3];
    let mut dir1: vec3_t = [0.0; 3];
    let mut dir2: vec3_t = [0.0; 3];
    let mut hordir: vec3_t = [0.0; 3];
    let mut bottomcenter: vec3_t = [0.0; 3];
    let mut result = new_result();

    //if standing on the plat
    if BotOnMover(&mut ms.origin, ms.entitynum, reach, bl) != 0 {
        //if vertically not too far from the end point
        // abs() of the float difference, through int, as the C
        if (c_ftoi(ms.origin[2] - reach.end[2]).wrapping_abs() as f32) < bl.mv.sv_maxbarrier.value() {
            //move to the end point
            VectorSubtract(&reach.end, &ms.origin, &mut hordir);
            hordir[2] = 0.0;
            VectorNormalize(&mut hordir);
            if BotCheckBarrierJump(ms, &mut hordir, 100.0, bl) == 0 {
                EA_Move(ms.client, &mut hordir, 400.0, &mut bl.ea);
            }
            VectorCopy(&hordir, &mut result.movedir);
        }
        //if not really close to the center of the elevator
        else {
            MoverBottomCenter(reach, &mut bottomcenter, bl);
            VectorSubtract(&bottomcenter, &ms.origin, &mut hordir);
            hordir[2] = 0.0;
            let mut dist = VectorNormalize(&mut hordir);
            //
            if dist > 10.0 {
                //move to the center of the plat
                if dist > 100.0 {
                    dist = 100.0;
                }
                let speed = 400.0 - (400.0 - 4.0 * dist);
                //
                EA_Move(ms.client, &mut hordir, speed, &mut bl.ea);
                VectorCopy(&hordir, &mut result.movedir);
            }
        }
    } else {
        //if very near the reachability end
        VectorSubtract(&reach.end, &ms.origin, &mut dir);
        let mut dist = VectorLength(&dir);
        if dist < 64.0 {
            if dist > 60.0 {
                dist = 60.0;
            }
            let speed = 360.0 - (360.0 - 6.0 * dist);
            //
            if (ms.moveflags & MFL_SWIMMING != 0 || BotCheckBarrierJump(ms, &mut dir, 50.0, bl) == 0) && speed > 5.0 {
                EA_Move(ms.client, &mut dir, speed, &mut bl.ea);
            }
            VectorCopy(&dir, &mut result.movedir);
            //
            if ms.moveflags & MFL_SWIMMING != 0 {
                result.flags |= MOVERESULT_SWIMVIEW;
            }
            //stop using this reachability
            ms.reachability_time = 0.0;
            return result;
        }
        //get direction and distance to reachability start
        VectorSubtract(&reach.start, &ms.origin, &mut dir1);
        if ms.moveflags & MFL_SWIMMING == 0 {
            dir1[2] = 0.0;
        }
        let dist1 = VectorNormalize(&mut dir1);
        //if the elevator isn't down
        if MoverDown(reach, bl) == 0 {
            dist = dist1;
            VectorCopy(&dir1, &mut dir);
            //
            BotCheckBlocked(ms, &mut dir, qfalse, &mut result, bl);
            //
            if dist > 60.0 {
                dist = 60.0;
            }
            let speed = 360.0 - (360.0 - 6.0 * dist);
            //
            if ms.moveflags & MFL_SWIMMING == 0 && BotCheckBarrierJump(ms, &mut dir, 50.0, bl) == 0 && speed > 5.0 {
                EA_Move(ms.client, &mut dir, speed, &mut bl.ea);
            }
            VectorCopy(&dir, &mut result.movedir);
            //
            if ms.moveflags & MFL_SWIMMING != 0 {
                result.flags |= MOVERESULT_SWIMVIEW;
            }
            //this isn't a failure... just wait till the elevator comes down
            result.type_ = RESULTTYPE_ELEVATORUP;
            result.flags |= MOVERESULT_WAITING;
            return result;
        }
        //get direction and distance to elevator bottom center
        MoverBottomCenter(reach, &mut bottomcenter, bl);
        VectorSubtract(&bottomcenter, &ms.origin, &mut dir2);
        if ms.moveflags & MFL_SWIMMING == 0 {
            dir2[2] = 0.0;
        }
        let dist2 = VectorNormalize(&mut dir2);
        //if very close to the reachability start or
        //closer to the elevator center or
        //between reachability start and elevator center
        if dist1 < 20.0 || dist2 < dist1 || DotProduct(&dir1, &dir2) < 0.0 {
            dist = dist2;
            VectorCopy(&dir2, &mut dir);
        } else {
            //closer to the reachability start
            dist = dist1;
            VectorCopy(&dir1, &mut dir);
        }
        //
        BotCheckBlocked(ms, &mut dir, qfalse, &mut result, bl);
        //
        if dist > 60.0 {
            dist = 60.0;
        }
        let speed = 400.0 - (400.0 - 6.0 * dist);
        //
        if ms.moveflags & MFL_SWIMMING == 0 && BotCheckBarrierJump(ms, &mut dir, 50.0, bl) == 0 {
            EA_Move(ms.client, &mut dir, speed, &mut bl.ea);
        }
        VectorCopy(&dir, &mut result.movedir);
        //
        if ms.moveflags & MFL_SWIMMING != 0 {
            result.flags |= MOVERESULT_SWIMVIEW;
        }
    }
    result
}

pub(crate) fn BotFinishTravel_Elevator(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut bottomcenter: vec3_t = [0.0; 3];
    let mut bottomdir: vec3_t = [0.0; 3];
    let mut topdir: vec3_t = [0.0; 3];
    let result = new_result();

    //
    MoverBottomCenter(reach, &mut bottomcenter, bl);
    VectorSubtract(&bottomcenter, &ms.origin, &mut bottomdir);
    //
    VectorSubtract(&reach.end, &ms.origin, &mut topdir);
    //
    if (bottomdir[2] as f64).abs() < (topdir[2] as f64).abs() {
        VectorNormalize(&mut bottomdir);
        EA_Move(ms.client, &mut bottomdir, 300.0, &mut bl.ea);
    } else {
        VectorNormalize(&mut topdir);
        EA_Move(ms.client, &mut topdir, 300.0, &mut bl.ea);
    }
    result
}

pub(crate) fn BotFuncBobStartEnd(
    reach: &aas_reachability_t,
    start: &mut vec3_t,
    end: &mut vec3_t,
    origin: &mut vec3_t,
    bl: &mut BotLibState,
) {
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut mid: vec3_t = [0.0; 3];
    let angles: vec3_t = [0.0, 0.0, 0.0];

    let modelnum = reach.facenum & 0x0000FFFF;
    if AAS_OriginOfMoverWithModelNum(modelnum, origin, &mut bl.aas) == 0 {
        bprint!(PRT_MESSAGE, c"BotFuncBobStartEnd: no entity with model %d\n", modelnum);
        VectorSet(start, 0.0, 0.0, 0.0);
        VectorSet(end, 0.0, 0.0, 0.0);
        return;
    }
    AAS_BSPModelMinsMaxsOrigin(modelnum, &angles, &mut mins, &mut maxs, None);
    VectorAdd(&mins, &maxs, &mut mid);
    let m = mid;
    VectorScale_d(&m, 0.5, &mut mid);
    VectorCopy(&mid, start);
    VectorCopy(&mid, end);
    let spawnflags = reach.facenum >> 16;
    let mut num0 = reach.edgenum >> 16;
    if num0 > 0x00007FFF {
        num0 = (num0 as u32 | 0xFFFF0000) as c_int;
    }
    let mut num1 = reach.edgenum & 0x0000FFFF;
    if num1 > 0x00007FFF {
        num1 = (num1 as u32 | 0xFFFF0000) as c_int;
    }
    if spawnflags & 1 != 0 {
        start[0] = num0 as f32;
        end[0] = num1 as f32;
        //
        origin[0] += mid[0];
        origin[1] = mid[1];
        origin[2] = mid[2];
    } else if spawnflags & 2 != 0 {
        start[1] = num0 as f32;
        end[1] = num1 as f32;
        //
        origin[0] = mid[0];
        origin[1] += mid[1];
        origin[2] = mid[2];
    } else {
        start[2] = num0 as f32;
        end[2] = num1 as f32;
        //
        origin[0] = mid[0];
        origin[1] = mid[1];
        origin[2] += mid[2];
    }
}

pub(crate) fn BotTravel_FuncBobbing(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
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
    BotFuncBobStartEnd(reach, &mut bob_start, &mut bob_end, &mut bob_origin, bl);
    //if standing ontop of the func_bobbing
    if BotOnMover(&mut ms.origin, ms.entitynum, reach, bl) != 0 {
        //if near end point of reachability
        VectorSubtract(&bob_origin, &bob_end, &mut dir);
        if VectorLength(&dir) < 24.0 {
            //move to the end point
            VectorSubtract(&reach.end, &ms.origin, &mut hordir);
            hordir[2] = 0.0;
            VectorNormalize(&mut hordir);
            if BotCheckBarrierJump(ms, &mut hordir, 100.0, bl) == 0 {
                EA_Move(ms.client, &mut hordir, 400.0, &mut bl.ea);
            }
            VectorCopy(&hordir, &mut result.movedir);
        }
        //if not really close to the center of the elevator
        else {
            MoverBottomCenter(reach, &mut bottomcenter, bl);
            VectorSubtract(&bottomcenter, &ms.origin, &mut hordir);
            hordir[2] = 0.0;
            let mut dist = VectorNormalize(&mut hordir);
            //
            if dist > 10.0 {
                //move to the center of the plat
                if dist > 100.0 {
                    dist = 100.0;
                }
                let speed = 400.0 - (400.0 - 4.0 * dist);
                //
                EA_Move(ms.client, &mut hordir, speed, &mut bl.ea);
                VectorCopy(&hordir, &mut result.movedir);
            }
        }
    } else {
        //if very near the reachability end
        VectorSubtract(&reach.end, &ms.origin, &mut dir);
        let mut dist = VectorLength(&dir);
        if dist < 64.0 {
            if dist > 60.0 {
                dist = 60.0;
            }
            let speed = 360.0 - (360.0 - 6.0 * dist);
            //if swimming or no barrier jump
            if (ms.moveflags & MFL_SWIMMING != 0 || BotCheckBarrierJump(ms, &mut dir, 50.0, bl) == 0) && speed > 5.0 {
                EA_Move(ms.client, &mut dir, speed, &mut bl.ea);
            }
            VectorCopy(&dir, &mut result.movedir);
            //
            if ms.moveflags & MFL_SWIMMING != 0 {
                result.flags |= MOVERESULT_SWIMVIEW;
            }
            //stop using this reachability
            ms.reachability_time = 0.0;
            return result;
        }
        //get direction and distance to reachability start
        VectorSubtract(&reach.start, &ms.origin, &mut dir1);
        if ms.moveflags & MFL_SWIMMING == 0 {
            dir1[2] = 0.0;
        }
        let dist1 = VectorNormalize(&mut dir1);
        //if func_bobbing is Not it's start position
        VectorSubtract(&bob_origin, &bob_start, &mut dir);
        if VectorLength(&dir) > 16.0 {
            dist = dist1;
            VectorCopy(&dir1, &mut dir);
            //
            BotCheckBlocked(ms, &mut dir, qfalse, &mut result, bl);
            //
            if dist > 60.0 {
                dist = 60.0;
            }
            let speed = 360.0 - (360.0 - 6.0 * dist);
            //
            if ms.moveflags & MFL_SWIMMING == 0 && BotCheckBarrierJump(ms, &mut dir, 50.0, bl) == 0 && speed > 5.0 {
                EA_Move(ms.client, &mut dir, speed, &mut bl.ea);
            }
            VectorCopy(&dir, &mut result.movedir);
            //
            if ms.moveflags & MFL_SWIMMING != 0 {
                result.flags |= MOVERESULT_SWIMVIEW;
            }
            //this isn't a failure... just wait till the func_bobbing arrives
            result.type_ = RESULTTYPE_WAITFORFUNCBOBBING;
            result.flags |= MOVERESULT_WAITING;
            return result;
        }
        //get direction and distance to func_bob bottom center
        MoverBottomCenter(reach, &mut bottomcenter, bl);
        VectorSubtract(&bottomcenter, &ms.origin, &mut dir2);
        if ms.moveflags & MFL_SWIMMING == 0 {
            dir2[2] = 0.0;
        }
        let dist2 = VectorNormalize(&mut dir2);
        //if very close to the reachability start or
        //closer to the elevator center or
        //between reachability start and func_bobbing center
        if dist1 < 20.0 || dist2 < dist1 || DotProduct(&dir1, &dir2) < 0.0 {
            dist = dist2;
            VectorCopy(&dir2, &mut dir);
        } else {
            //closer to the reachability start
            dist = dist1;
            VectorCopy(&dir1, &mut dir);
        }
        //
        BotCheckBlocked(ms, &mut dir, qfalse, &mut result, bl);
        //
        if dist > 60.0 {
            dist = 60.0;
        }
        let speed = 400.0 - (400.0 - 6.0 * dist);
        //
        if ms.moveflags & MFL_SWIMMING == 0 && BotCheckBarrierJump(ms, &mut dir, 50.0, bl) == 0 {
            EA_Move(ms.client, &mut dir, speed, &mut bl.ea);
        }
        VectorCopy(&dir, &mut result.movedir);
        //
        if ms.moveflags & MFL_SWIMMING != 0 {
            result.flags |= MOVERESULT_SWIMVIEW;
        }
    }
    result
}

pub(crate) fn BotFinishTravel_FuncBobbing(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut bob_origin: vec3_t = [0.0; 3];
    let mut bob_start: vec3_t = [0.0; 3];
    let mut bob_end: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut hordir: vec3_t = [0.0; 3];
    let mut bottomcenter: vec3_t = [0.0; 3];
    let mut result = new_result();

    //
    BotFuncBobStartEnd(reach, &mut bob_start, &mut bob_end, &mut bob_origin, bl);
    //
    VectorSubtract(&bob_origin, &bob_end, &mut dir);
    let mut dist = VectorLength(&dir);
    //if the func_bobbing is near the end
    if dist < 16.0 {
        VectorSubtract(&reach.end, &ms.origin, &mut hordir);
        if ms.moveflags & MFL_SWIMMING == 0 {
            hordir[2] = 0.0;
        }
        dist = VectorNormalize(&mut hordir);
        //
        if dist > 60.0 {
            dist = 60.0;
        }
        let speed = 360.0 - (360.0 - 6.0 * dist);
        //
        // `dir`, the bobber's offset, as the C (see the module doc)
        if speed > 5.0 {
            EA_Move(ms.client, &mut dir, speed, &mut bl.ea);
        }
        VectorCopy(&dir, &mut result.movedir);
        //
        if ms.moveflags & MFL_SWIMMING != 0 {
            result.flags |= MOVERESULT_SWIMVIEW;
        }
    } else {
        MoverBottomCenter(reach, &mut bottomcenter, bl);
        VectorSubtract(&bottomcenter, &ms.origin, &mut hordir);
        if ms.moveflags & MFL_SWIMMING == 0 {
            hordir[2] = 0.0;
        }
        dist = VectorNormalize(&mut hordir);
        //
        if dist > 5.0 {
            //move to the center of the plat
            if dist > 100.0 {
                dist = 100.0;
            }
            let speed = 400.0 - (400.0 - 4.0 * dist);
            //
            EA_Move(ms.client, &mut hordir, speed, &mut bl.ea);
            VectorCopy(&hordir, &mut result.movedir);
        }
    }
    result
}

// 0  no valid grapple hook visible
// 1  the grapple hook is still flying
// 2  the grapple hooked into a wall
pub(crate) fn GrappleState(ms: &mut bot_movestate_t, _reach: &aas_reachability_t, bl: &mut BotLibState) -> c_int {
    let mut entinfo: aas_entityinfo_t = Default::default();

    //if the grapple hook is pulling
    if ms.moveflags & MFL_GRAPPLEPULL != 0 {
        return 2;
    }
    //check for a visible grapple missile entity
    //or visible grapple entity
    let mut i = AAS_NextEntity(0, &mut bl.aas);
    while i != 0 {
        if AAS_EntityType(i, &mut bl.aas) == c_ftoi(bl.mv.entitytypemissile.value()) {
            AAS_EntityInfo(i, &mut entinfo, &mut bl.aas);
            if entinfo.weapon == c_ftoi(bl.mv.weapindex_grapple.value()) {
                return 1;
            }
        }
        i = AAS_NextEntity(i, &mut bl.aas);
    }
    //no valid grapple at all
    0
}

pub(crate) fn BotResetGrapple(ms: &mut bot_movestate_t, bl: &mut BotLibState) {
    let mut reach: aas_reachability_t = Default::default();

    AAS_ReachabilityFromNum(ms.lastreachnum, &mut reach, &mut bl.aas);
    //if not using the grapple hook reachability anymore
    if (reach.traveltype & TRAVELTYPE_MASK) != TRAVEL_GRAPPLEHOOK
        && (ms.moveflags & MFL_ACTIVEGRAPPLE != 0 || ms.grapplevisible_time != 0.0)
    {
        if bl.mv.offhandgrapple.value() != 0.0 {
            EA_Command(ms.client, &bl.mv.cmd_grappleoff.string());
        }
        ms.moveflags &= !MFL_ACTIVEGRAPPLE;
        ms.grapplevisible_time = 0.0;
    }
}

pub(crate) fn BotTravel_Grapple(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut dir: vec3_t = [0.0; 3];
    let mut viewdir: vec3_t = [0.0; 3];
    let mut org: vec3_t = [0.0; 3];
    let mut result = new_result();

    //
    if ms.moveflags & MFL_GRAPPLERESET != 0 {
        if bl.mv.offhandgrapple.value() != 0.0 {
            EA_Command(ms.client, &bl.mv.cmd_grappleoff.string());
        }
        ms.moveflags &= !MFL_ACTIVEGRAPPLE;
        return result;
    }
    //
    if c_ftoi(bl.mv.offhandgrapple.value()) == 0 {
        result.weapon = c_ftoi(bl.mv.weapindex_grapple.value());
        result.flags |= MOVERESULT_MOVEMENTWEAPON;
    }
    //
    if ms.moveflags & MFL_ACTIVEGRAPPLE != 0 {
        //
        let state = GrappleState(ms, reach, bl);
        //
        VectorSubtract(&reach.end, &ms.origin, &mut dir);
        dir[2] = 0.0;
        let dist = VectorLength(&dir);
        //if very close to the grapple end or the grappled is hooked and
        //the bot doesn't get any closer
        if state != 0 && dist < 48.0 {
            if ms.lastgrappledist - dist < 1.0 {
                if bl.mv.offhandgrapple.value() != 0.0 {
                    EA_Command(ms.client, &bl.mv.cmd_grappleoff.string());
                }
                ms.moveflags &= !MFL_ACTIVEGRAPPLE;
                ms.moveflags |= MFL_GRAPPLERESET;
                ms.reachability_time = 0.0; //end the reachability
                return result;
            }
        }
        //if no valid grapple at all, or the grapple hooked and the bot
        //isn't moving anymore
        else if state == 0 || (state == 2 && dist > ms.lastgrappledist - 2.0) {
            if (ms.grapplevisible_time as f64) < AAS_Time(&mut bl.aas) as f64 - 0.4 {
                if bl.mv.offhandgrapple.value() != 0.0 {
                    EA_Command(ms.client, &bl.mv.cmd_grappleoff.string());
                }
                ms.moveflags &= !MFL_ACTIVEGRAPPLE;
                ms.moveflags |= MFL_GRAPPLERESET;
                ms.reachability_time = 0.0; //end the reachability
                return result;
            }
        } else {
            ms.grapplevisible_time = AAS_Time(&mut bl.aas);
        }
        //
        if c_ftoi(bl.mv.offhandgrapple.value()) == 0 {
            EA_Attack(ms.client, &mut bl.ea);
        }
        //remember the current grapple distance
        ms.lastgrappledist = dist;
    } else {
        //
        ms.grapplevisible_time = AAS_Time(&mut bl.aas);
        //
        VectorSubtract(&reach.start, &ms.origin, &mut dir);
        if ms.moveflags & MFL_SWIMMING == 0 {
            dir[2] = 0.0;
        }
        VectorAdd(&ms.origin, &ms.viewoffset, &mut org);
        VectorSubtract(&reach.end, &org, &mut viewdir);
        //
        let dist = VectorNormalize(&mut dir);
        vectoangles(&viewdir, &mut result.ideal_viewangles);
        result.flags |= MOVERESULT_MOVEMENTVIEW;
        //
        if dist < 5.0
            && (AngleDiff(result.ideal_viewangles[0], ms.viewangles[0]) as f64).abs() < 2.0
            && (AngleDiff(result.ideal_viewangles[1], ms.viewangles[1]) as f64).abs() < 2.0
        {
            //check if the grapple missile path is clear
            VectorAdd(&ms.origin, &ms.viewoffset, &mut org);
            let trace = AAS_Trace(&org, &ZERO3, &ZERO3, &reach.end, ms.entitynum, CONTENTS_SOLID);
            VectorSubtract(&reach.end, &trace.endpos, &mut dir);
            if VectorLength(&dir) > 16.0 {
                result.failure = qtrue;
                return result;
            }
            //activate the grapple
            if bl.mv.offhandgrapple.value() != 0.0 {
                EA_Command(ms.client, &bl.mv.cmd_grappleon.string());
            } else {
                EA_Attack(ms.client, &mut bl.ea);
            }
            ms.moveflags |= MFL_ACTIVEGRAPPLE;
            ms.lastgrappledist = 999999.0;
        } else {
            let speed = if dist < 70.0 { 300.0 - (300.0 - 4.0 * dist) } else { 400.0 };
            //
            BotCheckBlocked(ms, &mut dir, qtrue, &mut result, bl);
            //elemantary action move in direction
            EA_Move(ms.client, &mut dir, speed, &mut bl.ea);
            VectorCopy(&dir, &mut result.movedir);
        }
        //if in another area before actually grappling
        let areanum = AAS_PointAreaNum(&mut ms.origin, &mut bl.aas);
        if areanum != 0 && areanum != ms.reachareanum {
            ms.reachability_time = 0.0;
        }
    }
    result
}

/// BotTravel_RocketJump and BotTravel_BFGJump, the same but for the
/// weapon and for the rocket jump's view angles set before the test.
fn weapon_jump(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    weapindex: LibVarRef,
    rocket: bool,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //
    hordir[0] = reach.start[0] - ms.origin[0];
    hordir[1] = reach.start[1] - ms.origin[1];
    hordir[2] = 0.0;
    //
    let mut dist = VectorNormalize(&mut hordir);
    if rocket {
        //look in the movement direction
        vectoangles(&hordir, &mut result.ideal_viewangles);
        //look straight down
        result.ideal_viewangles[PITCH] = 90.0;
    }
    //
    if dist < 5.0
        && (AngleDiff(result.ideal_viewangles[0], ms.viewangles[0]) as f64).abs() < 5.0
        && (AngleDiff(result.ideal_viewangles[1], ms.viewangles[1]) as f64).abs() < 5.0
    {
        hordir[0] = reach.end[0] - ms.origin[0];
        hordir[1] = reach.end[1] - ms.origin[1];
        hordir[2] = 0.0;
        VectorNormalize(&mut hordir);
        //elemantary action jump
        EA_Jump(ms.client, &mut bl.ea);
        EA_Attack(ms.client, &mut bl.ea);
        EA_Move(ms.client, &mut hordir, 800.0, &mut bl.ea);
        //
        ms.jumpreach = ms.lastreachnum;
    } else {
        if dist > 80.0 {
            dist = 80.0;
        }
        let speed = 400.0 - (400.0 - 5.0 * dist);
        EA_Move(ms.client, &mut hordir, speed, &mut bl.ea);
    }
    //look in the movement direction
    vectoangles(&hordir, &mut result.ideal_viewangles);
    //look straight down
    result.ideal_viewangles[PITCH] = 90.0;
    //set the view angles directly
    EA_View(ms.client, &mut result.ideal_viewangles, &mut bl.ea);
    //view is important for the movment
    result.flags |= MOVERESULT_MOVEMENTVIEWSET;
    //select the rocket launcher
    EA_SelectWeapon(ms.client, c_ftoi(weapindex.value()), &mut bl.ea);
    //weapon is used for movement
    result.weapon = c_ftoi(weapindex.value());
    result.flags |= MOVERESULT_MOVEMENTWEAPON;
    //
    VectorCopy(&hordir, &mut result.movedir);
    //
    result
}

pub(crate) fn BotTravel_RocketJump(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    weapon_jump(ms, reach, bl.mv.weapindex_rocketlauncher, true, bl)
}

/// Tests the view angles before setting them (zero, see the module doc).
pub(crate) fn BotTravel_BFGJump(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    weapon_jump(ms, reach, bl.mv.weapindex_bfg10k, false, bl)
}

pub(crate) fn BotFinishTravel_WeaponJump(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut speed: f32 = 0.0;
    let mut result = new_result();

    //if not jumped yet
    if ms.jumpreach == 0 {
        return result;
    }
    //
    if BotAirControl(&mut ms.origin, &mut ms.velocity, &reach.end, &mut hordir, &mut speed, bl) == 0 {
        //go straight to the reachability end
        VectorSubtract(&reach.end, &ms.origin, &mut hordir);
        hordir[2] = 0.0;
        VectorNormalize(&mut hordir);
        speed = 400.0;
    }
    //
    EA_Move(ms.client, &mut hordir, speed, &mut bl.ea);
    VectorCopy(&hordir, &mut result.movedir);
    //
    result
}

pub(crate) fn BotTravel_JumpPad(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //first walk straight to the reachability start
    hordir[0] = reach.start[0] - ms.origin[0];
    hordir[1] = reach.start[1] - ms.origin[1];
    hordir[2] = 0.0;
    VectorNormalize(&mut hordir);
    //
    BotCheckBlocked(ms, &mut hordir, qtrue, &mut result, bl);
    let speed: f32 = 400.0;
    //elemantary action move in direction
    EA_Move(ms.client, &mut hordir, speed, &mut bl.ea);
    VectorCopy(&hordir, &mut result.movedir);
    //
    result
}

pub(crate) fn BotFinishTravel_JumpPad(
    ms: &mut bot_movestate_t,
    reach: &aas_reachability_t,
    bl: &mut BotLibState,
) -> bot_moveresult_t {
    let mut hordir: vec3_t = [0.0; 3];
    let mut speed: f32 = 0.0;
    let mut result = new_result();

    if BotAirControl(&mut ms.origin, &mut ms.velocity, &reach.end, &mut hordir, &mut speed, bl) == 0 {
        hordir[0] = reach.end[0] - ms.origin[0];
        hordir[1] = reach.end[1] - ms.origin[1];
        hordir[2] = 0.0;
        VectorNormalize(&mut hordir);
        speed = 400.0;
    }
    BotCheckBlocked(ms, &mut hordir, qtrue, &mut result, bl);
    //elemantary action move in direction
    EA_Move(ms.client, &mut hordir, speed, &mut bl.ea);
    VectorCopy(&hordir, &mut result.movedir);
    //
    result
}

// time before the reachability times out
pub(crate) fn BotReachabilityTime(reach: &aas_reachability_t) -> c_int {
    match reach.traveltype & TRAVELTYPE_MASK {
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
            bprint!(PRT_ERROR, c"travel type %d not implemented yet\n", reach.traveltype);
            8
        }
    }
}

pub(crate) fn BotMoveInGoalArea(ms: &mut bot_movestate_t, goal: &bot_goal_t, bl: &mut BotLibState) -> bot_moveresult_t {
    let mut dir: vec3_t = [0.0; 3];
    let mut result = new_result();

    //walk straight to the goal origin
    dir[0] = goal.origin[0] - ms.origin[0];
    dir[1] = goal.origin[1] - ms.origin[1];
    if ms.moveflags & MFL_SWIMMING != 0 {
        dir[2] = goal.origin[2] - ms.origin[2];
        result.traveltype = TRAVEL_SWIM;
    } else {
        dir[2] = 0.0;
        result.traveltype = TRAVEL_WALK;
    }
    //
    let mut dist = VectorNormalize(&mut dir);
    if dist > 100.0 {
        dist = 100.0;
    }
    let mut speed = 400.0 - (400.0 - 4.0 * dist);
    if speed < 10.0 {
        speed = 0.0;
    }
    //
    BotCheckBlocked(ms, &mut dir, qtrue, &mut result, bl);
    //elemantary action move in direction
    EA_Move(ms.client, &mut dir, speed, &mut bl.ea);
    VectorCopy(&dir, &mut result.movedir);
    //
    if ms.moveflags & MFL_SWIMMING != 0 {
        vectoangles(&dir, &mut result.ideal_viewangles);
        result.flags |= MOVERESULT_SWIMVIEW;
    }
    //
    ms.lastreachnum = 0;
    ms.lastareanum = 0;
    ms.lastgoalareanum = goal.areanum;
    VectorCopy(&ms.origin, &mut ms.lastorigin);
    //
    result
}

pub(crate) fn BotMoveToGoal(
    result: &mut bot_moveresult_t,
    movestate: c_int,
    goal: &bot_goal_t,
    travelflags: c_int,
    bl: &mut BotLibState,
) {
    BotClearMoveResult(result);
    //
    let Some(mut ms) = BotMoveStateFromHandle(movestate, &mut bl.mv) else { return };
    move_to_goal(result, &mut ms, goal, travelflags, bl);
    BotMoveStatePutBack(movestate, ms, &mut bl.mv);
}

fn move_to_goal(
    result: &mut bot_moveresult_t,
    ms: &mut bot_movestate_t,
    goal: &bot_goal_t,
    travelflags: c_int,
    bl: &mut BotLibState,
) {
    let mut reach: aas_reachability_t = Default::default();
    let mut lastreach: aas_reachability_t = Default::default();

    //reset the grapple before testing if the bot has a valid goal
    //because the bot could loose all it's goals when stuck to a wall
    BotResetGrapple(ms, bl);
    //remove some of the move flags
    ms.moveflags &= !(MFL_SWIMMING | MFL_AGAINSTLADDER);
    //set some of the move flags
    //NOTE: the MFL_ONGROUND flag is also set in the higher AI
    if AAS_OnGround(&mut ms.origin, ms.presencetype, ms.entitynum, &mut bl.aas) != 0 {
        ms.moveflags |= MFL_ONGROUND;
    }
    //
    if ms.moveflags & MFL_ONGROUND != 0 {
        let ent = BotOnTopOfEntity(ms, bl);

        if ent != -1 {
            let modelnum = AAS_EntityModelindex(ent, &mut bl.aas);
            if modelnum >= 0 && modelnum < MAX_MODELS as c_int {
                let modeltype = bl.mv.modeltypes[modelnum as usize];

                if modeltype == MODELTYPE_FUNC_PLAT {
                    AAS_ReachabilityFromNum(ms.lastreachnum, &mut reach, &mut bl.aas);
                    //if the bot is Not using the elevator
                    if (reach.traveltype & TRAVELTYPE_MASK) != TRAVEL_ELEVATOR ||
                        //NOTE: the face number is the plat model number
                        (reach.facenum & 0x0000FFFF) != modelnum
                    {
                        let reachnum = AAS_NextModelReachability(0, modelnum, &mut bl.aas);
                        if reachnum != 0 {
                            AAS_ReachabilityFromNum(reachnum, &mut reach, &mut bl.aas);
                            ms.lastreachnum = reachnum;
                            ms.reachability_time = AAS_Time(&mut bl.aas) + BotReachabilityTime(&mut reach) as f32;
                        } else {
                            if bot_developer() != 0 {
                                bprint!(PRT_MESSAGE, c"client %d: on func_plat without reachability\n", ms.client);
                            }
                            result.blocked = qtrue;
                            result.blockentity = ent;
                            result.flags |= MOVERESULT_ONTOPOFOBSTACLE;
                            return;
                        }
                    }
                    result.flags |= MOVERESULT_ONTOPOF_ELEVATOR;
                } else if modeltype == MODELTYPE_FUNC_BOB {
                    AAS_ReachabilityFromNum(ms.lastreachnum, &mut reach, &mut bl.aas);
                    //if the bot is Not using the func bobbing
                    if (reach.traveltype & TRAVELTYPE_MASK) != TRAVEL_FUNCBOB ||
                        //NOTE: the face number is the func_bobbing model number
                        (reach.facenum & 0x0000FFFF) != modelnum
                    {
                        let reachnum = AAS_NextModelReachability(0, modelnum, &mut bl.aas);
                        if reachnum != 0 {
                            AAS_ReachabilityFromNum(reachnum, &mut reach, &mut bl.aas);
                            ms.lastreachnum = reachnum;
                            ms.reachability_time = AAS_Time(&mut bl.aas) + BotReachabilityTime(&mut reach) as f32;
                        } else {
                            if bot_developer() != 0 {
                                bprint!(PRT_MESSAGE, c"client %d: on func_bobbing without reachability\n", ms.client);
                            }
                            result.blocked = qtrue;
                            result.blockentity = ent;
                            result.flags |= MOVERESULT_ONTOPOFOBSTACLE;
                            return;
                        }
                    }
                    result.flags |= MOVERESULT_ONTOPOF_FUNCBOB;
                } else if modeltype == MODELTYPE_FUNC_STATIC || modeltype == MODELTYPE_FUNC_DOOR {
                    // check if ontop of a door bridge ?
                    ms.areanum = BotFuzzyPointReachabilityArea(&mut ms.origin, bl);
                    // if not in a reachability area
                    if AAS_AreaReachability(ms.areanum, &mut bl.aas) == 0 {
                        result.blocked = qtrue;
                        result.blockentity = ent;
                        result.flags |= MOVERESULT_ONTOPOFOBSTACLE;
                        return;
                    }
                } else {
                    result.blocked = qtrue;
                    result.blockentity = ent;
                    result.flags |= MOVERESULT_ONTOPOFOBSTACLE;
                    return;
                }
            }
        }
    }
    //if swimming
    if AAS_Swimming(&mut ms.origin, &mut bl.aas) != 0 {
        ms.moveflags |= MFL_SWIMMING;
    }
    //if against a ladder
    if AAS_AgainstLadder(&mut ms.origin, &mut bl.aas) != 0 {
        ms.moveflags |= MFL_AGAINSTLADDER;
    }
    //if the bot is on the ground, swimming or against a ladder
    if ms.moveflags & (MFL_ONGROUND | MFL_SWIMMING | MFL_AGAINSTLADDER) != 0 {
        //
        AAS_ReachabilityFromNum(ms.lastreachnum, &mut lastreach, &mut bl.aas);
        //reachability area the bot is in
        ms.areanum = BotFuzzyPointReachabilityArea(&mut ms.origin, bl);
        //
        if ms.areanum == 0 {
            result.failure = qtrue;
            result.blocked = qtrue;
            result.blockentity = 0;
            result.type_ = RESULTTYPE_INSOLIDAREA;
            return;
        }
        //if the bot is in the goal area
        if ms.areanum == goal.areanum {
            *result = BotMoveInGoalArea(ms, goal, bl);
            return;
        }
        //assume we can use the reachability from the last frame
        let mut reachnum = ms.lastreachnum;
        //if there is a last reachability
        if reachnum != 0 {
            AAS_ReachabilityFromNum(reachnum, &mut reach, &mut bl.aas);
            //check if the reachability is still valid
            if AAS_TravelFlagForType(reach.traveltype, &mut bl.aas) & travelflags == 0 {
                reachnum = 0;
            }
            //special grapple hook case
            else if (reach.traveltype & TRAVELTYPE_MASK) == TRAVEL_GRAPPLEHOOK {
                if ms.reachability_time < AAS_Time(&mut bl.aas) || ms.moveflags & MFL_GRAPPLERESET != 0 {
                    reachnum = 0;
                }
            }
            //special elevator case
            else if (reach.traveltype & TRAVELTYPE_MASK) == TRAVEL_ELEVATOR
                || (reach.traveltype & TRAVELTYPE_MASK) == TRAVEL_FUNCBOB
            {
                // the same flag twice, as the C (see the module doc)
                if result.flags & MOVERESULT_ONTOPOF_FUNCBOB != 0 || result.flags & MOVERESULT_ONTOPOF_FUNCBOB != 0 {
                    ms.reachability_time = AAS_Time(&mut bl.aas) + 5.0;
                }
                //if the bot was going for an elevator and reached the reachability area
                if ms.areanum == reach.areanum || ms.reachability_time < AAS_Time(&mut bl.aas) {
                    reachnum = 0;
                }
            } else {
                //if the goal area changed or the reachability timed out
                //or the area changed
                if ms.lastgoalareanum != goal.areanum
                    || ms.reachability_time < AAS_Time(&mut bl.aas)
                    || ms.lastareanum != ms.areanum
                {
                    reachnum = 0;
                }
            }
        }
        let mut resultflags: c_int = 0;
        //if the bot needs a new reachability
        if reachnum == 0 {
            //if the area has no reachability links (only reported with DEBUG)
            AAS_AreaReachability(ms.areanum, &mut bl.aas);
            //get a new reachability leading towards the goal
            reachnum = BotGetReachabilityToGoal(
                &mut ms.origin,
                ms.areanum,
                ms.lastgoalareanum,
                ms.lastareanum,
                &ms.avoidreach,
                &ms.avoidreachtimes,
                &ms.avoidreachtries,
                goal,
                travelflags,
                travelflags,
                &ms.avoidspots[..ms.numavoidspots as usize],
                Some(&mut resultflags),
                bl,
            );
            //the area number the reachability starts in
            ms.reachareanum = ms.areanum;
            //reset some state variables
            ms.jumpreach = 0; //for TRAVEL_JUMP
            ms.moveflags &= !MFL_GRAPPLERESET; //for TRAVEL_GRAPPLEHOOK
                                               //if there is a reachability to the goal
            if reachnum != 0 {
                AAS_ReachabilityFromNum(reachnum, &mut reach, &mut bl.aas);
                //set a timeout for this reachability
                ms.reachability_time = AAS_Time(&mut bl.aas) + BotReachabilityTime(&mut reach) as f32;
                //
                //add the reachability to the reachabilities to avoid for a while
                BotAddToAvoidReach(ms, reachnum, AVOIDREACH_TIME, bl);
            }
        }
        //
        ms.lastreachnum = reachnum;
        ms.lastgoalareanum = goal.areanum;
        ms.lastareanum = ms.areanum;
        //if the bot has a reachability
        if reachnum != 0 {
            //get the reachability from the number
            AAS_ReachabilityFromNum(reachnum, &mut reach, &mut bl.aas);
            result.traveltype = reach.traveltype;
            //
            let r = &reach;
            match reach.traveltype & TRAVELTYPE_MASK {
                TRAVEL_WALK => *result = BotTravel_Walk(ms, r, bl),
                TRAVEL_CROUCH => *result = BotTravel_Crouch(ms, r, bl),
                TRAVEL_BARRIERJUMP => *result = BotTravel_BarrierJump(ms, r, bl),
                TRAVEL_LADDER => *result = BotTravel_Ladder(ms, r, bl),
                TRAVEL_WALKOFFLEDGE => *result = BotTravel_WalkOffLedge(ms, r, bl),
                TRAVEL_JUMP => *result = BotTravel_Jump(ms, r, bl),
                TRAVEL_SWIM => *result = BotTravel_Swim(ms, r, bl),
                TRAVEL_WATERJUMP => *result = BotTravel_WaterJump(ms, r, bl),
                TRAVEL_TELEPORT => *result = BotTravel_Teleport(ms, r, bl),
                TRAVEL_ELEVATOR => *result = BotTravel_Elevator(ms, r, bl),
                TRAVEL_GRAPPLEHOOK => *result = BotTravel_Grapple(ms, r, bl),
                TRAVEL_ROCKETJUMP => *result = BotTravel_RocketJump(ms, r, bl),
                TRAVEL_BFGJUMP => *result = BotTravel_BFGJump(ms, r, bl),
                TRAVEL_JUMPPAD => *result = BotTravel_JumpPad(ms, r, bl),
                TRAVEL_FUNCBOB => *result = BotTravel_FuncBobbing(ms, r, bl),
                _ => {
                    bprint!(PRT_FATAL, c"travel type %d not implemented yet\n", reach.traveltype & TRAVELTYPE_MASK);
                }
            }
            result.traveltype = reach.traveltype;
            result.flags |= resultflags;
        } else {
            result.failure = qtrue;
            result.flags |= resultflags;
            // the C clears `reach` here for its DEBUG report only
        }
    } else {
        let mut areas = [0 as c_int; 16];
        let mut end: vec3_t = [0.0; 3];

        //special handling of jump pads when the bot uses a jump pad without knowing it
        let mut foundjumppad = qfalse;
        VectorMA(&ms.origin, -2.0 * ms.thinktime, &ms.velocity, &mut end);
        let numareas = AAS_TraceAreas(&ms.origin, &end, &mut areas, None, &mut bl.aas);
        let mut i = numareas - 1;
        while i >= 0 {
            let area = areas[i as usize];
            if AAS_AreaJumpPad(area, &mut bl.aas) != 0 {
                foundjumppad = qtrue;
                let mut lastreachnum = BotGetReachabilityToGoal(
                    &mut end,
                    area,
                    ms.lastgoalareanum,
                    ms.lastareanum,
                    &ms.avoidreach,
                    &ms.avoidreachtimes,
                    &ms.avoidreachtries,
                    goal,
                    travelflags,
                    TFL_JUMPPAD,
                    &ms.avoidspots[..ms.numavoidspots as usize],
                    None,
                    bl,
                );
                if lastreachnum != 0 {
                    ms.lastreachnum = lastreachnum;
                    ms.lastareanum = area;
                    break;
                } else {
                    lastreachnum = AAS_NextAreaReachability(area, 0, &mut bl.aas);
                    while lastreachnum != 0 {
                        //get the reachability from the number
                        AAS_ReachabilityFromNum(lastreachnum, &mut reach, &mut bl.aas);
                        if (reach.traveltype & TRAVELTYPE_MASK) == TRAVEL_JUMPPAD {
                            ms.lastreachnum = lastreachnum;
                            ms.lastareanum = area;
                            break;
                        }
                        lastreachnum = AAS_NextAreaReachability(area, lastreachnum, &mut bl.aas);
                    }
                    if lastreachnum != 0 {
                        break;
                    }
                }
            }
            i -= 1;
        }
        //if a jumppad is found with the trace but no reachability is found
        if bot_developer() != 0 && foundjumppad != 0 && ms.lastreachnum == 0 {
            bprint!(PRT_MESSAGE, c"client %d didn't find jumppad reachability\n", ms.client);
        }
        //
        if ms.lastreachnum != 0 {
            AAS_ReachabilityFromNum(ms.lastreachnum, &mut reach, &mut bl.aas);
            result.traveltype = reach.traveltype;
            //
            let r = &reach;
            match reach.traveltype & TRAVELTYPE_MASK {
                TRAVEL_WALK => *result = BotTravel_Walk(ms, r, bl), //BotFinishTravel_Walk(ms, &reach, bl); break;
                TRAVEL_CROUCH => { /*do nothing*/ }
                TRAVEL_BARRIERJUMP => *result = BotFinishTravel_BarrierJump(ms, r, bl),
                TRAVEL_LADDER => *result = BotTravel_Ladder(ms, r, bl),
                TRAVEL_WALKOFFLEDGE => *result = BotFinishTravel_WalkOffLedge(ms, r, bl),
                TRAVEL_JUMP => *result = BotFinishTravel_Jump(ms, r, bl),
                TRAVEL_SWIM => *result = BotTravel_Swim(ms, r, bl),
                TRAVEL_WATERJUMP => *result = BotFinishTravel_WaterJump(ms, r, bl),
                TRAVEL_TELEPORT => { /*do nothing*/ }
                TRAVEL_ELEVATOR => *result = BotFinishTravel_Elevator(ms, r, bl),
                TRAVEL_GRAPPLEHOOK => *result = BotTravel_Grapple(ms, r, bl),
                TRAVEL_ROCKETJUMP | TRAVEL_BFGJUMP => *result = BotFinishTravel_WeaponJump(ms, r, bl),
                TRAVEL_JUMPPAD => *result = BotFinishTravel_JumpPad(ms, r, bl),
                TRAVEL_FUNCBOB => *result = BotFinishTravel_FuncBobbing(ms, r, bl),
                _ => {
                    bprint!(
                        PRT_FATAL,
                        c"(last) travel type %d not implemented yet\n",
                        reach.traveltype & TRAVELTYPE_MASK
                    );
                }
            }
            result.traveltype = reach.traveltype;
        }
    }
    //FIXME: is it right to do this here?
    if result.blocked != 0 {
        ms.reachability_time -= 10.0 * ms.thinktime;
    }
    //copy the last origin
    VectorCopy(&ms.origin, &mut ms.lastorigin);
}

pub(crate) fn BotResetAvoidReach(movestate: c_int, mv: &mut MoveState) {
    let Some(mut ms) = BotMoveStateFromHandle(movestate, mv) else { return };
    ms.avoidreach = [0; MAX_AVOIDREACH_U];
    ms.avoidreachtimes = [0.0; MAX_AVOIDREACH_U];
    ms.avoidreachtries = [0; MAX_AVOIDREACH_U];
    BotMoveStatePutBack(movestate, ms, mv);
}

pub(crate) fn BotResetLastAvoidReach(movestate: c_int, mv: &mut MoveState) {
    let Some(mut ms) = BotMoveStateFromHandle(movestate, mv) else { return };
    let mut latesttime: f32 = 0.0;
    let mut latest = 0usize;
    for i in 0..MAX_AVOIDREACH_U {
        if ms.avoidreachtimes[i] > latesttime {
            latesttime = ms.avoidreachtimes[i];
            latest = i;
        }
    }
    if latesttime != 0.0 {
        ms.avoidreachtimes[latest] = 0.0;
        if ms.avoidreachtries[latest] > 0 {
            ms.avoidreachtries[latest] -= 1;
        }
    }
    BotMoveStatePutBack(movestate, ms, mv);
}

pub(crate) fn BotResetMoveState(movestate: c_int, mv: &mut MoveState) {
    let Some(mut ms) = BotMoveStateFromHandle(movestate, mv) else { return };
    *ms = bot_movestate_t::default();
    BotMoveStatePutBack(movestate, ms, mv);
}

pub(crate) fn BotSetupMoveAI(bl: &mut BotLibState) -> c_int {
    BotSetBrushModelTypes(bl);
    bl.mv.sv_maxstep = LibVar(c"sv_step", c"18");
    bl.mv.sv_maxbarrier = LibVar(c"sv_maxbarrier", c"32");
    bl.mv.sv_gravity = LibVar(c"sv_gravity", c"800");
    bl.mv.weapindex_rocketlauncher = LibVar(c"weapindex_rocketlauncher", c"5");
    bl.mv.weapindex_bfg10k = LibVar(c"weapindex_bfg10k", c"9");
    bl.mv.weapindex_grapple = LibVar(c"weapindex_grapple", c"10");
    bl.mv.entitytypemissile = LibVar(c"entitytypemissile", c"3");
    bl.mv.offhandgrapple = LibVar(c"offhandgrapple", c"0");
    bl.mv.cmd_grappleon = LibVar(c"cmd_grappleon", c"grappleon");
    bl.mv.cmd_grappleoff = LibVar(c"cmd_grappleoff", c"grappleoff");
    BLERR_NOERROR
}

pub(crate) fn BotShutdownMoveAI(mv: &mut MoveState) {
    for i in 1..=MAX_CLIENTS {
        mv.botmovestates[i] = None;
    }
}
