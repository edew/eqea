//! cg_snapshot.c: things that happen on snapshot transition, not
//! necessarily every single rendered frame: reading the client's
//! snapshots into the two slots, the initial snapshot, interpolation
//! flags for the next one, and moving entities (and the playerstate) from
//! one snapshot to the next with their events.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

unsafe fn entity(mut cx: Cx, num: c_int) -> *mut centity_t {
    (addr_of_mut!(cx.cg_entities) as *mut centity_t).offset(num as isize)
}

unsafe fn CG_ResetEntity(cx: Cx, cent: *mut centity_t) {
    // if the previous snapshot this entity was updated in is at least
    // an event window back in time then we can reset the previous event
    if (*cent).snapShotTime < cx.cg.time.wrapping_sub(EVENT_VALID_MSEC) {
        (*cent).previousEvent = 0;
    }

    (*cent).trailTime = (*cx.cg.snap).serverTime;

    VectorCopy((*cent).currentState.origin.as_ptr(), (*cent).lerpOrigin.as_mut_ptr());
    VectorCopy((*cent).currentState.angles.as_ptr(), (*cent).lerpAngles.as_mut_ptr());
    if (*cent).currentState.eType == ET_PLAYER as c_int {
        CG_ResetPlayerEntity(cx, cent);
    }
}

/// CG_TransitionEntity: cent->nextState is moved to cent->currentState
/// and events are fired
unsafe fn CG_TransitionEntity(cx: Cx, cent: *mut centity_t) {
    (*cent).currentState = (*cent).nextState;
    (*cent).currentValid = qtrue;

    // reset if the entity wasn't in the last frame or was teleported
    if (*cent).interpolate == 0 {
        CG_ResetEntity(cx, cent);
    }

    // clear the next state.  if will be set by the next CG_SetNextSnap
    (*cent).interpolate = qfalse;

    // check for events
    CG_CheckEvents(cx, cent);
}

/// CG_SetInitialSnapshot: this will only happen on the very first
/// snapshot, or on tourney restarts. All other times will use
/// CG_TransitionSnapshot instead.
///
/// FIXME: Also called by map_restart?
pub unsafe extern "C-unwind" fn CG_SetInitialSnapshot(mut cx: Cx, snap: *mut snapshot_t) {
    cx.cg.snap = snap;

    BG_PlayerStateToEntityState(&mut (*snap).ps, &mut (*entity(cx, (*snap).ps.clientNum)).currentState, qfalse);

    // sort out solid entities
    CG_BuildSolidList(cx);

    CG_ExecuteNewServerCommands(cx, (*snap).serverCommandSequence);

    // set our local weapon selection pointer to
    // what the server has indicated the current weapon is
    CG_Respawn(cx);

    let mut i: c_int = 0;
    while i < (*cx.cg.snap).numEntities {
        let state = (addr_of_mut!((*cx.cg.snap).entities) as *mut entityState_t).offset(i as isize);
        let cent = entity(cx, (*state).number);

        (*cent).currentState = *state;
        (*cent).interpolate = qfalse;
        (*cent).currentValid = qtrue;

        CG_ResetEntity(cx, cent);

        // check for events
        CG_CheckEvents(cx, cent);
        i += 1;
    }
}

/// CG_TransitionSnapshot: the transition point from snap to nextSnap has
/// passed
unsafe fn CG_TransitionSnapshot(mut cx: Cx) {
    if cx.cg.snap.is_null() {
        cg_error!(c!("CG_TransitionSnapshot: NULL cg.snap"));
    }
    if cx.cg.nextSnap.is_null() {
        cg_error!(c!("CG_TransitionSnapshot: NULL cg.nextSnap"));
    }

    // execute any server string commands before transitioning entities
    CG_ExecuteNewServerCommands(cx, (*cx.cg.nextSnap).serverCommandSequence);

    // clear the currentValid flag for all entities in the existing snapshot
    let mut i: c_int = 0;
    while i < (*cx.cg.snap).numEntities {
        let cent = entity(cx, (*cx.cg.snap).entities[i as usize].number);
        (*cent).currentValid = qfalse;
        i += 1;
    }

    // move nextSnap to snap and do the transitions
    let oldFrame = cx.cg.snap;
    cx.cg.snap = cx.cg.nextSnap;

    BG_PlayerStateToEntityState(
        &mut (*cx.cg.snap).ps,
        &mut (*entity(cx, (*cx.cg.snap).ps.clientNum)).currentState,
        qfalse,
    );
    (*entity(cx, (*cx.cg.snap).ps.clientNum)).interpolate = qfalse;

    i = 0;
    while i < (*cx.cg.snap).numEntities {
        let cent = entity(cx, (*cx.cg.snap).entities[i as usize].number);
        CG_TransitionEntity(cx, cent);

        // remember time of snapshot this entity was last updated in
        (*cent).snapShotTime = (*cx.cg.snap).serverTime;
        i += 1;
    }

    cx.cg.nextSnap = null_mut();

    // check for playerstate transition events
    if !oldFrame.is_null() {
        let ops = addr_of_mut!((*oldFrame).ps);
        let ps = addr_of_mut!((*cx.cg.snap).ps);
        // teleporting checks are irrespective of prediction
        if ((*ps).eFlags ^ (*ops).eFlags) & EF_TELEPORT_BIT != 0 {
            cx.cg.thisFrameTeleport = qtrue; // will be cleared by prediction code
        }

        // if we are not doing client side movement prediction for any
        // reason, then the client events and view changes will be issued now
        if cx.cg.demoPlayback != 0
            || ((*cx.cg.snap).ps.pm_flags & PMF_FOLLOW) != 0
            || cx.cv.cg_nopredict.integer != 0
            || cx.cv.cg_synchronousClients.integer != 0
        {
            CG_TransitionPlayerState(cx, ps, ops);
        }
    }
}

/// CG_SetNextSnap: a new snapshot has just been read in from the client
/// system.
unsafe fn CG_SetNextSnap(mut cx: Cx, snap: *mut snapshot_t) {
    cx.cg.nextSnap = snap;

    BG_PlayerStateToEntityState(&mut (*snap).ps, &mut (*entity(cx, (*snap).ps.clientNum)).nextState, qfalse);
    (*entity(cx, (*cx.cg.snap).ps.clientNum)).interpolate = qtrue;

    // check for extrapolation errors
    let mut num: c_int = 0;
    while num < (*snap).numEntities {
        let es = (addr_of_mut!((*snap).entities) as *mut entityState_t).offset(num as isize);
        let cent = entity(cx, (*es).number);

        (*cent).nextState = *es;

        // if this frame is a teleport, or the entity wasn't in the
        // previous frame, don't interpolate
        if (*cent).currentValid == 0 || (((*cent).currentState.eFlags ^ (*es).eFlags) & EF_TELEPORT_BIT) != 0 {
            (*cent).interpolate = qfalse;
        } else {
            (*cent).interpolate = qtrue;
        }
        num += 1;
    }

    // if the next frame is a teleport for the playerstate, we
    // can't interpolate during demos
    if !cx.cg.snap.is_null() && (((*snap).ps.eFlags ^ (*cx.cg.snap).ps.eFlags) & EF_TELEPORT_BIT) != 0 {
        cx.cg.nextFrameTeleport = qtrue;
    } else {
        cx.cg.nextFrameTeleport = qfalse;
    }

    // if changing follow mode, don't interpolate
    if (*cx.cg.nextSnap).ps.clientNum != (*cx.cg.snap).ps.clientNum {
        cx.cg.nextFrameTeleport = qtrue;
    }

    // if changing server restarts, don't interpolate
    if (((*cx.cg.nextSnap).snapFlags ^ (*cx.cg.snap).snapFlags) & SNAPFLAG_SERVERCOUNT) != 0 {
        cx.cg.nextFrameTeleport = qtrue;
    }

    // sort out solid entities
    CG_BuildSolidList(cx);
}

/// CG_ReadNextSnapshot: this is the only place new snapshots are
/// requested. This may increment cgs.processedSnapshotNum multiple times
/// if the client system fails to return a valid snapshot.
unsafe fn CG_ReadNextSnapshot(mut cx: Cx) -> *mut snapshot_t {
    if cx.cg.latestSnapshotNum > cx.cgs.processedSnapshotNum.wrapping_add(1000) {
        cg_printf!(
            c!("WARNING: CG_ReadNextSnapshot: way out of range, %i > %i"),
            cx.cg.latestSnapshotNum,
            cx.cgs.processedSnapshotNum,
        );
    }

    let slots = addr_of_mut!(cx.cg.activeSnapshots) as *mut snapshot_t;
    while cx.cgs.processedSnapshotNum < cx.cg.latestSnapshotNum {
        // decide which of the two slots to load it into
        let dest = if cx.cg.snap == slots { slots.add(1) } else { slots };

        // try to read the snapshot from the client system
        cx.cgs.processedSnapshotNum += 1;
        let r = trap_GetSnapshot(cx.cgs.processedSnapshotNum, &mut *dest);

        // FIXME: why would trap_GetSnapshot return a snapshot with the same server time

        // if it succeeded, return
        if r {
            CG_AddLagometerSnapshotInfo(cx, dest);
            return dest;
        }

        // a GetSnapshot will return failure if the snapshot
        // never arrived, or  is so old that its entities
        // have been shoved off the end of the circular
        // buffer in the client system.

        // record as a dropped packet
        CG_AddLagometerSnapshotInfo(cx, null_mut());

        // If there are additional snapshots, continue trying to
        // read them.
    }

    // nothing left to read
    null_mut()
}

/// CG_ProcessSnapshots: we are trying to set up a renderable view, so
/// determine what the simulated time is, and try to get snapshots both
/// before and after that time if available.
///
/// If we don't have a valid cg.snap after exiting this function, then a
/// 3D game view cannot be rendered. This should only happen right after
/// the initial connection. After cg.snap has been valid once, it will
/// never turn invalid.
///
/// Even if cg.snap is valid, cg.nextSnap may not be, if the snapshot
/// hasn't arrived yet (it becomes an extrapolating situation instead of an
/// interpolating one)
pub unsafe extern "C-unwind" fn CG_ProcessSnapshots(mut cx: Cx) {
    let mut n: c_int = 0;

    // see what the latest snapshot the client system has is
    trap_GetCurrentSnapshotNumber(&mut n, &mut cx.cg.latestSnapshotTime);
    if n != cx.cg.latestSnapshotNum {
        if n < cx.cg.latestSnapshotNum {
            // this should never happen
            cg_error!(c!("CG_ProcessSnapshots: n < cg.latestSnapshotNum"));
        }
        cx.cg.latestSnapshotNum = n;
    }

    // If we have yet to receive a snapshot, check for it.
    // Once we have gotten the first snapshot, cg.snap will
    // always have valid data for the rest of the game
    while cx.cg.snap.is_null() {
        let snap = CG_ReadNextSnapshot(cx);
        if snap.is_null() {
            // we can't continue until we get a snapshot
            return;
        }

        // set our weapon selection to what
        // the playerstate is currently using
        if (*snap).snapFlags & SNAPFLAG_NOT_ACTIVE == 0 {
            CG_SetInitialSnapshot(cx, snap);
        }
    }

    // loop until we either have a valid nextSnap with a serverTime
    // greater than cg.time to interpolate towards, or we run
    // out of available snapshots
    loop {
        // if we don't have a nextframe, try and read a new one in
        if cx.cg.nextSnap.is_null() {
            let snap = CG_ReadNextSnapshot(cx);

            // if we still don't have a nextframe, we will just have to
            // extrapolate
            if snap.is_null() {
                break;
            }

            CG_SetNextSnap(cx, snap);

            // if time went backwards, we have a level restart
            if (*cx.cg.nextSnap).serverTime < (*cx.cg.snap).serverTime {
                cg_error!(c!("CG_ProcessSnapshots: Server time went backwards"));
            }
        }

        // if our time is < nextFrame's, we have a nice interpolating state
        if cx.cg.time >= (*cx.cg.snap).serverTime && cx.cg.time < (*cx.cg.nextSnap).serverTime {
            break;
        }

        // we have passed the transition from nextFrame to frame
        CG_TransitionSnapshot(cx);
    }

    // assert our valid conditions upon exiting
    if cx.cg.snap.is_null() {
        cg_error!(c!("CG_ProcessSnapshots: cg.snap == NULL"));
    }
    if cx.cg.time < (*cx.cg.snap).serverTime {
        // this can happen right after a vid_restart
        cx.cg.time = (*cx.cg.snap).serverTime;
    }
    if !cx.cg.nextSnap.is_null() && (*cx.cg.nextSnap).serverTime <= cx.cg.time {
        cg_error!(c!("CG_ProcessSnapshots: cg.nextSnap->serverTime <= cg.time"));
    }
}
