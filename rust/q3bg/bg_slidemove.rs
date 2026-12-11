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
pub fn PM_SlideMove(gravity: qboolean, p: &mut Pm) -> qboolean {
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
    let mut trace: trace_t = q3zero::zeroed();
    let mut end: vec3_t = [0.0; 3];
    let mut time_left: f32;
    let mut into: f32;
    let mut endVelocity: vec3_t = [0.0; 3];
    let mut endClipVelocity: vec3_t = [0.0; 3];

    numbumps = 4;

    VectorCopy(&p.ps.velocity, &mut primal_velocity);

    if gravity != 0 {
        VectorCopy(&p.ps.velocity, &mut endVelocity);
        endVelocity[2] -= p.ps.gravity as f32 * p.pml.frametime;
        p.ps.velocity[2] = (p.ps.velocity[2] + endVelocity[2]) * 0.5;
        primal_velocity[2] = endVelocity[2];
        if p.pml.groundPlane != 0 {
            // slide along the ground plane
            PM_ClipVelocity(&{p.ps.velocity}, &p.pml.groundTrace.plane.normal, &mut p.ps.velocity, OVERCLIP);
        }
    }

    time_left = p.pml.frametime;

    // never turn against the ground plane
    if p.pml.groundPlane != 0 {
        numplanes = 1;
        VectorCopy(&p.pml.groundTrace.plane.normal, &mut planes[0]);
    } else {
        numplanes = 0;
    }

    // never turn against original velocity
    VectorNormalize2(&p.ps.velocity, &mut planes[numplanes]);
    numplanes += 1;

    bumpcount = 0;
    while bumpcount < numbumps {
        // calculate position we are trying to move to
        VectorMA(&p.ps.origin, time_left, &p.ps.velocity, &mut end);

        // see if we can make it there
        trace = p.env.trace(&p.ps.origin, Some(&p.pm.mins), Some(&p.pm.maxs), &end, p.ps.clientNum, p.pm.tracemask);

        if trace.allsolid != 0 {
            // entity is completely trapped in another solid
            p.ps.velocity[2] = 0.0; // don't build up falling damage, but allow sideways acceleration
            return qtrue;
        }

        if trace.fraction > 0.0 {
            // actually covered some distance
            VectorCopy(&trace.endpos, &mut p.ps.origin);
        }

        if trace.fraction == 1.0 {
            break; // moved the entire distance
        }

        // save entity for contact
        PM_AddTouchEnt(trace.entityNum, p);

        time_left -= time_left * trace.fraction;

        if numplanes >= MAX_CLIP_PLANES {
            // this shouldn't really happen
            VectorClear(&mut p.ps.velocity);
            return qtrue;
        }

        //
        // if this is the same plane we hit before, nudge velocity
        // out along it, which fixes some epsilon issues with
        // non-axial planes
        //
        i = 0;
        while i < numplanes {
            if DotProduct(&trace.plane.normal, &planes[i]) > 0.99 {
                VectorAdd(&trace.plane.normal, &{p.ps.velocity}, &mut p.ps.velocity);
                break;
            }
            i += 1;
        }
        if i < numplanes {
            bumpcount += 1;
            continue;
        }
        VectorCopy(&trace.plane.normal, &mut planes[numplanes]);
        numplanes += 1;

        //
        // modify velocity so it parallels all of the clip planes
        //

        // find a plane that it enters
        i = 0;
        while i < numplanes {
            into = DotProduct(&p.ps.velocity, &planes[i]);
            if into >= 0.1 {
                i += 1;
                continue; // move doesn't interact with the plane
            }

            // see how hard we are hitting things
            if -into > p.pml.impactSpeed {
                p.pml.impactSpeed = -into;
            }

            // slide along the plane
            PM_ClipVelocity(&p.ps.velocity, &planes[i], &mut clipVelocity, OVERCLIP);

            // slide along the plane
            PM_ClipVelocity(&endVelocity, &planes[i], &mut endClipVelocity, OVERCLIP);

            // see if there is a second plane that the new move enters
            j = 0;
            while j < numplanes {
                if j == i {
                    j += 1;
                    continue;
                }
                if DotProduct(&clipVelocity, &planes[j]) >= 0.1 {
                    j += 1;
                    continue; // move doesn't interact with the plane
                }

                // try clipping the move to the plane
                PM_ClipVelocity(&{clipVelocity}, &planes[j], &mut clipVelocity, OVERCLIP);
                PM_ClipVelocity(&{endClipVelocity}, &planes[j], &mut endClipVelocity, OVERCLIP);

                // see if it goes back into the first clip plane
                if DotProduct(&clipVelocity, &planes[i]) >= 0.0 {
                    j += 1;
                    continue;
                }

                // slide the original velocity along the crease
                CrossProduct(&planes[i], &planes[j], &mut dir);
                VectorNormalize(&mut dir);
                d = DotProduct(&dir, &p.ps.velocity);
                VectorScale(&dir, d, &mut clipVelocity);

                CrossProduct(&planes[i], &planes[j], &mut dir);
                VectorNormalize(&mut dir);
                d = DotProduct(&dir, &endVelocity);
                VectorScale(&dir, d, &mut endClipVelocity);

                // see if there is a third plane the the new move enters
                k = 0;
                while k < numplanes {
                    if k == i || k == j {
                        k += 1;
                        continue;
                    }
                    if DotProduct(&clipVelocity, &planes[k]) >= 0.1 {
                        k += 1;
                        continue; // move doesn't interact with the plane
                    }

                    // stop dead at a tripple plane interaction
                    VectorClear(&mut p.ps.velocity);
                    return qtrue;
                }
                j += 1;
            }

            // if we have fixed all interactions, try another move
            VectorCopy(&clipVelocity, &mut p.ps.velocity);
            VectorCopy(&endClipVelocity, &mut endVelocity);
            break;
        }
        bumpcount += 1;
    }

    if gravity != 0 {
        VectorCopy(&endVelocity, &mut p.ps.velocity);
    }

    // don't change velocity if in a timer (FIXME: is this correct?)
    if p.ps.pm_time != 0 {
        VectorCopy(&primal_velocity, &mut p.ps.velocity);
    }

    (bumpcount != 0) as qboolean
}

/*
==================
PM_StepSlideMove

==================
*/
pub fn PM_StepSlideMove(gravity: qboolean, p: &mut Pm) {
    let mut start_o: vec3_t = [0.0; 3];
    let mut start_v: vec3_t = [0.0; 3];
    let mut down_o: vec3_t = [0.0; 3];
    let mut down_v: vec3_t = [0.0; 3];
    let mut trace: trace_t = q3zero::zeroed();
    //	float		down_dist, up_dist;
    //	vec3_t		delta, delta2;
    let mut up: vec3_t = [0.0; 3];
    let mut down: vec3_t = [0.0; 3];
    let stepSize: f32;

    VectorCopy(&p.ps.origin, &mut start_o);
    VectorCopy(&p.ps.velocity, &mut start_v);

    if PM_SlideMove(gravity, p) == 0 {
        return; // we got exactly where we wanted to go first try
    }

    VectorCopy(&start_o, &mut down);
    down[2] -= STEPSIZE as f32;
    trace = p.env.trace(&start_o, Some(&p.pm.mins), Some(&p.pm.maxs), &down, p.ps.clientNum, p.pm.tracemask);
    VectorSet(&mut up, 0.0, 0.0, 1.0);
    // never step up when you still have up velocity
    if p.ps.velocity[2] > 0.0
        && (trace.fraction == 1.0 || DotProduct(&trace.plane.normal, &up) < 0.7)
    {
        return;
    }

    VectorCopy(&p.ps.origin, &mut down_o);
    VectorCopy(&p.ps.velocity, &mut down_v);

    VectorCopy(&start_o, &mut up);
    up[2] += STEPSIZE as f32;

    // test the player position if they were a stepheight higher
    trace = p.env.trace(&start_o, Some(&p.pm.mins), Some(&p.pm.maxs), &up, p.ps.clientNum, p.pm.tracemask);
    if trace.allsolid != 0 {
        if p.pm.debugLevel != 0 {
            com_printf!(c"%i:bend can't step\n", c_pmove.load(core::sync::atomic::Ordering::Relaxed));
        }
        return; // can't step up
    }

    stepSize = trace.endpos[2] - start_o[2];
    // try slidemove from this position
    VectorCopy(&trace.endpos, &mut p.ps.origin);
    VectorCopy(&start_v, &mut p.ps.velocity);

    PM_SlideMove(gravity, p);

    // push down the final amount
    VectorCopy(&p.ps.origin, &mut down);
    down[2] -= stepSize;
    trace = p.env.trace(&p.ps.origin, Some(&p.pm.mins), Some(&p.pm.maxs), &down, p.ps.clientNum, p.pm.tracemask);
    if trace.allsolid == 0 {
        VectorCopy(&trace.endpos, &mut p.ps.origin);
    }
    if trace.fraction < 1.0 {
        PM_ClipVelocity(&{p.ps.velocity}, &trace.plane.normal, &mut p.ps.velocity, OVERCLIP);
    }

    // (#if 0: if the down trace can trace back to the original position
    // directly, don't step)
    {
        // use the step move
        let delta: f32;

        delta = p.ps.origin[2] - start_o[2];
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
        if p.pm.debugLevel != 0 {
            com_printf!(c"%i:stepped\n", c_pmove.load(core::sync::atomic::Ordering::Relaxed));
        }
    }
}
