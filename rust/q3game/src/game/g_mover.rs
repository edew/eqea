//! g_mover.c: movers. The pushing code (G_MoverPush and the pushed[]
//! stack that backs a blocked move out), the binary movers (doors, plats,
//! buttons) and their triggers, trains and path corners, and the static,
//! rotating, bobbing and pendulum brush models.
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
    pub ent: EntIdx,
    pub origin: vec3_t,
    pub angles: vec3_t,
    pub deltayaw: f32,
}

/*
============
G_TestEntityPosition

============
*/
pub fn G_TestEntityPosition(ent: EntNum, g: &mut Game) -> Option<EntNum> {
    let tr: trace_t;
    let mask: c_int;

    if g.ents[ent].clipmask != 0 {
        mask = g.ents[ent].clipmask;
    } else {
        mask = MASK_SOLID;
    }
    if g.ents[ent].client.is_some() {
        tr = { let a0 = g.clients[g.ents[ent].client.n()].ps.origin; let a1 = g.ents[ent].r.mins; let a2 = g.ents[ent].r.maxs; let a3 = g.clients[g.ents[ent].client.n()].ps.origin; let a4 = g.ents[ent].s.number; trap_Trace(&a0, Some(&a1), Some(&a2), &a3, a4, mask, g) };
    } else {
        tr = { let a0 = g.ents[ent].s.pos.trBase; let a1 = g.ents[ent].r.mins; let a2 = g.ents[ent].r.maxs; let a3 = g.ents[ent].s.pos.trBase; let a4 = g.ents[ent].s.number; trap_Trace(&a0, Some(&a1), Some(&a2), &a3, a4, mask, g) };
    }

    if tr.startsolid != 0 {
        return Some(tr.entityNum as usize);
    }

    None
}

/*
================
G_CreateRotationMatrix
================
*/
pub fn G_CreateRotationMatrix(angles: &vec3_t, matrix: &mut [vec3_t; 3]) {
    let [forward, right, up] = matrix;
    AngleVectors(angles, Some(forward), Some(right), Some(up));
    VectorInverse(&mut matrix[1]);
}

/*
================
G_TransposeMatrix
================
*/
pub fn G_TransposeMatrix(matrix: &[vec3_t; 3], transpose: &mut [vec3_t; 3]) {
    for i in 0..3 {
        for j in 0..3 {
            transpose[i][j] = matrix[j][i];
        }
    }
}

/*
================
G_RotatePoint
================
*/
pub fn G_RotatePoint(point: &mut vec3_t, matrix: &[vec3_t; 3]) {
    let tvec: vec3_t = *point;

    point[0] = DotProduct(&matrix[0], &tvec);
    point[1] = DotProduct(&matrix[1], &tvec);
    point[2] = DotProduct(&matrix[2], &tvec);
}

/*
==================
G_TryPushingEntity

Returns qfalse if the move is blocked
==================
*/
pub fn G_TryPushingEntity(check: EntNum, pusher: EntNum, move_: &vec3_t, amove: &vec3_t, g: &mut Game) -> qboolean {
    let mut matrix: [vec3_t; 3] = [[0.0; 3]; 3];
    let mut transpose: [vec3_t; 3] = [[0.0; 3]; 3];
    let mut org: vec3_t = [0.0; 3];
    let mut org2: vec3_t;
    let mut move2: vec3_t = [0.0; 3];
    let mut block: Option<EntNum>;

    // EF_MOVER_STOP will just stop when contacting another entity
    // instead of pushing it, but entities can still ride on top of it
    if (g.ents[pusher].s.eFlags & EF_MOVER_STOP) != 0 && g.ents[check].s.groundEntityNum != g.ents[pusher].s.number {
        return qfalse;
    }

    // save off the old position
    // (the C tests `>`, which lets one entry be written past the end)
    if g.pushed.len() >= MAX_GENTITIES as usize {
        g_error!(c"pushed_p > &pushed[MAX_GENTITIES]");
    }
    // (deltayaw is read for clients only, as it is set)
    let mut saved = pushed_t {
        ent: EntIdx::some(check),
        origin: g.ents[check].s.pos.trBase,
        angles: g.ents[check].s.apos.trBase,
        deltayaw: 0.0,
    };
    if g.ents[check].client.is_some() {
        let cl = g.ents[check].client.n();
        saved.deltayaw = g.clients[cl].ps.delta_angles[YAW] as f32;
        saved.origin = g.clients[cl].ps.origin;
    }
    g.pushed.push(saved);

    // try moving the contacted entity
    // figure movement due to the pusher's amove
    G_CreateRotationMatrix(amove, &mut transpose);
    G_TransposeMatrix(&transpose, &mut matrix);
    if g.ents[check].client.is_some() {
        VectorSubtract(&g.clients[g.ents[check].client.n()].ps.origin, &g.ents[pusher].r.currentOrigin, &mut org);
    } else {
        VectorSubtract(&g.ents[check].s.pos.trBase, &g.ents[pusher].r.currentOrigin, &mut org);
    }
    org2 = org;
    G_RotatePoint(&mut org2, &matrix);
    VectorSubtract(&org2, &org, &mut move2);
    // add movement
    let trBase = g.ents[check].s.pos.trBase;
    VectorAdd(&trBase, move_, &mut g.ents[check].s.pos.trBase);
    let trBase = g.ents[check].s.pos.trBase;
    VectorAdd(&trBase, &move2, &mut g.ents[check].s.pos.trBase);
    if g.ents[check].client.is_some() {
        let cl = g.ents[check].client.n();
        let origin = g.clients[cl].ps.origin;
        VectorAdd(&origin, move_, &mut g.clients[cl].ps.origin);
        let origin = g.clients[cl].ps.origin;
        VectorAdd(&origin, &move2, &mut g.clients[cl].ps.origin);
        // make sure the client's view rotates when on a rotating mover
        let da = &mut g.clients[cl].ps.delta_angles[YAW];
        *da = da.wrapping_add(ANGLE2SHORT(amove[YAW]));
    }

    // may have pushed them off an edge
    if g.ents[check].s.groundEntityNum != g.ents[pusher].s.number {
        g.ents[check].s.groundEntityNum = -1;
    }

    block = G_TestEntityPosition(check, g);
    if block.is_none() {
        // pushed ok
        if g.ents[check].client.is_some() {
            g.ents[check].r.currentOrigin = g.clients[g.ents[check].client.n()].ps.origin;
        } else {
            g.ents[check].r.currentOrigin = g.ents[check].s.pos.trBase;
        }
        trap_LinkEntity(&mut g.ents[check]);
        return qtrue;
    }

    // if it is ok to leave in the old position, do it
    // this is only relevent for riding entities, not pushed
    // Sliding trapdoors can cause this.
    let last = g.pushed[g.pushed.len() - 1];
    g.ents[check].s.pos.trBase = last.origin;
    if g.ents[check].client.is_some() {
        let cl = g.ents[check].client.n();
        g.clients[cl].ps.origin = last.origin;
    }
    g.ents[check].s.apos.trBase = last.angles;
    block = G_TestEntityPosition(check, g);
    if block.is_none() {
        g.ents[check].s.groundEntityNum = -1;
        g.pushed.pop();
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
pub fn G_CheckProxMinePosition(check: EntNum, g: &mut Game) -> qboolean {
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let tr: trace_t;

    // VectorMA with a double 0.125
    for i in 0..3 {
        start[i] = g.ents[check].s.pos.trBase[i] + g.ents[check].movedir[i] * 0.125;
    }
    VectorMA(&g.ents[check].s.pos.trBase, 2.0, &g.ents[check].movedir, &mut end);
    tr = { let a4 = g.ents[check].s.number; trap_Trace(&start, None, None, &end, a4, MASK_SOLID, g) };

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
pub fn G_TryPushingProxMine(check: EntNum, pusher: EntNum, move_: &vec3_t, amove: &vec3_t, g: &mut Game) -> qboolean {
    let mut forward: vec3_t = [0.0; 3];
    let mut right: vec3_t = [0.0; 3];
    let mut up: vec3_t = [0.0; 3];
    let mut org: vec3_t = [0.0; 3];
    let mut org2: vec3_t = [0.0; 3];
    let mut move2: vec3_t = [0.0; 3];
    let ret: c_int;

    // we need this for pushing things later
    VectorSubtract(&vec3_origin, amove, &mut org);
    AngleVectors(&org, Some(&mut forward), Some(&mut right), Some(&mut up));

    // try moving the contacted entity
    let trBase = g.ents[check].s.pos.trBase;
    VectorAdd(&trBase, move_, &mut g.ents[check].s.pos.trBase);

    // figure movement due to the pusher's amove
    let trBase = g.ents[check].s.pos.trBase;
    VectorSubtract(&trBase, &g.ents[pusher].r.currentOrigin, &mut org);
    org2[0] = DotProduct(&org, &forward);
    org2[1] = -DotProduct(&org, &right);
    org2[2] = DotProduct(&org, &up);
    VectorSubtract(&org2, &org, &mut move2);
    VectorAdd(&trBase, &move2, &mut g.ents[check].s.pos.trBase);

    ret = G_CheckProxMinePosition(check, g) as c_int;
    if ret != 0 {
        g.ents[check].r.currentOrigin = g.ents[check].s.pos.trBase;
        trap_LinkEntity(&mut g.ents[check]);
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
pub fn G_MoverPush(
    pusher: EntNum,
    move_: &vec3_t,
    amove: &vec3_t,
    obstacle: &mut Option<EntNum>,
    g: &mut Game,
) -> qboolean {
    let mut check: EntNum;
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut entityList: [c_int; MAX_GENTITIES as usize] = [0; MAX_GENTITIES as usize];
    let listedEntities: c_int;
    let mut totalMins: vec3_t = [0.0; 3];
    let mut totalMaxs: vec3_t = [0.0; 3];
    let mv = |i: usize| move_[i];

    *obstacle = None;

    // mins/maxs are the bounds at the destination
    // totalMins / totalMaxs are the bounds for the entire move
    if g.ents[pusher].r.currentAngles[0] != 0.0
        || g.ents[pusher].r.currentAngles[1] != 0.0
        || g.ents[pusher].r.currentAngles[2] != 0.0
        || amove[0] != 0.0
        || amove[1] != 0.0
        || amove[2] != 0.0
    {
        let radius: f32;

        radius = RadiusFromBounds(&g.ents[pusher].r.mins, &g.ents[pusher].r.maxs);
        for i in 0..3 {
            mins[i] = g.ents[pusher].r.currentOrigin[i] + mv(i) - radius;
            maxs[i] = g.ents[pusher].r.currentOrigin[i] + mv(i) + radius;
            totalMins[i] = mins[i] - mv(i);
            totalMaxs[i] = maxs[i] - mv(i);
        }
    } else {
        for i in 0..3 {
            mins[i] = g.ents[pusher].r.absmin[i] + mv(i);
            maxs[i] = g.ents[pusher].r.absmax[i] + mv(i);
        }

        totalMins = g.ents[pusher].r.absmin;
        totalMaxs = g.ents[pusher].r.absmax;
        for i in 0..3 {
            if mv(i) > 0.0 {
                totalMaxs[i] += mv(i);
            } else {
                totalMins[i] += mv(i);
            }
        }
    }

    // unlink the pusher so we don't get it in the entityList
    trap_UnlinkEntity(&mut g.ents[pusher]);

    listedEntities = trap_EntitiesInBox(&totalMins, &totalMaxs, &mut entityList, g);

    // move the pusher to it's final position
    let co = g.ents[pusher].r.currentOrigin;
    VectorAdd(&co, move_, &mut g.ents[pusher].r.currentOrigin);
    let ca = g.ents[pusher].r.currentAngles;
    VectorAdd(&ca, amove, &mut g.ents[pusher].r.currentAngles);
    trap_LinkEntity(&mut g.ents[pusher]);

    // see if any solid entities are inside the final position
    for e in 0..listedEntities.max(0) as usize {
        check = entityList[e] as usize;

        #[cfg(missionpack)]
        {
            if g.ents[check].s.eType == ET_MISSILE {
                // if it is a prox mine
                if g.ents[check].classname == Some(c"prox mine") {
                    // if this prox mine is attached to this mover try to move it with the pusher
                    if g.ents[check].enemy.get() == Some(pusher) {
                        if G_TryPushingProxMine(check, pusher, move_, amove, g) == 0 {
                            //explode
                            g.ents[check].s.loopSound = 0;
                            G_AddEvent(check, EV_PROXIMITY_MINE_TRIGGER, 0, g);
                            G_ExplodeMissile(check, g);
                            if let Some(activator) = g.ents[check].activator.get() {
                                G_FreeEntity(activator, g);
                                g.ents[check].activator = EntIdx::NONE;
                            }
                            //G_Printf("prox mine explodes\n");
                        }
                    } else {
                        //check if the prox mine is crushed by the mover
                        if G_CheckProxMinePosition(check, g) == 0 {
                            //explode
                            g.ents[check].s.loopSound = 0;
                            G_AddEvent(check, EV_PROXIMITY_MINE_TRIGGER, 0, g);
                            G_ExplodeMissile(check, g);
                            if let Some(activator) = g.ents[check].activator.get() {
                                G_FreeEntity(activator, g);
                                g.ents[check].activator = EntIdx::NONE;
                            }
                            //G_Printf("prox mine explodes\n");
                        }
                    }
                    continue;
                }
            }
        }
        // only push items and players
        if g.ents[check].s.eType != ET_ITEM && g.ents[check].s.eType != ET_PLAYER && g.ents[check].physicsObject == 0 {
            continue;
        }

        // if the entity is standing on the pusher, it will definitely be moved
        if g.ents[check].s.groundEntityNum != g.ents[pusher].s.number {
            // see if the ent needs to be tested
            if g.ents[check].r.absmin[0] >= maxs[0]
                || g.ents[check].r.absmin[1] >= maxs[1]
                || g.ents[check].r.absmin[2] >= maxs[2]
                || g.ents[check].r.absmax[0] <= mins[0]
                || g.ents[check].r.absmax[1] <= mins[1]
                || g.ents[check].r.absmax[2] <= mins[2]
            {
                continue;
            }
            // see if the ent's bbox is inside the pusher's final position
            // this does allow a fast moving object to pass through a thin entity...
            if G_TestEntityPosition(check, g).is_none() {
                continue;
            }
        }

        // the entity needs to be pushed
        if G_TryPushingEntity(check, pusher, move_, amove, g) != 0 {
            continue;
        }

        // the move was blocked an entity

        // bobbing entities are instant-kill and never get blocked
        if g.ents[pusher].s.pos.trType == TR_SINE || g.ents[pusher].s.apos.trType == TR_SINE {
            G_Damage(check, Some(pusher), Some(pusher), None, None, 99999, 0, MOD_CRUSH, g);
            continue;
        }

        // save off the obstacle so we can call the block function (crush, etc)
        *obstacle = Some(check);

        // move back any entities we already moved
        // go backwards, so if the same entity was pushed
        // twice, it goes back to the original position
        for k in (0..g.pushed.len()).rev() {
            let p = g.pushed[k];
            let e = p.ent.n();
            g.ents[e].s.pos.trBase = p.origin;
            g.ents[e].s.apos.trBase = p.angles;
            if g.ents[e].client.is_some() {
                g.clients[g.ents[e].client.n()].ps.delta_angles[YAW] = c_ftoi(p.deltayaw);
                g.clients[g.ents[e].client.n()].ps.origin = p.origin;
            }
            trap_LinkEntity(&mut g.ents[e]);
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
pub fn G_MoverTeam(ent: EntNum, g: &mut Game) {
    let mut move_: vec3_t = [0.0; 3];
    let mut amove: vec3_t = [0.0; 3];
    let mut part: Option<EntNum>;
    let mut obstacle: Option<EntNum>;
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];

    obstacle = None;

    // make sure all team slaves can move before commiting
    // any moves or calling any think functions
    // if the move is blocked, all moved objects will be backed out
    g.pushed.clear();
    part = Some(ent);
    while let Some(p) = part {
        // get current position
        BG_EvaluateTrajectory(&g.ents[p].s.pos, g.level.time, &mut origin);
        BG_EvaluateTrajectory(&g.ents[p].s.apos, g.level.time, &mut angles);
        VectorSubtract(&origin, &g.ents[p].r.currentOrigin, &mut move_);
        VectorSubtract(&angles, &g.ents[p].r.currentAngles, &mut amove);
        if G_MoverPush(p, &move_, &amove, &mut obstacle, g) == 0 {
            break; // move was blocked
        }
        part = g.ents[p].teamchain.get();
    }

    if part.is_some() {
        // go back to the previous position
        part = Some(ent);
        while let Some(p) = part {
            let dt = g.level.time.wrapping_sub(g.level.previousTime);
            g.ents[p].s.pos.trTime = g.ents[p].s.pos.trTime.wrapping_add(dt);
            g.ents[p].s.apos.trTime = g.ents[p].s.apos.trTime.wrapping_add(dt);
            let (pos, apos) = (g.ents[p].s.pos, g.ents[p].s.apos);
            BG_EvaluateTrajectory(&pos, g.level.time, &mut g.ents[p].r.currentOrigin);
            BG_EvaluateTrajectory(&apos, g.level.time, &mut g.ents[p].r.currentAngles);
            trap_LinkEntity(&mut g.ents[p]);
            part = g.ents[p].teamchain.get();
        }

        // if the pusher has a "blocked" function, call it
        if let Some(blocked) = g.ents[ent].blocked {
            blocked(ent, obstacle.expect("G_MoverTeam: blocked without an obstacle"), g);
        }
        return;
    }

    // the move succeeded
    part = Some(ent);
    while let Some(p) = part {
        // call the reached function if time is at or past end point
        if g.ents[p].s.pos.trType == TR_LINEAR_STOP {
            if g.level.time >= g.ents[p].s.pos.trTime.wrapping_add(g.ents[p].s.pos.trDuration) {
                if let Some(reached) = g.ents[p].reached {
                    reached(p, g);
                }
            }
        }
        part = g.ents[p].teamchain.get();
    }
}

/*
================
G_RunMover

================
*/
pub fn G_RunMover(ent: EntNum, g: &mut Game) {
    // if not a team captain, don't do anything, because
    // the captain will handle everything
    if (g.ents[ent].flags & FL_TEAMSLAVE) != 0 {
        return;
    }

    // if stationary at one of the positions, don't move anything
    if g.ents[ent].s.pos.trType != TR_STATIONARY || g.ents[ent].s.apos.trType != TR_STATIONARY {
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
pub fn SetMoverState(ent: EntNum, moverState: moverState_t, time: c_int, g: &mut Game) {
    let mut delta: vec3_t = [0.0; 3];
    let f: f32;

    g.ents[ent].moverState = moverState;

    g.ents[ent].s.pos.trTime = time;
    match moverState {
        MOVER_POS1 => {
            g.ents[ent].s.pos.trBase = g.ents[ent].pos1;
            g.ents[ent].s.pos.trType = TR_STATIONARY;
        }
        MOVER_POS2 => {
            g.ents[ent].s.pos.trBase = g.ents[ent].pos2;
            g.ents[ent].s.pos.trType = TR_STATIONARY;
        }
        MOVER_1TO2 => {
            g.ents[ent].s.pos.trBase = g.ents[ent].pos1;
            VectorSubtract(&g.ents[ent].pos2, &g.ents[ent].pos1, &mut delta);
            f = 1000.0 / g.ents[ent].s.pos.trDuration as f32;
            VectorScale(&delta, f, &mut g.ents[ent].s.pos.trDelta);
            g.ents[ent].s.pos.trType = TR_LINEAR_STOP;
        }
        MOVER_2TO1 => {
            g.ents[ent].s.pos.trBase = g.ents[ent].pos2;
            VectorSubtract(&g.ents[ent].pos1, &g.ents[ent].pos2, &mut delta);
            f = 1000.0 / g.ents[ent].s.pos.trDuration as f32;
            VectorScale(&delta, f, &mut g.ents[ent].s.pos.trDelta);
            g.ents[ent].s.pos.trType = TR_LINEAR_STOP;
        }
        _ => {}
    }
    let pos = g.ents[ent].s.pos;
    BG_EvaluateTrajectory(&pos, g.level.time, &mut g.ents[ent].r.currentOrigin);
    trap_LinkEntity(&mut g.ents[ent]);
}

/*
================
MatchTeam

All entities in a mover team will move from pos1 to pos2
in the same amount of time
================
*/
pub fn MatchTeam(teamLeader: EntNum, moverState: c_int, time: c_int, g: &mut Game) {
    let mut slave: Option<EntNum>;

    slave = Some(teamLeader);
    while let Some(s) = slave {
        SetMoverState(s, moverState, time, g);
        slave = g.ents[s].teamchain.get();
    }
}

/*
================
ReturnToPos1
================
*/
pub fn ReturnToPos1(ent: EntNum, g: &mut Game) {
    MatchTeam(ent, MOVER_2TO1, g.level.time, g);

    // looping sound
    g.ents[ent].s.loopSound = g.ents[ent].soundLoop;

    // starting sound
    if g.ents[ent].sound2to1 != 0 {
        G_AddEvent(ent, EV_GENERAL_SOUND, g.ents[ent].sound2to1, g);
    }
}

/*
================
Reached_BinaryMover
================
*/
pub fn Reached_BinaryMover(ent: EntNum, g: &mut Game) {
    // stop the looping sound
    g.ents[ent].s.loopSound = g.ents[ent].soundLoop;

    if g.ents[ent].moverState == MOVER_1TO2 {
        // reached pos2
        SetMoverState(ent, MOVER_POS2, g.level.time, g);

        // play sound
        if g.ents[ent].soundPos2 != 0 {
            G_AddEvent(ent, EV_GENERAL_SOUND, g.ents[ent].soundPos2, g);
        }

        // return to pos1 after a delay
        g.ents[ent].think = Some(ReturnToPos1);
        g.ents[ent].nextthink = c_ftoi(g.level.time as f32 + g.ents[ent].wait);

        // fire targets
        if g.ents[ent].activator.is_none() {
            g.ents[ent].activator = EntIdx::some(ent);
        }
        G_UseTargets(ent, g.ents[ent].activator.get(), g);
    } else if g.ents[ent].moverState == MOVER_2TO1 {
        // reached pos1
        SetMoverState(ent, MOVER_POS1, g.level.time, g);

        // play sound
        if g.ents[ent].soundPos1 != 0 {
            G_AddEvent(ent, EV_GENERAL_SOUND, g.ents[ent].soundPos1, g);
        }

        // close areaportals
        if g.ents[ent].teammaster.get() == Some(ent) || g.ents[ent].teammaster.is_none() {
            trap_AdjustAreaPortalState(&mut g.ents[ent], false);
        }
    } else {
        g_error!(c"Reached_BinaryMover: bad moverState");
    }
}

/*
================
Use_BinaryMover
================
*/
pub fn Use_BinaryMover(ent: EntNum, other: EntNum, activator: Option<EntNum>, g: &mut Game) {
    let total: c_int;
    let mut partial: c_int;

    // only the master should be used
    if (g.ents[ent].flags & FL_TEAMSLAVE) != 0 {
        Use_BinaryMover(g.ents[ent].teammaster.n(), other, activator, g);
        return;
    }

    g.ents[ent].activator = EntIdx::of(activator);

    if g.ents[ent].moverState == MOVER_POS1 {
        // start moving 50 msec later, becase if this was player
        // triggered, level.time hasn't been advanced yet
        MatchTeam(ent, MOVER_1TO2, g.level.time.wrapping_add(50), g);

        // starting sound
        if g.ents[ent].sound1to2 != 0 {
            G_AddEvent(ent, EV_GENERAL_SOUND, g.ents[ent].sound1to2, g);
        }

        // looping sound
        g.ents[ent].s.loopSound = g.ents[ent].soundLoop;

        // open areaportal
        if g.ents[ent].teammaster.get() == Some(ent) || g.ents[ent].teammaster.is_none() {
            trap_AdjustAreaPortalState(&mut g.ents[ent], true);
        }
        return;
    }

    // if all the way up, just delay before coming down
    if g.ents[ent].moverState == MOVER_POS2 {
        g.ents[ent].nextthink = c_ftoi(g.level.time as f32 + g.ents[ent].wait);
        return;
    }

    // only partway down before reversing
    if g.ents[ent].moverState == MOVER_2TO1 {
        total = g.ents[ent].s.pos.trDuration;
        partial = g.level.time.wrapping_sub(g.ents[ent].s.pos.trTime);
        if partial > total {
            partial = total;
        }

        MatchTeam(ent, MOVER_1TO2, g.level.time.wrapping_sub(total.wrapping_sub(partial)), g);

        if g.ents[ent].sound1to2 != 0 {
            G_AddEvent(ent, EV_GENERAL_SOUND, g.ents[ent].sound1to2, g);
        }
        return;
    }

    // only partway up before reversing
    if g.ents[ent].moverState == MOVER_1TO2 {
        total = g.ents[ent].s.pos.trDuration;
        partial = g.level.time.wrapping_sub(g.ents[ent].s.pos.trTime);
        if partial > total {
            partial = total;
        }

        MatchTeam(ent, MOVER_2TO1, g.level.time.wrapping_sub(total.wrapping_sub(partial)), g);

        if g.ents[ent].sound2to1 != 0 {
            G_AddEvent(ent, EV_GENERAL_SOUND, g.ents[ent].sound2to1, g);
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
pub fn InitMover(ent: EntNum, g: &mut Game) {
    let mut move_: vec3_t = [0.0; 3];
    let distance: f32;
    let mut light: f32 = 0.0;
    let mut color: vec3_t = [0.0; 3];
    let lightSet: qboolean;
    let colorSet: qboolean;
    let mut sound = CString::default();

    // if the "model2" key is set, use a seperate model
    // for drawing, but clip against the brushes
    if g.ents[ent].model2.is_some() {
        g.ents[ent].s.modelindex2 = G_ModelIndex(g.ents[ent].model2);
    }

    // if the "loopsound" key is set, use a constant looping sound when moving
    if G_SpawnString(c"noise", c"100", &mut sound, g) != 0 {
        g.ents[ent].s.loopSound = G_SoundIndex(sound.as_c_str());
    }

    // if the "color" or "light" keys are set, setup constantLight
    lightSet = G_SpawnFloat(c"light", c"100", &mut light, g);
    colorSet = G_SpawnVector(c"color", c"1 1 1", &mut color, g);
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
        g.ents[ent].s.constantLight = r | (green << 8) | (b << 16) | (i << 24);
    }

    g.ents[ent].use_ = Some(Use_BinaryMover);
    g.ents[ent].reached = Some(Reached_BinaryMover);

    g.ents[ent].moverState = MOVER_POS1;
    g.ents[ent].r.svFlags = SVF_USE_CURRENT_ORIGIN;
    g.ents[ent].s.eType = ET_MOVER;
    g.ents[ent].r.currentOrigin = g.ents[ent].pos1;
    trap_LinkEntity(&mut g.ents[ent]);

    g.ents[ent].s.pos.trType = TR_STATIONARY;
    g.ents[ent].s.pos.trBase = g.ents[ent].pos1;

    // calculate time to reach second position from speed
    VectorSubtract(&g.ents[ent].pos2, &g.ents[ent].pos1, &mut move_);
    distance = VectorLength(&move_);
    if g.ents[ent].speed == 0.0 {
        g.ents[ent].speed = 100.0;
    }
    VectorScale(&move_, g.ents[ent].speed, &mut g.ents[ent].s.pos.trDelta);
    g.ents[ent].s.pos.trDuration = c_ftoi(distance * 1000.0 / g.ents[ent].speed);
    if g.ents[ent].s.pos.trDuration <= 0 {
        g.ents[ent].s.pos.trDuration = 1;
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
pub fn Blocked_Door(ent: EntNum, other: EntNum, g: &mut Game) {
    // remove anything other than a client
    if g.ents[other].client.is_none() {
        // except CTF flags!!!!
        if g.ents[other].s.eType == ET_ITEM && bg_itemlist[g.ents[other].item.n()].giType == IT_TEAM {
            Team_DroppedFlagThink(other, g);
            return;
        }
        G_TempEntity(&{ g.ents[other].s.origin }, EV_ITEM_POP, g);
        G_FreeEntity(other, g);
        return;
    }

    if g.ents[ent].damage != 0 {
        G_Damage(other, Some(ent), Some(ent), None, None, g.ents[ent].damage, 0, MOD_CRUSH, g);
    }
    if (g.ents[ent].spawnflags & 4) != 0 {
        return; // crushers don't reverse
    }

    // reverse direction
    Use_BinaryMover(ent, ent, Some(other), g);
}

/*
================
Touch_DoorTriggerSpectator
================
*/
fn Touch_DoorTriggerSpectator(ent: EntNum, other: EntNum, _trace: Option<&trace_t>, g: &mut Game) {
    let axis: usize;
    let mut origin: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];

    axis = g.ents[ent].count as usize;
    VectorClear(&mut dir);
    if (g.ents[other].s.origin[axis] - g.ents[ent].r.absmax[axis]).abs()
        < (g.ents[other].s.origin[axis] - g.ents[ent].r.absmin[axis]).abs()
    {
        origin[axis] = g.ents[ent].r.absmin[axis] - 10.0;
        dir[axis] = -1.0;
    } else {
        origin[axis] = g.ents[ent].r.absmax[axis] + 10.0;
        dir[axis] = 1.0;
    }
    for i in 0..3 {
        if i == axis {
            continue;
        }
        origin[i] = (g.ents[ent].r.absmin[i] + g.ents[ent].r.absmax[i]) * 0.5;
    }
    vectoangles(&dir, &mut angles);
    TeleportPlayer(other, &origin, &angles, g);
}

/*
================
Touch_DoorTrigger
================
*/
pub fn Touch_DoorTrigger(ent: EntNum, other: EntNum, trace: Option<&trace_t>, g: &mut Game) {
    if g.ents[other].client.is_some() && g.clients[g.ents[other].client.n()].sess.sessionTeam == TEAM_SPECTATOR {
        // if the door is not open and not opening
        if g.ents[g.ents[ent].parent.n()].moverState != MOVER_1TO2
            && g.ents[g.ents[ent].parent.n()].moverState != MOVER_POS2
        {
            Touch_DoorTriggerSpectator(ent, other, trace, g);
        }
    } else if g.ents[g.ents[ent].parent.n()].moverState != MOVER_1TO2 {
        Use_BinaryMover(g.ents[ent].parent.n(), ent, Some(other), g);
    }
}

/*
======================
Think_SpawnNewDoorTrigger

All of the parts of a door have been spawned, so create
a trigger that encloses all of them
======================
*/
pub fn Think_SpawnNewDoorTrigger(ent: EntNum, g: &mut Game) {
    let mut other: Option<EntNum>;
    let mut mins: vec3_t;
    let mut maxs: vec3_t;
    let mut best: usize;

    // set all of the slaves as shootable
    other = Some(ent);
    while let Some(o) = other {
        g.ents[o].takedamage = qtrue;
        other = g.ents[o].teamchain.get();
    }

    // find the bounds of everything on the team
    mins = g.ents[ent].r.absmin;
    maxs = g.ents[ent].r.absmax;

    other = g.ents[ent].teamchain.get();
    while let Some(o) = other {
        AddPointToBounds(&g.ents[o].r.absmin, &mut mins, &mut maxs);
        AddPointToBounds(&g.ents[o].r.absmax, &mut mins, &mut maxs);
        other = g.ents[o].teamchain.get();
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
    let other = G_Spawn(g);
    g.ents[other].classname = Some(c"door_trigger");
    g.ents[other].r.mins = mins;
    g.ents[other].r.maxs = maxs;
    g.ents[other].parent = EntIdx::some(ent);
    g.ents[other].r.contents = CONTENTS_TRIGGER;
    g.ents[other].touch = Some(Touch_DoorTrigger);
    // remember the thinnest axis
    g.ents[other].count = best as c_int;
    trap_LinkEntity(&mut g.ents[other]);

    MatchTeam(ent, g.ents[ent].moverState, g.level.time, g);
}

pub fn Think_MatchTeam(ent: EntNum, g: &mut Game) {
    MatchTeam(ent, g.ents[ent].moverState, g.level.time, g);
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
pub fn SP_func_door(ent: EntNum, g: &mut Game) {
    let mut abs_movedir: vec3_t = [0.0; 3];
    let distance: f32;
    let mut size: vec3_t = [0.0; 3];
    let mut lip: f32 = 0.0;

    g.ents[ent].sound2to1 = G_SoundIndex(c"sound/movers/doors/dr1_strt.wav");
    g.ents[ent].sound1to2 = g.ents[ent].sound2to1;
    g.ents[ent].soundPos2 = G_SoundIndex(c"sound/movers/doors/dr1_end.wav");
    g.ents[ent].soundPos1 = g.ents[ent].soundPos2;

    g.ents[ent].blocked = Some(Blocked_Door);

    // default speed of 400
    if g.ents[ent].speed == 0.0 {
        g.ents[ent].speed = 400.0;
    }

    // default wait of 2 seconds
    if g.ents[ent].wait == 0.0 {
        g.ents[ent].wait = 2.0;
    }
    g.ents[ent].wait *= 1000.0;

    // default lip of 8 units
    G_SpawnFloat(c"lip", c"8", &mut lip, g);

    // default damage of 2 points
    let mut spawned = g.ents[ent].damage;
    G_SpawnInt(c"dmg", c"2", &mut spawned, g);
    g.ents[ent].damage = spawned;

    // first position at start
    g.ents[ent].pos1 = g.ents[ent].s.origin;

    // calculate second position
    let model = g.ents[ent].model;
    trap_SetBrushModel(&mut g.ents[ent], model);
    {
        let (mut angles, mut movedir) = (g.ents[ent].s.angles, g.ents[ent].movedir);
        G_SetMovedir(&mut angles, &mut movedir);
        (g.ents[ent].s.angles, g.ents[ent].movedir) = (angles, movedir);
    }
    abs_movedir[0] = g.ents[ent].movedir[0].abs();
    abs_movedir[1] = g.ents[ent].movedir[1].abs();
    abs_movedir[2] = g.ents[ent].movedir[2].abs();
    VectorSubtract(&g.ents[ent].r.maxs, &g.ents[ent].r.mins, &mut size);
    distance = DotProduct(&abs_movedir, &size) - lip;
    VectorMA(&{ g.ents[ent].pos1 }, distance, &{ g.ents[ent].movedir }, &mut g.ents[ent].pos2);

    // if "start_open", reverse position 1 and 2
    if (g.ents[ent].spawnflags & 1) != 0 {
        let temp: vec3_t = g.ents[ent].pos2;
        g.ents[ent].pos2 = g.ents[ent].s.origin;
        g.ents[ent].pos1 = temp;
    }

    InitMover(ent, g);

    g.ents[ent].nextthink = g.level.time.wrapping_add(FRAMETIME);

    if (g.ents[ent].flags & FL_TEAMSLAVE) == 0 {
        let mut health: c_int = 0;

        G_SpawnInt(c"health", c"0", &mut health, g);
        if health != 0 {
            g.ents[ent].takedamage = qtrue;
        }
        if g.ents[ent].targetname.is_some() || health != 0 {
            // non touch/shoot doors
            g.ents[ent].think = Some(Think_MatchTeam);
        } else {
            g.ents[ent].think = Some(Think_SpawnNewDoorTrigger);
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
pub fn Touch_Plat(ent: EntNum, other: EntNum, _trace: Option<&trace_t>, g: &mut Game) {
    if g.ents[other].client.is_none() || g.clients[g.ents[other].client.n()].ps.stats[STAT_HEALTH as usize] <= 0 {
        return;
    }

    // delay return-to-pos1 by one second
    if g.ents[ent].moverState == MOVER_POS2 {
        g.ents[ent].nextthink = g.level.time.wrapping_add(1000);
    }
}

/*
==============
Touch_PlatCenterTrigger

If the plat is at the bottom position, start it going up
===============
*/
pub fn Touch_PlatCenterTrigger(ent: EntNum, other: EntNum, _trace: Option<&trace_t>, g: &mut Game) {
    if g.ents[other].client.is_none() {
        return;
    }

    if g.ents[g.ents[ent].parent.n()].moverState == MOVER_POS1 {
        Use_BinaryMover(g.ents[ent].parent.n(), ent, Some(other), g);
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
pub fn SpawnPlatTrigger(ent: EntNum, g: &mut Game) {
    let trigger: EntNum;
    let mut tmin: vec3_t = [0.0; 3];
    let mut tmax: vec3_t = [0.0; 3];

    // the middle trigger will be a thin trigger just
    // above the starting position
    trigger = G_Spawn(g);
    g.ents[trigger].classname = Some(c"plat_trigger");
    g.ents[trigger].touch = Some(Touch_PlatCenterTrigger);
    g.ents[trigger].r.contents = CONTENTS_TRIGGER;
    g.ents[trigger].parent = EntIdx::some(ent);

    tmin[0] = g.ents[ent].pos1[0] + g.ents[ent].r.mins[0] + 33.0;
    tmin[1] = g.ents[ent].pos1[1] + g.ents[ent].r.mins[1] + 33.0;
    tmin[2] = g.ents[ent].pos1[2] + g.ents[ent].r.mins[2];

    tmax[0] = g.ents[ent].pos1[0] + g.ents[ent].r.maxs[0] - 33.0;
    tmax[1] = g.ents[ent].pos1[1] + g.ents[ent].r.maxs[1] - 33.0;
    tmax[2] = g.ents[ent].pos1[2] + g.ents[ent].r.maxs[2] + 8.0;

    if tmax[0] <= tmin[0] {
        tmin[0] = g.ents[ent].pos1[0] + (g.ents[ent].r.mins[0] + g.ents[ent].r.maxs[0]) * 0.5;
        tmax[0] = tmin[0] + 1.0;
    }
    if tmax[1] <= tmin[1] {
        tmin[1] = g.ents[ent].pos1[1] + (g.ents[ent].r.mins[1] + g.ents[ent].r.maxs[1]) * 0.5;
        tmax[1] = tmin[1] + 1.0;
    }

    g.ents[trigger].r.mins = tmin;
    g.ents[trigger].r.maxs = tmax;

    trap_LinkEntity(&mut g.ents[trigger]);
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
pub fn SP_func_plat(ent: EntNum, g: &mut Game) {
    let mut lip: f32 = 0.0;
    let mut height: f32 = 0.0;

    g.ents[ent].sound2to1 = G_SoundIndex(c"sound/movers/plats/pt1_strt.wav");
    g.ents[ent].sound1to2 = g.ents[ent].sound2to1;
    g.ents[ent].soundPos2 = G_SoundIndex(c"sound/movers/plats/pt1_end.wav");
    g.ents[ent].soundPos1 = g.ents[ent].soundPos2;

    VectorClear(&mut g.ents[ent].s.angles);

    let mut spawned = g.ents[ent].speed;

    G_SpawnFloat(c"speed", c"200", &mut spawned, g);

    g.ents[ent].speed = spawned;
    let mut spawned = g.ents[ent].damage;
    G_SpawnInt(c"dmg", c"2", &mut spawned, g);
    g.ents[ent].damage = spawned;
    let mut spawned = g.ents[ent].wait;
    G_SpawnFloat(c"wait", c"1", &mut spawned, g);
    g.ents[ent].wait = spawned;
    G_SpawnFloat(c"lip", c"8", &mut lip, g);

    g.ents[ent].wait = 1000.0;

    // create second position
    let model = g.ents[ent].model;
    trap_SetBrushModel(&mut g.ents[ent], model);

    if G_SpawnFloat(c"height", c"0", &mut height, g) == 0 {
        height = (g.ents[ent].r.maxs[2] - g.ents[ent].r.mins[2]) - lip;
    }

    // pos1 is the rest (bottom) position, pos2 is the top
    g.ents[ent].pos2 = g.ents[ent].s.origin;
    g.ents[ent].pos1 = g.ents[ent].pos2;
    g.ents[ent].pos1[2] -= height;

    InitMover(ent, g);

    // touch function keeps the plat from returning while
    // a live player is standing on it
    g.ents[ent].touch = Some(Touch_Plat);

    g.ents[ent].blocked = Some(Blocked_Door);

    g.ents[ent].parent = EntIdx::some(ent); // so it can be treated as a door

    // spawn the trigger if one hasn't been custom made
    if g.ents[ent].targetname.is_none() {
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
pub fn Touch_Button(ent: EntNum, other: EntNum, _trace: Option<&trace_t>, g: &mut Game) {
    if g.ents[other].client.is_none() {
        return;
    }

    if g.ents[ent].moverState == MOVER_POS1 {
        Use_BinaryMover(ent, other, Some(other), g);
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
pub fn SP_func_button(ent: EntNum, g: &mut Game) {
    let mut abs_movedir: vec3_t = [0.0; 3];
    let distance: f32;
    let mut size: vec3_t = [0.0; 3];
    let mut lip: f32 = 0.0;

    g.ents[ent].sound1to2 = G_SoundIndex(c"sound/movers/switches/butn2.wav");

    if g.ents[ent].speed == 0.0 {
        g.ents[ent].speed = 40.0;
    }

    if g.ents[ent].wait == 0.0 {
        g.ents[ent].wait = 1.0;
    }
    g.ents[ent].wait *= 1000.0;

    // first position
    g.ents[ent].pos1 = g.ents[ent].s.origin;

    // calculate second position
    let model = g.ents[ent].model;
    trap_SetBrushModel(&mut g.ents[ent], model);

    G_SpawnFloat(c"lip", c"4", &mut lip, g);

    {
        let (mut angles, mut movedir) = (g.ents[ent].s.angles, g.ents[ent].movedir);
        G_SetMovedir(&mut angles, &mut movedir);
        (g.ents[ent].s.angles, g.ents[ent].movedir) = (angles, movedir);
    }
    abs_movedir[0] = g.ents[ent].movedir[0].abs();
    abs_movedir[1] = g.ents[ent].movedir[1].abs();
    abs_movedir[2] = g.ents[ent].movedir[2].abs();
    VectorSubtract(&g.ents[ent].r.maxs, &g.ents[ent].r.mins, &mut size);
    distance = abs_movedir[0] * size[0] + abs_movedir[1] * size[1] + abs_movedir[2] * size[2] - lip;
    VectorMA(&{ g.ents[ent].pos1 }, distance, &{ g.ents[ent].movedir }, &mut g.ents[ent].pos2);

    if g.ents[ent].health != 0 {
        // shootable button
        g.ents[ent].takedamage = qtrue;
    } else {
        // touchable button
        g.ents[ent].touch = Some(Touch_Button);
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
pub fn Think_BeginMoving(ent: EntNum, g: &mut Game) {
    g.ents[ent].s.pos.trTime = g.level.time;
    g.ents[ent].s.pos.trType = TR_LINEAR_STOP;
}

/*
===============
Reached_Train
===============
*/
pub fn Reached_Train(ent: EntNum, g: &mut Game) {
    let next: EntNum;
    let mut speed: f32;
    let mut move_: vec3_t = [0.0; 3];
    let length: f32;

    // copy the apropriate values
    let Some(n) = g.ents[ent].nextTrain.get() else {
        return; // just stop
    };
    next = n;
    if g.ents[next].nextTrain.is_none() {
        return; // just stop
    }

    // fire all other targets
    G_UseTargets(next, None, g);

    // set the new trajectory
    g.ents[ent].nextTrain = g.ents[next].nextTrain;
    g.ents[ent].pos1 = g.ents[next].s.origin;
    g.ents[ent].pos2 = g.ents[g.ents[next].nextTrain.n()].s.origin;

    // if the path_corner has a speed, use that
    if g.ents[next].speed != 0.0 {
        speed = g.ents[next].speed;
    } else {
        // otherwise use the train's speed
        speed = g.ents[ent].speed;
    }
    if speed < 1.0 {
        speed = 1.0;
    }

    // calculate duration
    VectorSubtract(&g.ents[ent].pos2, &g.ents[ent].pos1, &mut move_);
    length = VectorLength(&move_);

    g.ents[ent].s.pos.trDuration = c_ftoi(length * 1000.0 / speed);

    // looping sound
    g.ents[ent].s.loopSound = g.ents[next].soundLoop;

    // start it going
    SetMoverState(ent, MOVER_1TO2, g.level.time, g);

    // if there is a "wait" value on the target, don't start moving yet
    if g.ents[next].wait != 0.0 {
        g.ents[ent].nextthink = c_ftoi(g.level.time as f32 + g.ents[next].wait * 1000.0);
        g.ents[ent].think = Some(Think_BeginMoving);
        g.ents[ent].s.pos.trType = TR_STATIONARY;
    }
}

/*
===============
Think_SetupTrainTargets

Link all the corners together
===============
*/
pub fn Think_SetupTrainTargets(ent: EntNum, g: &mut Game) {
    let mut path: EntNum;
    let mut next: Option<EntNum>;
    let mut start: Option<EntNum>;
    let by_targetname: Fofs = |e| e.targetname;

    let target = g.ents[ent].target.expect("func_train without a target");
    g.ents[ent].nextTrain = EntIdx::of(G_Find(None, by_targetname, target, g));
    if g.ents[ent].nextTrain.is_none() {
        g_printf!(c"func_train at %s with an unfound target\n", vtos(&g.ents[ent].r.absmin));
        return;
    }

    start = None;
    path = g.ents[ent].nextTrain.n();
    while Some(path) != start {
        if start.is_none() {
            start = Some(path);
        }

        let Some(path_target) = g.ents[path].target else {
            g_printf!(c"Train corner at %s without a target\n", vtos(&g.ents[path].s.origin));
            return;
        };

        // find a path_corner among the targets
        // there may also be other targets that get fired when the corner
        // is reached
        next = None;
        loop {
            next = G_Find(next, by_targetname, path_target, g);
            let Some(n) = next else {
                g_printf!(c"Train corner at %s without a target path_corner\n", vtos(&g.ents[path].s.origin));
                return;
            };
            if g.ents[n].classname == Some(c"path_corner") {
                break;
            }
        }

        let n = next.unwrap();
        g.ents[path].nextTrain = EntIdx::some(n);
        path = n;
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
pub fn SP_path_corner(self_: EntNum, g: &mut Game) {
    if g.ents[self_].targetname.is_none() {
        g_printf!(c"path_corner with no targetname at %s\n", vtos(&g.ents[self_].s.origin));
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
pub fn SP_func_train(self_: EntNum, g: &mut Game) {
    VectorClear(&mut g.ents[self_].s.angles);

    if (g.ents[self_].spawnflags & TRAIN_BLOCK_STOPS) != 0 {
        g.ents[self_].damage = 0;
    } else if g.ents[self_].damage == 0 {
        g.ents[self_].damage = 2;
    }

    if g.ents[self_].speed == 0.0 {
        g.ents[self_].speed = 100.0;
    }

    if g.ents[self_].target.is_none() {
        g_printf!(c"func_train without a target at %s\n", vtos(&g.ents[self_].r.absmin));
        G_FreeEntity(self_, g);
        return;
    }

    let model = g.ents[self_].model;
    trap_SetBrushModel(&mut g.ents[self_], model);
    InitMover(self_, g);

    g.ents[self_].reached = Some(Reached_Train);

    // start trains on the second frame, to make sure their targets have had
    // a chance to spawn
    g.ents[self_].nextthink = g.level.time.wrapping_add(FRAMETIME);
    g.ents[self_].think = Some(Think_SetupTrainTargets);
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
pub fn SP_func_static(ent: EntNum, g: &mut Game) {
    let model = g.ents[ent].model;
    trap_SetBrushModel(&mut g.ents[ent], model);
    InitMover(ent, g);
    g.ents[ent].s.pos.trBase = g.ents[ent].s.origin;
    g.ents[ent].r.currentOrigin = g.ents[ent].s.origin;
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
pub fn SP_func_rotating(ent: EntNum, g: &mut Game) {
    if g.ents[ent].speed == 0.0 {
        g.ents[ent].speed = 100.0;
    }

    // set the axis of rotation
    g.ents[ent].s.apos.trType = TR_LINEAR;
    if (g.ents[ent].spawnflags & 4) != 0 {
        g.ents[ent].s.apos.trDelta[2] = g.ents[ent].speed;
    } else if (g.ents[ent].spawnflags & 8) != 0 {
        g.ents[ent].s.apos.trDelta[0] = g.ents[ent].speed;
    } else {
        g.ents[ent].s.apos.trDelta[1] = g.ents[ent].speed;
    }

    if g.ents[ent].damage == 0 {
        g.ents[ent].damage = 2;
    }

    let model = g.ents[ent].model;
    trap_SetBrushModel(&mut g.ents[ent], model);
    InitMover(ent, g);

    g.ents[ent].s.pos.trBase = g.ents[ent].s.origin;
    g.ents[ent].r.currentOrigin = g.ents[ent].s.pos.trBase;
    g.ents[ent].r.currentAngles = g.ents[ent].s.apos.trBase;

    trap_LinkEntity(&mut g.ents[ent]);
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
pub fn SP_func_bobbing(ent: EntNum, g: &mut Game) {
    let mut height: f32 = 0.0;
    let mut phase: f32 = 0.0;

    let mut spawned = g.ents[ent].speed;

    G_SpawnFloat(c"speed", c"4", &mut spawned, g);

    g.ents[ent].speed = spawned;
    G_SpawnFloat(c"height", c"32", &mut height, g);
    let mut spawned = g.ents[ent].damage;
    G_SpawnInt(c"dmg", c"2", &mut spawned, g);
    g.ents[ent].damage = spawned;
    G_SpawnFloat(c"phase", c"0", &mut phase, g);

    let model = g.ents[ent].model;
    trap_SetBrushModel(&mut g.ents[ent], model);
    InitMover(ent, g);

    g.ents[ent].s.pos.trBase = g.ents[ent].s.origin;
    g.ents[ent].r.currentOrigin = g.ents[ent].s.origin;

    g.ents[ent].s.pos.trDuration = c_ftoi(g.ents[ent].speed * 1000.0);
    g.ents[ent].s.pos.trTime = c_ftoi(g.ents[ent].s.pos.trDuration as f32 * phase);
    g.ents[ent].s.pos.trType = TR_SINE;

    // set the axis of bobbing
    if (g.ents[ent].spawnflags & 1) != 0 {
        g.ents[ent].s.pos.trDelta[0] = height;
    } else if (g.ents[ent].spawnflags & 2) != 0 {
        g.ents[ent].s.pos.trDelta[1] = height;
    } else {
        g.ents[ent].s.pos.trDelta[2] = height;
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
pub fn SP_func_pendulum(ent: EntNum, g: &mut Game) {
    let freq: f32;
    let mut length: f32;
    let mut phase: f32 = 0.0;
    let mut speed: f32 = 0.0;

    G_SpawnFloat(c"speed", c"30", &mut speed, g);
    let mut spawned = g.ents[ent].damage;
    G_SpawnInt(c"dmg", c"2", &mut spawned, g);
    g.ents[ent].damage = spawned;
    G_SpawnFloat(c"phase", c"0", &mut phase, g);

    let model = g.ents[ent].model;
    trap_SetBrushModel(&mut g.ents[ent], model);

    // find pendulum length
    length = g.ents[ent].r.mins[2].abs();
    if length < 8.0 {
        length = 8.0;
    }

    // 1 / ( M_PI * 2 ) * sqrt( g_gravity.value / ( 3 * length ) ), in double
    // 1 / ( M_PI * 2 ) folded
    freq = (1.0 / (M_PI * 2.0)) as f32 * (g.cv.g_gravity.value / (3.0 * length)).sqrt();

    g.ents[ent].s.pos.trDuration = c_ftoi(1000.0 / freq);

    InitMover(ent, g);

    g.ents[ent].s.pos.trBase = g.ents[ent].s.origin;
    g.ents[ent].r.currentOrigin = g.ents[ent].s.origin;

    g.ents[ent].s.apos.trBase = g.ents[ent].s.angles;

    g.ents[ent].s.apos.trDuration = c_ftoi(1000.0 / freq);
    g.ents[ent].s.apos.trTime = c_ftoi(g.ents[ent].s.apos.trDuration as f32 * phase);
    g.ents[ent].s.apos.trType = TR_SINE;
    g.ents[ent].s.apos.trDelta[2] = speed;
}
