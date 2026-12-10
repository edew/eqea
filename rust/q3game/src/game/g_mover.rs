//! g_mover.c: movers. The pushing code (G_MoverPush and the pushed[]
//! stack that backs a blocked move out), the binary movers (doors, plats,
//! buttons) and their triggers, trains and path corners, and the static,
//! rotating, bobbing and pendulum brush models.
//!
//! Every float step is the C's: f32 where the C computes in float, f64
//! where a double enters (`1000.0 / trDuration`, the `0.5` of the plat
//! trigger, the pendulum's `M_PI` and `sqrt`), narrowed where the C stores.
//!
//! Found in the C:
//! - G_TryPushingEntity checks `pushed_p > &pushed[MAX_GENTITIES]`, which
//!   lets a push write one entry past the end of pushed[]. Here the check
//!   is `>=`: the same G_Error one entry earlier instead of the overrun.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/*
===============================================================================

PUSHMOVE

===============================================================================
*/

#[repr(C)]
#[derive(Clone, Copy)]
pub struct pushed_t {
    pub ent: *mut gentity_t,
    pub origin: vec3_t,
    pub angles: vec3_t,
    pub deltayaw: f32,
}

/*
============
G_TestEntityPosition

============
*/
pub unsafe extern "C" fn G_TestEntityPosition(ent: *mut gentity_t) -> *mut gentity_t {
    let tr: trace_t;
    let mask: c_int;

    if (*ent).clipmask != 0 {
        mask = (*ent).clipmask;
    } else {
        mask = MASK_SOLID;
    }
    if !(*ent).client.is_null() {
        tr = trap_Trace(&(*(*ent).client).ps.origin, Some(&(*ent).r.mins), Some(&(*ent).r.maxs), &(*(*ent).client).ps.origin, (*ent).s.number, mask);
    } else {
        tr = trap_Trace(&(*ent).s.pos.trBase, Some(&(*ent).r.mins), Some(&(*ent).r.maxs), &(*ent).s.pos.trBase, (*ent).s.number, mask);
    }

    if tr.startsolid != 0 {
        return g_ent(tr.entityNum);
    }

    null_mut()
}

/*
================
G_CreateRotationMatrix
================
*/
pub unsafe extern "C" fn G_CreateRotationMatrix(angles: *mut vec_t, matrix: *mut vec3_t) {
    AngleVectors(angles, (*matrix).as_mut_ptr(), (*matrix.add(1)).as_mut_ptr(), (*matrix.add(2)).as_mut_ptr());
    VectorInverse((*matrix.add(1)).as_mut_ptr());
}

/*
================
G_TransposeMatrix
================
*/
pub unsafe extern "C" fn G_TransposeMatrix(matrix: *mut vec3_t, transpose: *mut vec3_t) {
    for i in 0..3 {
        for j in 0..3 {
            (*transpose.add(i))[j] = (*matrix.add(j))[i];
        }
    }
}

/*
================
G_RotatePoint
================
*/
pub unsafe extern "C" fn G_RotatePoint(point: *mut vec_t, matrix: *mut vec3_t) {
    let mut tvec: vec3_t = [0.0; 3];

    VectorCopy(point, tvec.as_mut_ptr());
    *point = DotProduct((*matrix).as_ptr(), tvec.as_ptr());
    *point.add(1) = DotProduct((*matrix.add(1)).as_ptr(), tvec.as_ptr());
    *point.add(2) = DotProduct((*matrix.add(2)).as_ptr(), tvec.as_ptr());
}

/*
==================
G_TryPushingEntity

Returns qfalse if the move is blocked
==================
*/
pub unsafe fn G_TryPushingEntity(
    check: *mut gentity_t, pusher: *mut gentity_t, move_: *mut vec_t, amove: *mut vec_t, g: &mut Game
) -> qboolean {
    let mut matrix: [vec3_t; 3] = [[0.0; 3]; 3];
    let mut transpose: [vec3_t; 3] = [[0.0; 3]; 3];
    let mut org: vec3_t = [0.0; 3];
    let mut org2: vec3_t = [0.0; 3];
    let mut move2: vec3_t = [0.0; 3];
    let mut block: *mut gentity_t;

    // EF_MOVER_STOP will just stop when contacting another entity
    // instead of pushing it, but entities can still ride on top of it
    if ((*pusher).s.eFlags & EF_MOVER_STOP) != 0 && (*check).s.groundEntityNum != (*pusher).s.number {
        return qfalse;
    }

    // save off the old position
    // (the C tests `>`, which lets one entry be written past the end)
    if g.pushed_p >= (addr_of_mut!(g.pushed) as *mut pushed_t).add(MAX_GENTITIES as usize) {
        g_error!(c!("pushed_p > &pushed[MAX_GENTITIES]"));
    }
    (*g.pushed_p).ent = check;
    VectorCopy((*check).s.pos.trBase.as_ptr(), (*g.pushed_p).origin.as_mut_ptr());
    VectorCopy((*check).s.apos.trBase.as_ptr(), (*g.pushed_p).angles.as_mut_ptr());
    if !(*check).client.is_null() {
        (*g.pushed_p).deltayaw = (*(*check).client).ps.delta_angles[YAW] as f32;
        VectorCopy((*(*check).client).ps.origin.as_ptr(), (*g.pushed_p).origin.as_mut_ptr());
    }
    g.pushed_p = g.pushed_p.add(1);

    // try moving the contacted entity
    // figure movement due to the pusher's amove
    G_CreateRotationMatrix(amove, transpose.as_mut_ptr());
    G_TransposeMatrix(transpose.as_mut_ptr(), matrix.as_mut_ptr());
    if !(*check).client.is_null() {
        VectorSubtract((*(*check).client).ps.origin.as_ptr(), (*pusher).r.currentOrigin.as_ptr(), org.as_mut_ptr());
    } else {
        VectorSubtract((*check).s.pos.trBase.as_ptr(), (*pusher).r.currentOrigin.as_ptr(), org.as_mut_ptr());
    }
    VectorCopy(org.as_ptr(), org2.as_mut_ptr());
    G_RotatePoint(org2.as_mut_ptr(), matrix.as_mut_ptr());
    VectorSubtract(org2.as_ptr(), org.as_ptr(), move2.as_mut_ptr());
    // add movement
    let trBase = (*check).s.pos.trBase.as_mut_ptr();
    VectorAdd(trBase, move_, trBase);
    VectorAdd(trBase, move2.as_ptr(), trBase);
    if !(*check).client.is_null() {
        let origin = (*(*check).client).ps.origin.as_mut_ptr();
        VectorAdd(origin, move_, origin);
        VectorAdd(origin, move2.as_ptr(), origin);
        // make sure the client's view rotates when on a rotating mover
        let da = &mut (*(*check).client).ps.delta_angles[YAW];
        *da = da.wrapping_add(ANGLE2SHORT(*amove.add(YAW)));
    }

    // may have pushed them off an edge
    if (*check).s.groundEntityNum != (*pusher).s.number {
        (*check).s.groundEntityNum = -1;
    }

    block = G_TestEntityPosition(check);
    if block.is_null() {
        // pushed ok
        if !(*check).client.is_null() {
            VectorCopy((*(*check).client).ps.origin.as_ptr(), (*check).r.currentOrigin.as_mut_ptr());
        } else {
            VectorCopy((*check).s.pos.trBase.as_ptr(), (*check).r.currentOrigin.as_mut_ptr());
        }
        trap_LinkEntity(&mut *check);
        return qtrue;
    }

    // if it is ok to leave in the old position, do it
    // this is only relevent for riding entities, not pushed
    // Sliding trapdoors can cause this.
    VectorCopy((*g.pushed_p.sub(1)).origin.as_ptr(), (*check).s.pos.trBase.as_mut_ptr());
    if !(*check).client.is_null() {
        VectorCopy((*g.pushed_p.sub(1)).origin.as_ptr(), (*(*check).client).ps.origin.as_mut_ptr());
    }
    VectorCopy((*g.pushed_p.sub(1)).angles.as_ptr(), (*check).s.apos.trBase.as_mut_ptr());
    block = G_TestEntityPosition(check);
    if block.is_null() {
        (*check).s.groundEntityNum = -1;
        g.pushed_p = g.pushed_p.sub(1);
        return qtrue;
    }

    // blocked
    qfalse
}

/*
==================
G_CheckProxMinePosition
==================
*/
#[cfg_attr(not(missionpack), allow(dead_code))] // used by MISSIONPACK code only
pub unsafe extern "C" fn G_CheckProxMinePosition(check: *mut gentity_t) -> qboolean {
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let tr: trace_t;

    // VectorMA with a double 0.125
    for i in 0..3 {
        start[i] = ((*check).s.pos.trBase[i] as f64 + (*check).movedir[i] as f64 * 0.125) as f32;
    }
    VectorMA((*check).s.pos.trBase.as_ptr(), 2.0, (*check).movedir.as_ptr(), end.as_mut_ptr());
    tr = trap_Trace(&start, None, None, &end, (*check).s.number, MASK_SOLID);

    if tr.startsolid != 0 || tr.fraction < 1.0 {
        return qfalse;
    }

    qtrue
}

/*
==================
G_TryPushingProxMine
==================
*/
#[cfg_attr(not(missionpack), allow(dead_code))] // used by MISSIONPACK code only
pub unsafe extern "C" fn G_TryPushingProxMine(
    check: *mut gentity_t, pusher: *mut gentity_t, move_: *mut vec_t, amove: *mut vec_t,
) -> qboolean {
    let mut forward: vec3_t = [0.0; 3];
    let mut right: vec3_t = [0.0; 3];
    let mut up: vec3_t = [0.0; 3];
    let mut org: vec3_t = [0.0; 3];
    let mut org2: vec3_t = [0.0; 3];
    let mut move2: vec3_t = [0.0; 3];
    let ret: c_int;

    // we need this for pushing things later
    VectorSubtract(addr_of!(vec3_origin) as *const vec_t, amove, org.as_mut_ptr());
    AngleVectors(org.as_ptr(), forward.as_mut_ptr(), right.as_mut_ptr(), up.as_mut_ptr());

    // try moving the contacted entity
    let trBase = (*check).s.pos.trBase.as_mut_ptr();
    VectorAdd(trBase, move_, trBase);

    // figure movement due to the pusher's amove
    VectorSubtract(trBase, (*pusher).r.currentOrigin.as_ptr(), org.as_mut_ptr());
    org2[0] = DotProduct(org.as_ptr(), forward.as_ptr());
    org2[1] = -DotProduct(org.as_ptr(), right.as_ptr());
    org2[2] = DotProduct(org.as_ptr(), up.as_ptr());
    VectorSubtract(org2.as_ptr(), org.as_ptr(), move2.as_mut_ptr());
    VectorAdd(trBase, move2.as_ptr(), trBase);

    ret = G_CheckProxMinePosition(check) as c_int;
    if ret != 0 {
        VectorCopy((*check).s.pos.trBase.as_ptr(), (*check).r.currentOrigin.as_mut_ptr());
        trap_LinkEntity(&mut *check);
    }
    ret as qboolean
}

/*
============
G_MoverPush

Objects need to be moved back on a failed push,
otherwise riders would continue to slide.
If qfalse is returned, *obstacle will be the blocking entity
============
*/
pub unsafe fn G_MoverPush(
    pusher: *mut gentity_t, move_: *mut vec_t, amove: *mut vec_t, obstacle: *mut *mut gentity_t, g: &mut Game
) -> qboolean {
    let mut check: *mut gentity_t;
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut p: *mut pushed_t;
    let mut entityList: [c_int; MAX_GENTITIES as usize] = [0; MAX_GENTITIES as usize];
    let listedEntities: c_int;
    let mut totalMins: vec3_t = [0.0; 3];
    let mut totalMaxs: vec3_t = [0.0; 3];
    let mv = |i: usize| *move_.add(i);

    *obstacle = null_mut();

    // mins/maxs are the bounds at the destination
    // totalMins / totalMaxs are the bounds for the entire move
    if (*pusher).r.currentAngles[0] != 0.0
        || (*pusher).r.currentAngles[1] != 0.0
        || (*pusher).r.currentAngles[2] != 0.0
        || *amove != 0.0
        || *amove.add(1) != 0.0
        || *amove.add(2) != 0.0
    {
        let radius: f32;

        radius = RadiusFromBounds((*pusher).r.mins.as_ptr(), (*pusher).r.maxs.as_ptr());
        for i in 0..3 {
            mins[i] = (*pusher).r.currentOrigin[i] + mv(i) - radius;
            maxs[i] = (*pusher).r.currentOrigin[i] + mv(i) + radius;
            totalMins[i] = mins[i] - mv(i);
            totalMaxs[i] = maxs[i] - mv(i);
        }
    } else {
        for i in 0..3 {
            mins[i] = (*pusher).r.absmin[i] + mv(i);
            maxs[i] = (*pusher).r.absmax[i] + mv(i);
        }

        VectorCopy((*pusher).r.absmin.as_ptr(), totalMins.as_mut_ptr());
        VectorCopy((*pusher).r.absmax.as_ptr(), totalMaxs.as_mut_ptr());
        for i in 0..3 {
            if mv(i) > 0.0 {
                totalMaxs[i] += mv(i);
            } else {
                totalMins[i] += mv(i);
            }
        }
    }

    // unlink the pusher so we don't get it in the entityList
    trap_UnlinkEntity(&mut *pusher);

    listedEntities = trap_EntitiesInBox(&totalMins, &totalMaxs, &mut entityList);

    // move the pusher to it's final position
    let co = (*pusher).r.currentOrigin.as_mut_ptr();
    VectorAdd(co, move_, co);
    let ca = (*pusher).r.currentAngles.as_mut_ptr();
    VectorAdd(ca, amove, ca);
    trap_LinkEntity(&mut *pusher);

    // see if any solid entities are inside the final position
    for e in 0..listedEntities.max(0) as usize {
        check = g_ent(entityList[e]);

        #[cfg(missionpack)]
        {
            if (*check).s.eType == ET_MISSILE {
                // if it is a prox mine
                if strcmp((*check).classname, c!("prox mine")) == 0 {
                    // if this prox mine is attached to this mover try to move it with the pusher
                    if (*check).enemy.ptr() == pusher {
                        if G_TryPushingProxMine(check, pusher, move_, amove) == 0 {
                            //explode
                            (*check).s.loopSound = 0;
                            G_AddEvent(check, EV_PROXIMITY_MINE_TRIGGER, 0, g);
                            G_ExplodeMissile(check, g);
                            if !(*check).activator.ptr().is_null() {
                                G_FreeEntity((*check).activator.ptr(), g);
                                (*check).activator = EntIdx::NONE;
                            }
                            //G_Printf("prox mine explodes\n");
                        }
                    } else {
                        //check if the prox mine is crushed by the mover
                        if G_CheckProxMinePosition(check) == 0 {
                            //explode
                            (*check).s.loopSound = 0;
                            G_AddEvent(check, EV_PROXIMITY_MINE_TRIGGER, 0, g);
                            G_ExplodeMissile(check, g);
                            if !(*check).activator.ptr().is_null() {
                                G_FreeEntity((*check).activator.ptr(), g);
                                (*check).activator = EntIdx::NONE;
                            }
                            //G_Printf("prox mine explodes\n");
                        }
                    }
                    continue;
                }
            }
        }
        // only push items and players
        if (*check).s.eType != ET_ITEM && (*check).s.eType != ET_PLAYER && (*check).physicsObject == 0 {
            continue;
        }

        // if the entity is standing on the pusher, it will definitely be moved
        if (*check).s.groundEntityNum != (*pusher).s.number {
            // see if the ent needs to be tested
            if (*check).r.absmin[0] >= maxs[0]
                || (*check).r.absmin[1] >= maxs[1]
                || (*check).r.absmin[2] >= maxs[2]
                || (*check).r.absmax[0] <= mins[0]
                || (*check).r.absmax[1] <= mins[1]
                || (*check).r.absmax[2] <= mins[2]
            {
                continue;
            }
            // see if the ent's bbox is inside the pusher's final position
            // this does allow a fast moving object to pass through a thin entity...
            if G_TestEntityPosition(check).is_null() {
                continue;
            }
        }

        // the entity needs to be pushed
        if G_TryPushingEntity(check, pusher, move_, amove, g) != 0 {
            continue;
        }

        // the move was blocked an entity

        // bobbing entities are instant-kill and never get blocked
        if (*pusher).s.pos.trType == TR_SINE || (*pusher).s.apos.trType == TR_SINE {
            G_Damage(check, pusher, pusher, null_mut(), null_mut(), 99999, 0, MOD_CRUSH, g);
            continue;
        }

        // save off the obstacle so we can call the block function (crush, etc)
        *obstacle = check;

        // move back any entities we already moved
        // go backwards, so if the same entity was pushed
        // twice, it goes back to the original position
        p = g.pushed_p;
        while p > addr_of_mut!(g.pushed) as *mut pushed_t {
            p = p.sub(1);
            VectorCopy((*p).origin.as_ptr(), (*(*p).ent).s.pos.trBase.as_mut_ptr());
            VectorCopy((*p).angles.as_ptr(), (*(*p).ent).s.apos.trBase.as_mut_ptr());
            if !(*(*p).ent).client.is_null() {
                (*(*(*p).ent).client).ps.delta_angles[YAW] = c_ftoi((*p).deltayaw);
                VectorCopy((*p).origin.as_ptr(), (*(*(*p).ent).client).ps.origin.as_mut_ptr());
            }
            trap_LinkEntity(&mut *(*p).ent);
        }
        return qfalse;
    }

    qtrue
}

/*
=================
G_MoverTeam
=================
*/
pub unsafe fn G_MoverTeam(ent: *mut gentity_t, g: &mut Game) {
    let mut move_: vec3_t = [0.0; 3];
    let mut amove: vec3_t = [0.0; 3];
    let mut part: *mut gentity_t;
    let mut obstacle: *mut gentity_t;
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];

    obstacle = null_mut();

    // make sure all team slaves can move before commiting
    // any moves or calling any think functions
    // if the move is blocked, all moved objects will be backed out
    g.pushed_p = addr_of_mut!(g.pushed) as *mut pushed_t;
    part = ent;
    while !part.is_null() {
        // get current position
        BG_EvaluateTrajectory(&(*part).s.pos, g.level.time, origin.as_mut_ptr());
        BG_EvaluateTrajectory(&(*part).s.apos, g.level.time, angles.as_mut_ptr());
        VectorSubtract(origin.as_ptr(), (*part).r.currentOrigin.as_ptr(), move_.as_mut_ptr());
        VectorSubtract(angles.as_ptr(), (*part).r.currentAngles.as_ptr(), amove.as_mut_ptr());
        if G_MoverPush(part, move_.as_mut_ptr(), amove.as_mut_ptr(), &mut obstacle, g) == 0 {
            break; // move was blocked
        }
        part = (*part).teamchain.ptr();
    }

    if !part.is_null() {
        // go back to the previous position
        part = ent;
        while !part.is_null() {
            let dt = g.level.time.wrapping_sub(g.level.previousTime);
            (*part).s.pos.trTime = (*part).s.pos.trTime.wrapping_add(dt);
            (*part).s.apos.trTime = (*part).s.apos.trTime.wrapping_add(dt);
            BG_EvaluateTrajectory(&(*part).s.pos, g.level.time, (*part).r.currentOrigin.as_mut_ptr());
            BG_EvaluateTrajectory(&(*part).s.apos, g.level.time, (*part).r.currentAngles.as_mut_ptr());
            trap_LinkEntity(&mut *part);
            part = (*part).teamchain.ptr();
        }

        // if the pusher has a "blocked" function, call it
        if let Some(blocked) = (*ent).blocked {
            blocked(ent, obstacle, g);
        }
        return;
    }

    // the move succeeded
    part = ent;
    while !part.is_null() {
        // call the reached function if time is at or past end point
        if (*part).s.pos.trType == TR_LINEAR_STOP {
            if g.level.time >= (*part).s.pos.trTime.wrapping_add((*part).s.pos.trDuration) {
                if let Some(reached) = (*part).reached {
                    reached(part, g);
                }
            }
        }
        part = (*part).teamchain.ptr();
    }
}

/*
================
G_RunMover

================
*/
pub unsafe fn G_RunMover(ent: *mut gentity_t, g: &mut Game) {
    // if not a team captain, don't do anything, because
    // the captain will handle everything
    if ((*ent).flags & FL_TEAMSLAVE) != 0 {
        return;
    }

    // if stationary at one of the positions, don't move anything
    if (*ent).s.pos.trType != TR_STATIONARY || (*ent).s.apos.trType != TR_STATIONARY {
        G_MoverTeam(ent, g);
    }

    // check think function
    G_RunThink(ent, g);
}

/*
============================================================================

GENERAL MOVERS

Doors, plats, and buttons are all binary (two position) movers
Pos1 is "at rest", pos2 is "activated"
============================================================================
*/

/*
===============
SetMoverState
===============
*/
pub unsafe fn SetMoverState(ent: *mut gentity_t, moverState: moverState_t, time: c_int, g: &mut Game) {
    let mut delta: vec3_t = [0.0; 3];
    let f: f32;

    (*ent).moverState = moverState;

    (*ent).s.pos.trTime = time;
    match moverState {
        MOVER_POS1 => {
            VectorCopy((*ent).pos1.as_ptr(), (*ent).s.pos.trBase.as_mut_ptr());
            (*ent).s.pos.trType = TR_STATIONARY;
        }
        MOVER_POS2 => {
            VectorCopy((*ent).pos2.as_ptr(), (*ent).s.pos.trBase.as_mut_ptr());
            (*ent).s.pos.trType = TR_STATIONARY;
        }
        MOVER_1TO2 => {
            VectorCopy((*ent).pos1.as_ptr(), (*ent).s.pos.trBase.as_mut_ptr());
            VectorSubtract((*ent).pos2.as_ptr(), (*ent).pos1.as_ptr(), delta.as_mut_ptr());
            f = (1000.0 / (*ent).s.pos.trDuration as f64) as f32;
            VectorScale(delta.as_ptr(), f, (*ent).s.pos.trDelta.as_mut_ptr());
            (*ent).s.pos.trType = TR_LINEAR_STOP;
        }
        MOVER_2TO1 => {
            VectorCopy((*ent).pos2.as_ptr(), (*ent).s.pos.trBase.as_mut_ptr());
            VectorSubtract((*ent).pos1.as_ptr(), (*ent).pos2.as_ptr(), delta.as_mut_ptr());
            f = (1000.0 / (*ent).s.pos.trDuration as f64) as f32;
            VectorScale(delta.as_ptr(), f, (*ent).s.pos.trDelta.as_mut_ptr());
            (*ent).s.pos.trType = TR_LINEAR_STOP;
        }
        _ => {}
    }
    BG_EvaluateTrajectory(&(*ent).s.pos, g.level.time, (*ent).r.currentOrigin.as_mut_ptr());
    trap_LinkEntity(&mut *ent);
}

/*
================
MatchTeam

All entities in a mover team will move from pos1 to pos2
in the same amount of time
================
*/
pub unsafe fn MatchTeam(teamLeader: *mut gentity_t, moverState: c_int, time: c_int, g: &mut Game) {
    let mut slave: *mut gentity_t;

    slave = teamLeader;
    while !slave.is_null() {
        SetMoverState(slave, moverState, time, g);
        slave = (*slave).teamchain.ptr();
    }
}

/*
================
ReturnToPos1
================
*/
pub unsafe fn ReturnToPos1(ent: *mut gentity_t, g: &mut Game) {
    MatchTeam(ent, MOVER_2TO1, g.level.time, g);

    // looping sound
    (*ent).s.loopSound = (*ent).soundLoop;

    // starting sound
    if (*ent).sound2to1 != 0 {
        G_AddEvent(ent, EV_GENERAL_SOUND, (*ent).sound2to1, g);
    }
}

/*
================
Reached_BinaryMover
================
*/
pub unsafe fn Reached_BinaryMover(ent: *mut gentity_t, g: &mut Game) {
    // stop the looping sound
    (*ent).s.loopSound = (*ent).soundLoop;

    if (*ent).moverState == MOVER_1TO2 {
        // reached pos2
        SetMoverState(ent, MOVER_POS2, g.level.time, g);

        // play sound
        if (*ent).soundPos2 != 0 {
            G_AddEvent(ent, EV_GENERAL_SOUND, (*ent).soundPos2, g);
        }

        // return to pos1 after a delay
        (*ent).think = Some(ReturnToPos1);
        (*ent).nextthink = c_ftoi(g.level.time as f32 + (*ent).wait);

        // fire targets
        if (*ent).activator.ptr().is_null() {
            (*ent).activator = EntIdx::of(ent);
        }
        G_UseTargets(ent, (*ent).activator.ptr(), g);
    } else if (*ent).moverState == MOVER_2TO1 {
        // reached pos1
        SetMoverState(ent, MOVER_POS1, g.level.time, g);

        // play sound
        if (*ent).soundPos1 != 0 {
            G_AddEvent(ent, EV_GENERAL_SOUND, (*ent).soundPos1, g);
        }

        // close areaportals
        if (*ent).teammaster.ptr() == ent || (*ent).teammaster.ptr().is_null() {
            trap_AdjustAreaPortalState(&mut *ent, false);
        }
    } else {
        g_error!(c!("Reached_BinaryMover: bad moverState"));
    }
}

/*
================
Use_BinaryMover
================
*/
pub unsafe fn Use_BinaryMover(ent: *mut gentity_t, other: *mut gentity_t, activator: *mut gentity_t, g: &mut Game) {
    let total: c_int;
    let mut partial: c_int;

    // only the master should be used
    if ((*ent).flags & FL_TEAMSLAVE) != 0 {
        Use_BinaryMover((*ent).teammaster.ptr(), other, activator, g);
        return;
    }

    (*ent).activator = EntIdx::of(activator);

    if (*ent).moverState == MOVER_POS1 {
        // start moving 50 msec later, becase if this was player
        // triggered, level.time hasn't been advanced yet
        MatchTeam(ent, MOVER_1TO2, g.level.time.wrapping_add(50), g);

        // starting sound
        if (*ent).sound1to2 != 0 {
            G_AddEvent(ent, EV_GENERAL_SOUND, (*ent).sound1to2, g);
        }

        // looping sound
        (*ent).s.loopSound = (*ent).soundLoop;

        // open areaportal
        if (*ent).teammaster.ptr() == ent || (*ent).teammaster.ptr().is_null() {
            trap_AdjustAreaPortalState(&mut *ent, true);
        }
        return;
    }

    // if all the way up, just delay before coming down
    if (*ent).moverState == MOVER_POS2 {
        (*ent).nextthink = c_ftoi(g.level.time as f32 + (*ent).wait);
        return;
    }

    // only partway down before reversing
    if (*ent).moverState == MOVER_2TO1 {
        total = (*ent).s.pos.trDuration;
        partial = g.level.time.wrapping_sub((*ent).s.pos.trTime);
        if partial > total {
            partial = total;
        }

        MatchTeam(ent, MOVER_1TO2, g.level.time.wrapping_sub(total.wrapping_sub(partial)), g);

        if (*ent).sound1to2 != 0 {
            G_AddEvent(ent, EV_GENERAL_SOUND, (*ent).sound1to2, g);
        }
        return;
    }

    // only partway up before reversing
    if (*ent).moverState == MOVER_1TO2 {
        total = (*ent).s.pos.trDuration;
        partial = g.level.time.wrapping_sub((*ent).s.pos.trTime);
        if partial > total {
            partial = total;
        }

        MatchTeam(ent, MOVER_2TO1, g.level.time.wrapping_sub(total.wrapping_sub(partial)), g);

        if (*ent).sound2to1 != 0 {
            G_AddEvent(ent, EV_GENERAL_SOUND, (*ent).sound2to1, g);
        }
        return;
    }
}

/*
================
InitMover

"pos1", "pos2", and "speed" should be set before calling,
so the movement delta can be calculated
================
*/
pub unsafe fn InitMover(ent: *mut gentity_t, g: &mut Game) {
    let mut move_: vec3_t = [0.0; 3];
    let distance: f32;
    let mut light: f32 = 0.0;
    let mut color: vec3_t = [0.0; 3];
    let lightSet: qboolean;
    let colorSet: qboolean;
    let mut sound: *mut c_char = null_mut();

    // if the "model2" key is set, use a seperate model
    // for drawing, but clip against the brushes
    if !(*ent).model2.is_null() {
        (*ent).s.modelindex2 = G_ModelIndex((*ent).model2);
    }

    // if the "loopsound" key is set, use a constant looping sound when moving
    if G_SpawnString(c!("noise"), c!("100"), &mut sound, g) != 0 {
        (*ent).s.loopSound = G_SoundIndex(sound);
    }

    // if the "color" or "light" keys are set, setup constantLight
    lightSet = G_SpawnFloat(c!("light"), c!("100"), &mut light, g);
    colorSet = G_SpawnVector(c!("color"), c!("1 1 1"), color.as_mut_ptr(), g);
    if lightSet != 0 || colorSet != 0 {
        let mut r: c_int;
        let mut green: c_int;
        let mut b: c_int;
        let mut i: c_int;

        r = c_ftoi(color[0] * 255.0);
        if r > 255 {
            r = 255;
        }
        green = c_ftoi(color[1] * 255.0);
        if green > 255 {
            green = 255;
        }
        b = c_ftoi(color[2] * 255.0);
        if b > 255 {
            b = 255;
        }
        i = c_ftoi(light / 4.0);
        if i > 255 {
            i = 255;
        }
        (*ent).s.constantLight = r | (green << 8) | (b << 16) | (i << 24);
    }

    (*ent).use_ = Some(Use_BinaryMover);
    (*ent).reached = Some(Reached_BinaryMover);

    (*ent).moverState = MOVER_POS1;
    (*ent).r.svFlags = SVF_USE_CURRENT_ORIGIN;
    (*ent).s.eType = ET_MOVER;
    VectorCopy((*ent).pos1.as_ptr(), (*ent).r.currentOrigin.as_mut_ptr());
    trap_LinkEntity(&mut *ent);

    (*ent).s.pos.trType = TR_STATIONARY;
    VectorCopy((*ent).pos1.as_ptr(), (*ent).s.pos.trBase.as_mut_ptr());

    // calculate time to reach second position from speed
    VectorSubtract((*ent).pos2.as_ptr(), (*ent).pos1.as_ptr(), move_.as_mut_ptr());
    distance = VectorLength(move_.as_ptr());
    if (*ent).speed == 0.0 {
        (*ent).speed = 100.0;
    }
    VectorScale(move_.as_ptr(), (*ent).speed, (*ent).s.pos.trDelta.as_mut_ptr());
    (*ent).s.pos.trDuration = c_ftoi(distance * 1000.0 / (*ent).speed);
    if (*ent).s.pos.trDuration <= 0 {
        (*ent).s.pos.trDuration = 1;
    }
}

/*
===============================================================================

DOOR

A use can be triggered either by a touch function, by being shot, or by being
targeted by another entity.

===============================================================================
*/

/*
================
Blocked_Door
================
*/
pub unsafe fn Blocked_Door(ent: *mut gentity_t, other: *mut gentity_t, g: &mut Game) {
    // remove anything other than a client
    if (*other).client.is_null() {
        // except CTF flags!!!!
        if (*other).s.eType == ET_ITEM && (*(*other).item).giType == IT_TEAM {
            Team_DroppedFlagThink(other, g);
            return;
        }
        G_TempEntity((*other).s.origin.as_mut_ptr(), EV_ITEM_POP, g);
        G_FreeEntity(other, g);
        return;
    }

    if (*ent).damage != 0 {
        G_Damage(other, ent, ent, null_mut(), null_mut(), (*ent).damage, 0, MOD_CRUSH, g);
    }
    if ((*ent).spawnflags & 4) != 0 {
        return; // crushers don't reverse
    }

    // reverse direction
    Use_BinaryMover(ent, ent, other, g);
}

/*
================
Touch_DoorTriggerSpectator
================
*/
unsafe fn Touch_DoorTriggerSpectator(ent: *mut gentity_t, other: *mut gentity_t, _trace: *mut trace_t, g: &mut Game) {
    let axis: usize;
    let mut origin: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];

    axis = (*ent).count as usize;
    VectorClear(dir.as_mut_ptr());
    if ((*other).s.origin[axis] - (*ent).r.absmax[axis]).abs() < ((*other).s.origin[axis] - (*ent).r.absmin[axis]).abs() {
        origin[axis] = (*ent).r.absmin[axis] - 10.0;
        dir[axis] = -1.0;
    } else {
        origin[axis] = (*ent).r.absmax[axis] + 10.0;
        dir[axis] = 1.0;
    }
    for i in 0..3 {
        if i == axis {
            continue;
        }
        origin[i] = (((*ent).r.absmin[i] + (*ent).r.absmax[i]) as f64 * 0.5) as f32;
    }
    vectoangles(dir.as_ptr(), angles.as_mut_ptr());
    TeleportPlayer(other, origin.as_mut_ptr(), angles.as_mut_ptr(), g);
}

/*
================
Touch_DoorTrigger
================
*/
pub unsafe fn Touch_DoorTrigger(ent: *mut gentity_t, other: *mut gentity_t, trace: *mut trace_t, g: &mut Game) {
    if !(*other).client.is_null() && (*(*other).client).sess.sessionTeam == TEAM_SPECTATOR {
        // if the door is not open and not opening
        if (*(*ent).parent.ptr()).moverState != MOVER_1TO2 && (*(*ent).parent.ptr()).moverState != MOVER_POS2 {
            Touch_DoorTriggerSpectator(ent, other, trace, g);
        }
    } else if (*(*ent).parent.ptr()).moverState != MOVER_1TO2 {
        Use_BinaryMover((*ent).parent.ptr(), ent, other, g);
    }
}

/*
======================
Think_SpawnNewDoorTrigger

All of the parts of a door have been spawned, so create
a trigger that encloses all of them
======================
*/
pub unsafe fn Think_SpawnNewDoorTrigger(ent: *mut gentity_t, g: &mut Game) {
    let mut other: *mut gentity_t;
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut best: usize;

    // set all of the slaves as shootable
    other = ent;
    while !other.is_null() {
        (*other).takedamage = qtrue;
        other = (*other).teamchain.ptr();
    }

    // find the bounds of everything on the team
    VectorCopy((*ent).r.absmin.as_ptr(), mins.as_mut_ptr());
    VectorCopy((*ent).r.absmax.as_ptr(), maxs.as_mut_ptr());

    other = (*ent).teamchain.ptr();
    while !other.is_null() {
        AddPointToBounds((*other).r.absmin.as_ptr(), mins.as_mut_ptr(), maxs.as_mut_ptr());
        AddPointToBounds((*other).r.absmax.as_ptr(), mins.as_mut_ptr(), maxs.as_mut_ptr());
        other = (*other).teamchain.ptr();
    }

    // find the thinnest axis, which will be the one we expand
    best = 0;
    for i in 1..3 {
        if maxs[i] - mins[i] < maxs[best] - mins[best] {
            best = i;
        }
    }
    maxs[best] += 120.0;
    mins[best] -= 120.0;

    // create a trigger with this size
    other = G_Spawn(g);
    (*other).classname = c!("door_trigger") as *mut c_char;
    VectorCopy(mins.as_ptr(), (*other).r.mins.as_mut_ptr());
    VectorCopy(maxs.as_ptr(), (*other).r.maxs.as_mut_ptr());
    (*other).parent = EntIdx::of(ent);
    (*other).r.contents = CONTENTS_TRIGGER;
    (*other).touch = Some(Touch_DoorTrigger);
    // remember the thinnest axis
    (*other).count = best as c_int;
    trap_LinkEntity(&mut *other);

    MatchTeam(ent, (*ent).moverState, g.level.time, g);
}

pub unsafe fn Think_MatchTeam(ent: *mut gentity_t, g: &mut Game) {
    MatchTeam(ent, (*ent).moverState, g.level.time, g);
}

/*QUAKED func_door (0 .5 .8) ? START_OPEN x CRUSHER
TOGGLE		wait in both the start and end states for a trigger event.
START_OPEN	the door to moves to its destination when spawned, and operate in reverse.  It is used to temporarily or permanently close off an area when triggered (not useful for touch or takedamage doors).
NOMONSTER	monsters will not trigger this door

"model2"	.md3 model to also draw
"angle"		determines the opening direction
"targetname" if set, no touch field will be spawned and a remote button or trigger field activates the door.
"speed"		movement speed (100 default)
"wait"		wait before returning (3 default, -1 = never return)
"lip"		lip remaining at end of move (8 default)
"dmg"		damage to inflict when blocked (2 default)
"color"		constantLight color
"light"		constantLight radius
"health"	if set, the door must be shot open
*/
pub unsafe fn SP_func_door(ent: *mut gentity_t, g: &mut Game) {
    let mut abs_movedir: vec3_t = [0.0; 3];
    let distance: f32;
    let mut size: vec3_t = [0.0; 3];
    let mut lip: f32 = 0.0;

    (*ent).sound2to1 = G_SoundIndex(c!("sound/movers/doors/dr1_strt.wav") as *mut c_char);
    (*ent).sound1to2 = (*ent).sound2to1;
    (*ent).soundPos2 = G_SoundIndex(c!("sound/movers/doors/dr1_end.wav") as *mut c_char);
    (*ent).soundPos1 = (*ent).soundPos2;

    (*ent).blocked = Some(Blocked_Door);

    // default speed of 400
    if (*ent).speed == 0.0 {
        (*ent).speed = 400.0;
    }

    // default wait of 2 seconds
    if (*ent).wait == 0.0 {
        (*ent).wait = 2.0;
    }
    (*ent).wait *= 1000.0;

    // default lip of 8 units
    G_SpawnFloat(c!("lip"), c!("8"), &mut lip, g);

    // default damage of 2 points
    G_SpawnInt(c!("dmg"), c!("2"), &mut (*ent).damage, g);

    // first position at start
    VectorCopy((*ent).s.origin.as_ptr(), (*ent).pos1.as_mut_ptr());

    // calculate second position
    trap_SetBrushModel(&mut *ent, ocs((*ent).model));
    G_SetMovedir((*ent).s.angles.as_mut_ptr(), (*ent).movedir.as_mut_ptr());
    abs_movedir[0] = (*ent).movedir[0].abs();
    abs_movedir[1] = (*ent).movedir[1].abs();
    abs_movedir[2] = (*ent).movedir[2].abs();
    VectorSubtract((*ent).r.maxs.as_ptr(), (*ent).r.mins.as_ptr(), size.as_mut_ptr());
    distance = DotProduct(abs_movedir.as_ptr(), size.as_ptr()) - lip;
    VectorMA((*ent).pos1.as_ptr(), distance, (*ent).movedir.as_ptr(), (*ent).pos2.as_mut_ptr());

    // if "start_open", reverse position 1 and 2
    if ((*ent).spawnflags & 1) != 0 {
        let mut temp: vec3_t = [0.0; 3];

        VectorCopy((*ent).pos2.as_ptr(), temp.as_mut_ptr());
        VectorCopy((*ent).s.origin.as_ptr(), (*ent).pos2.as_mut_ptr());
        VectorCopy(temp.as_ptr(), (*ent).pos1.as_mut_ptr());
    }

    InitMover(ent, g);

    (*ent).nextthink = g.level.time.wrapping_add(FRAMETIME);

    if ((*ent).flags & FL_TEAMSLAVE) == 0 {
        let mut health: c_int = 0;

        G_SpawnInt(c!("health"), c!("0"), &mut health, g);
        if health != 0 {
            (*ent).takedamage = qtrue;
        }
        if !(*ent).targetname.is_null() || health != 0 {
            // non touch/shoot doors
            (*ent).think = Some(Think_MatchTeam);
        } else {
            (*ent).think = Some(Think_SpawnNewDoorTrigger);
        }
    }
}

/*
===============================================================================

PLAT

===============================================================================
*/

/*
==============
Touch_Plat

Don't allow decent if a living player is on it
===============
*/
pub unsafe fn Touch_Plat(ent: *mut gentity_t, other: *mut gentity_t, _trace: *mut trace_t, g: &mut Game) {
    if (*other).client.is_null() || (*(*other).client).ps.stats[STAT_HEALTH as usize] <= 0 {
        return;
    }

    // delay return-to-pos1 by one second
    if (*ent).moverState == MOVER_POS2 {
        (*ent).nextthink = g.level.time.wrapping_add(1000);
    }
}

/*
==============
Touch_PlatCenterTrigger

If the plat is at the bottom position, start it going up
===============
*/
pub unsafe fn Touch_PlatCenterTrigger(ent: *mut gentity_t, other: *mut gentity_t, _trace: *mut trace_t, g: &mut Game) {
    if (*other).client.is_null() {
        return;
    }

    if (*(*ent).parent.ptr()).moverState == MOVER_POS1 {
        Use_BinaryMover((*ent).parent.ptr(), ent, other, g);
    }
}

/*
================
SpawnPlatTrigger

Spawn a trigger in the middle of the plat's low position
Elevator cars require that the trigger extend through the entire low position,
not just sit on top of it.
================
*/
pub unsafe fn SpawnPlatTrigger(ent: *mut gentity_t, g: &mut Game) {
    let trigger: *mut gentity_t;
    let mut tmin: vec3_t = [0.0; 3];
    let mut tmax: vec3_t = [0.0; 3];

    // the middle trigger will be a thin trigger just
    // above the starting position
    trigger = G_Spawn(g);
    (*trigger).classname = c!("plat_trigger") as *mut c_char;
    (*trigger).touch = Some(Touch_PlatCenterTrigger);
    (*trigger).r.contents = CONTENTS_TRIGGER;
    (*trigger).parent = EntIdx::of(ent);

    tmin[0] = (*ent).pos1[0] + (*ent).r.mins[0] + 33.0;
    tmin[1] = (*ent).pos1[1] + (*ent).r.mins[1] + 33.0;
    tmin[2] = (*ent).pos1[2] + (*ent).r.mins[2];

    tmax[0] = (*ent).pos1[0] + (*ent).r.maxs[0] - 33.0;
    tmax[1] = (*ent).pos1[1] + (*ent).r.maxs[1] - 33.0;
    tmax[2] = (*ent).pos1[2] + (*ent).r.maxs[2] + 8.0;

    if tmax[0] <= tmin[0] {
        tmin[0] = ((*ent).pos1[0] as f64 + ((*ent).r.mins[0] + (*ent).r.maxs[0]) as f64 * 0.5) as f32;
        tmax[0] = tmin[0] + 1.0;
    }
    if tmax[1] <= tmin[1] {
        tmin[1] = ((*ent).pos1[1] as f64 + ((*ent).r.mins[1] + (*ent).r.maxs[1]) as f64 * 0.5) as f32;
        tmax[1] = tmin[1] + 1.0;
    }

    VectorCopy(tmin.as_ptr(), (*trigger).r.mins.as_mut_ptr());
    VectorCopy(tmax.as_ptr(), (*trigger).r.maxs.as_mut_ptr());

    trap_LinkEntity(&mut *trigger);
}

/*QUAKED func_plat (0 .5 .8) ?
Plats are always drawn in the extended position so they will light correctly.

"lip"		default 8, protrusion above rest position
"height"	total height of movement, defaults to model height
"speed"		overrides default 200.
"dmg"		overrides default 2
"model2"	.md3 model to also draw
"color"		constantLight color
"light"		constantLight radius
*/
pub unsafe fn SP_func_plat(ent: *mut gentity_t, g: &mut Game) {
    let mut lip: f32 = 0.0;
    let mut height: f32 = 0.0;

    (*ent).sound2to1 = G_SoundIndex(c!("sound/movers/plats/pt1_strt.wav") as *mut c_char);
    (*ent).sound1to2 = (*ent).sound2to1;
    (*ent).soundPos2 = G_SoundIndex(c!("sound/movers/plats/pt1_end.wav") as *mut c_char);
    (*ent).soundPos1 = (*ent).soundPos2;

    VectorClear((*ent).s.angles.as_mut_ptr());

    G_SpawnFloat(c!("speed"), c!("200"), &mut (*ent).speed, g);
    G_SpawnInt(c!("dmg"), c!("2"), &mut (*ent).damage, g);
    G_SpawnFloat(c!("wait"), c!("1"), &mut (*ent).wait, g);
    G_SpawnFloat(c!("lip"), c!("8"), &mut lip, g);

    (*ent).wait = 1000.0;

    // create second position
    trap_SetBrushModel(&mut *ent, ocs((*ent).model));

    if G_SpawnFloat(c!("height"), c!("0"), &mut height, g) == 0 {
        height = ((*ent).r.maxs[2] - (*ent).r.mins[2]) - lip;
    }

    // pos1 is the rest (bottom) position, pos2 is the top
    VectorCopy((*ent).s.origin.as_ptr(), (*ent).pos2.as_mut_ptr());
    VectorCopy((*ent).pos2.as_ptr(), (*ent).pos1.as_mut_ptr());
    (*ent).pos1[2] -= height;

    InitMover(ent, g);

    // touch function keeps the plat from returning while
    // a live player is standing on it
    (*ent).touch = Some(Touch_Plat);

    (*ent).blocked = Some(Blocked_Door);

    (*ent).parent = EntIdx::of(ent); // so it can be treated as a door

    // spawn the trigger if one hasn't been custom made
    if (*ent).targetname.is_null() {
        SpawnPlatTrigger(ent, g);
    }
}

/*
===============================================================================

BUTTON

===============================================================================
*/

/*
==============
Touch_Button

===============
*/
pub unsafe fn Touch_Button(ent: *mut gentity_t, other: *mut gentity_t, _trace: *mut trace_t, g: &mut Game) {
    if (*other).client.is_null() {
        return;
    }

    if (*ent).moverState == MOVER_POS1 {
        Use_BinaryMover(ent, other, other, g);
    }
}

/*QUAKED func_button (0 .5 .8) ?
When a button is touched, it moves some distance in the direction of it's angle, triggers all of it's targets, waits some time, then returns to it's original position where it can be triggered again.

"model2"	.md3 model to also draw
"angle"		determines the opening direction
"target"	all entities with a matching targetname will be used
"speed"		override the default 40 speed
"wait"		override the default 1 second wait (-1 = never return)
"lip"		override the default 4 pixel lip remaining at end of move
"health"	if set, the button must be killed instead of touched
"color"		constantLight color
"light"		constantLight radius
*/
pub unsafe fn SP_func_button(ent: *mut gentity_t, g: &mut Game) {
    let mut abs_movedir: vec3_t = [0.0; 3];
    let distance: f32;
    let mut size: vec3_t = [0.0; 3];
    let mut lip: f32 = 0.0;

    (*ent).sound1to2 = G_SoundIndex(c!("sound/movers/switches/butn2.wav") as *mut c_char);

    if (*ent).speed == 0.0 {
        (*ent).speed = 40.0;
    }

    if (*ent).wait == 0.0 {
        (*ent).wait = 1.0;
    }
    (*ent).wait *= 1000.0;

    // first position
    VectorCopy((*ent).s.origin.as_ptr(), (*ent).pos1.as_mut_ptr());

    // calculate second position
    trap_SetBrushModel(&mut *ent, ocs((*ent).model));

    G_SpawnFloat(c!("lip"), c!("4"), &mut lip, g);

    G_SetMovedir((*ent).s.angles.as_mut_ptr(), (*ent).movedir.as_mut_ptr());
    abs_movedir[0] = (*ent).movedir[0].abs();
    abs_movedir[1] = (*ent).movedir[1].abs();
    abs_movedir[2] = (*ent).movedir[2].abs();
    VectorSubtract((*ent).r.maxs.as_ptr(), (*ent).r.mins.as_ptr(), size.as_mut_ptr());
    distance = abs_movedir[0] * size[0] + abs_movedir[1] * size[1] + abs_movedir[2] * size[2] - lip;
    VectorMA((*ent).pos1.as_ptr(), distance, (*ent).movedir.as_ptr(), (*ent).pos2.as_mut_ptr());

    if (*ent).health != 0 {
        // shootable button
        (*ent).takedamage = qtrue;
    } else {
        // touchable button
        (*ent).touch = Some(Touch_Button);
    }

    InitMover(ent, g);
}

/*
===============================================================================

TRAIN

===============================================================================
*/

const TRAIN_BLOCK_STOPS: c_int = 4;

/*
===============
Think_BeginMoving

The wait time at a corner has completed, so start moving again
===============
*/
pub unsafe fn Think_BeginMoving(ent: *mut gentity_t, g: &mut Game) {
    (*ent).s.pos.trTime = g.level.time;
    (*ent).s.pos.trType = TR_LINEAR_STOP;
}

/*
===============
Reached_Train
===============
*/
pub unsafe fn Reached_Train(ent: *mut gentity_t, g: &mut Game) {
    let next: *mut gentity_t;
    let mut speed: f32;
    let mut move_: vec3_t = [0.0; 3];
    let length: f32;

    // copy the apropriate values
    next = (*ent).nextTrain.ptr();
    if next.is_null() || (*next).nextTrain.ptr().is_null() {
        return; // just stop
    }

    // fire all other targets
    G_UseTargets(next, null_mut(), g);

    // set the new trajectory
    (*ent).nextTrain = (*next).nextTrain;
    VectorCopy((*next).s.origin.as_ptr(), (*ent).pos1.as_mut_ptr());
    VectorCopy((*(*next).nextTrain.ptr()).s.origin.as_ptr(), (*ent).pos2.as_mut_ptr());

    // if the path_corner has a speed, use that
    if (*next).speed != 0.0 {
        speed = (*next).speed;
    } else {
        // otherwise use the train's speed
        speed = (*ent).speed;
    }
    if speed < 1.0 {
        speed = 1.0;
    }

    // calculate duration
    VectorSubtract((*ent).pos2.as_ptr(), (*ent).pos1.as_ptr(), move_.as_mut_ptr());
    length = VectorLength(move_.as_ptr());

    (*ent).s.pos.trDuration = c_ftoi(length * 1000.0 / speed);

    // looping sound
    (*ent).s.loopSound = (*next).soundLoop;

    // start it going
    SetMoverState(ent, MOVER_1TO2, g.level.time, g);

    // if there is a "wait" value on the target, don't start moving yet
    if (*next).wait != 0.0 {
        (*ent).nextthink = c_ftoi(g.level.time as f32 + (*next).wait * 1000.0);
        (*ent).think = Some(Think_BeginMoving);
        (*ent).s.pos.trType = TR_STATIONARY;
    }
}

/*
===============
Think_SetupTrainTargets

Link all the corners together
===============
*/
pub unsafe fn Think_SetupTrainTargets(ent: *mut gentity_t, g: &mut Game) {
    let mut path: *mut gentity_t;
    let mut next: *mut gentity_t;
    let mut start: *mut gentity_t;

    (*ent).nextTrain = EntIdx::of(G_Find(null_mut(), core::mem::offset_of!(gentity_t, targetname) as c_int, (*ent).target, g));
    if (*ent).nextTrain.ptr().is_null() {
        g_printf!(c!("func_train at %s with an unfound target\n"), vtos((*ent).r.absmin.as_ptr(), g));
        return;
    }

    start = null_mut();
    path = (*ent).nextTrain.ptr();
    while path != start {
        if start.is_null() {
            start = path;
        }

        if (*path).target.is_null() {
            g_printf!(c!("Train corner at %s without a target\n"), vtos((*path).s.origin.as_ptr(), g));
            return;
        }

        // find a path_corner among the targets
        // there may also be other targets that get fired when the corner
        // is reached
        next = null_mut();
        loop {
            next = G_Find(next, core::mem::offset_of!(gentity_t, targetname) as c_int, (*path).target, g);
            if next.is_null() {
                g_printf!(c!("Train corner at %s without a target path_corner\n"), vtos((*path).s.origin.as_ptr(), g));
                return;
            }
            if strcmp((*next).classname, c!("path_corner")) == 0 {
                break;
            }
        }

        (*path).nextTrain = EntIdx::of(next);
        path = next;
    }

    // start the train moving from the first corner
    Reached_Train(ent, g);
}

/*QUAKED path_corner (.5 .3 0) (-8 -8 -8) (8 8 8)
Train path corners.
Target: next path corner and other targets to fire
"speed" speed to move to the next corner
"wait" seconds to wait before behining move to next corner
*/
pub unsafe fn SP_path_corner(self_: *mut gentity_t, g: &mut Game) {
    if (*self_).targetname.is_null() {
        g_printf!(c!("path_corner with no targetname at %s\n"), vtos((*self_).s.origin.as_ptr(), g));
        G_FreeEntity(self_, g);
        return;
    }
    // path corners don't need to be linked in
}

/*QUAKED func_train (0 .5 .8) ? START_ON TOGGLE BLOCK_STOPS
A train is a mover that moves between path_corner target points.
Trains MUST HAVE AN ORIGIN BRUSH.
The train spawns at the first target it is pointing at.
"model2"	.md3 model to also draw
"speed"		default 100
"dmg"		default	2
"noise"		looping sound to play when the train is in motion
"target"	next path corner
"color"		constantLight color
"light"		constantLight radius
*/
pub unsafe fn SP_func_train(self_: *mut gentity_t, g: &mut Game) {
    VectorClear((*self_).s.angles.as_mut_ptr());

    if ((*self_).spawnflags & TRAIN_BLOCK_STOPS) != 0 {
        (*self_).damage = 0;
    } else if (*self_).damage == 0 {
        (*self_).damage = 2;
    }

    if (*self_).speed == 0.0 {
        (*self_).speed = 100.0;
    }

    if (*self_).target.is_null() {
        g_printf!(c!("func_train without a target at %s\n"), vtos((*self_).r.absmin.as_ptr(), g));
        G_FreeEntity(self_, g);
        return;
    }

    trap_SetBrushModel(&mut *self_, ocs((*self_).model));
    InitMover(self_, g);

    (*self_).reached = Some(Reached_Train);

    // start trains on the second frame, to make sure their targets have had
    // a chance to spawn
    (*self_).nextthink = g.level.time.wrapping_add(FRAMETIME);
    (*self_).think = Some(Think_SetupTrainTargets);
}

/*
===============================================================================

STATIC

===============================================================================
*/

/*QUAKED func_static (0 .5 .8) ?
A bmodel that just sits there, doing nothing.  Can be used for conditional walls and models.
"model2"	.md3 model to also draw
"color"		constantLight color
"light"		constantLight radius
*/
pub unsafe fn SP_func_static(ent: *mut gentity_t, g: &mut Game) {
    trap_SetBrushModel(&mut *ent, ocs((*ent).model));
    InitMover(ent, g);
    VectorCopy((*ent).s.origin.as_ptr(), (*ent).s.pos.trBase.as_mut_ptr());
    VectorCopy((*ent).s.origin.as_ptr(), (*ent).r.currentOrigin.as_mut_ptr());
}

/*
===============================================================================

ROTATING

===============================================================================
*/

/*QUAKED func_rotating (0 .5 .8) ? START_ON - X_AXIS Y_AXIS
You need to have an origin brush as part of this entity.  The center of that brush will be
the point around which it is rotated. It will rotate around the Z axis by default.  You can
check either the X_AXIS or Y_AXIS box to change that.

"model2"	.md3 model to also draw
"speed"		determines how fast it moves; default value is 100.
"dmg"		damage to inflict when blocked (2 default)
"color"		constantLight color
"light"		constantLight radius
*/
pub unsafe fn SP_func_rotating(ent: *mut gentity_t, g: &mut Game) {
    if (*ent).speed == 0.0 {
        (*ent).speed = 100.0;
    }

    // set the axis of rotation
    (*ent).s.apos.trType = TR_LINEAR;
    if ((*ent).spawnflags & 4) != 0 {
        (*ent).s.apos.trDelta[2] = (*ent).speed;
    } else if ((*ent).spawnflags & 8) != 0 {
        (*ent).s.apos.trDelta[0] = (*ent).speed;
    } else {
        (*ent).s.apos.trDelta[1] = (*ent).speed;
    }

    if (*ent).damage == 0 {
        (*ent).damage = 2;
    }

    trap_SetBrushModel(&mut *ent, ocs((*ent).model));
    InitMover(ent, g);

    VectorCopy((*ent).s.origin.as_ptr(), (*ent).s.pos.trBase.as_mut_ptr());
    VectorCopy((*ent).s.pos.trBase.as_ptr(), (*ent).r.currentOrigin.as_mut_ptr());
    VectorCopy((*ent).s.apos.trBase.as_ptr(), (*ent).r.currentAngles.as_mut_ptr());

    trap_LinkEntity(&mut *ent);
}

/*
===============================================================================

BOBBING

===============================================================================
*/

/*QUAKED func_bobbing (0 .5 .8) ? X_AXIS Y_AXIS
Normally bobs on the Z axis
"model2"	.md3 model to also draw
"height"	amplitude of bob (32 default)
"speed"		seconds to complete a bob cycle (4 default)
"phase"		the 0.0 to 1.0 offset in the cycle to start at
"dmg"		damage to inflict when blocked (2 default)
"color"		constantLight color
"light"		constantLight radius
*/
pub unsafe fn SP_func_bobbing(ent: *mut gentity_t, g: &mut Game) {
    let mut height: f32 = 0.0;
    let mut phase: f32 = 0.0;

    G_SpawnFloat(c!("speed"), c!("4"), &mut (*ent).speed, g);
    G_SpawnFloat(c!("height"), c!("32"), &mut height, g);
    G_SpawnInt(c!("dmg"), c!("2"), &mut (*ent).damage, g);
    G_SpawnFloat(c!("phase"), c!("0"), &mut phase, g);

    trap_SetBrushModel(&mut *ent, ocs((*ent).model));
    InitMover(ent, g);

    VectorCopy((*ent).s.origin.as_ptr(), (*ent).s.pos.trBase.as_mut_ptr());
    VectorCopy((*ent).s.origin.as_ptr(), (*ent).r.currentOrigin.as_mut_ptr());

    (*ent).s.pos.trDuration = c_ftoi((*ent).speed * 1000.0);
    (*ent).s.pos.trTime = c_ftoi((*ent).s.pos.trDuration as f32 * phase);
    (*ent).s.pos.trType = TR_SINE;

    // set the axis of bobbing
    if ((*ent).spawnflags & 1) != 0 {
        (*ent).s.pos.trDelta[0] = height;
    } else if ((*ent).spawnflags & 2) != 0 {
        (*ent).s.pos.trDelta[1] = height;
    } else {
        (*ent).s.pos.trDelta[2] = height;
    }
}

/*
===============================================================================

PENDULUM

===============================================================================
*/

/*QUAKED func_pendulum (0 .5 .8) ?
You need to have an origin brush as part of this entity.
Pendulums always swing north / south on unrotated models.  Add an angles field to the model to allow rotation in other directions.
Pendulum frequency is a physical constant based on the length of the beam and gravity.
"model2"	.md3 model to also draw
"speed"		the number of degrees each way the pendulum swings, (30 default)
"phase"		the 0.0 to 1.0 offset in the cycle to start at
"dmg"		damage to inflict when blocked (2 default)
"color"		constantLight color
"light"		constantLight radius
*/
pub unsafe fn SP_func_pendulum(ent: *mut gentity_t, g: &mut Game) {
    let freq: f32;
    let mut length: f32;
    let mut phase: f32 = 0.0;
    let mut speed: f32 = 0.0;

    G_SpawnFloat(c!("speed"), c!("30"), &mut speed, g);
    G_SpawnInt(c!("dmg"), c!("2"), &mut (*ent).damage, g);
    G_SpawnFloat(c!("phase"), c!("0"), &mut phase, g);

    trap_SetBrushModel(&mut *ent, ocs((*ent).model));

    // find pendulum length
    length = (*ent).r.mins[2].abs();
    if length < 8.0 {
        length = 8.0;
    }

    // 1 / ( M_PI * 2 ) * sqrt( g_gravity.value / ( 3 * length ) ), in double
    freq = (1.0 / (M_PI * 2.0) * ((g_gravity.value / (3.0 * length)) as f64).sqrt()) as f32;

    (*ent).s.pos.trDuration = c_ftoi(1000.0 / freq);

    InitMover(ent, g);

    VectorCopy((*ent).s.origin.as_ptr(), (*ent).s.pos.trBase.as_mut_ptr());
    VectorCopy((*ent).s.origin.as_ptr(), (*ent).r.currentOrigin.as_mut_ptr());

    VectorCopy((*ent).s.angles.as_ptr(), (*ent).s.apos.trBase.as_mut_ptr());

    (*ent).s.apos.trDuration = c_ftoi(1000.0 / freq);
    (*ent).s.apos.trTime = c_ftoi((*ent).s.apos.trDuration as f32 * phase);
    (*ent).s.apos.trType = TR_SINE;
    (*ent).s.apos.trDelta[2] = speed;
}
