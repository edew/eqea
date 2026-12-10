//! bg_slidemove.c: part of bg_pmove functionality, the sliding and stepping
//! moves against the world.
//!
//! input: origin, velocity, bounds, groundPlane, trace function
//!
//! output: origin, velocity, impacts, stairup boolean
//!
//! Shared with cgame like bg_pmove.rs (same dependencies).
//!
//! Found in the C:
//! - PM_SlideMove(qfalse) leaves endVelocity uninitialised and still clips
//!   it (the result is never used without gravity); here it starts zeroed.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/*
==================
PM_SlideMove

Returns qtrue if the velocity was clipped in some way
==================
*/
const MAX_CLIP_PLANES: usize = 5;
pub unsafe fn PM_SlideMove(gravity: qboolean, p: &mut Pm) -> qboolean {
    let mut bumpcount: c_int;
    let numbumps: c_int;
    let mut dir: vec3_t = [0.0; 3];
    let mut d: f32;
    let mut numplanes: usize;
    let mut planes: [vec3_t; MAX_CLIP_PLANES] = [[0.0; 3]; MAX_CLIP_PLANES];
    let mut primal_velocity: vec3_t = [0.0; 3];
    let mut clipVelocity: vec3_t = [0.0; 3];
    let mut i: usize;
    let mut j: usize;
    let mut k: usize;
    let mut trace: trace_t = core::mem::zeroed();
    let mut end: vec3_t = [0.0; 3];
    let mut time_left: f32;
    let mut into: f32;
    let mut endVelocity: vec3_t = [0.0; 3];
    let mut endClipVelocity: vec3_t = [0.0; 3];

    numbumps = 4;

    VectorCopy((*(*p.pm).ps).velocity.as_ptr(), primal_velocity.as_mut_ptr());

    if gravity != 0 {
        VectorCopy((*(*p.pm).ps).velocity.as_ptr(), endVelocity.as_mut_ptr());
        endVelocity[2] -= (*(*p.pm).ps).gravity as f32 * p.pml.frametime;
        (*(*p.pm).ps).velocity[2] = (((*(*p.pm).ps).velocity[2] + endVelocity[2]) as f64 * 0.5) as f32;
        primal_velocity[2] = endVelocity[2];
        if p.pml.groundPlane != 0 {
            // slide along the ground plane
            PM_ClipVelocity(
                (*(*p.pm).ps).velocity.as_mut_ptr(),
                p.pml.groundTrace.plane.normal.as_mut_ptr(),
                (*(*p.pm).ps).velocity.as_mut_ptr(),
                OVERCLIP,
            );
        }
    }

    time_left = p.pml.frametime;

    // never turn against the ground plane
    if p.pml.groundPlane != 0 {
        numplanes = 1;
        VectorCopy(p.pml.groundTrace.plane.normal.as_ptr(), planes[0].as_mut_ptr());
    } else {
        numplanes = 0;
    }

    // never turn against original velocity
    VectorNormalize2((*(*p.pm).ps).velocity.as_ptr(), planes[numplanes].as_mut_ptr());
    numplanes += 1;

    bumpcount = 0;
    while bumpcount < numbumps {
        // calculate position we are trying to move to
        VectorMA((*(*p.pm).ps).origin.as_ptr(), time_left, (*(*p.pm).ps).velocity.as_ptr(), end.as_mut_ptr());

        // see if we can make it there
        ((*p.pm).trace.unwrap())(
            &mut trace,
            (*(*p.pm).ps).origin.as_ptr(),
            (*p.pm).mins.as_ptr(),
            (*p.pm).maxs.as_ptr(),
            end.as_ptr(),
            (*(*p.pm).ps).clientNum,
            (*p.pm).tracemask,
        );

        if trace.allsolid != 0 {
            // entity is completely trapped in another solid
            (*(*p.pm).ps).velocity[2] = 0.0; // don't build up falling damage, but allow sideways acceleration
            return qtrue;
        }

        if trace.fraction > 0.0 {
            // actually covered some distance
            VectorCopy(trace.endpos.as_ptr(), (*(*p.pm).ps).origin.as_mut_ptr());
        }

        if trace.fraction == 1.0 {
            break; // moved the entire distance
        }

        // save entity for contact
        PM_AddTouchEnt(trace.entityNum, p);

        time_left -= time_left * trace.fraction;

        if numplanes >= MAX_CLIP_PLANES {
            // this shouldn't really happen
            VectorClear((*(*p.pm).ps).velocity.as_mut_ptr());
            return qtrue;
        }

        //
        // if this is the same plane we hit before, nudge velocity
        // out along it, which fixes some epsilon issues with
        // non-axial planes
        //
        i = 0;
        while i < numplanes {
            if DotProduct(trace.plane.normal.as_ptr(), planes[i].as_ptr()) as f64 > 0.99 {
                VectorAdd(
                    trace.plane.normal.as_ptr(),
                    (*(*p.pm).ps).velocity.as_ptr(),
                    (*(*p.pm).ps).velocity.as_mut_ptr(),
                );
                break;
            }
            i += 1;
        }
        if i < numplanes {
            bumpcount += 1;
            continue;
        }
        VectorCopy(trace.plane.normal.as_ptr(), planes[numplanes].as_mut_ptr());
        numplanes += 1;

        //
        // modify velocity so it parallels all of the clip planes
        //

        // find a plane that it enters
        i = 0;
        while i < numplanes {
            into = DotProduct((*(*p.pm).ps).velocity.as_ptr(), planes[i].as_ptr());
            if into as f64 >= 0.1 {
                i += 1;
                continue; // move doesn't interact with the plane
            }

            // see how hard we are hitting things
            if -into > p.pml.impactSpeed {
                p.pml.impactSpeed = -into;
            }

            // slide along the plane
            PM_ClipVelocity(
                (*(*p.pm).ps).velocity.as_mut_ptr(),
                planes[i].as_mut_ptr(),
                clipVelocity.as_mut_ptr(),
                OVERCLIP,
            );

            // slide along the plane
            PM_ClipVelocity(
                endVelocity.as_mut_ptr(),
                planes[i].as_mut_ptr(),
                endClipVelocity.as_mut_ptr(),
                OVERCLIP,
            );

            // see if there is a second plane that the new move enters
            j = 0;
            while j < numplanes {
                if j == i {
                    j += 1;
                    continue;
                }
                if DotProduct(clipVelocity.as_ptr(), planes[j].as_ptr()) as f64 >= 0.1 {
                    j += 1;
                    continue; // move doesn't interact with the plane
                }

                // try clipping the move to the plane
                PM_ClipVelocity(
                    clipVelocity.as_mut_ptr(),
                    planes[j].as_mut_ptr(),
                    clipVelocity.as_mut_ptr(),
                    OVERCLIP,
                );
                PM_ClipVelocity(
                    endClipVelocity.as_mut_ptr(),
                    planes[j].as_mut_ptr(),
                    endClipVelocity.as_mut_ptr(),
                    OVERCLIP,
                );

                // see if it goes back into the first clip plane
                if DotProduct(clipVelocity.as_ptr(), planes[i].as_ptr()) >= 0.0 {
                    j += 1;
                    continue;
                }

                // slide the original velocity along the crease
                CrossProduct(planes[i].as_ptr(), planes[j].as_ptr(), dir.as_mut_ptr());
                VectorNormalize(dir.as_mut_ptr());
                d = DotProduct(dir.as_ptr(), (*(*p.pm).ps).velocity.as_ptr());
                VectorScale(dir.as_ptr(), d, clipVelocity.as_mut_ptr());

                CrossProduct(planes[i].as_ptr(), planes[j].as_ptr(), dir.as_mut_ptr());
                VectorNormalize(dir.as_mut_ptr());
                d = DotProduct(dir.as_ptr(), endVelocity.as_ptr());
                VectorScale(dir.as_ptr(), d, endClipVelocity.as_mut_ptr());

                // see if there is a third plane the the new move enters
                k = 0;
                while k < numplanes {
                    if k == i || k == j {
                        k += 1;
                        continue;
                    }
                    if DotProduct(clipVelocity.as_ptr(), planes[k].as_ptr()) as f64 >= 0.1 {
                        k += 1;
                        continue; // move doesn't interact with the plane
                    }

                    // stop dead at a tripple plane interaction
                    VectorClear((*(*p.pm).ps).velocity.as_mut_ptr());
                    return qtrue;
                }
                j += 1;
            }

            // if we have fixed all interactions, try another move
            VectorCopy(clipVelocity.as_ptr(), (*(*p.pm).ps).velocity.as_mut_ptr());
            VectorCopy(endClipVelocity.as_ptr(), endVelocity.as_mut_ptr());
            break;
        }
        bumpcount += 1;
    }

    if gravity != 0 {
        VectorCopy(endVelocity.as_ptr(), (*(*p.pm).ps).velocity.as_mut_ptr());
    }

    // don't change velocity if in a timer (FIXME: is this correct?)
    if (*(*p.pm).ps).pm_time != 0 {
        VectorCopy(primal_velocity.as_ptr(), (*(*p.pm).ps).velocity.as_mut_ptr());
    }

    (bumpcount != 0) as qboolean
}

/*
==================
PM_StepSlideMove

==================
*/
pub unsafe fn PM_StepSlideMove(gravity: qboolean, p: &mut Pm) {
    let mut start_o: vec3_t = [0.0; 3];
    let mut start_v: vec3_t = [0.0; 3];
    let mut down_o: vec3_t = [0.0; 3];
    let mut down_v: vec3_t = [0.0; 3];
    let mut trace: trace_t = core::mem::zeroed();
    //	float		down_dist, up_dist;
    //	vec3_t		delta, delta2;
    let mut up: vec3_t = [0.0; 3];
    let mut down: vec3_t = [0.0; 3];
    let stepSize: f32;

    VectorCopy((*(*p.pm).ps).origin.as_ptr(), start_o.as_mut_ptr());
    VectorCopy((*(*p.pm).ps).velocity.as_ptr(), start_v.as_mut_ptr());

    if PM_SlideMove(gravity, p) == 0 {
        return; // we got exactly where we wanted to go first try
    }

    VectorCopy(start_o.as_ptr(), down.as_mut_ptr());
    down[2] -= STEPSIZE as f32;
    ((*p.pm).trace.unwrap())(
        &mut trace,
        start_o.as_ptr(),
        (*p.pm).mins.as_ptr(),
        (*p.pm).maxs.as_ptr(),
        down.as_ptr(),
        (*(*p.pm).ps).clientNum,
        (*p.pm).tracemask,
    );
    VectorSet(up.as_mut_ptr(), 0.0, 0.0, 1.0);
    // never step up when you still have up velocity
    if (*(*p.pm).ps).velocity[2] > 0.0
        && (trace.fraction == 1.0 || (DotProduct(trace.plane.normal.as_ptr(), up.as_ptr()) as f64) < 0.7)
    {
        return;
    }

    VectorCopy((*(*p.pm).ps).origin.as_ptr(), down_o.as_mut_ptr());
    VectorCopy((*(*p.pm).ps).velocity.as_ptr(), down_v.as_mut_ptr());

    VectorCopy(start_o.as_ptr(), up.as_mut_ptr());
    up[2] += STEPSIZE as f32;

    // test the player position if they were a stepheight higher
    ((*p.pm).trace.unwrap())(
        &mut trace,
        start_o.as_ptr(),
        (*p.pm).mins.as_ptr(),
        (*p.pm).maxs.as_ptr(),
        up.as_ptr(),
        (*(*p.pm).ps).clientNum,
        (*p.pm).tracemask,
    );
    if trace.allsolid != 0 {
        if (*p.pm).debugLevel != 0 {
            com_printf!(c"%i:bend can't step\n".as_ptr(), c_pmove.load(core::sync::atomic::Ordering::Relaxed));
        }
        return; // can't step up
    }

    stepSize = trace.endpos[2] - start_o[2];
    // try slidemove from this position
    VectorCopy(trace.endpos.as_ptr(), (*(*p.pm).ps).origin.as_mut_ptr());
    VectorCopy(start_v.as_ptr(), (*(*p.pm).ps).velocity.as_mut_ptr());

    PM_SlideMove(gravity, p);

    // push down the final amount
    VectorCopy((*(*p.pm).ps).origin.as_ptr(), down.as_mut_ptr());
    down[2] -= stepSize;
    ((*p.pm).trace.unwrap())(
        &mut trace,
        (*(*p.pm).ps).origin.as_ptr(),
        (*p.pm).mins.as_ptr(),
        (*p.pm).maxs.as_ptr(),
        down.as_ptr(),
        (*(*p.pm).ps).clientNum,
        (*p.pm).tracemask,
    );
    if trace.allsolid == 0 {
        VectorCopy(trace.endpos.as_ptr(), (*(*p.pm).ps).origin.as_mut_ptr());
    }
    if trace.fraction < 1.0 {
        PM_ClipVelocity(
            (*(*p.pm).ps).velocity.as_mut_ptr(),
            trace.plane.normal.as_mut_ptr(),
            (*(*p.pm).ps).velocity.as_mut_ptr(),
            OVERCLIP,
        );
    }

    // (#if 0: if the down trace can trace back to the original position
    // directly, don't step)
    {
        // use the step move
        let delta: f32;

        delta = (*(*p.pm).ps).origin[2] - start_o[2];
        if delta > 2.0 {
            if delta < 7.0 {
                PM_AddEvent(EV_STEP_4, p);
            } else if delta < 11.0 {
                PM_AddEvent(EV_STEP_8, p);
            } else if delta < 15.0 {
                PM_AddEvent(EV_STEP_12, p);
            } else {
                PM_AddEvent(EV_STEP_16, p);
            }
        }
        if (*p.pm).debugLevel != 0 {
            com_printf!(c"%i:stepped\n".as_ptr(), c_pmove.load(core::sync::atomic::Ordering::Relaxed));
        }
    }
}
