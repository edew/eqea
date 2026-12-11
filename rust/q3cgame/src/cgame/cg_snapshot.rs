//! cg_snapshot.c: things that happen on snapshot transition, not
//! necessarily every single rendered frame: reading the client's
//! snapshots into the two slots, the initial snapshot, interpolation
//! flags for the next one, and moving entities (and the playerstate) from
//! one snapshot to the next with their events.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

fn entity(num: c_int) -> EntRef {
    EntRef::Ent(num as usize)
}

fn CG_ResetEntity(mut cx: Cx, cent: EntRef) {
    // if the previous snapshot this entity was updated in is at least
    // an event window back in time then we can reset the previous event
    if cx.cent(cent).snapShotTime < cx.cg.time.wrapping_sub(EVENT_VALID_MSEC) {
        cx.cent_mut(cent).previousEvent = 0;
    }

    cx.cent_mut(cent).trailTime = cx.cg.snap().serverTime;

    let c = cx.cent_mut(cent);
    VectorCopy(&c.currentState.origin, &mut c.lerpOrigin);
    VectorCopy(&c.currentState.angles, &mut c.lerpAngles);
    if c.currentState.eType == ET_PLAYER as c_int {
        CG_ResetPlayerEntity(cx, cent);
    }
}

/// CG_TransitionEntity: cent->nextState is moved to cent->currentState
/// and events are fired
fn CG_TransitionEntity(mut cx: Cx, cent: EntRef) {
    let c = cx.cent_mut(cent);
    c.currentState = c.nextState;
    c.currentValid = qtrue;

    // reset if the entity wasn't in the last frame or was teleported
    if cx.cent(cent).interpolate == 0 {
        CG_ResetEntity(cx, cent);
    }

    // clear the next state.  if will be set by the next CG_SetNextSnap
    cx.cent_mut(cent).interpolate = qfalse;

    // check for events
    CG_CheckEvents(cx, cent);
}

/// CG_SetInitialSnapshot: this will only happen on the very first
/// snapshot, or on tourney restarts. All other times will use
/// CG_TransitionSnapshot instead.
///
/// FIXME: Also called by map_restart?
fn CG_SetInitialSnapshot(mut cx: Cx, slot: usize) {
    cx.cg.snap = Idx::some(slot);

    let clientNum = cx.cg.snap().ps.clientNum;
    let mut ps = cx.cg.activeSnapshots[slot].ps;
    BG_PlayerStateToEntityState(&mut ps, &mut cx.cent_mut(entity(clientNum)).currentState, false);
    cx.cg.activeSnapshots[slot].ps = ps;

    // sort out solid entities
    CG_BuildSolidList(cx);

    CG_ExecuteNewServerCommands(cx, cx.cg.snap().serverCommandSequence);

    // set our local weapon selection pointer to
    // what the server has indicated the current weapon is
    CG_Respawn(cx);

    for i in 0..cx.cg.snap().numEntities as usize {
        let state = cx.cg.snap().entities[i];
        let cent = entity(state.number);

        cx.cent_mut(cent).currentState = state;
        cx.cent_mut(cent).interpolate = qfalse;
        cx.cent_mut(cent).currentValid = qtrue;

        CG_ResetEntity(cx, cent);

        // check for events
        CG_CheckEvents(cx, cent);
    }
}

/// CG_TransitionSnapshot: the transition point from snap to nextSnap has
/// passed
fn CG_TransitionSnapshot(mut cx: Cx) {
    if cx.cg.snap.is_none() {
        cg_error!(c"CG_TransitionSnapshot: NULL cg.snap");
    }
    if cx.cg.nextSnap.is_none() {
        cg_error!(c"CG_TransitionSnapshot: NULL cg.nextSnap");
    }

    // execute any server string commands before transitioning entities
    CG_ExecuteNewServerCommands(cx, cx.cg.next_snap().serverCommandSequence);

    // clear the currentValid flag for all entities in the existing snapshot
    for i in 0..cx.cg.snap().numEntities as usize {
        let cent = entity(cx.cg.snap().entities[i].number);
        cx.cent_mut(cent).currentValid = qfalse;
    }

    // move nextSnap to snap and do the transitions
    let oldFrame = cx.cg.snap;
    cx.cg.snap = cx.cg.nextSnap;

    let clientNum = cx.cg.snap().ps.clientNum;
    let mut ps = cx.cg.snap().ps;
    BG_PlayerStateToEntityState(&mut ps, &mut cx.cent_mut(entity(clientNum)).currentState, false);
    cx.cg.snap_mut().ps = ps;
    cx.cent_mut(entity(clientNum)).interpolate = qfalse;

    for i in 0..cx.cg.snap().numEntities as usize {
        let cent = entity(cx.cg.snap().entities[i].number);
        CG_TransitionEntity(cx, cent);

        // remember time of snapshot this entity was last updated in
        cx.cent_mut(cent).snapShotTime = cx.cg.snap().serverTime;
    }

    cx.cg.nextSnap = Idx::NONE;

    // check for playerstate transition events
    if let Some(old) = oldFrame.get() {
        let mut ops = cx.cg.activeSnapshots[old].ps;
        let ps = cx.cg.snap().ps;
        // teleporting checks are irrespective of prediction
        if (ps.eFlags ^ ops.eFlags) & EF_TELEPORT_BIT != 0 {
            cx.cg.thisFrameTeleport = qtrue; // will be cleared by prediction code
        }

        // if we are not doing client side movement prediction for any
        // reason, then the client events and view changes will be issued now
        if cx.cg.demoPlayback != 0
            || (cx.cg.snap().ps.pm_flags & PMF_FOLLOW) != 0
            || cx.cv.cg_nopredict.integer != 0
            || cx.cv.cg_synchronousClients.integer != 0
        {
            CG_TransitionPlayerState(cx, &ps, &mut ops);
            cx.cg.activeSnapshots[old].ps = ops;
        }
    }
}

/// CG_SetNextSnap: a new snapshot has just been read in from the client
/// system.
fn CG_SetNextSnap(mut cx: Cx, slot: usize) {
    cx.cg.nextSnap = Idx::some(slot);

    let clientNum = cx.cg.next_snap().ps.clientNum;
    let mut ps = cx.cg.activeSnapshots[slot].ps;
    BG_PlayerStateToEntityState(&mut ps, &mut cx.cent_mut(entity(clientNum)).nextState, false);
    cx.cg.activeSnapshots[slot].ps = ps;
    let snapClientNum = cx.cg.snap().ps.clientNum;
    cx.cent_mut(entity(snapClientNum)).interpolate = qtrue;

    // check for extrapolation errors
    for num in 0..cx.cg.next_snap().numEntities as usize {
        let es = cx.cg.next_snap().entities[num];
        let cent = entity(es.number);

        cx.cent_mut(cent).nextState = es;

        // if this frame is a teleport, or the entity wasn't in the
        // previous frame, don't interpolate
        if cx.cent(cent).currentValid == 0 || ((cx.cent(cent).currentState.eFlags ^ es.eFlags) & EF_TELEPORT_BIT) != 0 {
            cx.cent_mut(cent).interpolate = qfalse;
        } else {
            cx.cent_mut(cent).interpolate = qtrue;
        }
    }

    let (snap, next) = (cx.cg.snap(), cx.cg.next_snap());
    // if the next frame is a teleport for the playerstate, we
    // can't interpolate during demos
    let mut teleport = ((next.ps.eFlags ^ snap.ps.eFlags) & EF_TELEPORT_BIT) != 0;

    // if changing follow mode, don't interpolate
    if next.ps.clientNum != snap.ps.clientNum {
        teleport = true;
    }

    // if changing server restarts, don't interpolate
    if ((next.snapFlags ^ snap.snapFlags) & SNAPFLAG_SERVERCOUNT) != 0 {
        teleport = true;
    }
    cx.cg.nextFrameTeleport = teleport as qboolean;

    // sort out solid entities
    CG_BuildSolidList(cx);
}

/// CG_ReadNextSnapshot: this is the only place new snapshots are
/// requested. This may increment cgs.processedSnapshotNum multiple times
/// if the client system fails to return a valid snapshot. Returns the
/// slot of cg.activeSnapshots it read into.
fn CG_ReadNextSnapshot(mut cx: Cx) -> Option<usize> {
    if cx.cg.latestSnapshotNum > cx.cgs.processedSnapshotNum.wrapping_add(1000) {
        cg_printf!(
            c"WARNING: CG_ReadNextSnapshot: way out of range, %i > %i",
            cx.cg.latestSnapshotNum,
            cx.cgs.processedSnapshotNum,
        );
    }

    while cx.cgs.processedSnapshotNum < cx.cg.latestSnapshotNum {
        // decide which of the two slots to load it into
        let dest = if cx.cg.snap == Idx::some(0) { 1 } else { 0 };

        // try to read the snapshot from the client system
        cx.cgs.processedSnapshotNum += 1;
        let r = trap_GetSnapshot(cx.cgs.processedSnapshotNum, &mut cx.cg.activeSnapshots[dest]);

        // FIXME: why would trap_GetSnapshot return a snapshot with the same server time

        // if it succeeded, return
        if r {
            let snap = &cx.cg.activeSnapshots[dest];
            let (ping, snapFlags) = (snap.ping, snap.snapFlags);
            CG_AddLagometerSnapshotInfo(cx, Some((ping, snapFlags)));
            return Some(dest);
        }

        // a GetSnapshot will return failure if the snapshot
        // never arrived, or  is so old that its entities
        // have been shoved off the end of the circular
        // buffer in the client system.

        // record as a dropped packet
        CG_AddLagometerSnapshotInfo(cx, None);

        // If there are additional snapshots, continue trying to
        // read them.
    }

    // nothing left to read
    None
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
pub fn CG_ProcessSnapshots(mut cx: Cx) {
    let mut n: c_int = 0;

    // see what the latest snapshot the client system has is
    trap_GetCurrentSnapshotNumber(&mut n, &mut cx.cg.latestSnapshotTime);
    if n != cx.cg.latestSnapshotNum {
        if n < cx.cg.latestSnapshotNum {
            // this should never happen
            cg_error!(c"CG_ProcessSnapshots: n < cg.latestSnapshotNum");
        }
        cx.cg.latestSnapshotNum = n;
    }

    // If we have yet to receive a snapshot, check for it.
    // Once we have gotten the first snapshot, cg.snap will
    // always have valid data for the rest of the game
    while cx.cg.snap.is_none() {
        let Some(slot) = CG_ReadNextSnapshot(cx) else {
            // we can't continue until we get a snapshot
            return;
        };

        // set our weapon selection to what
        // the playerstate is currently using
        if cx.cg.activeSnapshots[slot].snapFlags & SNAPFLAG_NOT_ACTIVE == 0 {
            CG_SetInitialSnapshot(cx, slot);
        }
    }

    // loop until we either have a valid nextSnap with a serverTime
    // greater than cg.time to interpolate towards, or we run
    // out of available snapshots
    loop {
        // if we don't have a nextframe, try and read a new one in
        if cx.cg.nextSnap.is_none() {
            // if we still don't have a nextframe, we will just have to
            // extrapolate
            let Some(slot) = CG_ReadNextSnapshot(cx) else {
                break;
            };

            CG_SetNextSnap(cx, slot);

            // if time went backwards, we have a level restart
            if cx.cg.next_snap().serverTime < cx.cg.snap().serverTime {
                cg_error!(c"CG_ProcessSnapshots: Server time went backwards");
            }
        }

        // if our time is < nextFrame's, we have a nice interpolating state
        if cx.cg.time >= cx.cg.snap().serverTime && cx.cg.time < cx.cg.next_snap().serverTime {
            break;
        }

        // we have passed the transition from nextFrame to frame
        CG_TransitionSnapshot(cx);
    }

    // assert our valid conditions upon exiting
    if cx.cg.snap.is_none() {
        cg_error!(c"CG_ProcessSnapshots: cg.snap == NULL");
    }
    if cx.cg.time < cx.cg.snap().serverTime {
        // this can happen right after a vid_restart
        cx.cg.time = cx.cg.snap().serverTime;
    }
    if cx.cg.nextSnap.is_some() && cx.cg.next_snap().serverTime <= cx.cg.time {
        cg_error!(c"CG_ProcessSnapshots: cg.nextSnap->serverTime <= cg.time");
    }
}
