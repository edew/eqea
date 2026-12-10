//! be_aas_move.c: the AAS movement settings (libvars "phys_*", "rs_*") and
//! client movement prediction: friction, acceleration, stepping, falling
//! and the stop events the reachability code and the bots ask for.
//!
//! Found in the C, and what the port does instead:
//! - `AAS_AgainstLadder` takes `abs()` (of int) of a float distance: the
//!   distance is truncated to int first. The port does the same (x86's
//!   conversion: NaN and out of range give INT_MIN, whose abs stays
//!   negative).
//! - `AAS_PredictClientMovement` passes its uninitialised `mins`/`maxs` on
//!   (they are only read for SE_HITBOUNDINGBOX, which it never asks for);
//!   the port passes zeroes.
//! - VectorMA with a scale that reads the vector being written
//!   (`VectorMA(v, -DotProduct(v, n), n, v)`) re-evaluates the scale for
//!   each component, after the earlier components changed; the port does
//!   the same.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::c_int;

use crate::l_libvar::LibVarValue;
use crate::shared::*;
use q3shared::c_ftoi;

// defined in other botlib files
use crate::be_aas_bspq3::{AAS_PointContents, AAS_Trace};
use crate::be_aas_debug::AAS_DebugLine;
use crate::be_aas_main::AasWorld;
use crate::be_aas_sample::{
    aas_point_area_num, aas_trace_areas, aas_trace_client_b_box, AAS_PlaneFromNum, AAS_PointInsideFace,
    AAS_PointPresenceType, AAS_PresenceTypeBoundingBox,
};

// surfaceflags.h
const CONTENTS_SOLID: c_int = 1;
const CONTENTS_LAVA: c_int = 8;
const CONTENTS_SLIME: c_int = 16;
const CONTENTS_WATER: c_int = 32;
// q_shared.h
const PITCH: usize = 0;
const YAW: usize = 1;
const ROLL: usize = 2;

pub(crate) unsafe fn AAS_DropToFloor(origin: *mut f32, mins: *mut f32, maxs: *mut f32) -> c_int {
    let mut end: vec3_t = [0.0; 3];

    VectorCopy(origin, end.as_mut_ptr());
    end[2] -= 100.0;
    let trace = AAS_Trace(origin, mins, maxs, end.as_mut_ptr(), 0, CONTENTS_SOLID);
    if trace.startsolid != 0 {
        return qfalse;
    }
    VectorCopy(trace.endpos.as_ptr(), origin);
    qtrue
}

pub(crate) unsafe fn AAS_InitSettings(aasworld: &mut AasWorld) {
    let s = &mut *std::ptr::addr_of_mut!(aasworld.aassettings);
    s.phys_gravitydirection[0] = 0.0;
    s.phys_gravitydirection[1] = 0.0;
    s.phys_gravitydirection[2] = -1.0;
    s.phys_friction = LibVarValue(cs!("phys_friction"), cs!("6"));
    s.phys_stopspeed = LibVarValue(cs!("phys_stopspeed"), cs!("100"));
    s.phys_gravity = LibVarValue(cs!("phys_gravity"), cs!("800"));
    s.phys_waterfriction = LibVarValue(cs!("phys_waterfriction"), cs!("1"));
    s.phys_watergravity = LibVarValue(cs!("phys_watergravity"), cs!("400"));
    s.phys_maxvelocity = LibVarValue(cs!("phys_maxvelocity"), cs!("320"));
    s.phys_maxwalkvelocity = LibVarValue(cs!("phys_maxwalkvelocity"), cs!("320"));
    s.phys_maxcrouchvelocity = LibVarValue(cs!("phys_maxcrouchvelocity"), cs!("100"));
    s.phys_maxswimvelocity = LibVarValue(cs!("phys_maxswimvelocity"), cs!("150"));
    s.phys_walkaccelerate = LibVarValue(cs!("phys_walkaccelerate"), cs!("10"));
    s.phys_airaccelerate = LibVarValue(cs!("phys_airaccelerate"), cs!("1"));
    s.phys_swimaccelerate = LibVarValue(cs!("phys_swimaccelerate"), cs!("4"));
    s.phys_maxstep = LibVarValue(cs!("phys_maxstep"), cs!("19"));
    s.phys_maxsteepness = LibVarValue(cs!("phys_maxsteepness"), cs!("0.7"));
    s.phys_maxwaterjump = LibVarValue(cs!("phys_maxwaterjump"), cs!("18"));
    s.phys_maxbarrier = LibVarValue(cs!("phys_maxbarrier"), cs!("33"));
    s.phys_jumpvel = LibVarValue(cs!("phys_jumpvel"), cs!("270"));
    s.phys_falldelta5 = LibVarValue(cs!("phys_falldelta5"), cs!("40"));
    s.phys_falldelta10 = LibVarValue(cs!("phys_falldelta10"), cs!("60"));
    s.rs_waterjump = LibVarValue(cs!("rs_waterjump"), cs!("400"));
    s.rs_teleport = LibVarValue(cs!("rs_teleport"), cs!("50"));
    s.rs_barrierjump = LibVarValue(cs!("rs_barrierjump"), cs!("100"));
    s.rs_startcrouch = LibVarValue(cs!("rs_startcrouch"), cs!("300"));
    s.rs_startgrapple = LibVarValue(cs!("rs_startgrapple"), cs!("500"));
    s.rs_startwalkoffledge = LibVarValue(cs!("rs_startwalkoffledge"), cs!("70"));
    s.rs_startjump = LibVarValue(cs!("rs_startjump"), cs!("300"));
    s.rs_rocketjump = LibVarValue(cs!("rs_rocketjump"), cs!("500"));
    s.rs_bfgjump = LibVarValue(cs!("rs_bfgjump"), cs!("500"));
    s.rs_jumppad = LibVarValue(cs!("rs_jumppad"), cs!("250"));
    s.rs_aircontrolledjumppad = LibVarValue(cs!("rs_aircontrolledjumppad"), cs!("300"));
    s.rs_funcbob = LibVarValue(cs!("rs_funcbob"), cs!("300"));
    s.rs_startelevator = LibVarValue(cs!("rs_startelevator"), cs!("50"));
    s.rs_falldamage5 = LibVarValue(cs!("rs_falldamage5"), cs!("300"));
    s.rs_falldamage10 = LibVarValue(cs!("rs_falldamage10"), cs!("500"));
    s.rs_maxfallheight = LibVarValue(cs!("rs_maxfallheight"), cs!("0"));
    s.rs_maxjumpfallheight = LibVarValue(cs!("rs_maxjumpfallheight"), cs!("450"));
}

/// returns qtrue if the bot is against a ladder
pub(crate) unsafe fn aas_against_ladder(origin: *mut f32, aasworld: &mut AasWorld) -> c_int {
    let mut org: vec3_t = [0.0; 3];

    VectorCopy(origin, org.as_mut_ptr());
    let mut areanum = aas_point_area_num(org.as_mut_ptr(), aasworld);
    if areanum == 0 {
        org[0] += 1.0;
        areanum = aas_point_area_num(org.as_mut_ptr(), aasworld);
        if areanum == 0 {
            org[1] += 1.0;
            areanum = aas_point_area_num(org.as_mut_ptr(), aasworld);
            if areanum == 0 {
                org[0] -= 2.0;
                areanum = aas_point_area_num(org.as_mut_ptr(), aasworld);
                if areanum == 0 {
                    org[1] -= 2.0;
                    areanum = aas_point_area_num(org.as_mut_ptr(), aasworld);
                }
            }
        }
    }
    //if in solid... wrrr shouldn't happen
    if areanum == 0 {
        return qfalse;
    }
    let settings = aasworld.areasettings.as_mut_ptr().offset(areanum as isize);
    //if not in a ladder area
    if (*settings).areaflags & AREA_LADDER == 0 {
        return qfalse;
    }
    //if a crouch only area
    if (*settings).presencetype & PRESENCE_NORMAL == 0 {
        return qfalse;
    }
    //
    let area = aasworld.areas.as_mut_ptr().offset(areanum as isize);
    for i in 0..(*area).numfaces.max(0) {
        let facenum = *aasworld.faceindex.as_mut_ptr().offset((*area).firstface.wrapping_add(i) as isize);
        let side = (facenum < 0) as c_int;
        let face = aasworld.faces.as_mut_ptr().offset(facenum.wrapping_abs() as isize);
        //if the face isn't a ladder face
        if (*face).faceflags & FACE_LADDER == 0 {
            continue;
        }
        //get the plane the face is in
        let plane = aasworld.planes.as_mut_ptr().offset(((*face).planenum ^ side) as isize);
        //if the origin is pretty close to the plane (abs of an int)
        if c_ftoi(DotProduct((*plane).normal.as_ptr(), origin) - (*plane).dist).wrapping_abs() < 3
            && AAS_PointInsideFace(facenum.wrapping_abs(), origin, 0.1f32, aasworld) != 0
        {
            return qtrue;
        }
    }
    qfalse
}

/// `aas_against_ladder` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_AgainstLadder(origin: *mut f32) -> c_int {
    aas_against_ladder(origin, crate::be_aas_main::AASWORLD.get())
}

/// returns qtrue if the bot is on the ground
pub(crate) unsafe fn aas_on_ground(
    origin: *mut f32,
    presencetype: c_int,
    passent: c_int,
    aasworld: &mut AasWorld,
) -> c_int {
    let mut end: vec3_t = [0.0; 3];
    let up: vec3_t = [0.0, 0.0, 1.0];

    VectorCopy(origin, end.as_mut_ptr());
    end[2] -= 10.0;

    let trace = aas_trace_client_b_box(origin, end.as_mut_ptr(), presencetype, passent, aasworld);

    //if in solid
    if trace.startsolid != 0 {
        return qfalse;
    }
    //if nothing hit at all
    if trace.fraction as f64 >= 1.0 {
        return qfalse;
    }
    //if too far from the hit plane
    if *origin.add(2) - trace.endpos[2] > 10.0 {
        return qfalse;
    }
    //check if the plane isn't too steep
    let plane = AAS_PlaneFromNum(trace.planenum, aasworld);
    if DotProduct((*plane).normal.as_ptr(), up.as_ptr()) < aasworld.aassettings.phys_maxsteepness {
        return qfalse;
    }
    //the bot is on the ground
    qtrue
}

/// `aas_on_ground` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_OnGround(origin: *mut f32, presencetype: c_int, passent: c_int) -> c_int {
    aas_on_ground(origin, presencetype, passent, crate::be_aas_main::AASWORLD.get())
}

/// returns qtrue if a bot at the given position is swimming
pub(crate) unsafe fn AAS_Swimming(origin: *mut f32) -> c_int {
    let mut testorg: vec3_t = [0.0; 3];

    VectorCopy(origin, testorg.as_mut_ptr());
    testorg[2] -= 2.0;
    if AAS_PointContents(testorg.as_mut_ptr()) & (CONTENTS_LAVA | CONTENTS_SLIME | CONTENTS_WATER) != 0 {
        return qtrue;
    }
    qfalse
}

pub(crate) unsafe fn aas_jump_reach_run_start(
    reach: *mut aas_reachability_t,
    runstart: *mut f32,
    aasworld: &mut AasWorld,
) {
    let mut hordir: vec3_t = [0.0; 3];
    let mut start: vec3_t = [0.0; 3];
    let mut cmdmove: vec3_t = [0.0; 3];
    let mut move_: aas_clientmove_t = std::mem::zeroed();

    //
    hordir[0] = (*reach).start[0] - (*reach).end[0];
    hordir[1] = (*reach).start[1] - (*reach).end[1];
    hordir[2] = 0.0;
    VectorNormalize(hordir.as_mut_ptr());
    //start point
    VectorCopy((*reach).start.as_ptr(), start.as_mut_ptr());
    start[2] += 1.0;
    //get command movement
    VectorScale(hordir.as_ptr(), 400.0, cmdmove.as_mut_ptr());
    //
    aas_predict_client_movement(
        &mut move_,
        -1,
        start.as_mut_ptr(),
        PRESENCE_NORMAL,
        qtrue,
        addr_of_mut!(vec3_origin) as *mut f32,
        cmdmove.as_mut_ptr(),
        1,
        2,
        0.1f32,
        SE_ENTERWATER | SE_ENTERSLIME | SE_ENTERLAVA | SE_HITGROUNDDAMAGE | SE_GAP,
        0,
        qfalse,
        aasworld,
    );
    VectorCopy(move_.endpos.as_ptr(), runstart);
    //don't enter slime or lava and don't fall from too high
    if move_.stopevent & (SE_ENTERSLIME | SE_ENTERLAVA | SE_HITGROUNDDAMAGE) != 0 {
        VectorCopy(start.as_ptr(), runstart);
    }
}

/// `aas_jump_reach_run_start` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_JumpReachRunStart(reach: *mut aas_reachability_t, runstart: *mut f32) {
    aas_jump_reach_run_start(reach, runstart, crate::be_aas_main::AASWORLD.get())
}

/// returns the Z velocity when rocket jumping at the origin
pub(crate) unsafe fn AAS_WeaponJumpZVelocity(origin: *mut f32, radiusdamage: f32, aasworld: &mut AasWorld) -> f32 {
    let mut kvel: vec3_t = [0.0; 3];
    let mut v: vec3_t = [0.0; 3];
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut forward: vec3_t = [0.0; 3];
    let mut right: vec3_t = [0.0; 3];
    let mut viewangles: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let rocketoffset: vec3_t = [8.0, 8.0, -8.0];
    let botmins: vec3_t = [-16.0, -16.0, -24.0];
    let botmaxs: vec3_t = [16.0, 16.0, 32.0];

    //look down (90 degrees)
    viewangles[PITCH] = 90.0;
    viewangles[YAW] = 0.0;
    viewangles[ROLL] = 0.0;
    //get the start point shooting from
    VectorCopy(origin, start.as_mut_ptr());
    start[2] += 8.0; //view offset Z
    AngleVectors(viewangles.as_ptr(), forward.as_mut_ptr(), right.as_mut_ptr(), null_mut());
    start[0] += forward[0] * rocketoffset[0] + right[0] * rocketoffset[1];
    start[1] += forward[1] * rocketoffset[0] + right[1] * rocketoffset[1];
    start[2] += forward[2] * rocketoffset[0] + right[2] * rocketoffset[1] + rocketoffset[2];
    //end point of the trace
    VectorMA(start.as_ptr(), 500.0, forward.as_ptr(), end.as_mut_ptr());
    //trace a line to get the impact point
    let bsptrace = AAS_Trace(start.as_mut_ptr(), null_mut(), null_mut(), end.as_mut_ptr(), 1, CONTENTS_SOLID);
    //calculate the damage the bot will get from the rocket impact
    VectorAdd(botmins.as_ptr(), botmaxs.as_ptr(), v.as_mut_ptr());
    VectorMA_d(origin, 0.5, v.as_ptr(), v.as_mut_ptr());
    VectorSubtract(bsptrace.endpos.as_ptr(), v.as_ptr(), v.as_mut_ptr());
    //
    let mut points: f32 = (radiusdamage as f64 - 0.5 * VectorLength(v.as_ptr()) as f64) as f32;
    if points < 0.0 {
        points = 0.0;
    }
    //the owner of the rocket gets half the damage
    points = (points as f64 * 0.5) as f32;
    //mass of the bot (p_client.c: PutClientInServer)
    let mass: f32 = 200.0;
    //knockback is the same as the damage points
    let knockback: f32 = points;
    //direction of the damage (from trace.endpos to bot origin)
    VectorSubtract(origin, bsptrace.endpos.as_ptr(), dir.as_mut_ptr());
    VectorNormalize(dir.as_mut_ptr());
    //damage velocity
    VectorScale_d(dir.as_ptr(), 1600.0 * knockback as f64 / mass as f64, kvel.as_mut_ptr()); //the rocket jump hack...
                                                                                             //rocket impact velocity + jump velocity
    kvel[2] + aasworld.aassettings.phys_jumpvel
}

pub(crate) unsafe fn AAS_RocketJumpZVelocity(origin: *mut f32, aasworld: &mut AasWorld) -> f32 {
    //rocket radius damage is 120 (p_weapon.c: Weapon_RocketLauncher_Fire)
    AAS_WeaponJumpZVelocity(origin, 120.0, aasworld)
}

pub(crate) unsafe fn AAS_BFGJumpZVelocity(origin: *mut f32, aasworld: &mut AasWorld) -> f32 {
    //bfg radius damage is 1000 (p_weapon.c: weapon_bfg_fire)
    AAS_WeaponJumpZVelocity(origin, 120.0, aasworld)
}

/// applies ground friction to the given velocity
pub(crate) unsafe fn AAS_Accelerate(velocity: *mut f32, frametime: f32, wishdir: *mut f32, wishspeed: f32, accel: f32) {
    // q2 style
    let currentspeed = DotProduct(velocity, wishdir);
    let addspeed = wishspeed - currentspeed;
    if addspeed <= 0.0 {
        return;
    }
    let mut accelspeed = accel * frametime * wishspeed;
    if accelspeed > addspeed {
        accelspeed = addspeed;
    }

    for i in 0..3 {
        *velocity.add(i) += accelspeed * *wishdir.add(i);
    }
}

/// applies ground friction to the given velocity
pub(crate) unsafe fn AAS_ApplyFriction(vel: *mut f32, friction: f32, stopspeed: f32, frametime: f32) {
    //horizontal speed
    let speed: f32 = ((*vel * *vel + *vel.add(1) * *vel.add(1)) as f64).sqrt() as f32;
    if speed != 0.0 {
        let control = if speed < stopspeed { stopspeed } else { speed };
        let mut newspeed = speed - frametime * control * friction;
        if newspeed < 0.0 {
            newspeed = 0.0;
        }
        newspeed /= speed;
        *vel *= newspeed;
        *vel.add(1) *= newspeed;
    }
}

// mid[i] = planedist: a store the C never reads, kept
#[allow(unused_assignments)]
pub(crate) unsafe fn AAS_ClipToBBox(
    trace: *mut aas_trace_t,
    start: *mut f32,
    end: *mut f32,
    presencetype: c_int,
    mins: *mut f32,
    maxs: *mut f32,
) -> c_int {
    let mut frac: f32;
    let mut planedist: f32;
    let mut bboxmins: vec3_t = [0.0; 3];
    let mut bboxmaxs: vec3_t = [0.0; 3];
    let mut absmins: vec3_t = [0.0; 3];
    let mut absmaxs: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut mid: vec3_t = [0.0; 3];

    AAS_PresenceTypeBoundingBox(presencetype, bboxmins.as_mut_ptr(), bboxmaxs.as_mut_ptr());
    VectorSubtract(mins, bboxmaxs.as_ptr(), absmins.as_mut_ptr());
    VectorSubtract(maxs, bboxmins.as_ptr(), absmaxs.as_mut_ptr());
    //
    VectorCopy(end, (*trace).endpos.as_mut_ptr());
    (*trace).fraction = 1.0;
    for i in 0..3 {
        if *start.add(i) < absmins[i] && *end.add(i) < absmins[i] {
            return qfalse;
        }
        if *start.add(i) > absmaxs[i] && *end.add(i) > absmaxs[i] {
            return qfalse;
        }
    }
    //check bounding box collision
    VectorSubtract(end, start, dir.as_mut_ptr());
    frac = 1.0;
    let mut i = 0usize;
    while i < 3 {
        //get plane to test collision with for the current axis direction
        if dir[i] > 0.0 {
            planedist = absmins[i];
        } else {
            planedist = absmaxs[i];
        }
        //calculate collision fraction
        let front = *start.add(i) - planedist;
        let back = *end.add(i) - planedist;
        frac = front / (front - back);
        //check if between bounding planes of next axis
        let mut side = i + 1;
        if side > 2 {
            side = 0;
        }
        mid[side] = *start.add(side) + dir[side] * frac;
        if mid[side] > absmins[side] && mid[side] < absmaxs[side] {
            //check if between bounding planes of next axis
            side += 1;
            if side > 2 {
                side = 0;
            }
            mid[side] = *start.add(side) + dir[side] * frac;
            if mid[side] > absmins[side] && mid[side] < absmaxs[side] {
                mid[i] = planedist;
                break;
            }
        }
        i += 1;
    }
    //if there was a collision
    if i != 3 {
        (*trace).startsolid = qfalse as qboolean;
        (*trace).fraction = frac;
        (*trace).ent = 0;
        (*trace).planenum = 0;
        (*trace).area = 0;
        (*trace).lastarea = 0;
        //trace endpos
        for j in 0..3 {
            (*trace).endpos[j] = *start.add(j) + dir[j] * frac;
        }
        return qtrue;
    }
    qfalse
}

/// The stop of a prediction: the fields every stop event sets.
#[allow(clippy::too_many_arguments)]
unsafe fn stop_move(
    move_: *mut aas_clientmove_t,
    endpos: *const f32,
    endarea: c_int,
    frame_test_vel: *const f32,
    frametime: f32,
    stopevent: c_int,
    presencetype: c_int,
    n: c_int,
) {
    VectorCopy(endpos, (*move_).endpos.as_mut_ptr());
    (*move_).endarea = endarea;
    VectorScale(frame_test_vel, 1.0 / frametime, (*move_).velocity.as_mut_ptr());
    (*move_).stopevent = stopevent;
    (*move_).presencetype = presencetype;
    (*move_).endcontents = 0;
    (*move_).time = n as f32 * frametime;
    (*move_).frames = n;
}

/// predicts the movement
/// assumes regular bounding box sizes
/// NOTE: out of water jumping is not included
/// NOTE: grappling hook is not included
pub(crate) unsafe fn AAS_ClientMovementPrediction(
    move_: *mut aas_clientmove_t,
    entnum: c_int,
    origin: *mut f32,
    mut presencetype: c_int,
    mut onground: c_int,
    velocity: *mut f32,
    cmdmove: *mut f32,
    cmdframes: c_int,
    maxframes: c_int,
    mut frametime: f32,
    stopevent: c_int,
    stopareanum: c_int,
    mins: *mut f32,
    maxs: *mut f32,
    visualize: c_int,
    aasworld: &mut AasWorld,
) -> c_int {
    let mut gravity: f32;
    let mut delta: f32;
    let mut maxvel: f32;
    let mut wishspeed: f32;
    let mut accelerate: f32;
    let mut crouch: c_int;
    let mut event: c_int;
    let mut jump_frame: c_int;
    let mut step: c_int;
    let mut j: c_int;
    let mut areas: [c_int; 20] = [0; 20];
    let mut numareas: c_int;
    let mut points: [vec3_t; 20] = [[0.0; 3]; 20];
    let mut org: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut feet: vec3_t = [0.0; 3];
    let mut start: vec3_t = [0.0; 3];
    let mut stepend: vec3_t = [0.0; 3];
    let mut lastorg: vec3_t = [0.0; 3];
    let mut wishdir: vec3_t = [0.0; 3];
    let mut frame_test_vel: vec3_t = [0.0; 3];
    let mut old_frame_test_vel: vec3_t = [0.0; 3];
    let mut left_test_vel: vec3_t = [0.0; 3];
    let up: vec3_t = [0.0, 0.0, 1.0];
    let mut trace: aas_trace_t;
    let mut steptrace: aas_trace_t;

    if frametime <= 0.0 {
        frametime = 0.1f32;
    }
    //
    let phys_friction = aasworld.aassettings.phys_friction;
    let phys_stopspeed = aasworld.aassettings.phys_stopspeed;
    let phys_gravity = aasworld.aassettings.phys_gravity;
    let phys_waterfriction = aasworld.aassettings.phys_waterfriction;
    let phys_watergravity = aasworld.aassettings.phys_watergravity;
    let phys_maxwalkvelocity = aasworld.aassettings.phys_maxwalkvelocity; // * frametime;
    let phys_maxcrouchvelocity = aasworld.aassettings.phys_maxcrouchvelocity; // * frametime;
    let phys_maxswimvelocity = aasworld.aassettings.phys_maxswimvelocity; // * frametime;
    let phys_walkaccelerate = aasworld.aassettings.phys_walkaccelerate;
    let phys_airaccelerate = aasworld.aassettings.phys_airaccelerate;
    let phys_swimaccelerate = aasworld.aassettings.phys_swimaccelerate;
    let phys_maxstep = aasworld.aassettings.phys_maxstep;
    let phys_maxsteepness = aasworld.aassettings.phys_maxsteepness;
    let phys_jumpvel = aasworld.aassettings.phys_jumpvel * frametime;
    //
    memzero(move_);
    // (the C clears trace here; every path assigns it before reading)
    //start at the current origin
    VectorCopy(origin, org.as_mut_ptr());
    org[2] = (org[2] as f64 + 0.25) as f32;
    //velocity to test for the first frame
    VectorScale(velocity, frametime, frame_test_vel.as_mut_ptr());
    //
    jump_frame = -1;
    //predict a maximum of 'maxframes' ahead
    let mut n: c_int = 0;
    while n < maxframes {
        let swimming = AAS_Swimming(org.as_mut_ptr());
        //get gravity depending on swimming or not
        gravity = if swimming != 0 { phys_watergravity } else { phys_gravity };
        //apply gravity at the START of the frame
        frame_test_vel[2] = (frame_test_vel[2] as f64 - (gravity as f64 * 0.1 * frametime as f64)) as f32;
        //if on the ground or swimming
        if onground != 0 || swimming != 0 {
            let friction = if swimming != 0 { phys_friction } else { phys_waterfriction };
            //apply friction
            VectorScale(frame_test_vel.as_ptr(), 1.0 / frametime, frame_test_vel.as_mut_ptr());
            AAS_ApplyFriction(frame_test_vel.as_mut_ptr(), friction, phys_stopspeed, frametime);
            VectorScale(frame_test_vel.as_ptr(), frametime, frame_test_vel.as_mut_ptr());
        }
        crouch = qfalse;
        //apply command movement
        if n < cmdframes {
            maxvel = phys_maxwalkvelocity;
            accelerate = phys_airaccelerate;
            VectorCopy(cmdmove, wishdir.as_mut_ptr());
            if onground != 0 {
                if *cmdmove.add(2) < -300.0 {
                    crouch = qtrue;
                    maxvel = phys_maxcrouchvelocity;
                }
                //if not swimming and upmove is positive then jump
                if swimming == 0 && *cmdmove.add(2) > 1.0 {
                    //jump velocity minus the gravity for one frame + 5 for safety
                    frame_test_vel[2] = (phys_jumpvel as f64 - (gravity as f64 * 0.1 * frametime as f64) + 5.0) as f32;
                    jump_frame = n;
                    //jumping so air accelerate
                    accelerate = phys_airaccelerate;
                } else {
                    accelerate = phys_walkaccelerate;
                }
            }
            if swimming != 0 {
                maxvel = phys_maxswimvelocity;
                accelerate = phys_swimaccelerate;
            } else {
                wishdir[2] = 0.0;
            }
            //
            wishspeed = VectorNormalize(wishdir.as_mut_ptr());
            if wishspeed > maxvel {
                wishspeed = maxvel;
            }
            VectorScale(frame_test_vel.as_ptr(), 1.0 / frametime, frame_test_vel.as_mut_ptr());
            AAS_Accelerate(frame_test_vel.as_mut_ptr(), frametime, wishdir.as_mut_ptr(), wishspeed, accelerate);
            VectorScale(frame_test_vel.as_ptr(), frametime, frame_test_vel.as_mut_ptr());
        }
        if crouch != 0 {
            presencetype = PRESENCE_CROUCH;
        } else if presencetype == PRESENCE_CROUCH
            && AAS_PointPresenceType(org.as_mut_ptr(), aasworld) & PRESENCE_NORMAL != 0
        {
            presencetype = PRESENCE_NORMAL;
        }
        //save the current origin
        VectorCopy(org.as_ptr(), lastorg.as_mut_ptr());
        //move linear during one frame
        VectorCopy(frame_test_vel.as_ptr(), left_test_vel.as_mut_ptr());
        j = 0;
        loop {
            VectorAdd(org.as_ptr(), left_test_vel.as_ptr(), end.as_mut_ptr());
            //trace a bounding box
            trace = aas_trace_client_b_box(org.as_mut_ptr(), end.as_mut_ptr(), presencetype, entnum, aasworld);
            //
            if visualize != 0 {
                if trace.startsolid != 0 {
                    bprint!(PRT_MESSAGE, "PredictMovement: start solid\n");
                }
                AAS_DebugLine(org.as_mut_ptr(), trace.endpos.as_mut_ptr(), LINECOLOR_RED, aasworld);
            }
            //
            if stopevent & (SE_ENTERAREA | SE_TOUCHJUMPPAD | SE_TOUCHTELEPORTER | SE_TOUCHCLUSTERPORTAL) != 0 {
                numareas = aas_trace_areas(
                    org.as_mut_ptr(),
                    trace.endpos.as_mut_ptr(),
                    areas.as_mut_ptr(),
                    points.as_mut_ptr(),
                    20,
                    aasworld,
                );
                for i in 0..numareas.max(0) as usize {
                    if stopevent & SE_ENTERAREA != 0 && areas[i] == stopareanum {
                        stop_move(
                            move_,
                            points[i].as_ptr(),
                            areas[i],
                            frame_test_vel.as_ptr(),
                            frametime,
                            SE_ENTERAREA,
                            presencetype,
                            n,
                        );
                        (*move_).trace = trace;
                        return qtrue;
                    }
                    let contents = (*aasworld.areasettings.as_mut_ptr().offset(areas[i] as isize)).contents;
                    //NOTE: if not the first frame
                    if (stopevent & SE_TOUCHJUMPPAD) != 0 && n != 0 && contents & AREACONTENTS_JUMPPAD != 0 {
                        stop_move(
                            move_,
                            points[i].as_ptr(),
                            areas[i],
                            frame_test_vel.as_ptr(),
                            frametime,
                            SE_TOUCHJUMPPAD,
                            presencetype,
                            n,
                        );
                        (*move_).trace = trace;
                        return qtrue;
                    }
                    if stopevent & SE_TOUCHTELEPORTER != 0 && contents & AREACONTENTS_TELEPORTER != 0 {
                        stop_move(
                            move_,
                            points[i].as_ptr(),
                            areas[i],
                            frame_test_vel.as_ptr(),
                            frametime,
                            SE_TOUCHTELEPORTER,
                            presencetype,
                            n,
                        );
                        (*move_).trace = trace;
                        return qtrue;
                    }
                    if stopevent & SE_TOUCHCLUSTERPORTAL != 0 && contents & AREACONTENTS_CLUSTERPORTAL != 0 {
                        stop_move(
                            move_,
                            points[i].as_ptr(),
                            areas[i],
                            frame_test_vel.as_ptr(),
                            frametime,
                            SE_TOUCHCLUSTERPORTAL,
                            presencetype,
                            n,
                        );
                        (*move_).trace = trace;
                        return qtrue;
                    }
                }
            }
            //
            if stopevent & SE_HITBOUNDINGBOX != 0
                && AAS_ClipToBBox(&mut trace, org.as_mut_ptr(), trace.endpos.as_mut_ptr(), presencetype, mins, maxs)
                    != 0
            {
                VectorCopy(trace.endpos.as_ptr(), (*move_).endpos.as_mut_ptr());
                let endarea = aas_point_area_num((*move_).endpos.as_mut_ptr(), aasworld);
                stop_move(
                    move_,
                    trace.endpos.as_ptr(),
                    endarea,
                    frame_test_vel.as_ptr(),
                    frametime,
                    SE_HITBOUNDINGBOX,
                    presencetype,
                    n,
                );
                (*move_).trace = trace;
                return qtrue;
            }
            //move the entity to the trace end point
            VectorCopy(trace.endpos.as_ptr(), org.as_mut_ptr());
            //if there was a collision
            if (trace.fraction as f64) < 1.0 {
                //get the plane the bounding box collided with
                let plane = AAS_PlaneFromNum(trace.planenum, aasworld);
                //
                if stopevent & SE_HITGROUNDAREA != 0
                    && DotProduct((*plane).normal.as_ptr(), up.as_ptr()) > phys_maxsteepness
                {
                    VectorCopy(org.as_ptr(), start.as_mut_ptr());
                    start[2] = (start[2] as f64 + 0.5) as f32;
                    if aas_point_area_num(start.as_mut_ptr(), aasworld) == stopareanum {
                        stop_move(
                            move_,
                            start.as_ptr(),
                            stopareanum,
                            frame_test_vel.as_ptr(),
                            frametime,
                            SE_HITGROUNDAREA,
                            presencetype,
                            n,
                        );
                        (*move_).trace = trace;
                        return qtrue;
                    }
                }
                //assume there's no step
                step = qfalse;
                //if it is a vertical plane and the bot didn't jump recently
                if (*plane).normal[2] == 0.0 && (jump_frame < 0 || n.wrapping_sub(jump_frame) > 2) {
                    //check for a step
                    VectorMA_d(org.as_ptr(), -0.25, (*plane).normal.as_ptr(), start.as_mut_ptr());
                    VectorCopy(start.as_ptr(), stepend.as_mut_ptr());
                    start[2] += phys_maxstep;
                    steptrace = aas_trace_client_b_box(
                        start.as_mut_ptr(),
                        stepend.as_mut_ptr(),
                        presencetype,
                        entnum,
                        aasworld,
                    );
                    //
                    if steptrace.startsolid == 0 {
                        let plane2 = AAS_PlaneFromNum(steptrace.planenum, aasworld);
                        if DotProduct((*plane2).normal.as_ptr(), up.as_ptr()) > phys_maxsteepness {
                            VectorSubtract(end.as_ptr(), steptrace.endpos.as_ptr(), left_test_vel.as_mut_ptr());
                            left_test_vel[2] = 0.0;
                            frame_test_vel[2] = 0.0;
                            if visualize != 0 && (steptrace.endpos[2] - org[2]) as f64 > 0.125 {
                                VectorCopy(org.as_ptr(), start.as_mut_ptr());
                                start[2] = steptrace.endpos[2];
                                AAS_DebugLine(org.as_mut_ptr(), start.as_mut_ptr(), LINECOLOR_BLUE, aasworld);
                            }
                            org[2] = steptrace.endpos[2];
                            step = qtrue;
                        }
                    }
                }
                //
                if step == 0 {
                    //velocity left to test for this frame is the projection
                    //of the current test velocity into the hit plane
                    // (VectorMA re-evaluates the scale for each component)
                    for k in 0..3 {
                        let s = -DotProduct(left_test_vel.as_ptr(), (*plane).normal.as_ptr());
                        left_test_vel[k] += (*plane).normal[k] * s;
                    }
                    //store the old velocity for landing check
                    VectorCopy(frame_test_vel.as_ptr(), old_frame_test_vel.as_mut_ptr());
                    //test velocity for the next frame is the projection
                    //of the velocity of the current frame into the hit plane
                    for k in 0..3 {
                        let s = -DotProduct(frame_test_vel.as_ptr(), (*plane).normal.as_ptr());
                        frame_test_vel[k] += (*plane).normal[k] * s;
                    }
                    //check for a landing on an almost horizontal floor
                    if DotProduct((*plane).normal.as_ptr(), up.as_ptr()) > phys_maxsteepness {
                        onground = qtrue;
                    }
                    if stopevent & SE_HITGROUNDDAMAGE != 0 {
                        delta = 0.0;
                        if old_frame_test_vel[2] < 0.0 && frame_test_vel[2] > old_frame_test_vel[2] && onground == 0 {
                            delta = old_frame_test_vel[2];
                        } else if onground != 0 {
                            delta = frame_test_vel[2] - old_frame_test_vel[2];
                        }
                        if delta != 0.0 {
                            delta *= 10.0;
                            delta = (delta as f64 * delta as f64 * 0.0001) as f32;
                            if swimming != 0 {
                                delta = 0.0;
                            }
                            // never take falling damage if completely underwater
                            if delta > 40.0 {
                                let endarea = aas_point_area_num(org.as_mut_ptr(), aasworld);
                                VectorCopy(org.as_ptr(), (*move_).endpos.as_mut_ptr());
                                (*move_).endarea = endarea;
                                VectorCopy(frame_test_vel.as_ptr(), (*move_).velocity.as_mut_ptr());
                                (*move_).trace = trace;
                                (*move_).stopevent = SE_HITGROUNDDAMAGE;
                                (*move_).presencetype = presencetype;
                                (*move_).endcontents = 0;
                                (*move_).time = n as f32 * frametime;
                                (*move_).frames = n;
                                return qtrue;
                            }
                        }
                    }
                }
            }
            //extra check to prevent endless loop
            j += 1;
            if j > 20 {
                return qfalse;
            }
            //while there is a plane hit
            if !((trace.fraction as f64) < 1.0) {
                break;
            }
        }
        //if going down
        if frame_test_vel[2] <= 10.0 {
            //check for a liquid at the feet of the bot
            VectorCopy(org.as_ptr(), feet.as_mut_ptr());
            feet[2] -= 22.0;
            let pc = AAS_PointContents(feet.as_mut_ptr());
            //get event from pc
            event = SE_NONE;
            if pc & CONTENTS_LAVA != 0 {
                event |= SE_ENTERLAVA;
            }
            if pc & CONTENTS_SLIME != 0 {
                event |= SE_ENTERSLIME;
            }
            if pc & CONTENTS_WATER != 0 {
                event |= SE_ENTERWATER;
            }
            //
            let areanum = aas_point_area_num(org.as_mut_ptr(), aasworld);
            let contents = (*aasworld.areasettings.as_mut_ptr().offset(areanum as isize)).contents;
            if contents & AREACONTENTS_LAVA != 0 {
                event |= SE_ENTERLAVA;
            }
            if contents & AREACONTENTS_SLIME != 0 {
                event |= SE_ENTERSLIME;
            }
            if contents & AREACONTENTS_WATER != 0 {
                event |= SE_ENTERWATER;
            }
            //if in lava or slime
            if event & stopevent != 0 {
                stop_move(
                    move_,
                    org.as_ptr(),
                    areanum,
                    frame_test_vel.as_ptr(),
                    frametime,
                    event & stopevent,
                    presencetype,
                    n,
                );
                (*move_).endcontents = pc;
                return qtrue;
            }
        }
        //
        onground = aas_on_ground(org.as_mut_ptr(), presencetype, entnum, aasworld);
        //if onground and on the ground for at least one whole frame
        if onground != 0 {
            if stopevent & SE_HITGROUND != 0 {
                let endarea = aas_point_area_num(org.as_mut_ptr(), aasworld);
                stop_move(
                    move_,
                    org.as_ptr(),
                    endarea,
                    frame_test_vel.as_ptr(),
                    frametime,
                    SE_HITGROUND,
                    presencetype,
                    n,
                );
                (*move_).trace = trace;
                return qtrue;
            }
        } else if stopevent & SE_LEAVEGROUND != 0 {
            let endarea = aas_point_area_num(org.as_mut_ptr(), aasworld);
            stop_move(
                move_,
                org.as_ptr(),
                endarea,
                frame_test_vel.as_ptr(),
                frametime,
                SE_LEAVEGROUND,
                presencetype,
                n,
            );
            (*move_).trace = trace;
            return qtrue;
        } else if stopevent & SE_GAP != 0 {
            VectorCopy(org.as_ptr(), start.as_mut_ptr());
            VectorCopy(start.as_ptr(), end.as_mut_ptr());
            end[2] -= 48.0 + aasworld.aassettings.phys_maxbarrier;
            let gaptrace = aas_trace_client_b_box(start.as_mut_ptr(), end.as_mut_ptr(), PRESENCE_CROUCH, -1, aasworld);
            //if solid is found the bot cannot walk any further and will not fall into a gap
            //if it is a gap (lower than one step height)
            if gaptrace.startsolid == 0
                && gaptrace.endpos[2] < org[2] - aasworld.aassettings.phys_maxstep - 1.0
                && AAS_PointContents(end.as_mut_ptr()) & CONTENTS_WATER == 0
            {
                let endarea = aas_point_area_num(lastorg.as_mut_ptr(), aasworld);
                stop_move(
                    move_,
                    lastorg.as_ptr(),
                    endarea,
                    frame_test_vel.as_ptr(),
                    frametime,
                    SE_GAP,
                    presencetype,
                    n,
                );
                (*move_).trace = trace;
                return qtrue;
            }
        }
        n += 1;
    }
    //
    let endarea = aas_point_area_num(org.as_mut_ptr(), aasworld);
    stop_move(move_, org.as_ptr(), endarea, frame_test_vel.as_ptr(), frametime, SE_NONE, presencetype, n);
    //
    qtrue
}

pub(crate) unsafe fn aas_predict_client_movement(
    move_: *mut aas_clientmove_t,
    entnum: c_int,
    origin: *mut f32,
    presencetype: c_int,
    onground: c_int,
    velocity: *mut f32,
    cmdmove: *mut f32,
    cmdframes: c_int,
    maxframes: c_int,
    frametime: f32,
    stopevent: c_int,
    stopareanum: c_int,
    visualize: c_int,
    aasworld: &mut AasWorld,
) -> c_int {
    // uninitialised in the C (see the module doc)
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    AAS_ClientMovementPrediction(
        move_,
        entnum,
        origin,
        presencetype,
        onground,
        velocity,
        cmdmove,
        cmdframes,
        maxframes,
        frametime,
        stopevent,
        stopareanum,
        mins.as_mut_ptr(),
        maxs.as_mut_ptr(),
        visualize,
        aasworld,
    )
}

/// `aas_predict_client_movement` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_PredictClientMovement(
    move_: *mut aas_clientmove_t,
    entnum: c_int,
    origin: *mut f32,
    presencetype: c_int,
    onground: c_int,
    velocity: *mut f32,
    cmdmove: *mut f32,
    cmdframes: c_int,
    maxframes: c_int,
    frametime: f32,
    stopevent: c_int,
    stopareanum: c_int,
    visualize: c_int,
) -> c_int {
    aas_predict_client_movement(
        move_,
        entnum,
        origin,
        presencetype,
        onground,
        velocity,
        cmdmove,
        cmdframes,
        maxframes,
        frametime,
        stopevent,
        stopareanum,
        visualize,
        unsafe { crate::be_aas_main::AASWORLD.get() },
    )
}

pub(crate) unsafe fn AAS_ClientMovementHitBBox(
    move_: *mut aas_clientmove_t,
    entnum: c_int,
    origin: *mut f32,
    presencetype: c_int,
    onground: c_int,
    velocity: *mut f32,
    cmdmove: *mut f32,
    cmdframes: c_int,
    maxframes: c_int,
    frametime: f32,
    mins: *mut f32,
    maxs: *mut f32,
    visualize: c_int,
    aasworld: &mut AasWorld,
) -> c_int {
    AAS_ClientMovementPrediction(
        move_,
        entnum,
        origin,
        presencetype,
        onground,
        velocity,
        cmdmove,
        cmdframes,
        maxframes,
        frametime,
        SE_HITBOUNDINGBOX,
        0,
        mins,
        maxs,
        visualize,
        aasworld,
    )
}

/// calculates the horizontal velocity needed to perform a jump from start
/// to end
pub(crate) unsafe fn aas_horizontal_velocity_for_jump(
    zvel: f32,
    start: *mut f32,
    end: *mut f32,
    velocity: *mut f32,
    aasworld: &mut AasWorld,
) -> c_int {
    let mut dir: vec3_t = [0.0; 3];

    let phys_gravity = aasworld.aassettings.phys_gravity;
    let phys_maxvelocity = aasworld.aassettings.phys_maxvelocity;

    //maximum height a player can jump with the given initial z velocity
    let maxjump: f32 = (0.5 * phys_gravity as f64 * (zvel / phys_gravity) as f64 * (zvel / phys_gravity) as f64) as f32;
    //top of the parabolic jump
    let top = *start.add(2) + maxjump;
    //height the bot will fall from the top
    let height2fall = top - *end.add(2);
    //if the goal is to high to jump to
    if height2fall < 0.0 {
        *velocity = phys_maxvelocity;
        return 0;
    }
    //time a player takes to fall the height
    let t: f32 = (height2fall as f64 / (0.5 * phys_gravity as f64)).sqrt() as f32;
    //direction from start to end
    VectorSubtract(end, start, dir.as_mut_ptr());
    //
    if (t + zvel / phys_gravity) == 0.0f32 {
        *velocity = phys_maxvelocity;
        return 0;
    }
    //calculate horizontal speed
    *velocity = (((dir[0] * dir[0] + dir[1] * dir[1]) as f64).sqrt() / (t + zvel / phys_gravity) as f64) as f32;
    //the horizontal speed must be lower than the max speed
    if *velocity > phys_maxvelocity {
        *velocity = phys_maxvelocity;
        return 0;
    }
    1
}

/// `aas_horizontal_velocity_for_jump` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_HorizontalVelocityForJump(
    zvel: f32,
    start: *mut f32,
    end: *mut f32,
    velocity: *mut f32,
) -> c_int {
    aas_horizontal_velocity_for_jump(zvel, start, end, velocity, crate::be_aas_main::AASWORLD.get())
}
