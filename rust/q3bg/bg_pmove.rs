//! bg_pmove.c: both games' player movement code. Takes a playerstate and a
//! usercmd as input and returns a modifed playerstate.
//!
//! Shared with cgame: it uses only the q_shared.h, bg_public.h and
//! bg_local.h modules, q3shared, Com_Printf (provided by whichever module
//! includes this file) and trap_SnapVector, the one trap the C calls (a
//! syscall in both modules, G_SNAPVECTOR / CG_SNAPVECTOR: the engine
//! rounds to nearest; the SnapVector macro, which truncates, is not used
//! here).
//!
//! Floats as the C computes them: the double literals (0.001, 0.25, 0.5,
//! 1.5, 3.0, 1.0) and sqrt make the expressions they are in double, narrowed
//! where the C stores to a float; MIN_WALK_NORMAL (0.7f) and OVERCLIP
//! (1.001f) are floats.
//!
//! Found in the C:
//! - PM_Weapon (and, in missionpack, its fire rate) and PmoveSingle read
//!   bg_itemlist[ps->stats[STAT_HOLDABLE_ITEM]] /
//!   bg_itemlist[ps->stats[STAT_PERSISTANT_POWERUP]] and
//!   ps->ammo[ps->weapon] unchecked: outside the arrays the C reads other
//!   memory; here that is a Com_Error (`bg_itemlist_giTag`, `pm_ammo`).
//! - Pmove with pmove_fixed and pmove_msec <= 0 never reaches finalTime
//!   (an endless loop, kept: the game clamps pmove_msec to 8..33).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/// bg_pmove.c's globals `pm` and `pml`: the state of one PmoveSingle,
/// passed down as `p`.
pub struct Pm<'a> {
    /// the caller's pmove_t
    pub pm: &'a mut pmove_t,
    /// the locals of the move (pml_t)
    pub pml: pml_t,
}

// movement parameters
pub static pm_stopspeed: f32 = 100.0;
pub static pm_duckScale: f32 = 0.25;
pub static pm_swimScale: f32 = 0.50;

pub static pm_accelerate: f32 = 10.0;
pub static pm_airaccelerate: f32 = 1.0;
pub static pm_wateraccelerate: f32 = 4.0;
pub static pm_flyaccelerate: f32 = 8.0;

pub static pm_friction: f32 = 6.0;
pub static pm_waterfriction: f32 = 1.0;
pub static pm_flightfriction: f32 = 3.0;
pub static pm_spectatorfriction: f32 = 5.0;

/// The number of PmoveSingle calls, for the debug prints (atomic: no
/// `static mut`; the engine is single-threaded).
pub static c_pmove: core::sync::atomic::AtomicI32 = core::sync::atomic::AtomicI32::new(0);

/// `pm->ps->ammo[ pm->ps->weapon ]`: a weapon outside the array, where the
/// C reads other fields, is a Com_Error.
unsafe fn pm_ammo(p: &mut Pm) -> *mut c_int {
    let weapon = (*(*p.pm).ps).weapon;
    if weapon < 0 || weapon >= MAX_WEAPONS {
        com_error!(ERR_DROP as c_int, c"Pmove: weapon %i out of range".as_ptr(), weapon);
    }
    addr_of_mut!((*(*p.pm).ps).ammo[weapon as usize])
}

/*
===============
PM_AddEvent

===============
*/
pub unsafe fn PM_AddEvent(newEvent: c_int, p: &mut Pm) {
    BG_AddPredictableEventToPlayerstate(newEvent, 0, (*p.pm).ps);
}

/*
===============
PM_AddTouchEnt
===============
*/
pub unsafe fn PM_AddTouchEnt(entityNum: c_int, p: &mut Pm) {
    let mut i: c_int;

    if entityNum == ENTITYNUM_WORLD {
        return;
    }
    if (*p.pm).numtouch == MAXTOUCH {
        return;
    }

    // see if it is already added
    i = 0;
    while i < (*p.pm).numtouch {
        if (*p.pm).touchents[i as usize] == entityNum {
            return;
        }
        i += 1;
    }

    // add it
    (*p.pm).touchents[(*p.pm).numtouch as usize] = entityNum;
    (*p.pm).numtouch += 1;
}

/*
===================
PM_StartTorsoAnim
===================
*/
unsafe fn PM_StartTorsoAnim(anim: c_int, p: &mut Pm) {
    if (*(*p.pm).ps).pm_type >= PM_DEAD {
        return;
    }
    (*(*p.pm).ps).torsoAnim = (((*(*p.pm).ps).torsoAnim & ANIM_TOGGLEBIT) ^ ANIM_TOGGLEBIT) | anim;
}
unsafe fn PM_StartLegsAnim(anim: c_int, p: &mut Pm) {
    if (*(*p.pm).ps).pm_type >= PM_DEAD {
        return;
    }
    if (*(*p.pm).ps).legsTimer > 0 {
        return; // a high priority animation is running
    }
    (*(*p.pm).ps).legsAnim = (((*(*p.pm).ps).legsAnim & ANIM_TOGGLEBIT) ^ ANIM_TOGGLEBIT) | anim;
}

unsafe fn PM_ContinueLegsAnim(anim: c_int, p: &mut Pm) {
    if ((*(*p.pm).ps).legsAnim & !ANIM_TOGGLEBIT) == anim {
        return;
    }
    if (*(*p.pm).ps).legsTimer > 0 {
        return; // a high priority animation is running
    }
    PM_StartLegsAnim(anim, p);
}

unsafe fn PM_ContinueTorsoAnim(anim: c_int, p: &mut Pm) {
    if ((*(*p.pm).ps).torsoAnim & !ANIM_TOGGLEBIT) == anim {
        return;
    }
    if (*(*p.pm).ps).torsoTimer > 0 {
        return; // a high priority animation is running
    }
    PM_StartTorsoAnim(anim, p);
}

unsafe fn PM_ForceLegsAnim(anim: c_int, p: &mut Pm) {
    (*(*p.pm).ps).legsTimer = 0;
    PM_StartLegsAnim(anim, p);
}

/*
==================
PM_ClipVelocity

Slide off of the impacting surface
==================
*/
pub unsafe fn PM_ClipVelocity(in_: *mut vec_t, normal: *mut vec_t, out: *mut vec_t, overbounce: f32) {
    let mut backoff: f32;
    let mut change: f32;
    let mut i: usize;

    backoff = DotProduct(in_, normal);

    if backoff < 0.0 {
        backoff *= overbounce;
    } else {
        backoff /= overbounce;
    }

    i = 0;
    while i < 3 {
        change = *normal.add(i) * backoff;
        *out.add(i) = *in_.add(i) - change;
        i += 1;
    }
}

/*
==================
PM_Friction

Handles both ground friction and water friction
==================
*/
unsafe fn PM_Friction(p: &mut Pm) {
    let mut vec: vec3_t = [0.0; 3];
    let vel: *mut f32;
    let speed: f32;
    let mut newspeed: f32;
    let control: f32;
    let mut drop: f32;

    vel = (*(*p.pm).ps).velocity.as_mut_ptr();

    VectorCopy(vel, vec.as_mut_ptr());
    if p.pml.walking != 0 {
        vec[2] = 0.0; // ignore slope movement
    }

    speed = VectorLength(vec.as_ptr());
    if speed < 1.0 {
        *vel = 0.0;
        *vel.add(1) = 0.0; // allow sinking underwater
                           // FIXME: still have z friction underwater?
        return;
    }

    drop = 0.0;

    // apply ground friction
    if (*p.pm).waterlevel <= 1 {
        if p.pml.walking != 0 && (p.pml.groundTrace.surfaceFlags & SURF_SLICK) == 0 {
            // if getting knocked back, no friction
            if ((*(*p.pm).ps).pm_flags & PMF_TIME_KNOCKBACK) == 0 {
                control = if speed < pm_stopspeed { pm_stopspeed } else { speed };
                drop += control * pm_friction * p.pml.frametime;
            }
        }
    }

    // apply water friction even if just wading
    if (*p.pm).waterlevel != 0 {
        drop += speed * pm_waterfriction * (*p.pm).waterlevel as f32 * p.pml.frametime;
    }

    // apply flying friction
    if (*(*p.pm).ps).powerups[PW_FLIGHT as usize] != 0 {
        drop += speed * pm_flightfriction * p.pml.frametime;
    }

    if (*(*p.pm).ps).pm_type == PM_SPECTATOR {
        drop += speed * pm_spectatorfriction * p.pml.frametime;
    }

    // scale the velocity
    newspeed = speed - drop;
    if newspeed < 0.0 {
        newspeed = 0.0;
    }
    newspeed /= speed;

    *vel = *vel * newspeed;
    *vel.add(1) = *vel.add(1) * newspeed;
    *vel.add(2) = *vel.add(2) * newspeed;
}

/*
==============
PM_Accelerate

Handles user intended acceleration
==============
*/
unsafe fn PM_Accelerate(wishdir: *mut vec_t, wishspeed: f32, accel: f32, p: &mut Pm) {
    // q2 style (the C's #if 1; the "proper way" in its #else is not built)
    let mut i: usize;
    let addspeed: f32;
    let mut accelspeed: f32;
    let currentspeed: f32;

    currentspeed = DotProduct((*(*p.pm).ps).velocity.as_ptr(), wishdir);
    addspeed = wishspeed - currentspeed;
    if addspeed <= 0.0 {
        return;
    }
    accelspeed = accel * p.pml.frametime * wishspeed;
    if accelspeed > addspeed {
        accelspeed = addspeed;
    }

    i = 0;
    while i < 3 {
        (*(*p.pm).ps).velocity[i] += accelspeed * *wishdir.add(i);
        i += 1;
    }
}

/*
============
PM_CmdScale

Returns the scale factor to apply to cmd movements
This allows the clients to use axial -127 to 127 values for all directions
without getting a sqrt(2) distortion in speed.
============
*/
unsafe fn PM_CmdScale(cmd: *mut usercmd_t, p: &mut Pm) -> f32 {
    let mut max: c_int;
    let total: f32;
    let scale: f32;

    max = ((*cmd).forwardmove as c_int).abs();
    if ((*cmd).rightmove as c_int).abs() > max {
        max = ((*cmd).rightmove as c_int).abs();
    }
    if ((*cmd).upmove as c_int).abs() > max {
        max = ((*cmd).upmove as c_int).abs();
    }
    if max == 0 {
        return 0.0;
    }

    let (f, r, u) = ((*cmd).forwardmove as c_int, (*cmd).rightmove as c_int, (*cmd).upmove as c_int);
    total = ((f * f + r * r + u * u) as f64).sqrt() as f32;
    scale = (((*(*p.pm).ps).speed as f32 * max as f32) as f64 / (127.0 * total as f64)) as f32;

    scale
}

/*
================
PM_SetMovementDir

Determine the rotation of the legs reletive
to the facing dir
================
*/
unsafe fn PM_SetMovementDir(p: &mut Pm) {
    let fm = (*p.pm).cmd.forwardmove;
    let rm = (*p.pm).cmd.rightmove;
    if fm != 0 || rm != 0 {
        if rm == 0 && fm > 0 {
            (*(*p.pm).ps).movementDir = 0;
        } else if rm < 0 && fm > 0 {
            (*(*p.pm).ps).movementDir = 1;
        } else if rm < 0 && fm == 0 {
            (*(*p.pm).ps).movementDir = 2;
        } else if rm < 0 && fm < 0 {
            (*(*p.pm).ps).movementDir = 3;
        } else if rm == 0 && fm < 0 {
            (*(*p.pm).ps).movementDir = 4;
        } else if rm > 0 && fm < 0 {
            (*(*p.pm).ps).movementDir = 5;
        } else if rm > 0 && fm == 0 {
            (*(*p.pm).ps).movementDir = 6;
        } else if rm > 0 && fm > 0 {
            (*(*p.pm).ps).movementDir = 7;
        }
    } else {
        // if they aren't actively going directly sideways,
        // change the animation to the diagonal so they
        // don't stop too crooked
        if (*(*p.pm).ps).movementDir == 2 {
            (*(*p.pm).ps).movementDir = 1;
        } else if (*(*p.pm).ps).movementDir == 6 {
            (*(*p.pm).ps).movementDir = 7;
        }
    }
}

/*
=============
PM_CheckJump
=============
*/
unsafe fn PM_CheckJump(p: &mut Pm) -> qboolean {
    if ((*(*p.pm).ps).pm_flags & PMF_RESPAWNED) != 0 {
        return qfalse; // don't allow jump until all buttons are up
    }

    if (*p.pm).cmd.upmove < 10 {
        // not holding jump
        return qfalse;
    }

    // must wait for jump to be released
    if ((*(*p.pm).ps).pm_flags & PMF_JUMP_HELD) != 0 {
        // clear upmove so cmdscale doesn't lower running speed
        (*p.pm).cmd.upmove = 0;
        return qfalse;
    }

    p.pml.groundPlane = qfalse; // jumping away
    p.pml.walking = qfalse;
    (*(*p.pm).ps).pm_flags |= PMF_JUMP_HELD;

    (*(*p.pm).ps).groundEntityNum = ENTITYNUM_NONE;
    (*(*p.pm).ps).velocity[2] = JUMP_VELOCITY as f32;
    PM_AddEvent(EV_JUMP, p);

    if (*p.pm).cmd.forwardmove >= 0 {
        PM_ForceLegsAnim(LEGS_JUMP, p);
        (*(*p.pm).ps).pm_flags &= !PMF_BACKWARDS_JUMP;
    } else {
        PM_ForceLegsAnim(LEGS_JUMPB, p);
        (*(*p.pm).ps).pm_flags |= PMF_BACKWARDS_JUMP;
    }

    qtrue
}

/*
=============
PM_CheckWaterJump
=============
*/
unsafe fn PM_CheckWaterJump(p: &mut Pm) -> qboolean {
    let mut spot: vec3_t = [0.0; 3];
    let mut cont: c_int;
    let mut flatforward: vec3_t = [0.0; 3];

    if (*(*p.pm).ps).pm_time != 0 {
        return qfalse;
    }

    // check for water jump
    if (*p.pm).waterlevel != 2 {
        return qfalse;
    }

    flatforward[0] = p.pml.forward[0];
    flatforward[1] = p.pml.forward[1];
    flatforward[2] = 0.0;
    VectorNormalize(flatforward.as_mut_ptr());

    VectorMA((*(*p.pm).ps).origin.as_ptr(), 30.0, flatforward.as_ptr(), spot.as_mut_ptr());
    spot[2] += 4.0;
    cont = ((*p.pm).pointcontents.unwrap())(spot.as_ptr(), (*(*p.pm).ps).clientNum);
    if (cont & CONTENTS_SOLID) == 0 {
        return qfalse;
    }

    spot[2] += 16.0;
    cont = ((*p.pm).pointcontents.unwrap())(spot.as_ptr(), (*(*p.pm).ps).clientNum);
    if cont != 0 {
        return qfalse;
    }

    // jump out of water
    VectorScale(p.pml.forward.as_ptr(), 200.0, (*(*p.pm).ps).velocity.as_mut_ptr());
    (*(*p.pm).ps).velocity[2] = 350.0;

    (*(*p.pm).ps).pm_flags |= PMF_TIME_WATERJUMP;
    (*(*p.pm).ps).pm_time = 2000;

    qtrue
}

//============================================================================

/*
===================
PM_WaterJumpMove

Flying out of the water
===================
*/
unsafe fn PM_WaterJumpMove(p: &mut Pm) {
    // waterjump has no control, but falls

    PM_StepSlideMove(qtrue, p);

    (*(*p.pm).ps).velocity[2] -= (*(*p.pm).ps).gravity as f32 * p.pml.frametime;
    if (*(*p.pm).ps).velocity[2] < 0.0 {
        // cancel as soon as we are falling down again
        (*(*p.pm).ps).pm_flags &= !PMF_ALL_TIMES;
        (*(*p.pm).ps).pm_time = 0;
    }
}

/*
===================
PM_WaterMove

===================
*/
unsafe fn PM_WaterMove(p: &mut Pm) {
    let mut i: usize;
    let mut wishvel: vec3_t = [0.0; 3];
    let mut wishspeed: f32;
    let mut wishdir: vec3_t = [0.0; 3];
    let scale: f32;
    let vel: f32;

    if PM_CheckWaterJump(p) != 0 {
        PM_WaterJumpMove(p);
        return;
    }
    // (#if 0: jump = head for surface)
    PM_Friction(p);

    scale = PM_CmdScale(addr_of_mut!((*p.pm).cmd), p);
    //
    // user intentions
    //
    if scale == 0.0 {
        wishvel[0] = 0.0;
        wishvel[1] = 0.0;
        wishvel[2] = -60.0; // sink towards bottom
    } else {
        i = 0;
        while i < 3 {
            wishvel[i] = scale * p.pml.forward[i] * (*p.pm).cmd.forwardmove as f32
                + scale * p.pml.right[i] * (*p.pm).cmd.rightmove as f32;
            i += 1;
        }

        wishvel[2] += scale * (*p.pm).cmd.upmove as f32;
    }

    VectorCopy(wishvel.as_ptr(), wishdir.as_mut_ptr());
    wishspeed = VectorNormalize(wishdir.as_mut_ptr());

    if wishspeed > (*(*p.pm).ps).speed as f32 * pm_swimScale {
        wishspeed = (*(*p.pm).ps).speed as f32 * pm_swimScale;
    }

    PM_Accelerate(wishdir.as_mut_ptr(), wishspeed, pm_wateraccelerate, p);

    // make sure we can go up slopes easily under water
    if p.pml.groundPlane != 0
        && DotProduct((*(*p.pm).ps).velocity.as_ptr(), p.pml.groundTrace.plane.normal.as_ptr()) < 0.0
    {
        vel = VectorLength((*(*p.pm).ps).velocity.as_ptr());
        // slide along the ground plane
        PM_ClipVelocity(
            (*(*p.pm).ps).velocity.as_mut_ptr(),
            p.pml.groundTrace.plane.normal.as_mut_ptr(),
            (*(*p.pm).ps).velocity.as_mut_ptr(),
            OVERCLIP,
        );

        VectorNormalize((*(*p.pm).ps).velocity.as_mut_ptr());
        VectorScale((*(*p.pm).ps).velocity.as_ptr(), vel, (*(*p.pm).ps).velocity.as_mut_ptr());
    }

    PM_SlideMove(qfalse, p);
}

/*
===================
PM_InvulnerabilityMove

Only with the invulnerability powerup
===================
*/
#[cfg(missionpack)]
unsafe fn PM_InvulnerabilityMove(p: &mut Pm) {
    (*p.pm).cmd.forwardmove = 0;
    (*p.pm).cmd.rightmove = 0;
    (*p.pm).cmd.upmove = 0;
    VectorClear((*(*p.pm).ps).velocity.as_mut_ptr());
}

/*
===================
PM_FlyMove

Only with the flight powerup
===================
*/
unsafe fn PM_FlyMove(p: &mut Pm) {
    let mut i: usize;
    let mut wishvel: vec3_t = [0.0; 3];
    let wishspeed: f32;
    let mut wishdir: vec3_t = [0.0; 3];
    let scale: f32;

    // normal slowdown
    PM_Friction(p);

    scale = PM_CmdScale(addr_of_mut!((*p.pm).cmd), p);
    //
    // user intentions
    //
    if scale == 0.0 {
        wishvel[0] = 0.0;
        wishvel[1] = 0.0;
        wishvel[2] = 0.0;
    } else {
        i = 0;
        while i < 3 {
            wishvel[i] = scale * p.pml.forward[i] * (*p.pm).cmd.forwardmove as f32
                + scale * p.pml.right[i] * (*p.pm).cmd.rightmove as f32;
            i += 1;
        }

        wishvel[2] += scale * (*p.pm).cmd.upmove as f32;
    }

    VectorCopy(wishvel.as_ptr(), wishdir.as_mut_ptr());
    wishspeed = VectorNormalize(wishdir.as_mut_ptr());

    PM_Accelerate(wishdir.as_mut_ptr(), wishspeed, pm_flyaccelerate, p);

    PM_StepSlideMove(qfalse, p);
}

/*
===================
PM_AirMove

===================
*/
unsafe fn PM_AirMove(p: &mut Pm) {
    let mut i: usize;
    let mut wishvel: vec3_t = [0.0; 3];
    let fmove: f32;
    let smove: f32;
    let mut wishdir: vec3_t = [0.0; 3];
    let mut wishspeed: f32;
    let scale: f32;
    let mut cmd: usercmd_t;

    PM_Friction(p);

    fmove = (*p.pm).cmd.forwardmove as f32;
    smove = (*p.pm).cmd.rightmove as f32;

    cmd = (*p.pm).cmd;
    scale = PM_CmdScale(&mut cmd, p);

    // set the movementDir so clients can rotate the legs for strafing
    PM_SetMovementDir(p);

    // project moves down to flat plane
    p.pml.forward[2] = 0.0;
    p.pml.right[2] = 0.0;
    VectorNormalize(p.pml.forward.as_mut_ptr());
    VectorNormalize(p.pml.right.as_mut_ptr());

    i = 0;
    while i < 2 {
        wishvel[i] = p.pml.forward[i] * fmove + p.pml.right[i] * smove;
        i += 1;
    }
    wishvel[2] = 0.0;

    VectorCopy(wishvel.as_ptr(), wishdir.as_mut_ptr());
    wishspeed = VectorNormalize(wishdir.as_mut_ptr());
    wishspeed *= scale;

    // not on ground, so little effect on velocity
    PM_Accelerate(wishdir.as_mut_ptr(), wishspeed, pm_airaccelerate, p);

    // we may have a ground plane that is very steep, even
    // though we don't have a groundentity
    // slide along the steep plane
    if p.pml.groundPlane != 0 {
        PM_ClipVelocity(
            (*(*p.pm).ps).velocity.as_mut_ptr(),
            p.pml.groundTrace.plane.normal.as_mut_ptr(),
            (*(*p.pm).ps).velocity.as_mut_ptr(),
            OVERCLIP,
        );
    }

    // (#if 0: ZOID's stair-stepping on the grapple)

    PM_StepSlideMove(qtrue, p);
}

/*
===================
PM_GrappleMove

===================
*/
unsafe fn PM_GrappleMove(p: &mut Pm) {
    let mut vel: vec3_t = [0.0; 3];
    let mut v: vec3_t = [0.0; 3];
    let vlen: f32;

    VectorScale(p.pml.forward.as_ptr(), -16.0, v.as_mut_ptr());
    VectorAdd((*(*p.pm).ps).grapplePoint.as_ptr(), v.as_ptr(), v.as_mut_ptr());
    VectorSubtract(v.as_ptr(), (*(*p.pm).ps).origin.as_ptr(), vel.as_mut_ptr());
    vlen = VectorLength(vel.as_ptr());
    VectorNormalize(vel.as_mut_ptr());

    if vlen <= 100.0 {
        VectorScale(vel.as_ptr(), 10.0 * vlen, vel.as_mut_ptr());
    } else {
        VectorScale(vel.as_ptr(), 800.0, vel.as_mut_ptr());
    }

    VectorCopy(vel.as_ptr(), (*(*p.pm).ps).velocity.as_mut_ptr());

    p.pml.groundPlane = qfalse;
}

/*
===================
PM_WalkMove

===================
*/
unsafe fn PM_WalkMove(p: &mut Pm) {
    let mut i: usize;
    let mut wishvel: vec3_t = [0.0; 3];
    let fmove: f32;
    let smove: f32;
    let mut wishdir: vec3_t = [0.0; 3];
    let mut wishspeed: f32;
    let scale: f32;
    let mut cmd: usercmd_t;
    let accelerate: f32;
    let vel: f32;

    if (*p.pm).waterlevel > 2 && DotProduct(p.pml.forward.as_ptr(), p.pml.groundTrace.plane.normal.as_ptr()) > 0.0 {
        // begin swimming
        PM_WaterMove(p);
        return;
    }

    if PM_CheckJump(p) != 0 {
        // jumped away
        if (*p.pm).waterlevel > 1 {
            PM_WaterMove(p);
        } else {
            PM_AirMove(p);
        }
        return;
    }

    PM_Friction(p);

    fmove = (*p.pm).cmd.forwardmove as f32;
    smove = (*p.pm).cmd.rightmove as f32;

    cmd = (*p.pm).cmd;
    scale = PM_CmdScale(&mut cmd, p);

    // set the movementDir so clients can rotate the legs for strafing
    PM_SetMovementDir(p);

    // project moves down to flat plane
    p.pml.forward[2] = 0.0;
    p.pml.right[2] = 0.0;

    // project the forward and right directions onto the ground plane
    PM_ClipVelocity(
        p.pml.forward.as_mut_ptr(),
        p.pml.groundTrace.plane.normal.as_mut_ptr(),
        p.pml.forward.as_mut_ptr(),
        OVERCLIP,
    );
    PM_ClipVelocity(
        p.pml.right.as_mut_ptr(),
        p.pml.groundTrace.plane.normal.as_mut_ptr(),
        p.pml.right.as_mut_ptr(),
        OVERCLIP,
    );
    //
    VectorNormalize(p.pml.forward.as_mut_ptr());
    VectorNormalize(p.pml.right.as_mut_ptr());

    i = 0;
    while i < 3 {
        wishvel[i] = p.pml.forward[i] * fmove + p.pml.right[i] * smove;
        i += 1;
    }
    // when going up or down slopes the wish velocity should Not be zero
    //	wishvel[2] = 0;

    VectorCopy(wishvel.as_ptr(), wishdir.as_mut_ptr());
    wishspeed = VectorNormalize(wishdir.as_mut_ptr());
    wishspeed *= scale;

    // clamp the speed lower if ducking
    if ((*(*p.pm).ps).pm_flags & PMF_DUCKED) != 0 {
        if wishspeed > (*(*p.pm).ps).speed as f32 * pm_duckScale {
            wishspeed = (*(*p.pm).ps).speed as f32 * pm_duckScale;
        }
    }

    // clamp the speed lower if wading or walking on the bottom
    if (*p.pm).waterlevel != 0 {
        let mut waterScale: f32;

        waterScale = ((*p.pm).waterlevel as f64 / 3.0) as f32;
        waterScale = (1.0 - (1.0 - pm_swimScale as f64) * waterScale as f64) as f32;
        if wishspeed > (*(*p.pm).ps).speed as f32 * waterScale {
            wishspeed = (*(*p.pm).ps).speed as f32 * waterScale;
        }
    }

    // when a player gets hit, they temporarily lose
    // full control, which allows them to be moved a bit
    if (p.pml.groundTrace.surfaceFlags & SURF_SLICK) != 0 || ((*(*p.pm).ps).pm_flags & PMF_TIME_KNOCKBACK) != 0 {
        accelerate = pm_airaccelerate;
    } else {
        accelerate = pm_accelerate;
    }

    PM_Accelerate(wishdir.as_mut_ptr(), wishspeed, accelerate, p);

    //Com_Printf("velocity = %1.1f %1.1f %1.1f\n", pm->ps->velocity[0], pm->ps->velocity[1], pm->ps->velocity[2]);
    //Com_Printf("velocity1 = %1.1f\n", VectorLength(pm->ps->velocity));

    if (p.pml.groundTrace.surfaceFlags & SURF_SLICK) != 0 || ((*(*p.pm).ps).pm_flags & PMF_TIME_KNOCKBACK) != 0 {
        (*(*p.pm).ps).velocity[2] -= (*(*p.pm).ps).gravity as f32 * p.pml.frametime;
    } else {
        // don't reset the z velocity for slopes
        //		pm->ps->velocity[2] = 0;
    }

    vel = VectorLength((*(*p.pm).ps).velocity.as_ptr());

    // slide along the ground plane
    PM_ClipVelocity(
        (*(*p.pm).ps).velocity.as_mut_ptr(),
        p.pml.groundTrace.plane.normal.as_mut_ptr(),
        (*(*p.pm).ps).velocity.as_mut_ptr(),
        OVERCLIP,
    );

    // don't decrease velocity when going up or down a slope
    VectorNormalize((*(*p.pm).ps).velocity.as_mut_ptr());
    VectorScale((*(*p.pm).ps).velocity.as_ptr(), vel, (*(*p.pm).ps).velocity.as_mut_ptr());

    // don't do anything if standing still
    if (*(*p.pm).ps).velocity[0] == 0.0 && (*(*p.pm).ps).velocity[1] == 0.0 {
        return;
    }

    PM_StepSlideMove(qfalse, p);

    //Com_Printf("velocity2 = %1.1f\n", VectorLength(pm->ps->velocity));
}

/*
==============
PM_DeadMove
==============
*/
unsafe fn PM_DeadMove(p: &mut Pm) {
    let mut forward: f32;

    if p.pml.walking == 0 {
        return;
    }

    // extra friction

    forward = VectorLength((*(*p.pm).ps).velocity.as_ptr());
    forward -= 20.0;
    if forward <= 0.0 {
        VectorClear((*(*p.pm).ps).velocity.as_mut_ptr());
    } else {
        VectorNormalize((*(*p.pm).ps).velocity.as_mut_ptr());
        VectorScale((*(*p.pm).ps).velocity.as_ptr(), forward, (*(*p.pm).ps).velocity.as_mut_ptr());
    }
}

/*
===============
PM_NoclipMove
===============
*/
unsafe fn PM_NoclipMove(p: &mut Pm) {
    let speed: f32;
    let mut drop: f32;
    let friction: f32;
    let control: f32;
    let mut newspeed: f32;
    let mut i: usize;
    let mut wishvel: vec3_t = [0.0; 3];
    let fmove: f32;
    let smove: f32;
    let mut wishdir: vec3_t = [0.0; 3];
    let mut wishspeed: f32;
    let scale: f32;

    (*(*p.pm).ps).viewheight = DEFAULT_VIEWHEIGHT;

    // friction

    speed = VectorLength((*(*p.pm).ps).velocity.as_ptr());
    if speed < 1.0 {
        VectorCopy(addr_of!(vec3_origin) as *const f32, (*(*p.pm).ps).velocity.as_mut_ptr());
    } else {
        drop = 0.0;

        friction = (pm_friction as f64 * 1.5) as f32; // extra friction
        control = if speed < pm_stopspeed { pm_stopspeed } else { speed };
        drop += control * friction * p.pml.frametime;

        // scale the velocity
        newspeed = speed - drop;
        if newspeed < 0.0 {
            newspeed = 0.0;
        }
        newspeed /= speed;

        VectorScale((*(*p.pm).ps).velocity.as_ptr(), newspeed, (*(*p.pm).ps).velocity.as_mut_ptr());
    }

    // accelerate
    scale = PM_CmdScale(addr_of_mut!((*p.pm).cmd), p);

    fmove = (*p.pm).cmd.forwardmove as f32;
    smove = (*p.pm).cmd.rightmove as f32;

    i = 0;
    while i < 3 {
        wishvel[i] = p.pml.forward[i] * fmove + p.pml.right[i] * smove;
        i += 1;
    }
    wishvel[2] += (*p.pm).cmd.upmove as f32;

    VectorCopy(wishvel.as_ptr(), wishdir.as_mut_ptr());
    wishspeed = VectorNormalize(wishdir.as_mut_ptr());
    wishspeed *= scale;

    PM_Accelerate(wishdir.as_mut_ptr(), wishspeed, pm_accelerate, p);

    // move
    VectorMA(
        (*(*p.pm).ps).origin.as_ptr(),
        p.pml.frametime,
        (*(*p.pm).ps).velocity.as_ptr(),
        (*(*p.pm).ps).origin.as_mut_ptr(),
    );
}

//============================================================================

/*
================
PM_FootstepForSurface

Returns an event number apropriate for the groundsurface
================
*/
unsafe fn PM_FootstepForSurface(p: &mut Pm) -> c_int {
    if (p.pml.groundTrace.surfaceFlags & SURF_NOSTEPS) != 0 {
        return 0;
    }
    if (p.pml.groundTrace.surfaceFlags & SURF_METALSTEPS) != 0 {
        return EV_FOOTSTEP_METAL;
    }
    EV_FOOTSTEP
}

/*
=================
PM_CrashLand

Check for hard landings that generate sound events
=================
*/
unsafe fn PM_CrashLand(p: &mut Pm) {
    let mut delta: f32;
    let dist: f32;
    let vel: f32;
    let acc: f32;
    let t: f32;
    let a: f32;
    let b: f32;
    let c: f32;
    let den: f32;

    // decide which landing animation to use
    if ((*(*p.pm).ps).pm_flags & PMF_BACKWARDS_JUMP) != 0 {
        PM_ForceLegsAnim(LEGS_LANDB, p);
    } else {
        PM_ForceLegsAnim(LEGS_LAND, p);
    }

    (*(*p.pm).ps).legsTimer = TIMER_LAND;

    // calculate the exact velocity on landing
    dist = (*(*p.pm).ps).origin[2] - p.pml.previous_origin[2];
    vel = p.pml.previous_velocity[2];
    acc = (*(*p.pm).ps).gravity.wrapping_neg() as f32;

    a = acc / 2.0;
    b = vel;
    c = -dist;

    den = b * b - 4.0 * a * c;
    if den < 0.0 {
        return;
    }
    t = ((-b as f64 - (den as f64).sqrt()) / (2.0 * a) as f64) as f32;

    delta = vel + t * acc;
    delta = ((delta * delta) as f64 * 0.0001) as f32;

    // ducking while falling doubles damage
    if ((*(*p.pm).ps).pm_flags & PMF_DUCKED) != 0 {
        delta *= 2.0;
    }

    // never take falling damage if completely underwater
    if (*p.pm).waterlevel == 3 {
        return;
    }

    // reduce falling damage if there is standing water
    if (*p.pm).waterlevel == 2 {
        delta = (delta as f64 * 0.25) as f32;
    }
    if (*p.pm).waterlevel == 1 {
        delta = (delta as f64 * 0.5) as f32;
    }

    if delta < 1.0 {
        return;
    }

    // create a local entity event to play the sound

    // SURF_NODAMAGE is used for bounce pads where you don't ever
    // want to take damage or play a crunch sound
    if (p.pml.groundTrace.surfaceFlags & SURF_NODAMAGE) == 0 {
        if delta > 60.0 {
            PM_AddEvent(EV_FALL_FAR, p);
        } else if delta > 40.0 {
            // this is a pain grunt, so don't play it if dead
            if (*(*p.pm).ps).stats[STAT_HEALTH as usize] > 0 {
                PM_AddEvent(EV_FALL_MEDIUM, p);
            }
        } else if delta > 7.0 {
            PM_AddEvent(EV_FALL_SHORT, p);
        } else {
            PM_AddEvent(PM_FootstepForSurface(p), p);
        }
    }

    // start footstep cycle over
    (*(*p.pm).ps).bobCycle = 0;
}

/*
=============
PM_CheckStuck
=============
*/
// (commented out in the C)

/*
=============
PM_CorrectAllSolid
=============
*/
unsafe fn PM_CorrectAllSolid(trace: *mut trace_t, p: &mut Pm) -> c_int {
    let mut i: c_int;
    let mut j: c_int;
    let mut k: c_int;
    let mut point: vec3_t = [0.0; 3];

    if (*p.pm).debugLevel != 0 {
        com_printf!(c"%i:allsolid\n".as_ptr(), c_pmove.load(core::sync::atomic::Ordering::Relaxed));
    }

    // jitter around
    i = -1;
    while i <= 1 {
        j = -1;
        while j <= 1 {
            k = -1;
            while k <= 1 {
                VectorCopy((*(*p.pm).ps).origin.as_ptr(), point.as_mut_ptr());
                point[0] += i as f32;
                point[1] += j as f32;
                point[2] += k as f32;
                ((*p.pm).trace.unwrap())(
                    trace,
                    point.as_ptr(),
                    (*p.pm).mins.as_ptr(),
                    (*p.pm).maxs.as_ptr(),
                    point.as_ptr(),
                    (*(*p.pm).ps).clientNum,
                    (*p.pm).tracemask,
                );
                if (*trace).allsolid == 0 {
                    point[0] = (*(*p.pm).ps).origin[0];
                    point[1] = (*(*p.pm).ps).origin[1];
                    point[2] = ((*(*p.pm).ps).origin[2] as f64 - 0.25) as f32;

                    ((*p.pm).trace.unwrap())(
                        trace,
                        (*(*p.pm).ps).origin.as_ptr(),
                        (*p.pm).mins.as_ptr(),
                        (*p.pm).maxs.as_ptr(),
                        point.as_ptr(),
                        (*(*p.pm).ps).clientNum,
                        (*p.pm).tracemask,
                    );
                    p.pml.groundTrace = *trace;
                    return qtrue as c_int;
                }
                k += 1;
            }
            j += 1;
        }
        i += 1;
    }

    (*(*p.pm).ps).groundEntityNum = ENTITYNUM_NONE;
    p.pml.groundPlane = qfalse;
    p.pml.walking = qfalse;

    qfalse as c_int
}

/*
=============
PM_GroundTraceMissed

The ground trace didn't hit a surface, so we are in freefall
=============
*/
unsafe fn PM_GroundTraceMissed(p: &mut Pm) {
    let mut trace: trace_t = core::mem::zeroed();
    let mut point: vec3_t = [0.0; 3];

    if (*(*p.pm).ps).groundEntityNum != ENTITYNUM_NONE {
        // we just transitioned into freefall
        if (*p.pm).debugLevel != 0 {
            com_printf!(c"%i:lift\n".as_ptr(), c_pmove.load(core::sync::atomic::Ordering::Relaxed));
        }

        // if they aren't in a jumping animation and the ground is a ways away, force into it
        // if we didn't do the trace, the player would be backflipping down staircases
        VectorCopy((*(*p.pm).ps).origin.as_ptr(), point.as_mut_ptr());
        point[2] -= 64.0;

        ((*p.pm).trace.unwrap())(
            &mut trace,
            (*(*p.pm).ps).origin.as_ptr(),
            (*p.pm).mins.as_ptr(),
            (*p.pm).maxs.as_ptr(),
            point.as_ptr(),
            (*(*p.pm).ps).clientNum,
            (*p.pm).tracemask,
        );
        if trace.fraction == 1.0 {
            if (*p.pm).cmd.forwardmove >= 0 {
                PM_ForceLegsAnim(LEGS_JUMP, p);
                (*(*p.pm).ps).pm_flags &= !PMF_BACKWARDS_JUMP;
            } else {
                PM_ForceLegsAnim(LEGS_JUMPB, p);
                (*(*p.pm).ps).pm_flags |= PMF_BACKWARDS_JUMP;
            }
        }
    }

    (*(*p.pm).ps).groundEntityNum = ENTITYNUM_NONE;
    p.pml.groundPlane = qfalse;
    p.pml.walking = qfalse;
}

/*
=============
PM_GroundTrace
=============
*/
unsafe fn PM_GroundTrace(p: &mut Pm) {
    let mut point: vec3_t = [0.0; 3];
    let mut trace: trace_t = core::mem::zeroed();

    point[0] = (*(*p.pm).ps).origin[0];
    point[1] = (*(*p.pm).ps).origin[1];
    point[2] = ((*(*p.pm).ps).origin[2] as f64 - 0.25) as f32;

    ((*p.pm).trace.unwrap())(
        &mut trace,
        (*(*p.pm).ps).origin.as_ptr(),
        (*p.pm).mins.as_ptr(),
        (*p.pm).maxs.as_ptr(),
        point.as_ptr(),
        (*(*p.pm).ps).clientNum,
        (*p.pm).tracemask,
    );
    p.pml.groundTrace = trace;

    // do something corrective if the trace starts in a solid...
    if trace.allsolid != 0 {
        if PM_CorrectAllSolid(&mut trace, p) == 0 {
            return;
        }
    }

    // if the trace didn't hit anything, we are in free fall
    if trace.fraction == 1.0 {
        PM_GroundTraceMissed(p);
        p.pml.groundPlane = qfalse;
        p.pml.walking = qfalse;
        return;
    }

    // check if getting thrown off the ground
    if (*(*p.pm).ps).velocity[2] > 0.0
        && DotProduct((*(*p.pm).ps).velocity.as_ptr(), trace.plane.normal.as_ptr()) > 10.0
    {
        if (*p.pm).debugLevel != 0 {
            com_printf!(c"%i:kickoff\n".as_ptr(), c_pmove.load(core::sync::atomic::Ordering::Relaxed));
        }
        // go into jump animation
        if (*p.pm).cmd.forwardmove >= 0 {
            PM_ForceLegsAnim(LEGS_JUMP, p);
            (*(*p.pm).ps).pm_flags &= !PMF_BACKWARDS_JUMP;
        } else {
            PM_ForceLegsAnim(LEGS_JUMPB, p);
            (*(*p.pm).ps).pm_flags |= PMF_BACKWARDS_JUMP;
        }

        (*(*p.pm).ps).groundEntityNum = ENTITYNUM_NONE;
        p.pml.groundPlane = qfalse;
        p.pml.walking = qfalse;
        return;
    }

    // slopes that are too steep will not be considered onground
    if trace.plane.normal[2] < MIN_WALK_NORMAL {
        if (*p.pm).debugLevel != 0 {
            com_printf!(c"%i:steep\n".as_ptr(), c_pmove.load(core::sync::atomic::Ordering::Relaxed));
        }
        // FIXME: if they can't slide down the slope, let them
        // walk (sharp crevices)
        (*(*p.pm).ps).groundEntityNum = ENTITYNUM_NONE;
        p.pml.groundPlane = qtrue;
        p.pml.walking = qfalse;
        return;
    }

    p.pml.groundPlane = qtrue;
    p.pml.walking = qtrue;

    // hitting solid ground will end a waterjump
    if ((*(*p.pm).ps).pm_flags & PMF_TIME_WATERJUMP) != 0 {
        (*(*p.pm).ps).pm_flags &= !(PMF_TIME_WATERJUMP | PMF_TIME_LAND);
        (*(*p.pm).ps).pm_time = 0;
    }

    if (*(*p.pm).ps).groundEntityNum == ENTITYNUM_NONE {
        // just hit the ground
        if (*p.pm).debugLevel != 0 {
            com_printf!(c"%i:Land\n".as_ptr(), c_pmove.load(core::sync::atomic::Ordering::Relaxed));
        }

        PM_CrashLand(p);

        // don't do landing time if we were just going down a slope
        if p.pml.previous_velocity[2] < -200.0 {
            // don't allow another jump for a little while
            (*(*p.pm).ps).pm_flags |= PMF_TIME_LAND;
            (*(*p.pm).ps).pm_time = 250;
        }
    }

    (*(*p.pm).ps).groundEntityNum = trace.entityNum;

    // don't reset the z velocity for slopes
    //	pm->ps->velocity[2] = 0;

    PM_AddTouchEnt(trace.entityNum, p);
}

/*
=============
PM_SetWaterLevel	FIXME: avoid this twice?  certainly if not moving
=============
*/
unsafe fn PM_SetWaterLevel(p: &mut Pm) {
    let mut point: vec3_t = [0.0; 3];
    let mut cont: c_int;
    let sample1: c_int;
    let sample2: c_int;

    //
    // get waterlevel, accounting for ducking
    //
    (*p.pm).waterlevel = 0;
    (*p.pm).watertype = 0;

    point[0] = (*(*p.pm).ps).origin[0];
    point[1] = (*(*p.pm).ps).origin[1];
    point[2] = (*(*p.pm).ps).origin[2] + MINS_Z as f32 + 1.0;
    cont = ((*p.pm).pointcontents.unwrap())(point.as_ptr(), (*(*p.pm).ps).clientNum);

    if (cont & MASK_WATER) != 0 {
        sample2 = (*(*p.pm).ps).viewheight.wrapping_sub(MINS_Z);
        sample1 = sample2 / 2;

        (*p.pm).watertype = cont;
        (*p.pm).waterlevel = 1;
        point[2] = (*(*p.pm).ps).origin[2] + MINS_Z as f32 + sample1 as f32;
        cont = ((*p.pm).pointcontents.unwrap())(point.as_ptr(), (*(*p.pm).ps).clientNum);
        if (cont & MASK_WATER) != 0 {
            (*p.pm).waterlevel = 2;
            point[2] = (*(*p.pm).ps).origin[2] + MINS_Z as f32 + sample2 as f32;
            cont = ((*p.pm).pointcontents.unwrap())(point.as_ptr(), (*(*p.pm).ps).clientNum);
            if (cont & MASK_WATER) != 0 {
                (*p.pm).waterlevel = 3;
            }
        }
    }
}

/*
==============
PM_CheckDuck

Sets mins, maxs, and pm->ps->viewheight
==============
*/
unsafe fn PM_CheckDuck(p: &mut Pm) {
    let mut trace: trace_t = core::mem::zeroed();

    if (*(*p.pm).ps).powerups[PW_INVULNERABILITY as usize] != 0 {
        if ((*(*p.pm).ps).pm_flags & PMF_INVULEXPAND) != 0 {
            // invulnerability sphere has a 42 units radius
            VectorSet((*p.pm).mins.as_mut_ptr(), -42.0, -42.0, -42.0);
            VectorSet((*p.pm).maxs.as_mut_ptr(), 42.0, 42.0, 42.0);
        } else {
            VectorSet((*p.pm).mins.as_mut_ptr(), -15.0, -15.0, MINS_Z as f32);
            VectorSet((*p.pm).maxs.as_mut_ptr(), 15.0, 15.0, 16.0);
        }
        (*(*p.pm).ps).pm_flags |= PMF_DUCKED;
        (*(*p.pm).ps).viewheight = CROUCH_VIEWHEIGHT;
        return;
    }
    (*(*p.pm).ps).pm_flags &= !PMF_INVULEXPAND;

    (*p.pm).mins[0] = -15.0;
    (*p.pm).mins[1] = -15.0;

    (*p.pm).maxs[0] = 15.0;
    (*p.pm).maxs[1] = 15.0;

    (*p.pm).mins[2] = MINS_Z as f32;

    if (*(*p.pm).ps).pm_type == PM_DEAD {
        (*p.pm).maxs[2] = -8.0;
        (*(*p.pm).ps).viewheight = DEAD_VIEWHEIGHT;
        return;
    }

    if (*p.pm).cmd.upmove < 0 {
        // duck
        (*(*p.pm).ps).pm_flags |= PMF_DUCKED;
    } else {
        // stand up if possible
        if ((*(*p.pm).ps).pm_flags & PMF_DUCKED) != 0 {
            // try to stand up
            (*p.pm).maxs[2] = 32.0;
            ((*p.pm).trace.unwrap())(
                &mut trace,
                (*(*p.pm).ps).origin.as_ptr(),
                (*p.pm).mins.as_ptr(),
                (*p.pm).maxs.as_ptr(),
                (*(*p.pm).ps).origin.as_ptr(),
                (*(*p.pm).ps).clientNum,
                (*p.pm).tracemask,
            );
            if trace.allsolid == 0 {
                (*(*p.pm).ps).pm_flags &= !PMF_DUCKED;
            }
        }
    }

    if ((*(*p.pm).ps).pm_flags & PMF_DUCKED) != 0 {
        (*p.pm).maxs[2] = 16.0;
        (*(*p.pm).ps).viewheight = CROUCH_VIEWHEIGHT;
    } else {
        (*p.pm).maxs[2] = 32.0;
        (*(*p.pm).ps).viewheight = DEFAULT_VIEWHEIGHT;
    }
}

//===================================================================

/*
===============
PM_Footsteps
===============
*/
unsafe fn PM_Footsteps(p: &mut Pm) {
    let bobmove: f32;
    let old: c_int;
    let mut footstep: qboolean;

    //
    // calculate speed and cycle to be used for
    // all cyclic walking effects
    //
    (*p.pm).xyspeed = (((*(*p.pm).ps).velocity[0] * (*(*p.pm).ps).velocity[0]
        + (*(*p.pm).ps).velocity[1] * (*(*p.pm).ps).velocity[1]) as f64)
        .sqrt() as f32;

    if (*(*p.pm).ps).groundEntityNum == ENTITYNUM_NONE {
        if (*(*p.pm).ps).powerups[PW_INVULNERABILITY as usize] != 0 {
            PM_ContinueLegsAnim(LEGS_IDLECR, p);
        }
        // airborne leaves position in cycle intact, but doesn't advance
        if (*p.pm).waterlevel > 1 {
            PM_ContinueLegsAnim(LEGS_SWIM, p);
        }
        return;
    }

    // if not trying to move
    if (*p.pm).cmd.forwardmove == 0 && (*p.pm).cmd.rightmove == 0 {
        if (*p.pm).xyspeed < 5.0 {
            (*(*p.pm).ps).bobCycle = 0; // start at beginning of cycle again
            if ((*(*p.pm).ps).pm_flags & PMF_DUCKED) != 0 {
                PM_ContinueLegsAnim(LEGS_IDLECR, p);
            } else {
                PM_ContinueLegsAnim(LEGS_IDLE, p);
            }
        }
        return;
    }

    footstep = qfalse;

    if ((*(*p.pm).ps).pm_flags & PMF_DUCKED) != 0 {
        bobmove = 0.5; // ducked characters bob much faster
        if ((*(*p.pm).ps).pm_flags & PMF_BACKWARDS_RUN) != 0 {
            PM_ContinueLegsAnim(LEGS_BACKCR, p);
        } else {
            PM_ContinueLegsAnim(LEGS_WALKCR, p);
        }
        // ducked characters never play footsteps
        // (a commented-out PMF_BACKWARDS_RUN case in the C)
    } else if ((*p.pm).cmd.buttons & BUTTON_WALKING) == 0 {
        bobmove = 0.4; // faster speeds bob faster
        if ((*(*p.pm).ps).pm_flags & PMF_BACKWARDS_RUN) != 0 {
            PM_ContinueLegsAnim(LEGS_BACK, p);
        } else {
            PM_ContinueLegsAnim(LEGS_RUN, p);
        }
        footstep = qtrue;
    } else {
        bobmove = 0.3; // walking bobs slow
        if ((*(*p.pm).ps).pm_flags & PMF_BACKWARDS_RUN) != 0 {
            PM_ContinueLegsAnim(LEGS_BACKWALK, p);
        } else {
            PM_ContinueLegsAnim(LEGS_WALK, p);
        }
    }

    // check for footstep / splash sounds
    old = (*(*p.pm).ps).bobCycle;
    (*(*p.pm).ps).bobCycle = c_ftoi(old as f32 + bobmove * p.pml.msec as f32) & 255;

    // if we just crossed a cycle boundary, play an apropriate footstep event
    if ((old.wrapping_add(64) ^ (*(*p.pm).ps).bobCycle.wrapping_add(64)) & 128) != 0 {
        if (*p.pm).waterlevel == 0 {
            // on ground will only play sounds if running
            if footstep != 0 && (*p.pm).noFootsteps == 0 {
                PM_AddEvent(PM_FootstepForSurface(p), p);
            }
        } else if (*p.pm).waterlevel == 1 {
            // splashing
            PM_AddEvent(EV_FOOTSPLASH, p);
        } else if (*p.pm).waterlevel == 2 {
            // wading / swimming at surface
            PM_AddEvent(EV_SWIM, p);
        } else if (*p.pm).waterlevel == 3 {
            // no sound when completely underwater
        }
    }
}

/*
==============
PM_WaterEvents

Generate sound events for entering and leaving water
==============
*/
unsafe fn PM_WaterEvents(p: &mut Pm) {
    // FIXME?
    //
    // if just entered a water volume, play a sound
    //
    if p.pml.previous_waterlevel == 0 && (*p.pm).waterlevel != 0 {
        PM_AddEvent(EV_WATER_TOUCH, p);
    }

    //
    // if just completely exited a water volume, play a sound
    //
    if p.pml.previous_waterlevel != 0 && (*p.pm).waterlevel == 0 {
        PM_AddEvent(EV_WATER_LEAVE, p);
    }

    //
    // check for head just going under water
    //
    if p.pml.previous_waterlevel != 3 && (*p.pm).waterlevel == 3 {
        PM_AddEvent(EV_WATER_UNDER, p);
    }

    //
    // check for head just coming out of water
    //
    if p.pml.previous_waterlevel == 3 && (*p.pm).waterlevel != 3 {
        PM_AddEvent(EV_WATER_CLEAR, p);
    }
}

/*
===============
PM_BeginWeaponChange
===============
*/
unsafe fn PM_BeginWeaponChange(weapon: c_int, p: &mut Pm) {
    if weapon <= WP_NONE || weapon >= WP_NUM_WEAPONS {
        return;
    }

    if ((*(*p.pm).ps).stats[STAT_WEAPONS as usize] & (1 << weapon)) == 0 {
        return;
    }

    if (*(*p.pm).ps).weaponstate == WEAPON_DROPPING {
        return;
    }

    PM_AddEvent(EV_CHANGE_WEAPON, p);
    (*(*p.pm).ps).weaponstate = WEAPON_DROPPING;
    (*(*p.pm).ps).weaponTime = (*(*p.pm).ps).weaponTime.wrapping_add(200);
    PM_StartTorsoAnim(TORSO_DROP, p);
}

/*
===============
PM_FinishWeaponChange
===============
*/
unsafe fn PM_FinishWeaponChange(p: &mut Pm) {
    let mut weapon: c_int;

    weapon = (*p.pm).cmd.weapon as c_int;
    if weapon < WP_NONE || weapon >= WP_NUM_WEAPONS {
        weapon = WP_NONE;
    }

    if ((*(*p.pm).ps).stats[STAT_WEAPONS as usize] & (1 << weapon)) == 0 {
        weapon = WP_NONE;
    }

    (*(*p.pm).ps).weapon = weapon;
    (*(*p.pm).ps).weaponstate = WEAPON_RAISING;
    (*(*p.pm).ps).weaponTime = (*(*p.pm).ps).weaponTime.wrapping_add(250);
    PM_StartTorsoAnim(TORSO_RAISE, p);
}

/*
==============
PM_TorsoAnimation

==============
*/
unsafe fn PM_TorsoAnimation(p: &mut Pm) {
    if (*(*p.pm).ps).weaponstate == WEAPON_READY {
        if (*(*p.pm).ps).weapon == WP_GAUNTLET {
            PM_ContinueTorsoAnim(TORSO_STAND2, p);
        } else {
            PM_ContinueTorsoAnim(TORSO_STAND, p);
        }
        return;
    }
}

/*
==============
PM_Weapon

Generates weapon events and modifes the weapon counter
==============
*/
unsafe fn PM_Weapon(p: &mut Pm) {
    let mut addTime: c_int;

    // don't allow attack until all buttons are up
    if ((*(*p.pm).ps).pm_flags & PMF_RESPAWNED) != 0 {
        return;
    }

    // ignore if spectator
    if (*(*p.pm).ps).persistant[PERS_TEAM as usize] == TEAM_SPECTATOR {
        return;
    }

    // check for dead player
    if (*(*p.pm).ps).stats[STAT_HEALTH as usize] <= 0 {
        (*(*p.pm).ps).weapon = WP_NONE;
        return;
    }

    // check for item using
    if ((*p.pm).cmd.buttons & BUTTON_USE_HOLDABLE) != 0 {
        if ((*(*p.pm).ps).pm_flags & PMF_USE_ITEM_HELD) == 0 {
            if bg_itemlist_giTag((*(*p.pm).ps).stats[STAT_HOLDABLE_ITEM as usize]) == HI_MEDKIT
                && (*(*p.pm).ps).stats[STAT_HEALTH as usize]
                    >= (*(*p.pm).ps).stats[STAT_MAX_HEALTH as usize].wrapping_add(25)
            {
                // don't use medkit if at max health
            } else {
                (*(*p.pm).ps).pm_flags |= PMF_USE_ITEM_HELD;
                PM_AddEvent(
                    EV_USE_ITEM0.wrapping_add(bg_itemlist_giTag((*(*p.pm).ps).stats[STAT_HOLDABLE_ITEM as usize])),
                    p,
                );
                (*(*p.pm).ps).stats[STAT_HOLDABLE_ITEM as usize] = 0;
            }
            return;
        }
    } else {
        (*(*p.pm).ps).pm_flags &= !PMF_USE_ITEM_HELD;
    }

    // make weapon function
    if (*(*p.pm).ps).weaponTime > 0 {
        (*(*p.pm).ps).weaponTime = (*(*p.pm).ps).weaponTime.wrapping_sub(p.pml.msec);
    }

    // check for weapon change
    // can't change if weapon is firing, but can change
    // again if lowering or raising
    if (*(*p.pm).ps).weaponTime <= 0 || (*(*p.pm).ps).weaponstate != WEAPON_FIRING {
        if (*(*p.pm).ps).weapon != (*p.pm).cmd.weapon as c_int {
            PM_BeginWeaponChange((*p.pm).cmd.weapon as c_int, p);
        }
    }

    if (*(*p.pm).ps).weaponTime > 0 {
        return;
    }

    // change weapon if time
    if (*(*p.pm).ps).weaponstate == WEAPON_DROPPING {
        PM_FinishWeaponChange(p);
        return;
    }

    if (*(*p.pm).ps).weaponstate == WEAPON_RAISING {
        (*(*p.pm).ps).weaponstate = WEAPON_READY;
        if (*(*p.pm).ps).weapon == WP_GAUNTLET {
            PM_StartTorsoAnim(TORSO_STAND2, p);
        } else {
            PM_StartTorsoAnim(TORSO_STAND, p);
        }
        return;
    }

    // check for fire
    if ((*p.pm).cmd.buttons & BUTTON_ATTACK) == 0 {
        (*(*p.pm).ps).weaponTime = 0;
        (*(*p.pm).ps).weaponstate = WEAPON_READY;
        return;
    }

    // start the animation even if out of ammo
    if (*(*p.pm).ps).weapon == WP_GAUNTLET {
        // the guantlet only "fires" when it actually hits something
        if (*p.pm).gauntletHit == 0 {
            (*(*p.pm).ps).weaponTime = 0;
            (*(*p.pm).ps).weaponstate = WEAPON_READY;
            return;
        }
        PM_StartTorsoAnim(TORSO_ATTACK2, p);
    } else {
        PM_StartTorsoAnim(TORSO_ATTACK, p);
    }

    (*(*p.pm).ps).weaponstate = WEAPON_FIRING;

    // check for out of ammo
    if *pm_ammo(p) == 0 {
        PM_AddEvent(EV_NOAMMO, p);
        (*(*p.pm).ps).weaponTime = (*(*p.pm).ps).weaponTime.wrapping_add(500);
        return;
    }

    // take an ammo away if not infinite
    if *pm_ammo(p) != -1 {
        *pm_ammo(p) = (*pm_ammo(p)).wrapping_sub(1);
    }

    // fire weapon
    PM_AddEvent(EV_FIRE_WEAPON, p);

    addTime = match (*(*p.pm).ps).weapon {
        WP_LIGHTNING => 50,
        WP_SHOTGUN => 1000,
        WP_MACHINEGUN => 100,
        WP_GRENADE_LAUNCHER => 800,
        WP_ROCKET_LAUNCHER => 800,
        WP_PLASMAGUN => 100,
        WP_RAILGUN => 1500,
        WP_BFG => 200,
        WP_GRAPPLING_HOOK => 400,
        #[cfg(missionpack)]
        WP_NAILGUN => 1000,
        #[cfg(missionpack)]
        WP_PROX_LAUNCHER => 800,
        #[cfg(missionpack)]
        WP_CHAINGUN => 30,
        // default: and WP_GAUNTLET
        _ => 400,
    };

    #[cfg(missionpack)]
    {
        if bg_itemlist_giTag((*(*p.pm).ps).stats[STAT_PERSISTANT_POWERUP as usize]) == PW_SCOUT {
            addTime = c_dtoi(addTime as f64 / 1.5);
        } else if bg_itemlist_giTag((*(*p.pm).ps).stats[STAT_PERSISTANT_POWERUP as usize]) == PW_AMMOREGEN {
            addTime = c_dtoi(addTime as f64 / 1.3);
        } else if (*(*p.pm).ps).powerups[PW_HASTE as usize] != 0 {
            addTime = c_dtoi(addTime as f64 / 1.3);
        }
    }
    #[cfg(not(missionpack))]
    {
        if (*(*p.pm).ps).powerups[PW_HASTE as usize] != 0 {
            addTime = c_dtoi(addTime as f64 / 1.3);
        }
    }

    (*(*p.pm).ps).weaponTime = (*(*p.pm).ps).weaponTime.wrapping_add(addTime);
}

/*
================
PM_Animate
================
*/

unsafe fn PM_Animate(p: &mut Pm) {
    if ((*p.pm).cmd.buttons & BUTTON_GESTURE) != 0 {
        if (*(*p.pm).ps).torsoTimer == 0 {
            PM_StartTorsoAnim(TORSO_GESTURE, p);
            (*(*p.pm).ps).torsoTimer = TIMER_GESTURE;
            PM_AddEvent(EV_TAUNT, p);
        }
    } else {
        #[cfg(missionpack)]
        if ((*p.pm).cmd.buttons & BUTTON_GETFLAG) != 0 {
            if (*(*p.pm).ps).torsoTimer == 0 {
                PM_StartTorsoAnim(TORSO_GETFLAG, p);
                (*(*p.pm).ps).torsoTimer = 600; //TIMER_GESTURE;
            }
        } else if ((*p.pm).cmd.buttons & BUTTON_GUARDBASE) != 0 {
            if (*(*p.pm).ps).torsoTimer == 0 {
                PM_StartTorsoAnim(TORSO_GUARDBASE, p);
                (*(*p.pm).ps).torsoTimer = 600; //TIMER_GESTURE;
            }
        } else if ((*p.pm).cmd.buttons & BUTTON_PATROL) != 0 {
            if (*(*p.pm).ps).torsoTimer == 0 {
                PM_StartTorsoAnim(TORSO_PATROL, p);
                (*(*p.pm).ps).torsoTimer = 600; //TIMER_GESTURE;
            }
        } else if ((*p.pm).cmd.buttons & BUTTON_FOLLOWME) != 0 {
            if (*(*p.pm).ps).torsoTimer == 0 {
                PM_StartTorsoAnim(TORSO_FOLLOWME, p);
                (*(*p.pm).ps).torsoTimer = 600; //TIMER_GESTURE;
            }
        } else if ((*p.pm).cmd.buttons & BUTTON_AFFIRMATIVE) != 0 {
            if (*(*p.pm).ps).torsoTimer == 0 {
                PM_StartTorsoAnim(TORSO_AFFIRMATIVE, p);
                (*(*p.pm).ps).torsoTimer = 600; //TIMER_GESTURE;
            }
        } else if ((*p.pm).cmd.buttons & BUTTON_NEGATIVE) != 0 {
            if (*(*p.pm).ps).torsoTimer == 0 {
                PM_StartTorsoAnim(TORSO_NEGATIVE, p);
                (*(*p.pm).ps).torsoTimer = 600; //TIMER_GESTURE;
            }
        }
    }
}

/*
================
PM_DropTimers
================
*/
unsafe fn PM_DropTimers(p: &mut Pm) {
    // drop misc timing counter
    if (*(*p.pm).ps).pm_time != 0 {
        if p.pml.msec >= (*(*p.pm).ps).pm_time {
            (*(*p.pm).ps).pm_flags &= !PMF_ALL_TIMES;
            (*(*p.pm).ps).pm_time = 0;
        } else {
            (*(*p.pm).ps).pm_time = (*(*p.pm).ps).pm_time.wrapping_sub(p.pml.msec);
        }
    }

    // drop animation counter
    if (*(*p.pm).ps).legsTimer > 0 {
        (*(*p.pm).ps).legsTimer = (*(*p.pm).ps).legsTimer.wrapping_sub(p.pml.msec);
        if (*(*p.pm).ps).legsTimer < 0 {
            (*(*p.pm).ps).legsTimer = 0;
        }
    }

    if (*(*p.pm).ps).torsoTimer > 0 {
        (*(*p.pm).ps).torsoTimer = (*(*p.pm).ps).torsoTimer.wrapping_sub(p.pml.msec);
        if (*(*p.pm).ps).torsoTimer < 0 {
            (*(*p.pm).ps).torsoTimer = 0;
        }
    }
}

/*
================
PM_UpdateViewAngles

This can be used as another entry point when only the viewangles
are being updated isntead of a full move
================
*/
pub unsafe extern "C-unwind" fn PM_UpdateViewAngles(ps: *mut playerState_t, cmd: *const usercmd_t) {
    let mut temp: c_short;
    let mut i: usize;

    if (*ps).pm_type == PM_INTERMISSION || (*ps).pm_type == PM_SPINTERMISSION {
        return; // no view changes at all
    }

    if (*ps).pm_type != PM_SPECTATOR && (*ps).stats[STAT_HEALTH as usize] <= 0 {
        return; // no view changes at all
    }

    // circularly clamp the angles with deltas
    i = 0;
    while i < 3 {
        temp = (*cmd).angles[i].wrapping_add((*ps).delta_angles[i]) as c_short;
        if i == PITCH {
            // don't let the player look up or down more than 90 degrees
            if temp > 16000 {
                (*ps).delta_angles[i] = 16000i32.wrapping_sub((*cmd).angles[i]);
                temp = 16000;
            } else if temp < -16000 {
                (*ps).delta_angles[i] = (-16000i32).wrapping_sub((*cmd).angles[i]);
                temp = -16000;
            }
        }
        (*ps).viewangles[i] = SHORT2ANGLE(temp as c_int) as f32;
        i += 1;
    }
}

/*
================
PmoveSingle

================
*/
pub unsafe extern "C-unwind" fn PmoveSingle(pmove: *mut pmove_t) {
    let mut p = Pm { pm: &mut *pmove, pml: core::mem::zeroed() };
    pmove_single(&mut p);
}

unsafe fn pmove_single(p: &mut Pm) {
    // this counter lets us debug movement problems with a journal
    // by setting a conditional breakpoint fot the previous frame
    c_pmove.fetch_add(1, core::sync::atomic::Ordering::Relaxed);

    // clear results
    (*p.pm).numtouch = 0;
    (*p.pm).watertype = 0;
    (*p.pm).waterlevel = 0;

    if (*(*p.pm).ps).stats[STAT_HEALTH as usize] <= 0 {
        (*p.pm).tracemask &= !CONTENTS_BODY; // corpses can fly through bodies
    }

    // make sure walking button is clear if they are running, to avoid
    // proxy no-footsteps cheats
    if ((*p.pm).cmd.forwardmove as c_int).abs() > 64 || ((*p.pm).cmd.rightmove as c_int).abs() > 64 {
        (*p.pm).cmd.buttons &= !BUTTON_WALKING;
    }

    // set the talk balloon flag
    if ((*p.pm).cmd.buttons & BUTTON_TALK) != 0 {
        (*(*p.pm).ps).eFlags |= EF_TALK;
    } else {
        (*(*p.pm).ps).eFlags &= !EF_TALK;
    }

    // set the firing flag for continuous beam weapons
    if ((*(*p.pm).ps).pm_flags & PMF_RESPAWNED) == 0
        && (*(*p.pm).ps).pm_type != PM_INTERMISSION
        && ((*p.pm).cmd.buttons & BUTTON_ATTACK) != 0
        && *pm_ammo(p) != 0
    {
        (*(*p.pm).ps).eFlags |= EF_FIRING;
    } else {
        (*(*p.pm).ps).eFlags &= !EF_FIRING;
    }

    // clear the respawned flag if attack and use are cleared
    if (*(*p.pm).ps).stats[STAT_HEALTH as usize] > 0
        && ((*p.pm).cmd.buttons & (BUTTON_ATTACK | BUTTON_USE_HOLDABLE)) == 0
    {
        (*(*p.pm).ps).pm_flags &= !PMF_RESPAWNED;
    }

    // if talk button is down, dissallow all other input
    // this is to prevent any possible intercept proxy from
    // adding fake talk balloons
    if ((*p.pm).cmd.buttons & BUTTON_TALK) != 0 {
        // keep the talk button set tho for when the cmd.serverTime > 66 msec
        // and the same cmd is used multiple times in Pmove
        (*p.pm).cmd.buttons = BUTTON_TALK;
        (*p.pm).cmd.forwardmove = 0;
        (*p.pm).cmd.rightmove = 0;
        (*p.pm).cmd.upmove = 0;
    }

    // clear all pmove local vars
    p.pml = core::mem::zeroed();

    // determine the time
    p.pml.msec = (*p.pm).cmd.serverTime.wrapping_sub((*(*p.pm).ps).commandTime);
    if p.pml.msec < 1 {
        p.pml.msec = 1;
    } else if p.pml.msec > 200 {
        p.pml.msec = 200;
    }
    (*(*p.pm).ps).commandTime = (*p.pm).cmd.serverTime;

    // save old org in case we get stuck
    VectorCopy((*(*p.pm).ps).origin.as_ptr(), p.pml.previous_origin.as_mut_ptr());

    // save old velocity for crashlanding
    VectorCopy((*(*p.pm).ps).velocity.as_ptr(), p.pml.previous_velocity.as_mut_ptr());

    p.pml.frametime = (p.pml.msec as f64 * 0.001) as f32;

    // update the viewangles
    PM_UpdateViewAngles((*p.pm).ps, addr_of!((*p.pm).cmd));

    AngleVectors(
        (*(*p.pm).ps).viewangles.as_ptr(),
        p.pml.forward.as_mut_ptr(),
        p.pml.right.as_mut_ptr(),
        p.pml.up.as_mut_ptr(),
    );

    if (*p.pm).cmd.upmove < 10 {
        // not holding jump
        (*(*p.pm).ps).pm_flags &= !PMF_JUMP_HELD;
    }

    // decide if backpedaling animations should be used
    if (*p.pm).cmd.forwardmove < 0 {
        (*(*p.pm).ps).pm_flags |= PMF_BACKWARDS_RUN;
    } else if (*p.pm).cmd.forwardmove > 0 || ((*p.pm).cmd.forwardmove == 0 && (*p.pm).cmd.rightmove != 0) {
        (*(*p.pm).ps).pm_flags &= !PMF_BACKWARDS_RUN;
    }

    if (*(*p.pm).ps).pm_type >= PM_DEAD {
        (*p.pm).cmd.forwardmove = 0;
        (*p.pm).cmd.rightmove = 0;
        (*p.pm).cmd.upmove = 0;
    }

    if (*(*p.pm).ps).pm_type == PM_SPECTATOR {
        PM_CheckDuck(p);
        PM_FlyMove(p);
        PM_DropTimers(p);
        return;
    }

    if (*(*p.pm).ps).pm_type == PM_NOCLIP {
        PM_NoclipMove(p);
        PM_DropTimers(p);
        return;
    }

    if (*(*p.pm).ps).pm_type == PM_FREEZE {
        return; // no movement at all
    }

    if (*(*p.pm).ps).pm_type == PM_INTERMISSION || (*(*p.pm).ps).pm_type == PM_SPINTERMISSION {
        return; // no movement at all
    }

    // set watertype, and waterlevel
    PM_SetWaterLevel(p);
    p.pml.previous_waterlevel = (*p.pm).waterlevel;

    // set mins, maxs, and viewheight
    PM_CheckDuck(p);

    // set groundentity
    PM_GroundTrace(p);

    if (*(*p.pm).ps).pm_type == PM_DEAD {
        PM_DeadMove(p);
    }

    PM_DropTimers(p);

    // missionpack: invulnerability before everything else
    #[cfg(missionpack)]
    let invulnerable = (*(*p.pm).ps).powerups[PW_INVULNERABILITY as usize] != 0;
    #[cfg(not(missionpack))]
    let invulnerable = false;
    if invulnerable {
        #[cfg(missionpack)]
        PM_InvulnerabilityMove(p);
    } else if (*(*p.pm).ps).powerups[PW_FLIGHT as usize] != 0 {
        // flight powerup doesn't allow jump and has different friction
        PM_FlyMove(p);
    } else if ((*(*p.pm).ps).pm_flags & PMF_GRAPPLE_PULL) != 0 {
        PM_GrappleMove(p);
        // We can wiggle a bit
        PM_AirMove(p);
    } else if ((*(*p.pm).ps).pm_flags & PMF_TIME_WATERJUMP) != 0 {
        PM_WaterJumpMove(p);
    } else if (*p.pm).waterlevel > 1 {
        // swimming
        PM_WaterMove(p);
    } else if p.pml.walking != 0 {
        // walking on ground
        PM_WalkMove(p);
    } else {
        // airborne
        PM_AirMove(p);
    }

    PM_Animate(p);

    // set groundentity, watertype, and waterlevel
    PM_GroundTrace(p);
    PM_SetWaterLevel(p);

    // weapons
    PM_Weapon(p);

    // torso animation
    PM_TorsoAnimation(p);

    // footstep events / legs animations
    PM_Footsteps(p);

    // entering / leaving water splashes
    PM_WaterEvents(p);

    // snap some parts of playerstate to save network bandwidth
    trap_SnapVector((*(*p.pm).ps).velocity.as_mut_ptr());
}

/*
================
Pmove

Can be called by either the server or the client
================
*/
pub unsafe extern "C-unwind" fn Pmove(pmove: *mut pmove_t) {
    let finalTime: c_int;

    finalTime = (*pmove).cmd.serverTime;

    if finalTime < (*(*pmove).ps).commandTime {
        return; // should not happen
    }

    if finalTime > (*(*pmove).ps).commandTime.wrapping_add(1000) {
        (*(*pmove).ps).commandTime = finalTime.wrapping_sub(1000);
    }

    (*(*pmove).ps).pmove_framecount =
        ((*(*pmove).ps).pmove_framecount.wrapping_add(1)) & ((1 << PS_PMOVEFRAMECOUNTBITS) - 1);

    // chop the move up if it is too long, to prevent framerate
    // dependent behavior
    while (*(*pmove).ps).commandTime != finalTime {
        let mut msec: c_int;

        msec = finalTime.wrapping_sub((*(*pmove).ps).commandTime);

        if (*pmove).pmove_fixed != 0 {
            if msec > (*pmove).pmove_msec {
                msec = (*pmove).pmove_msec;
            }
        } else {
            if msec > 66 {
                msec = 66;
            }
        }
        (*pmove).cmd.serverTime = (*(*pmove).ps).commandTime.wrapping_add(msec);
        PmoveSingle(pmove);

        if ((*(*pmove).ps).pm_flags & PMF_JUMP_HELD) != 0 {
            (*pmove).cmd.upmove = 20;
        }
    }

    //PM_CheckStuck();
}
