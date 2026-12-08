//! cg_predict.c: generates cg.predictedPlayerState by either
//! interpolating between snapshots from the server or locally predicting
//! ahead the client's movement. It also handles local physics
//! interaction, like fragments bouncing off walls.
//!
//! Found in the C: with pmove_fixed set, CG_PredictPlayerState divides by
//! pmove_msec.integer, which is 0 for the frame after `pmove_msec 0` (the
//! clamp to 8 is a cvar set, seen only at the next CG_UpdateCvars). The
//! port raises CG_Error there, as q3game's ClientThink_real does
//! (ub-patches/06 for the oracle), and the rounding wraps.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

static mut cg_pmove: pmove_t = unsafe { std::mem::zeroed() };

static mut cg_numSolidEntities: c_int = 0;
static mut cg_solidEntities: [*mut centity_t; MAX_ENTITIES_IN_SNAPSHOT as usize] =
    [null_mut(); MAX_ENTITIES_IN_SNAPSHOT as usize];
static mut cg_numTriggerEntities: c_int = 0;
static mut cg_triggerEntities: [*mut centity_t; MAX_ENTITIES_IN_SNAPSHOT as usize] =
    [null_mut(); MAX_ENTITIES_IN_SNAPSHOT as usize];

unsafe fn entity(num: c_int) -> *mut centity_t {
    (addr_of_mut!(cg_entities) as *mut centity_t).offset(num as isize)
}

/// CG_BuildSolidList: when a new cg.snap has been set, this function
/// builds a sublist of the entities that are actually solid, to make for
/// more efficient collision detection
#[no_mangle]
pub unsafe extern "C" fn CG_BuildSolidList() {
    cg_numSolidEntities = 0;
    cg_numTriggerEntities = 0;

    let snap = if !cg.nextSnap.is_null() && cg.nextFrameTeleport == 0 && cg.thisFrameTeleport == 0 {
        cg.nextSnap
    } else {
        cg.snap
    };

    let mut i: c_int = 0;
    while i < (*snap).numEntities {
        let cent = entity((*snap).entities[i as usize].number);
        let ent = addr_of_mut!((*cent).currentState);

        if (*ent).eType == ET_ITEM as c_int
            || (*ent).eType == ET_PUSH_TRIGGER as c_int
            || (*ent).eType == ET_TELEPORT_TRIGGER as c_int
        {
            cg_triggerEntities[cg_numTriggerEntities as usize] = cent;
            cg_numTriggerEntities += 1;
            i += 1;
            continue;
        }

        if (*cent).nextState.solid != 0 {
            cg_solidEntities[cg_numSolidEntities as usize] = cent;
            cg_numSolidEntities += 1;
            i += 1;
            continue;
        }
        i += 1;
    }
}

unsafe fn CG_ClipMoveToEntities(
    start: *const vec_t,
    mins: *const vec_t,
    maxs: *const vec_t,
    end: *const vec_t,
    skipNumber: c_int,
    mask: c_int,
    tr: *mut trace_t,
) {
    let mut trace: trace_t = std::mem::zeroed();
    let mut bmins: vec3_t = [0.0; 3];
    let mut bmaxs: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];

    let mut i: c_int = 0;
    while i < cg_numSolidEntities {
        let cent = cg_solidEntities[i as usize];
        let ent = addr_of_mut!((*cent).currentState);
        i += 1;

        if (*ent).number == skipNumber {
            continue;
        }

        let cmodel;
        if (*ent).solid == SOLID_BMODEL as c_int {
            // special value for bmodel
            cmodel = trap_CM_InlineModel((*ent).modelindex);
            VectorCopy((*cent).lerpAngles.as_ptr(), angles.as_mut_ptr());
            BG_EvaluateTrajectory(&(*cent).currentState.pos, cg.physicsTime, origin.as_mut_ptr());
        } else {
            // encoded bbox
            let x = (*ent).solid & 255;
            let zd = ((*ent).solid >> 8) & 255;
            let zu = (((*ent).solid >> 16) & 255) - 32;

            bmins[1] = -x as f32;
            bmins[0] = bmins[1];
            bmaxs[1] = x as f32;
            bmaxs[0] = bmaxs[1];
            bmins[2] = -zd as f32;
            bmaxs[2] = zu as f32;

            cmodel = trap_CM_TempBoxModel(bmins.as_ptr(), bmaxs.as_ptr());
            VectorCopy(addr_of!(vec3_origin) as *const vec_t, angles.as_mut_ptr());
            VectorCopy((*cent).lerpOrigin.as_ptr(), origin.as_mut_ptr());
        }

        trap_CM_TransformedBoxTrace(
            &mut trace,
            start,
            end,
            mins,
            maxs,
            cmodel,
            mask,
            origin.as_ptr(),
            angles.as_ptr(),
        );

        if trace.allsolid != 0 || trace.fraction < (*tr).fraction {
            trace.entityNum = (*ent).number;
            *tr = trace;
        } else if trace.startsolid != 0 {
            (*tr).startsolid = qtrue;
        }
        if (*tr).allsolid != 0 {
            return;
        }
    }
}

/// CG_Trace
#[no_mangle]
pub unsafe extern "C" fn CG_Trace(
    result: *mut trace_t,
    start: *const vec_t,
    mins: *const vec_t,
    maxs: *const vec_t,
    end: *const vec_t,
    skipNumber: c_int,
    mask: c_int,
) {
    let mut t: trace_t = std::mem::zeroed();

    trap_CM_BoxTrace(&mut t, start, end, mins, maxs, 0, mask);
    t.entityNum = if t.fraction as f64 != 1.0 { ENTITYNUM_WORLD as c_int } else { ENTITYNUM_NONE as c_int };
    // check all other solid models
    CG_ClipMoveToEntities(start, mins, maxs, end, skipNumber, mask, &mut t);

    *result = t;
}

/// CG_PointContents
#[no_mangle]
pub unsafe extern "C" fn CG_PointContents(point: *const vec_t, passEntityNum: c_int) -> c_int {
    let mut contents = trap_CM_PointContents(point, 0);

    let mut i: c_int = 0;
    while i < cg_numSolidEntities {
        let cent = cg_solidEntities[i as usize];
        let ent = addr_of_mut!((*cent).currentState);
        i += 1;

        if (*ent).number == passEntityNum {
            continue;
        }

        if (*ent).solid != SOLID_BMODEL as c_int {
            // special value for bmodel
            continue;
        }

        let cmodel = trap_CM_InlineModel((*ent).modelindex);
        if cmodel == 0 {
            continue;
        }

        contents |= trap_CM_TransformedPointContents(point, cmodel, (*ent).origin.as_ptr(), (*ent).angles.as_ptr());
    }

    contents
}

/// CG_InterpolatePlayerState: generates cg.predictedPlayerState by
/// interpolating between cg.snap->player_state and
/// cg.nextFrame->player_state
unsafe fn CG_InterpolatePlayerState(grabAngles: qboolean) {
    let out = addr_of_mut!(cg.predictedPlayerState);
    let prev = cg.snap;
    let next = cg.nextSnap;

    *out = (*cg.snap).ps;

    // if we are still allowing local input, short circuit the view angles
    if grabAngles != 0 {
        let mut cmd: usercmd_t = std::mem::zeroed();

        let cmdNum = trap_GetCurrentCmdNumber();
        trap_GetUserCmd(cmdNum, &mut cmd);

        PM_UpdateViewAngles(out, &cmd);
    }

    // if the next frame is a teleport, we can't lerp to it
    if cg.nextFrameTeleport != 0 {
        return;
    }

    if next.is_null() || (*next).serverTime <= (*prev).serverTime {
        return;
    }

    let f: f32 = cg.time.wrapping_sub((*prev).serverTime) as f32
        / (*next).serverTime.wrapping_sub((*prev).serverTime) as f32;

    let mut i = (*next).ps.bobCycle;
    if i < (*prev).ps.bobCycle {
        i = i.wrapping_add(256); // handle wraparound
    }
    (*out).bobCycle =
        c_ftoi((*prev).ps.bobCycle as f32 + f * i.wrapping_sub((*prev).ps.bobCycle) as f32);

    for i in 0..3 {
        (*out).origin[i] = (*prev).ps.origin[i] + f * ((*next).ps.origin[i] - (*prev).ps.origin[i]);
        if grabAngles == 0 {
            (*out).viewangles[i] = LerpAngle((*prev).ps.viewangles[i], (*next).ps.viewangles[i], f);
        }
        (*out).velocity[i] = (*prev).ps.velocity[i] + f * ((*next).ps.velocity[i] - (*prev).ps.velocity[i]);
    }
}

/// CG_TouchItem
unsafe fn CG_TouchItem(cent: *mut centity_t) {
    if cg_predictItems.integer == 0 {
        return;
    }
    if BG_PlayerTouchesItem(&mut cg.predictedPlayerState, &mut (*cent).currentState, cg.time) == 0 {
        return;
    }

    // never pick an item up twice in a prediction
    if (*cent).miscTime == cg.time {
        return;
    }

    if BG_CanItemBeGrabbed(cgs.gametype as c_int, &(*cent).currentState, &cg.predictedPlayerState) == 0 {
        return; // can't hold it
    }

    let item = (addr_of_mut!(bg_itemlist) as *mut gitem_t).offset((*cent).currentState.modelindex as isize);

    // Special case for flags.
    // We don't predict touching our own flag
    #[cfg(missionpack)]
    {
        if cgs.gametype == GT_1FCTF {
            if (*item).giTag != PW_NEUTRALFLAG as c_int {
                return;
            }
        }
    }
    #[cfg(missionpack)]
    let flags = cgs.gametype == GT_CTF || cgs.gametype == GT_HARVESTER;
    #[cfg(not(missionpack))]
    let flags = cgs.gametype == GT_CTF;
    if flags {
        if cg.predictedPlayerState.persistant[PERS_TEAM as usize] == TEAM_RED as c_int
            && (*item).giTag == PW_REDFLAG as c_int
        {
            return;
        }
        if cg.predictedPlayerState.persistant[PERS_TEAM as usize] == TEAM_BLUE as c_int
            && (*item).giTag == PW_BLUEFLAG as c_int
        {
            return;
        }
    }

    // grab it
    BG_AddPredictableEventToPlayerstate(
        EV_ITEM_PICKUP as c_int,
        (*cent).currentState.modelindex,
        &mut cg.predictedPlayerState,
    );

    // remove it from the frame so it won't be drawn
    (*cent).currentState.eFlags |= EF_NODRAW as c_int;

    // don't touch it again this prediction
    (*cent).miscTime = cg.time;

    // if its a weapon, give them some predicted ammo so the autoswitch will work
    if (*item).giType == IT_WEAPON {
        cg.predictedPlayerState.stats[STAT_WEAPONS as usize] |= 1i32.wrapping_shl((*item).giTag as u32);
        if cg.predictedPlayerState.ammo[(*item).giTag as usize] == 0 {
            cg.predictedPlayerState.ammo[(*item).giTag as usize] = 1;
        }
    }
}

/// CG_TouchTriggerPrediction: predict push triggers and items
unsafe fn CG_TouchTriggerPrediction() {
    let mut trace: trace_t = std::mem::zeroed();

    // dead clients don't activate triggers
    if cg.predictedPlayerState.stats[STAT_HEALTH as usize] <= 0 {
        return;
    }

    let spectator = cg.predictedPlayerState.pm_type == PM_SPECTATOR as c_int;

    if cg.predictedPlayerState.pm_type != PM_NORMAL as c_int && !spectator {
        return;
    }

    let mut i: c_int = 0;
    while i < cg_numTriggerEntities {
        let cent = cg_triggerEntities[i as usize];
        let ent = addr_of_mut!((*cent).currentState);
        i += 1;

        if (*ent).eType == ET_ITEM as c_int && !spectator {
            CG_TouchItem(cent);
            continue;
        }

        if (*ent).solid != SOLID_BMODEL as c_int {
            continue;
        }

        let cmodel = trap_CM_InlineModel((*ent).modelindex);
        if cmodel == 0 {
            continue;
        }

        trap_CM_BoxTrace(
            &mut trace,
            cg.predictedPlayerState.origin.as_ptr(),
            cg.predictedPlayerState.origin.as_ptr(),
            cg_pmove.mins.as_ptr(),
            cg_pmove.maxs.as_ptr(),
            cmodel,
            -1,
        );

        if trace.startsolid == 0 {
            continue;
        }

        if (*ent).eType == ET_TELEPORT_TRIGGER as c_int {
            cg.hyperspace = qtrue;
        } else if (*ent).eType == ET_PUSH_TRIGGER as c_int {
            BG_TouchJumpPad(&mut cg.predictedPlayerState, ent);
        }
    }

    // if we didn't touch a jump pad this pmove frame
    if cg.predictedPlayerState.jumppad_frame != cg.predictedPlayerState.pmove_framecount {
        cg.predictedPlayerState.jumppad_frame = 0;
        cg.predictedPlayerState.jumppad_ent = 0;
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
#[no_mangle]
pub unsafe extern "C" fn CG_PredictPlayerState() {
    let mut oldestCmd: usercmd_t = std::mem::zeroed();
    let mut latestCmd: usercmd_t = std::mem::zeroed();

    cg.hyperspace = qfalse; // will be set if touching a trigger_teleport

    // if this is the first frame we must guarantee
    // predictedPlayerState is valid even if there is some
    // other error condition
    if cg.validPPS == 0 {
        cg.validPPS = qtrue;
        cg.predictedPlayerState = (*cg.snap).ps;
    }

    // demo playback just copies the moves
    if cg.demoPlayback != 0 || ((*cg.snap).ps.pm_flags & PMF_FOLLOW as c_int) != 0 {
        CG_InterpolatePlayerState(qfalse);
        return;
    }

    // non-predicting local movement will grab the latest angles
    if cg_nopredict.integer != 0 || cg_synchronousClients.integer != 0 {
        CG_InterpolatePlayerState(qtrue);
        return;
    }

    // prepare for pmove
    cg_pmove.ps = addr_of_mut!(cg.predictedPlayerState);
    cg_pmove.trace = Some(CG_Trace);
    cg_pmove.pointcontents = Some(CG_PointContents);
    if (*cg_pmove.ps).pm_type == PM_DEAD as c_int {
        cg_pmove.tracemask = MASK_PLAYERSOLID as c_int & !(CONTENTS_BODY as c_int);
    } else {
        cg_pmove.tracemask = MASK_PLAYERSOLID as c_int;
    }
    if (*cg.snap).ps.persistant[PERS_TEAM as usize] == TEAM_SPECTATOR as c_int {
        cg_pmove.tracemask &= !(CONTENTS_BODY as c_int); // spectators can fly through bodies
    }
    cg_pmove.noFootsteps = ((cgs.dmflags & DF_NO_FOOTSTEPS as c_int) > 0) as qboolean;

    // save the state before the pmove so we can detect transitions
    let mut oldPlayerState: playerState_t = cg.predictedPlayerState;

    let current = trap_GetCurrentCmdNumber();

    // if we don't have the commands right after the snapshot, we
    // can't accurately predict a current position, so just freeze at
    // the last good position we had
    let mut cmdNum = current.wrapping_sub(CMD_BACKUP as c_int).wrapping_add(1);
    trap_GetUserCmd(cmdNum, &mut oldestCmd);
    if oldestCmd.serverTime > (*cg.snap).ps.commandTime && oldestCmd.serverTime < cg.time {
        // special check for map_restart
        if cg_showmiss.integer != 0 {
            CG_Printf(c!("exceeded PACKET_BACKUP on commands\n"));
        }
        return;
    }

    // get the latest command so we can know which commands are from previous map_restarts
    trap_GetUserCmd(current, &mut latestCmd);

    // get the most recent information we have, even if
    // the server time is beyond our current cg.time,
    // because predicted player positions are going to
    // be ahead of everything else anyway
    if !cg.nextSnap.is_null() && cg.nextFrameTeleport == 0 && cg.thisFrameTeleport == 0 {
        cg.predictedPlayerState = (*cg.nextSnap).ps;
        cg.physicsTime = (*cg.nextSnap).serverTime;
    } else {
        cg.predictedPlayerState = (*cg.snap).ps;
        cg.physicsTime = (*cg.snap).serverTime;
    }

    if pmove_msec.integer < 8 {
        trap_Cvar_Set(c!("pmove_msec"), c!("8"));
    } else if pmove_msec.integer > 33 {
        trap_Cvar_Set(c!("pmove_msec"), c!("33"));
    }

    cg_pmove.pmove_fixed = pmove_fixed.integer; // | cg_pmove_fixed.integer;
    cg_pmove.pmove_msec = pmove_msec.integer;

    // run cmds
    let mut moved = false;
    cmdNum = current.wrapping_sub(CMD_BACKUP as c_int).wrapping_add(1);
    while cmdNum <= current {
        // get the command
        trap_GetUserCmd(cmdNum, &mut cg_pmove.cmd);
        cmdNum = cmdNum.wrapping_add(1);

        if cg_pmove.pmove_fixed != 0 {
            PM_UpdateViewAngles(cg_pmove.ps, &cg_pmove.cmd);
        }

        // don't do anything if the time is before the snapshot player time
        if cg_pmove.cmd.serverTime <= cg.predictedPlayerState.commandTime {
            continue;
        }

        // don't do anything if the command was from a previous map_restart
        if cg_pmove.cmd.serverTime > latestCmd.serverTime {
            continue;
        }

        // check for a prediction error from last frame
        // on a lan, this will often be the exact value
        // from the snapshot, but on a wan we will have
        // to predict several commands to get to the point
        // we want to compare
        if cg.predictedPlayerState.commandTime == oldPlayerState.commandTime {
            let mut delta: vec3_t = [0.0; 3];

            if cg.thisFrameTeleport != 0 {
                // a teleport will not cause an error decay
                VectorClear(cg.predictedError.as_mut_ptr());
                if cg_showmiss.integer != 0 {
                    CG_Printf(c!("PredictionTeleport\n"));
                }
                cg.thisFrameTeleport = qfalse;
            } else {
                let mut adjusted: vec3_t = [0.0; 3];
                CG_AdjustPositionForMover(
                    cg.predictedPlayerState.origin.as_ptr(),
                    cg.predictedPlayerState.groundEntityNum,
                    cg.physicsTime,
                    cg.oldTime,
                    adjusted.as_mut_ptr(),
                );

                if cg_showmiss.integer != 0 {
                    if VectorCompare(oldPlayerState.origin.as_ptr(), adjusted.as_ptr()) == 0 {
                        CG_Printf(c!("prediction error\n"));
                    }
                }
                VectorSubtract(oldPlayerState.origin.as_ptr(), adjusted.as_ptr(), delta.as_mut_ptr());
                let len = VectorLength(delta.as_ptr());
                if len as f64 > 0.1 {
                    if cg_showmiss.integer != 0 {
                        CG_Printf(c!("Prediction miss: %f\n"), len as f64);
                    }
                    if cg_errorDecay.integer != 0 {
                        let t = cg.time.wrapping_sub(cg.predictedErrorTime);
                        let mut f: f32 = (cg_errorDecay.value - t as f32) / cg_errorDecay.value;
                        if f < 0.0 {
                            f = 0.0;
                        }
                        if f > 0.0 && cg_showmiss.integer != 0 {
                            CG_Printf(c!("Double prediction decay: %f\n"), f as f64);
                        }
                        VectorScale(cg.predictedError.as_ptr(), f, cg.predictedError.as_mut_ptr());
                    } else {
                        VectorClear(cg.predictedError.as_mut_ptr());
                    }
                    VectorAdd(delta.as_ptr(), cg.predictedError.as_ptr(), cg.predictedError.as_mut_ptr());
                    cg.predictedErrorTime = cg.oldTime;
                }
            }
        }

        // don't predict gauntlet firing, which is only supposed to happen
        // when it actually inflicts damage
        cg_pmove.gauntletHit = qfalse;

        if cg_pmove.pmove_fixed != 0 {
            let msec = pmove_msec.integer;
            if msec == 0 {
                // the C divides by zero here (see the module comment)
                CG_Error(c!("CG_PredictPlayerState: pmove_msec 0"));
                return;
            }
            cg_pmove.cmd.serverTime =
                cg_pmove.cmd.serverTime.wrapping_add(msec).wrapping_sub(1).wrapping_div(msec).wrapping_mul(msec);
        }

        Pmove(addr_of_mut!(cg_pmove));

        moved = true;

        // add push trigger movement effects
        CG_TouchTriggerPrediction();

        // check for predictable events that changed from previous predictions
        //CG_CheckChangedPredictableEvents(&cg.predictedPlayerState);
    }

    if cg_showmiss.integer > 1 {
        CG_Printf(c!("[%i : %i] "), cg_pmove.cmd.serverTime, cg.time);
    }

    if !moved {
        if cg_showmiss.integer != 0 {
            CG_Printf(c!("not moved\n"));
        }
        return;
    }

    // adjust for the movement of the groundentity
    CG_AdjustPositionForMover(
        cg.predictedPlayerState.origin.as_ptr(),
        cg.predictedPlayerState.groundEntityNum,
        cg.physicsTime,
        cg.time,
        cg.predictedPlayerState.origin.as_mut_ptr(),
    );

    if cg_showmiss.integer != 0 {
        if cg.predictedPlayerState.eventSequence > oldPlayerState.eventSequence.wrapping_add(MAX_PS_EVENTS as c_int) {
            CG_Printf(c!("WARNING: dropped event\n"));
        }
    }

    // fire events and other transition triggered things
    CG_TransitionPlayerState(&mut cg.predictedPlayerState, &mut oldPlayerState);

    if cg_showmiss.integer != 0 {
        if cg.eventSequence > cg.predictedPlayerState.eventSequence {
            CG_Printf(c!("WARNING: double event\n"));
            cg.eventSequence = cg.predictedPlayerState.eventSequence;
        }
    }
}
