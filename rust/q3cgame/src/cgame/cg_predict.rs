//! cg_predict.c: generates cg.predictedPlayerState by either
//! interpolating between snapshots from the server or locally predicting
//! ahead the client's movement. It also handles local physics
//! interaction, like fragments bouncing off walls.
//!
//! Found in the C: with pmove_fixed set, CG_PredictPlayerState divides by
//! pmove_msec.integer, which is 0 for the frame after `pmove_msec 0` (the
//! clamp to 8 is a cvar set, seen only at the next CG_UpdateCvars). The
//! port raises CG_Error there, as q3game's ClientThink_real does,
//! and the rounding wraps.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/// CG_BuildSolidList: when a new cg.snap has been set, this function
/// builds a sublist of the entities that are actually solid, to make for
/// more efficient collision detection
pub fn CG_BuildSolidList(cx: Cx) {
    cx.cg_numSolidEntities = 0;
    cx.cg_numTriggerEntities = 0;

    let snap = if cx.cg.nextSnap.is_some() && cx.cg.nextFrameTeleport == 0 && cx.cg.thisFrameTeleport == 0 {
        cx.cg.nextSnap
    } else {
        cx.cg.snap
    };
    let snap = snap.get().unwrap();

    let mut i: c_int = 0;
    while i < cx.cg.activeSnapshots[snap].numEntities {
        let number = cx.cg.activeSnapshots[snap].entities[i as usize].number;
        let cent = &cx.cg_entities[number as usize];

        if cent.currentState.eType == ET_ITEM as c_int
            || cent.currentState.eType == ET_PUSH_TRIGGER as c_int
            || cent.currentState.eType == ET_TELEPORT_TRIGGER as c_int
        {
            let slot = cx.cg_numTriggerEntities as usize;
            cx.cg_triggerEntities[slot] = number;
            cx.cg_numTriggerEntities += 1;
            i += 1;
            continue;
        }

        if cent.nextState.solid != 0 {
            let slot = cx.cg_numSolidEntities as usize;
            cx.cg_solidEntities[slot] = number;
            cx.cg_numSolidEntities += 1;
            i += 1;
            continue;
        }
        i += 1;
    }
}

fn CG_ClipMoveToEntities(
    cx: &CgState,
    start: &vec3_t,
    mins: Option<&vec3_t>,
    maxs: Option<&vec3_t>,
    end: &vec3_t,
    skipNumber: c_int,
    mask: c_int,
    tr: &mut trace_t,
) {
    let mut trace: trace_t = q3zero::zeroed();
    let mut bmins: vec3_t = [0.0; 3];
    let mut bmaxs: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];

    let mut i: c_int = 0;
    while i < cx.cg_numSolidEntities {
        let cent = &cx.cg_entities[cx.cg_solidEntities[i as usize] as usize];
        let ent = &cent.currentState;
        i += 1;

        if ent.number == skipNumber {
            continue;
        }

        let cmodel;
        if ent.solid == SOLID_BMODEL as c_int {
            // special value for bmodel
            cmodel = trap_CM_InlineModel(ent.modelindex);
            VectorCopy(&cent.lerpAngles, &mut angles);
            BG_EvaluateTrajectory(&cent.currentState.pos, cx.cg.physicsTime, &mut origin);
        } else {
            // encoded bbox
            let x = ent.solid & 255;
            let zd = (ent.solid >> 8) & 255;
            let zu = ((ent.solid >> 16) & 255) - 32;

            bmins[1] = -x as f32;
            bmins[0] = bmins[1];
            bmaxs[1] = x as f32;
            bmaxs[0] = bmaxs[1];
            bmins[2] = -zd as f32;
            bmaxs[2] = zu as f32;

            cmodel = trap_CM_TempBoxModel(&bmins, &bmaxs);
            VectorCopy(&vec3_origin, &mut angles);
            VectorCopy(&cent.lerpOrigin, &mut origin);
        }

        trap_CM_TransformedBoxTrace(&mut trace, start, end, mins, maxs, cmodel, mask, &origin, &angles);

        if trace.allsolid != 0 || trace.fraction < tr.fraction {
            trace.entityNum = ent.number;
            *tr = trace;
        } else if trace.startsolid != 0 {
            tr.startsolid = qtrue;
        }
        if tr.allsolid != 0 {
            return;
        }
    }
}

/// CG_Trace
pub fn CG_Trace(
    cx: &CgState,
    start: &vec3_t,
    mins: Option<&vec3_t>,
    maxs: Option<&vec3_t>,
    end: &vec3_t,
    skipNumber: c_int,
    mask: c_int,
) -> trace_t {
    let mut t: trace_t = q3zero::zeroed();

    trap_CM_BoxTrace(&mut t, start, end, mins, maxs, 0, mask);
    t.entityNum = if t.fraction != 1.0 { ENTITYNUM_WORLD as c_int } else { ENTITYNUM_NONE as c_int };
    // check all other solid models
    CG_ClipMoveToEntities(cx, start, mins, maxs, end, skipNumber, mask, &mut t);

    t
}

/// CG_PointContents
pub fn CG_PointContents(cx: &CgState, point: &vec3_t, passEntityNum: c_int) -> c_int {
    let mut contents = trap_CM_PointContents(point, 0);

    let mut i: c_int = 0;
    while i < cx.cg_numSolidEntities {
        let ent = &cx.cg_entities[cx.cg_solidEntities[i as usize] as usize].currentState;
        i += 1;

        if ent.number == passEntityNum {
            continue;
        }

        if ent.solid != SOLID_BMODEL as c_int {
            // special value for bmodel
            continue;
        }

        let cmodel = trap_CM_InlineModel(ent.modelindex);
        if cmodel == 0 {
            continue;
        }

        contents |= trap_CM_TransformedPointContents(point, cmodel, &ent.origin, &ent.angles);
    }

    contents
}

/// What pmove tests the world with: the module's traces
struct PredictEnv<'a>(&'a CgState);

impl PmoveEnv for PredictEnv<'_> {
    fn snap_vector(&mut self, v: &mut vec3_t) {
        trap_SnapVector(v);
    }
    fn trace(
        &mut self,
        start: &vec3_t,
        mins: Option<&vec3_t>,
        maxs: Option<&vec3_t>,
        end: &vec3_t,
        passEntityNum: c_int,
        contentMask: c_int,
    ) -> trace_t {
        CG_Trace(self.0, start, mins, maxs, end, passEntityNum, contentMask)
    }
    fn point_contents(&mut self, point: &vec3_t, passEntityNum: c_int) -> c_int {
        CG_PointContents(self.0, point, passEntityNum)
    }
}

/// CG_InterpolatePlayerState: generates cg.predictedPlayerState by
/// interpolating between cg.snap->player_state and
/// cg.nextFrame->player_state
fn CG_InterpolatePlayerState(cx: Cx, grabAngles: qboolean) {
    let mut out: playerState_t = cx.cg.snap().ps;

    // if we are still allowing local input, short circuit the view angles
    if grabAngles != 0 {
        let mut cmd: usercmd_t = usercmd_t::default();

        let cmdNum = trap_GetCurrentCmdNumber();
        trap_GetUserCmd(cmdNum, &mut cmd);

        PM_UpdateViewAngles(&mut out, &cmd);
    }
    cx.cg.predictedPlayerState = out;

    // if the next frame is a teleport, we can't lerp to it
    if cx.cg.nextFrameTeleport != 0 {
        return;
    }

    if cx.cg.nextSnap.is_none() {
        return;
    }
    struct S {
        serverTime: c_int,
        ps: playerState_t,
    }
    let (prev, next) = (
        S { serverTime: cx.cg.snap().serverTime, ps: cx.cg.snap().ps },
        S { serverTime: cx.cg.next_snap().serverTime, ps: cx.cg.next_snap().ps },
    );
    if next.serverTime <= prev.serverTime {
        return;
    }

    let f: f32 = cx.cg.time.wrapping_sub(prev.serverTime) as f32 / next.serverTime.wrapping_sub(prev.serverTime) as f32;

    let mut i = next.ps.bobCycle;
    if i < prev.ps.bobCycle {
        i = i.wrapping_add(256); // handle wraparound
    }
    let out = &mut cx.cg.predictedPlayerState;
    out.bobCycle = c_ftoi(prev.ps.bobCycle as f32 + f * i.wrapping_sub(prev.ps.bobCycle) as f32);

    for i in 0..3 {
        out.origin[i] = prev.ps.origin[i] + f * (next.ps.origin[i] - prev.ps.origin[i]);
        if grabAngles == 0 {
            out.viewangles[i] = LerpAngle(prev.ps.viewangles[i], next.ps.viewangles[i], f);
        }
        out.velocity[i] = prev.ps.velocity[i] + f * (next.ps.velocity[i] - prev.ps.velocity[i]);
    }
}

/// CG_TouchItem
fn CG_TouchItem(cx: Cx, cent: usize) {
    if cx.cv.cg_predictItems.integer == 0 {
        return;
    }
    if !BG_PlayerTouchesItem(&cx.cg.predictedPlayerState, &cx.cg_entities[cent].currentState, cx.cg.time) {
        return;
    }

    // never pick an item up twice in a prediction
    if cx.cg_entities[cent].miscTime == cx.cg.time {
        return;
    }

    if !BG_CanItemBeGrabbed(cx.cgs.gametype as c_int, &cx.cg_entities[cent].currentState, &cx.cg.predictedPlayerState) {
        return; // can't hold it
    }

    let item = &bg_itemlist[cx.cg_entities[cent].currentState.modelindex as usize];

    // Special case for flags.
    // We don't predict touching our own flag
    #[cfg(missionpack)]
    {
        if cx.cgs.gametype == GT_1FCTF {
            if item.giTag != PW_NEUTRALFLAG as c_int {
                return;
            }
        }
    }
    #[cfg(missionpack)]
    let flags = cx.cgs.gametype == GT_CTF || cx.cgs.gametype == GT_HARVESTER;
    #[cfg(not(missionpack))]
    let flags = cx.cgs.gametype == GT_CTF;
    if flags {
        if cx.cg.predictedPlayerState.persistant[PERS_TEAM as usize] == TEAM_RED as c_int
            && item.giTag == PW_REDFLAG as c_int
        {
            return;
        }
        if cx.cg.predictedPlayerState.persistant[PERS_TEAM as usize] == TEAM_BLUE as c_int
            && item.giTag == PW_BLUEFLAG as c_int
        {
            return;
        }
    }

    // grab it
    BG_AddPredictableEventToPlayerstate(
        EV_ITEM_PICKUP as c_int,
        cx.cg_entities[cent].currentState.modelindex,
        &mut cx.cg.predictedPlayerState,
    );

    // remove it from the frame so it won't be drawn
    cx.cg_entities[cent].currentState.eFlags |= EF_NODRAW as c_int;

    // don't touch it again this prediction
    cx.cg_entities[cent].miscTime = cx.cg.time;

    // if its a weapon, give them some predicted ammo so the autoswitch will work
    if item.giType == IT_WEAPON {
        cx.cg.predictedPlayerState.stats[STAT_WEAPONS as usize] |= 1i32.wrapping_shl(item.giTag as u32);
        if cx.cg.predictedPlayerState.ammo[item.giTag as usize] == 0 {
            cx.cg.predictedPlayerState.ammo[item.giTag as usize] = 1;
        }
    }
}

/// CG_TouchTriggerPrediction: predict push triggers and items
fn CG_TouchTriggerPrediction(cx: Cx) {
    let mut trace: trace_t = q3zero::zeroed();

    // dead clients don't activate triggers
    if cx.cg.predictedPlayerState.stats[STAT_HEALTH as usize] <= 0 {
        return;
    }

    let spectator = cx.cg.predictedPlayerState.pm_type == PM_SPECTATOR as c_int;

    if cx.cg.predictedPlayerState.pm_type != PM_NORMAL as c_int && !spectator {
        return;
    }

    let mut i: c_int = 0;
    while i < cx.cg_numTriggerEntities {
        let cent = cx.cg_triggerEntities[i as usize] as usize;
        let eType = cx.cg_entities[cent].currentState.eType;
        let solid = cx.cg_entities[cent].currentState.solid;
        let modelindex = cx.cg_entities[cent].currentState.modelindex;
        i += 1;

        if eType == ET_ITEM as c_int && !spectator {
            CG_TouchItem(cx, cent);
            continue;
        }

        if solid != SOLID_BMODEL as c_int {
            continue;
        }

        let cmodel = trap_CM_InlineModel(modelindex);
        if cmodel == 0 {
            continue;
        }

        trap_CM_BoxTrace(
            &mut trace,
            &cx.cg.predictedPlayerState.origin,
            &cx.cg.predictedPlayerState.origin,
            Some(&cx.cg_pmove.mins),
            Some(&cx.cg_pmove.maxs),
            cmodel,
            -1,
        );

        if trace.startsolid == 0 {
            continue;
        }

        if eType == ET_TELEPORT_TRIGGER as c_int {
            cx.cg.hyperspace = qtrue;
        } else if eType == ET_PUSH_TRIGGER as c_int {
            BG_TouchJumpPad(&mut cx.cg.predictedPlayerState, &cx.cg_entities[cent].currentState);
        }
    }

    // if we didn't touch a jump pad this pmove frame
    if cx.cg.predictedPlayerState.jumppad_frame != cx.cg.predictedPlayerState.pmove_framecount {
        cx.cg.predictedPlayerState.jumppad_frame = 0;
        cx.cg.predictedPlayerState.jumppad_ent = 0;
    }
}

/// CG_PredictPlayerState: generates cg.predictedPlayerState for the
/// current cg.time. cg.predictedPlayerState is guaranteed to be valid
/// after exiting.
///
/// For demo playback, this will be an interpolation between two valid
/// playerState_t.
///
/// For normal gameplay, it will be the result of predicted usercmd_t on
/// top of the most recent playerState_t received from the server.
///
/// Each new snapshot will usually have one or more new usercmd over the
/// last, but we simulate all unacknowledged commands each time, not just
/// the new ones. This means that on an internet connection, quite a few
/// pmoves may be issued each frame.
///
/// OPTIMIZE: don't re-simulate unless the newly arrived snapshot
/// playerState_t differs from the predicted one. Would require saving all
/// intermediate playerState_t during prediction.
///
/// We detect prediction errors and allow them to be decayed off over
/// several frames to ease the jerk.
pub fn CG_PredictPlayerState(cx: Cx) {
    let mut oldestCmd: usercmd_t = usercmd_t::default();
    let mut latestCmd: usercmd_t = usercmd_t::default();

    cx.cg.hyperspace = qfalse; // will be set if touching a trigger_teleport

    // if this is the first frame we must guarantee
    // predictedPlayerState is valid even if there is some
    // other error condition
    if cx.cg.validPPS == 0 {
        cx.cg.validPPS = qtrue;
        cx.cg.predictedPlayerState = cx.cg.snap().ps;
    }

    // demo playback just copies the moves
    if cx.cg.demoPlayback != 0 || (cx.cg.snap().ps.pm_flags & PMF_FOLLOW as c_int) != 0 {
        CG_InterpolatePlayerState(cx, qfalse);
        return;
    }

    // non-predicting local movement will grab the latest angles
    if cx.cv.cg_nopredict.integer != 0 || cx.cv.cg_synchronousClients.integer != 0 {
        CG_InterpolatePlayerState(cx, qtrue);
        return;
    }

    // prepare for pmove
    if cx.cg.predictedPlayerState.pm_type == PM_DEAD as c_int {
        cx.cg_pmove.tracemask = MASK_PLAYERSOLID as c_int & !(CONTENTS_BODY as c_int);
    } else {
        cx.cg_pmove.tracemask = MASK_PLAYERSOLID as c_int;
    }
    if cx.cg.snap().ps.persistant[PERS_TEAM as usize] == TEAM_SPECTATOR as c_int {
        cx.cg_pmove.tracemask &= !(CONTENTS_BODY as c_int); // spectators can fly through bodies
    }
    cx.cg_pmove.noFootsteps = ((cx.cgs.dmflags & DF_NO_FOOTSTEPS as c_int) > 0) as qboolean;

    // save the state before the pmove so we can detect transitions
    let mut oldPlayerState: playerState_t = cx.cg.predictedPlayerState;

    let current = trap_GetCurrentCmdNumber();

    // if we don't have the commands right after the snapshot, we
    // can't accurately predict a current position, so just freeze at
    // the last good position we had
    let mut cmdNum = current.wrapping_sub(CMD_BACKUP as c_int).wrapping_add(1);
    trap_GetUserCmd(cmdNum, &mut oldestCmd);
    if oldestCmd.serverTime > cx.cg.snap().ps.commandTime && oldestCmd.serverTime < cx.cg.time {
        // special check for map_restart
        if cx.cv.cg_showmiss.integer != 0 {
            cg_printf!(c"exceeded PACKET_BACKUP on commands\n");
        }
        return;
    }

    // get the latest command so we can know which commands are from previous map_restarts
    trap_GetUserCmd(current, &mut latestCmd);

    // get the most recent information we have, even if
    // the server time is beyond our current cg.time,
    // because predicted player positions are going to
    // be ahead of everything else anyway
    if cx.cg.nextSnap.is_some() && cx.cg.nextFrameTeleport == 0 && cx.cg.thisFrameTeleport == 0 {
        cx.cg.predictedPlayerState = cx.cg.next_snap().ps;
        cx.cg.physicsTime = cx.cg.next_snap().serverTime;
    } else {
        cx.cg.predictedPlayerState = cx.cg.snap().ps;
        cx.cg.physicsTime = cx.cg.snap().serverTime;
    }

    if cx.cv.pmove_msec.integer < 8 {
        trap_Cvar_Set(c"pmove_msec", c"8");
    } else if cx.cv.pmove_msec.integer > 33 {
        trap_Cvar_Set(c"pmove_msec", c"33");
    }

    cx.cg_pmove.pmove_fixed = cx.cv.pmove_fixed.integer; // | cg_pmove_fixed.integer;
    cx.cg_pmove.pmove_msec = cx.cv.pmove_msec.integer;

    // run cmds
    let mut moved = false;
    cmdNum = current.wrapping_sub(CMD_BACKUP as c_int).wrapping_add(1);
    while cmdNum <= current {
        // get the command
        trap_GetUserCmd(cmdNum, &mut cx.cg_pmove.cmd);
        cmdNum = cmdNum.wrapping_add(1);

        if cx.cg_pmove.pmove_fixed != 0 {
            PM_UpdateViewAngles(&mut cx.cg.predictedPlayerState, &cx.cg_pmove.cmd);
        }

        // don't do anything if the time is before the snapshot player time
        if cx.cg_pmove.cmd.serverTime <= cx.cg.predictedPlayerState.commandTime {
            continue;
        }

        // don't do anything if the command was from a previous map_restart
        if cx.cg_pmove.cmd.serverTime > latestCmd.serverTime {
            continue;
        }

        // check for a prediction error from last frame
        // on a lan, this will often be the exact value
        // from the snapshot, but on a wan we will have
        // to predict several commands to get to the point
        // we want to compare
        if cx.cg.predictedPlayerState.commandTime == oldPlayerState.commandTime {
            let mut delta: vec3_t = [0.0; 3];

            if cx.cg.thisFrameTeleport != 0 {
                // a teleport will not cause an error decay
                VectorClear(&mut cx.cg.predictedError);
                if cx.cv.cg_showmiss.integer != 0 {
                    cg_printf!(c"PredictionTeleport\n");
                }
                cx.cg.thisFrameTeleport = qfalse;
            } else {
                let mut adjusted: vec3_t = [0.0; 3];
                let porigin = cx.cg.predictedPlayerState.origin;
                CG_AdjustPositionForMover(
                    cx,
                    &porigin,
                    cx.cg.predictedPlayerState.groundEntityNum,
                    cx.cg.physicsTime,
                    cx.cg.oldTime,
                    &mut adjusted,
                );

                if cx.cv.cg_showmiss.integer != 0 {
                    if !VectorCompare(&oldPlayerState.origin, &adjusted) {
                        cg_printf!(c"prediction error\n");
                    }
                }
                VectorSubtract(&oldPlayerState.origin, &adjusted, &mut delta);
                let len = VectorLength(&delta);
                if len > 0.1 {
                    if cx.cv.cg_showmiss.integer != 0 {
                        cg_printf!(c"Prediction miss: %f\n", len as f64);
                    }
                    if cx.cv.cg_errorDecay.integer != 0 {
                        let t = cx.cg.time.wrapping_sub(cx.cg.predictedErrorTime);
                        let mut f: f32 = (cx.cv.cg_errorDecay.value - t as f32) / cx.cv.cg_errorDecay.value;
                        if f < 0.0 {
                            f = 0.0;
                        }
                        if f > 0.0 && cx.cv.cg_showmiss.integer != 0 {
                            cg_printf!(c"Double prediction decay: %f\n", f as f64);
                        }
                        let err = cx.cg.predictedError;
                        VectorScale(&err, f, &mut cx.cg.predictedError);
                    } else {
                        VectorClear(&mut cx.cg.predictedError);
                    }
                    let err = cx.cg.predictedError;
                    VectorAdd(&delta, &err, &mut cx.cg.predictedError);
                    cx.cg.predictedErrorTime = cx.cg.oldTime;
                }
            }
        }

        // don't predict gauntlet firing, which is only supposed to happen
        // when it actually inflicts damage
        cx.cg_pmove.gauntletHit = qfalse;

        if cx.cg_pmove.pmove_fixed != 0 {
            let msec = cx.cv.pmove_msec.integer;
            if msec == 0 {
                // the C divides by zero here (see the module comment)
                cg_error!(c"CG_PredictPlayerState: pmove_msec 0");
                return;
            }
            cx.cg_pmove.cmd.serverTime =
                cx.cg_pmove.cmd.serverTime.wrapping_add(msec).wrapping_sub(1).wrapping_div(msec).wrapping_mul(msec);
        }

        // pmove runs on copies of its parameters; its world is a shared borrow of the state
        let mut pm = cx.cg_pmove;
        let mut pmps = cx.cg.predictedPlayerState;
        Pmove(&mut pm, &mut pmps, &mut PredictEnv(&*cx));
        cx.cg_pmove = pm;
        cx.cg.predictedPlayerState = pmps;

        moved = true;

        // add push trigger movement effects
        CG_TouchTriggerPrediction(cx);

        // check for predictable events that changed from previous predictions
        //CG_CheckChangedPredictableEvents(&cg.predictedPlayerState);
    }

    if cx.cv.cg_showmiss.integer > 1 {
        cg_printf!(c"[%i : %i] ", cx.cg_pmove.cmd.serverTime, cx.cg.time);
    }

    if !moved {
        if cx.cv.cg_showmiss.integer != 0 {
            cg_printf!(c"not moved\n");
        }
        return;
    }

    // adjust for the movement of the groundentity
    let porigin = cx.cg.predictedPlayerState.origin;
    let mut adjusted: vec3_t = [0.0; 3];
    CG_AdjustPositionForMover(
        cx,
        &porigin,
        cx.cg.predictedPlayerState.groundEntityNum,
        cx.cg.physicsTime,
        cx.cg.time,
        &mut adjusted,
    );
    cx.cg.predictedPlayerState.origin = adjusted;

    if cx.cv.cg_showmiss.integer != 0 {
        if cx.cg.predictedPlayerState.eventSequence > oldPlayerState.eventSequence.wrapping_add(MAX_PS_EVENTS as c_int)
        {
            cg_printf!(c"WARNING: dropped event\n");
        }
    }

    // fire events and other transition triggered things
    // (ps is read-only there: a copy, as cx is borrowed mutably)
    let pps = cx.cg.predictedPlayerState;
    CG_TransitionPlayerState(cx, &pps, &mut oldPlayerState);

    if cx.cv.cg_showmiss.integer != 0 {
        if cx.cg.eventSequence > cx.cg.predictedPlayerState.eventSequence {
            cg_printf!(c"WARNING: double event\n");
            cx.cg.eventSequence = cx.cg.predictedPlayerState.eventSequence;
        }
    }
}
