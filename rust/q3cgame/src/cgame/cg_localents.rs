//! cg_localents.c: every frame, generate renderer commands for locally
//! processed entities, like smoke puffs, gibs, shells, etc. The pool of
//! local entities (a doubly linked active list and a singly linked free
//! list), fragments that bounce and bleed, the fading and scaling sprites,
//! explosions, score plums; missionpack's kamikaze, invulnerability and
//! plain refentity ones.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
//!
//! Found in the C (ub-patches/04-cgame-cg_localents.c.patch, applied to
//! the oracle too): CG_AddScorePlum writes the digits of the score into
//! `digits[10]`, which a negative score of ten digits overflows (the minus
//! sign is the eleventh), and negates the score in int, which leaves
//! INT_MIN negative (with -fwrapv; undefined without) so that its digits
//! are negative and index `numberShaders` before its start. A score of
//! 2^31 or more becomes INT_MIN too, through the float `radius` it is kept
//! in. The port, like the patched C, has eleven digits and takes the
//! magnitude in unsigned.

use super::*;

/// `VectorMA(v, s, b, o)` with a double `s`: each component is computed in
/// double, as the C's macro does when its scale is a double expression.
#[inline(always)]
pub(crate) unsafe fn VectorMA_d(v: *const vec_t, s: f64, b: *const vec_t, o: *mut vec_t) {
    *o = (*v as f64 + *b as f64 * s) as f32;
    *o.add(1) = (*v.add(1) as f64 + *b.add(1) as f64 * s) as f32;
    *o.add(2) = (*v.add(2) as f64 + *b.add(2) as f64 * s) as f32;
}

/// `VectorScale(v, s, o)` with a double `s`.
#[inline(always)]
pub(crate) unsafe fn VectorScale_d(v: *const vec_t, s: f64, o: *mut vec_t) {
    *o = (*v as f64 * s) as f32;
    *o.add(1) = (*v.add(1) as f64 * s) as f32;
    *o.add(2) = (*v.add(2) as f64 * s) as f32;
}

const MAX_LOCAL_ENTITIES: usize = 512;
#[no_mangle]
pub static mut cg_localEntities: [localEntity_t; MAX_LOCAL_ENTITIES] = unsafe { std::mem::zeroed() };
/// double linked list
#[no_mangle]
pub static mut cg_activeLocalEntities: localEntity_t = unsafe { std::mem::zeroed() };
/// single linked list
#[no_mangle]
pub static mut cg_freeLocalEntities: *mut localEntity_t = null_mut();

/*
===================
CG_InitLocalEntities

This is called at startup and for tournement restarts
===================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_InitLocalEntities() {
    memset(addr_of_mut!(cg_localEntities) as *mut c_void, 0, size_of::<[localEntity_t; MAX_LOCAL_ENTITIES]>());
    cg_activeLocalEntities.next = addr_of_mut!(cg_activeLocalEntities);
    cg_activeLocalEntities.prev = addr_of_mut!(cg_activeLocalEntities);
    cg_freeLocalEntities = addr_of_mut!(cg_localEntities) as *mut localEntity_t;
    for i in 0..MAX_LOCAL_ENTITIES - 1 {
        cg_localEntities[i].next = addr_of_mut!(cg_localEntities[i + 1]);
    }
}

/*
==================
CG_FreeLocalEntity
==================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_FreeLocalEntity(le: *mut localEntity_t) {
    if (*le).prev.is_null() {
        CG_Error(c!("CG_FreeLocalEntity: not active"));
    }

    // remove from the doubly linked active list
    (*(*le).prev).next = (*le).next;
    (*(*le).next).prev = (*le).prev;

    // the free list is only singly linked
    (*le).next = cg_freeLocalEntities;
    cg_freeLocalEntities = le;
}

/*
===================
CG_AllocLocalEntity

Will allways succeed, even if it requires freeing an old active entity
===================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_AllocLocalEntity() -> *mut localEntity_t {
    let le: *mut localEntity_t;

    if cg_freeLocalEntities.is_null() {
        // no free entities, so free the one at the end of the chain
        // remove the oldest active entity
        CG_FreeLocalEntity(cg_activeLocalEntities.prev);
    }

    le = cg_freeLocalEntities;
    cg_freeLocalEntities = (*cg_freeLocalEntities).next;

    memset(le as *mut c_void, 0, size_of::<localEntity_t>());

    // link into the active list
    (*le).next = cg_activeLocalEntities.next;
    (*le).prev = addr_of_mut!(cg_activeLocalEntities);
    (*cg_activeLocalEntities.next).prev = le;
    cg_activeLocalEntities.next = le;
    le
}

/*
====================================================================================

FRAGMENT PROCESSING

A fragment localentity interacts with the environment in some way (hitting walls),
or generates more localentities along a trail.

====================================================================================
*/

/*
================
CG_BloodTrail

Leave expanding blood puffs behind gibs
================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_BloodTrail(le: *mut localEntity_t) {
    let mut t: c_int;
    let t2: c_int;
    let step: c_int;
    let mut newOrigin: vec3_t = [0.0; 3];
    let mut blood: *mut localEntity_t;

    step = 150;
    t = step.wrapping_mul((cg.time.wrapping_sub(cg.frametime).wrapping_add(step)) / step);
    t2 = step.wrapping_mul(cg.time / step);

    while t <= t2 {
        BG_EvaluateTrajectory(&(*le).pos, t, newOrigin.as_mut_ptr());

        blood = CG_SmokePuff(
            newOrigin.as_ptr(),
            addr_of!(vec3_origin) as *const vec_t,
            20.0, // radius
            1.0,
            1.0,
            1.0,
            1.0,    // color
            2000.0, // trailTime
            t,      // startTime
            0,      // fadeInTime
            0,      // flags
            cgs.media.bloodTrailShader,
        );
        // use the optimized version
        (*blood).leType = LE_FALL_SCALE_FADE;
        // drop a total of 40 units over its lifetime
        (*blood).pos.trDelta[2] = 40.0;
        t = t.wrapping_add(step);
    }
}

/*
================
CG_FragmentBounceMark
================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_FragmentBounceMark(le: *mut localEntity_t, trace: *mut trace_t) {
    let radius: c_int;

    if (*le).leMarkType == LEMT_BLOOD {
        radius = 16 + (rand() & 31);
        CG_ImpactMark(
            cgs.media.bloodMarkShader,
            (*trace).endpos.as_ptr(),
            (*trace).plane.normal.as_ptr(),
            random() * 360.0,
            1.0,
            1.0,
            1.0,
            1.0,
            qtrue,
            radius as f32,
            qfalse,
        );
    } else if (*le).leMarkType == LEMT_BURN {
        radius = 8 + (rand() & 15);
        CG_ImpactMark(
            cgs.media.burnMarkShader,
            (*trace).endpos.as_ptr(),
            (*trace).plane.normal.as_ptr(),
            random() * 360.0,
            1.0,
            1.0,
            1.0,
            1.0,
            qtrue,
            radius as f32,
            qfalse,
        );
    }

    // don't allow a fragment to make multiple marks, or they
    // pile up while settling
    (*le).leMarkType = LEMT_NONE;
}

/*
================
CG_FragmentBounceSound
================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_FragmentBounceSound(le: *mut localEntity_t, trace: *mut trace_t) {
    if (*le).leBounceSoundType == LEBS_BLOOD {
        // half the gibs will make splat sounds
        if rand() & 1 != 0 {
            let r = rand() & 3;
            let s: sfxHandle_t;

            if r == 0 {
                s = cgs.media.gibBounce1Sound;
            } else if r == 1 {
                s = cgs.media.gibBounce2Sound;
            } else {
                s = cgs.media.gibBounce3Sound;
            }
            trap_S_StartSound((*trace).endpos.as_mut_ptr(), ENTITYNUM_WORLD, CHAN_AUTO, s);
        }
    } else if (*le).leBounceSoundType == LEBS_BRASS {
    }

    // don't allow a fragment to make multiple bounce sounds,
    // or it gets too noisy as they settle
    (*le).leBounceSoundType = LEBS_NONE;
}

/*
================
CG_ReflectVelocity
================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_ReflectVelocity(le: *mut localEntity_t, trace: *mut trace_t) {
    let mut velocity: vec3_t = [0.0; 3];
    let dot: f32;
    let hitTime: c_int;

    // reflect the velocity on the trace plane
    hitTime = c_ftoi(cg.time.wrapping_sub(cg.frametime) as f32 + cg.frametime as f32 * (*trace).fraction);
    BG_EvaluateTrajectoryDelta(&(*le).pos, hitTime, velocity.as_mut_ptr());
    dot = DotProduct(velocity.as_ptr(), (*trace).plane.normal.as_ptr());
    VectorMA(velocity.as_ptr(), -2.0 * dot, (*trace).plane.normal.as_ptr(), (*le).pos.trDelta.as_mut_ptr());

    VectorScale((*le).pos.trDelta.as_ptr(), (*le).bounceFactor, (*le).pos.trDelta.as_mut_ptr());

    VectorCopy((*trace).endpos.as_ptr(), (*le).pos.trBase.as_mut_ptr());
    (*le).pos.trTime = cg.time;

    // check for stop, making sure that even on low FPS systems it doesn't bobble
    if (*trace).allsolid != 0
        || ((*trace).plane.normal[2] > 0.0
            && ((*le).pos.trDelta[2] < 40.0
                || (*le).pos.trDelta[2] < cg.frametime.wrapping_neg() as f32 * (*le).pos.trDelta[2]))
    {
        (*le).pos.trType = TR_STATIONARY;
    } else {
    }
}

/*
================
CG_AddFragment
================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_AddFragment(le: *mut localEntity_t) {
    let mut newOrigin: vec3_t = [0.0; 3];
    let mut trace: trace_t = std::mem::zeroed();

    if (*le).pos.trType == TR_STATIONARY {
        // sink into the ground if near the removal time
        let t: c_int;
        let oldZ: f32;

        t = (*le).endTime.wrapping_sub(cg.time);
        if t < SINK_TIME {
            // we must use an explicit lighting origin, otherwise the
            // lighting would be lost as soon as the origin went
            // into the ground
            VectorCopy((*le).refEntity.origin.as_ptr(), (*le).refEntity.lightingOrigin.as_mut_ptr());
            (*le).refEntity.renderfx |= RF_LIGHTING_ORIGIN;
            oldZ = (*le).refEntity.origin[2];
            (*le).refEntity.origin[2] = ((*le).refEntity.origin[2] as f64
                - 16.0 * (1.0 - (t as f32 / SINK_TIME as f32) as f64))
                as f32;
            trap_R_AddRefEntityToScene(&(*le).refEntity);
            (*le).refEntity.origin[2] = oldZ;
        } else {
            trap_R_AddRefEntityToScene(&(*le).refEntity);
        }

        return;
    }

    // calculate new position
    BG_EvaluateTrajectory(&(*le).pos, cg.time, newOrigin.as_mut_ptr());

    // trace a line from previous position to new position
    CG_Trace(&mut trace, (*le).refEntity.origin.as_ptr(), null(), null(), newOrigin.as_ptr(), -1, CONTENTS_SOLID);
    if trace.fraction == 1.0 {
        // still in free fall
        VectorCopy(newOrigin.as_ptr(), (*le).refEntity.origin.as_mut_ptr());

        if (*le).leFlags & LEF_TUMBLE != 0 {
            let mut angles: vec3_t = [0.0; 3];

            BG_EvaluateTrajectory(&(*le).angles, cg.time, angles.as_mut_ptr());
            AnglesToAxis(angles.as_ptr(), (*le).refEntity.axis.as_mut_ptr());
        }

        trap_R_AddRefEntityToScene(&(*le).refEntity);

        // add a blood trail
        if (*le).leBounceSoundType == LEBS_BLOOD {
            CG_BloodTrail(le);
        }

        return;
    }

    // if it is in a nodrop zone, remove it
    // this keeps gibs from waiting at the bottom of pits of death
    // and floating levels
    if trap_CM_PointContents(trace.endpos.as_ptr(), 0) as u32 & CONTENTS_NODROP as u32 != 0 {
        CG_FreeLocalEntity(le);
        return;
    }

    // leave a mark
    CG_FragmentBounceMark(le, &mut trace);

    // do a bouncy sound
    CG_FragmentBounceSound(le, &mut trace);

    // reflect the velocity on the trace plane
    CG_ReflectVelocity(le, &mut trace);

    trap_R_AddRefEntityToScene(&(*le).refEntity);
}

/*
=====================================================================

TRIVIAL LOCAL ENTITIES

These only do simple scaling or modulation before passing to the renderer
=====================================================================
*/

/*
====================
CG_AddFadeRGB
====================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_AddFadeRGB(le: *mut localEntity_t) {
    let re: *mut refEntity_t;
    let mut c: f32;

    re = &mut (*le).refEntity;

    c = (*le).endTime.wrapping_sub(cg.time) as f32 * (*le).lifeRate;
    c *= 255.0;

    (*re).shaderRGBA[0] = c_ftoi((*le).color[0] * c) as byte;
    (*re).shaderRGBA[1] = c_ftoi((*le).color[1] * c) as byte;
    (*re).shaderRGBA[2] = c_ftoi((*le).color[2] * c) as byte;
    (*re).shaderRGBA[3] = c_ftoi((*le).color[3] * c) as byte;

    trap_R_AddRefEntityToScene(re);
}

/*
==================
CG_AddMoveScaleFade
==================
*/
unsafe fn CG_AddMoveScaleFade(le: *mut localEntity_t) {
    let re: *mut refEntity_t;
    let c: f32;
    let mut delta: vec3_t = [0.0; 3];
    let len: f32;

    re = &mut (*le).refEntity;

    if (*le).fadeInTime > (*le).startTime && cg.time < (*le).fadeInTime {
        // fade / grow time
        c = (1.0
            - ((*le).fadeInTime.wrapping_sub(cg.time) as f32 / (*le).fadeInTime.wrapping_sub((*le).startTime) as f32)
                as f64) as f32;
    } else {
        // fade / grow time
        c = (*le).endTime.wrapping_sub(cg.time) as f32 * (*le).lifeRate;
    }

    (*re).shaderRGBA[3] = c_ftoi(255.0 * c * (*le).color[3]) as byte;

    if (*le).leFlags & LEF_PUFF_DONT_SCALE == 0 {
        (*re).radius = ((*le).radius as f64 * (1.0 - c as f64) + 8.0) as f32;
    }

    BG_EvaluateTrajectory(&(*le).pos, cg.time, (*re).origin.as_mut_ptr());

    // if the view would be "inside" the sprite, kill the sprite
    // so it doesn't add too much overdraw
    VectorSubtract((*re).origin.as_ptr(), cg.refdef.vieworg.as_ptr(), delta.as_mut_ptr());
    len = VectorLength(delta.as_ptr());
    if len < (*le).radius {
        CG_FreeLocalEntity(le);
        return;
    }

    trap_R_AddRefEntityToScene(re);
}

/*
===================
CG_AddScaleFade

For rocket smokes that hang in place, fade out, and are
removed if the view passes through them.
There are often many of these, so it needs to be simple.
===================
*/
unsafe fn CG_AddScaleFade(le: *mut localEntity_t) {
    let re: *mut refEntity_t;
    let c: f32;
    let mut delta: vec3_t = [0.0; 3];
    let len: f32;

    re = &mut (*le).refEntity;

    // fade / grow time
    c = (*le).endTime.wrapping_sub(cg.time) as f32 * (*le).lifeRate;

    (*re).shaderRGBA[3] = c_ftoi(255.0 * c * (*le).color[3]) as byte;
    (*re).radius = ((*le).radius as f64 * (1.0 - c as f64) + 8.0) as f32;

    // if the view would be "inside" the sprite, kill the sprite
    // so it doesn't add too much overdraw
    VectorSubtract((*re).origin.as_ptr(), cg.refdef.vieworg.as_ptr(), delta.as_mut_ptr());
    len = VectorLength(delta.as_ptr());
    if len < (*le).radius {
        CG_FreeLocalEntity(le);
        return;
    }

    trap_R_AddRefEntityToScene(re);
}

/*
=================
CG_AddFallScaleFade

This is just an optimized CG_AddMoveScaleFade
For blood mists that drift down, fade out, and are
removed if the view passes through them.
There are often 100+ of these, so it needs to be simple.
=================
*/
unsafe fn CG_AddFallScaleFade(le: *mut localEntity_t) {
    let re: *mut refEntity_t;
    let c: f32;
    let mut delta: vec3_t = [0.0; 3];
    let len: f32;

    re = &mut (*le).refEntity;

    // fade time
    c = (*le).endTime.wrapping_sub(cg.time) as f32 * (*le).lifeRate;

    (*re).shaderRGBA[3] = c_ftoi(255.0 * c * (*le).color[3]) as byte;

    (*re).origin[2] = ((*le).pos.trBase[2] as f64 - (1.0 - c as f64) * (*le).pos.trDelta[2] as f64) as f32;

    (*re).radius = ((*le).radius as f64 * (1.0 - c as f64) + 16.0) as f32;

    // if the view would be "inside" the sprite, kill the sprite
    // so it doesn't add too much overdraw
    VectorSubtract((*re).origin.as_ptr(), cg.refdef.vieworg.as_ptr(), delta.as_mut_ptr());
    len = VectorLength(delta.as_ptr());
    if len < (*le).radius {
        CG_FreeLocalEntity(le);
        return;
    }

    trap_R_AddRefEntityToScene(re);
}

/// The dlight of an explosion: full for the first half of its life, then
/// fading. `light = (float)(cg.time - startTime) / (endTime - startTime)`.
unsafe fn explosion_light(le: *const localEntity_t) -> f32 {
    let mut light: f32;

    light = cg.time.wrapping_sub((*le).startTime) as f32 / (*le).endTime.wrapping_sub((*le).startTime) as f32;
    if (light as f64) < 0.5 {
        light = 1.0;
    } else {
        light = (1.0 - (light as f64 - 0.5) * 2.0) as f32;
    }
    (*le).light * light
}

/*
================
CG_AddExplosion
================
*/
unsafe fn CG_AddExplosion(ex: *mut localEntity_t) {
    let ent: *mut refEntity_t;

    ent = &mut (*ex).refEntity;

    // add the entity
    trap_R_AddRefEntityToScene(ent);

    // add the dlight
    if (*ex).light != 0.0 {
        let light = explosion_light(ex);
        trap_R_AddLightToScene(
            (*ent).origin.as_ptr(),
            light,
            (*ex).lightColor[0],
            (*ex).lightColor[1],
            (*ex).lightColor[2],
        );
    }
}

/*
================
CG_AddSpriteExplosion
================
*/
unsafe fn CG_AddSpriteExplosion(le: *mut localEntity_t) {
    let mut re: refEntity_t;
    let mut c: f32;

    re = (*le).refEntity;

    c = (*le).endTime.wrapping_sub(cg.time) as f32 / (*le).endTime.wrapping_sub((*le).startTime) as f32;
    if c > 1.0 {
        c = 1.0; // can happen during connection problems
    }

    re.shaderRGBA[0] = 0xff;
    re.shaderRGBA[1] = 0xff;
    re.shaderRGBA[2] = 0xff;
    re.shaderRGBA[3] = c_dtoi((255.0 * c) as f64 * 0.33) as byte;

    re.reType = RT_SPRITE;
    re.radius = (42.0 * (1.0 - c as f64) + 30.0) as f32;

    trap_R_AddRefEntityToScene(&re);

    // add the dlight
    if (*le).light != 0.0 {
        let light = explosion_light(le);
        trap_R_AddLightToScene(re.origin.as_ptr(), light, (*le).lightColor[0], (*le).lightColor[1], (*le).lightColor[2]);
    }
}

/// `shockwave.shaderRGBA[k] = 0xff - c` for each k: float to byte
#[cfg(missionpack)]
fn fade_rgba(c: f32) -> [byte; 4] {
    let v = c_ftoi(255.0 - c) as byte;
    [v; 4]
}

/*
====================
CG_AddKamikaze
====================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn CG_AddKamikaze(le: *mut localEntity_t) {
    let re: *mut refEntity_t;
    let mut shockwave: refEntity_t;
    let mut c: f32;
    let mut test: vec3_t = [0.0; 3];
    let mut axis: [vec3_t; 3] = [[0.0; 3]; 3];
    let t: c_int;

    re = &mut (*le).refEntity;

    t = cg.time.wrapping_sub((*le).startTime);
    VectorClear(test.as_mut_ptr());
    AnglesToAxis(test.as_ptr(), axis.as_mut_ptr());

    if t > KAMI_SHOCKWAVE_STARTTIME && t < KAMI_SHOCKWAVE_ENDTIME {
        if (*le).leFlags & LEF_SOUND1 == 0 {
            //			trap_S_StartSound (re->origin, ENTITYNUM_WORLD, CHAN_AUTO, cgs.media.kamikazeExplodeSound );
            trap_S_StartLocalSound(cgs.media.kamikazeExplodeSound, CHAN_AUTO);
            (*le).leFlags |= LEF_SOUND1;
        }
        // 1st kamikaze shockwave
        shockwave = std::mem::zeroed();
        shockwave.hModel = cgs.media.kamikazeShockWave;
        shockwave.reType = RT_MODEL;
        shockwave.shaderTime = (*re).shaderTime;
        VectorCopy((*re).origin.as_ptr(), shockwave.origin.as_mut_ptr());

        c = (t - KAMI_SHOCKWAVE_STARTTIME) as f32 / (KAMI_SHOCKWAVE_ENDTIME - KAMI_SHOCKWAVE_STARTTIME) as f32;
        let s = c * KAMI_SHOCKWAVE_MAXRADIUS as f32 / KAMI_SHOCKWAVEMODEL_RADIUS as f32;
        VectorScale(axis[0].as_ptr(), s, shockwave.axis[0].as_mut_ptr());
        VectorScale(axis[1].as_ptr(), s, shockwave.axis[1].as_mut_ptr());
        VectorScale(axis[2].as_ptr(), s, shockwave.axis[2].as_mut_ptr());
        shockwave.nonNormalizedAxes = qtrue;

        if t > KAMI_SHOCKWAVEFADE_STARTTIME {
            c = (t - KAMI_SHOCKWAVEFADE_STARTTIME) as f32
                / (KAMI_SHOCKWAVE_ENDTIME - KAMI_SHOCKWAVEFADE_STARTTIME) as f32;
        } else {
            c = 0.0;
        }
        c *= 255.0;
        shockwave.shaderRGBA = fade_rgba(c);

        trap_R_AddRefEntityToScene(&shockwave);
    }

    if t > KAMI_EXPLODE_STARTTIME && t < KAMI_IMPLODE_ENDTIME {
        // explosion and implosion
        c = (*le).endTime.wrapping_sub(cg.time) as f32 * (*le).lifeRate;
        c *= 255.0;
        (*re).shaderRGBA[0] = c_ftoi((*le).color[0] * c) as byte;
        (*re).shaderRGBA[1] = c_ftoi((*le).color[1] * c) as byte;
        (*re).shaderRGBA[2] = c_ftoi((*le).color[2] * c) as byte;
        (*re).shaderRGBA[3] = c_ftoi((*le).color[3] * c) as byte;

        if t < KAMI_IMPLODE_STARTTIME {
            c = (t - KAMI_EXPLODE_STARTTIME) as f32 / (KAMI_IMPLODE_STARTTIME - KAMI_EXPLODE_STARTTIME) as f32;
        } else {
            if (*le).leFlags & LEF_SOUND2 == 0 {
                //				trap_S_StartSound (re->origin, ENTITYNUM_WORLD, CHAN_AUTO, cgs.media.kamikazeImplodeSound );
                trap_S_StartLocalSound(cgs.media.kamikazeImplodeSound, CHAN_AUTO);
                (*le).leFlags |= LEF_SOUND2;
            }
            c = (KAMI_IMPLODE_ENDTIME - t) as f32 / (KAMI_IMPLODE_ENDTIME - KAMI_IMPLODE_STARTTIME) as f32;
        }
        let s = c * KAMI_BOOMSPHERE_MAXRADIUS as f32 / KAMI_BOOMSPHEREMODEL_RADIUS as f32;
        VectorScale(axis[0].as_ptr(), s, (*re).axis[0].as_mut_ptr());
        VectorScale(axis[1].as_ptr(), s, (*re).axis[1].as_mut_ptr());
        VectorScale(axis[2].as_ptr(), s, (*re).axis[2].as_mut_ptr());
        (*re).nonNormalizedAxes = qtrue;

        trap_R_AddRefEntityToScene(re);
        // add the dlight
        trap_R_AddLightToScene((*re).origin.as_ptr(), (c as f64 * 1000.0) as f32, 1.0, 1.0, c);
    }

    if t > KAMI_SHOCKWAVE2_STARTTIME && t < KAMI_SHOCKWAVE2_ENDTIME {
        // 2nd kamikaze shockwave
        if (*le).angles.trBase[0] == 0.0 && (*le).angles.trBase[1] == 0.0 && (*le).angles.trBase[2] == 0.0 {
            (*le).angles.trBase[0] = random() * 360.0;
            (*le).angles.trBase[1] = random() * 360.0;
            (*le).angles.trBase[2] = random() * 360.0;
        } else {
            // c = 0 in the C, overwritten below
        }
        shockwave = std::mem::zeroed();
        shockwave.hModel = cgs.media.kamikazeShockWave;
        shockwave.reType = RT_MODEL;
        shockwave.shaderTime = (*re).shaderTime;
        VectorCopy((*re).origin.as_ptr(), shockwave.origin.as_mut_ptr());

        test[0] = (*le).angles.trBase[0];
        test[1] = (*le).angles.trBase[1];
        test[2] = (*le).angles.trBase[2];
        AnglesToAxis(test.as_ptr(), axis.as_mut_ptr());

        c = (t - KAMI_SHOCKWAVE2_STARTTIME) as f32 / (KAMI_SHOCKWAVE2_ENDTIME - KAMI_SHOCKWAVE2_STARTTIME) as f32;
        let s = c * KAMI_SHOCKWAVE2_MAXRADIUS as f32 / KAMI_SHOCKWAVEMODEL_RADIUS as f32;
        VectorScale(axis[0].as_ptr(), s, shockwave.axis[0].as_mut_ptr());
        VectorScale(axis[1].as_ptr(), s, shockwave.axis[1].as_mut_ptr());
        VectorScale(axis[2].as_ptr(), s, shockwave.axis[2].as_mut_ptr());
        shockwave.nonNormalizedAxes = qtrue;

        if t > KAMI_SHOCKWAVE2FADE_STARTTIME {
            c = (t - KAMI_SHOCKWAVE2FADE_STARTTIME) as f32
                / (KAMI_SHOCKWAVE2_ENDTIME - KAMI_SHOCKWAVE2FADE_STARTTIME) as f32;
        } else {
            c = 0.0;
        }
        c *= 255.0;
        shockwave.shaderRGBA = fade_rgba(c);

        trap_R_AddRefEntityToScene(&shockwave);
    }
}

/*
===================
CG_AddInvulnerabilityImpact
===================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn CG_AddInvulnerabilityImpact(le: *mut localEntity_t) {
    trap_R_AddRefEntityToScene(&(*le).refEntity);
}

/*
===================
CG_AddInvulnerabilityJuiced
===================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn CG_AddInvulnerabilityJuiced(le: *mut localEntity_t) {
    let t: c_int;

    t = cg.time.wrapping_sub((*le).startTime);
    if t > 3000 {
        (*le).refEntity.axis[0][0] = (1.0f32 as f64 + 0.3 * (t - 3000) as f64 / 2000.0) as f32;
        (*le).refEntity.axis[1][1] = (1.0f32 as f64 + 0.3 * (t - 3000) as f64 / 2000.0) as f32;
        (*le).refEntity.axis[2][2] = (0.7f32 as f64 + 0.3 * (2000 - (t - 3000)) as f64 / 2000.0) as f32;
    }
    if t > 5000 {
        (*le).endTime = 0;
        CG_GibPlayer((*le).refEntity.origin.as_mut_ptr());
    } else {
        trap_R_AddRefEntityToScene(&(*le).refEntity);
    }
}

/*
===================
CG_AddRefEntity
===================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn CG_AddRefEntity(le: *mut localEntity_t) {
    if (*le).endTime < cg.time {
        CG_FreeLocalEntity(le);
        return;
    }
    trap_R_AddRefEntityToScene(&(*le).refEntity);
}

/*
===================
CG_AddScorePlum
===================
*/
const NUMBER_SIZE: c_int = 8;

#[no_mangle]
pub unsafe extern "C" fn CG_AddScorePlum(le: *mut localEntity_t) {
    let re: *mut refEntity_t;
    let mut origin: vec3_t = [0.0; 3];
    let mut delta: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut vec: vec3_t = [0.0; 3];
    let up: vec3_t = [0.0, 0.0, 1.0];
    let c: f32;
    let len: f32;
    let score: c_int;
    // the C's digits[10] and int score: see the module doc
    let mut digits: [c_int; 11] = [0; 11];
    let mut numdigits: usize;
    let mut negative: qboolean;
    let mut uscore: c_uint;

    re = &mut (*le).refEntity;

    c = (*le).endTime.wrapping_sub(cg.time) as f32 * (*le).lifeRate;

    score = c_ftoi((*le).radius);
    if score < 0 {
        (*re).shaderRGBA[0] = 0xff;
        (*re).shaderRGBA[1] = 0x11;
        (*re).shaderRGBA[2] = 0x11;
    } else {
        (*re).shaderRGBA[0] = 0xff;
        (*re).shaderRGBA[1] = 0xff;
        (*re).shaderRGBA[2] = 0xff;
        if score >= 50 {
            (*re).shaderRGBA[1] = 0;
        } else if score >= 20 {
            (*re).shaderRGBA[0] = 0;
            (*re).shaderRGBA[1] = 0;
        } else if score >= 10 {
            (*re).shaderRGBA[2] = 0;
        } else if score >= 2 {
            (*re).shaderRGBA[0] = 0;
            (*re).shaderRGBA[2] = 0;
        }
    }
    if (c as f64) < 0.25 {
        (*re).shaderRGBA[3] = c_ftoi((255 * 4) as f32 * c) as byte;
    } else {
        (*re).shaderRGBA[3] = 0xff;
    }

    (*re).radius = (NUMBER_SIZE / 2) as f32;

    VectorCopy((*le).pos.trBase.as_ptr(), origin.as_mut_ptr());
    origin[2] += 110.0 - c * 100.0;

    VectorSubtract(cg.refdef.vieworg.as_ptr(), origin.as_ptr(), dir.as_mut_ptr());
    CrossProduct(dir.as_ptr(), up.as_ptr(), vec.as_mut_ptr());
    VectorNormalize(vec.as_mut_ptr());

    VectorMA_d(
        origin.as_ptr(),
        -10.0 + 20.0 * ((c * 2.0) as f64 * M_PI).sin(),
        vec.as_ptr(),
        origin.as_mut_ptr(),
    );

    // if the view would be "inside" the sprite, kill the sprite
    // so it doesn't add too much overdraw
    VectorSubtract(origin.as_ptr(), cg.refdef.vieworg.as_ptr(), delta.as_mut_ptr());
    len = VectorLength(delta.as_ptr());
    if len < 20.0 {
        CG_FreeLocalEntity(le);
        return;
    }

    negative = qfalse;
    uscore = score as c_uint;
    if score < 0 {
        negative = qtrue;
        uscore = (score as c_uint).wrapping_neg();
    }

    numdigits = 0;
    while !(numdigits != 0 && uscore == 0) {
        digits[numdigits] = (uscore % 10) as c_int;
        uscore /= 10;
        numdigits += 1;
    }

    if negative != 0 {
        digits[numdigits] = 10;
        numdigits += 1;
    }

    for i in 0..numdigits {
        VectorMA(
            origin.as_ptr(),
            (numdigits as f32 / 2.0 - i as f32) * NUMBER_SIZE as f32,
            vec.as_ptr(),
            (*re).origin.as_mut_ptr(),
        );
        (*re).customShader = cgs.media.numberShaders[digits[numdigits - 1 - i] as usize];
        trap_R_AddRefEntityToScene(re);
    }
}

//==============================================================================

/*
===================
CG_AddLocalEntities

===================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_AddLocalEntities() {
    let mut le: *mut localEntity_t;
    let mut next: *mut localEntity_t;

    // walk the list backwards, so any new local entities generated
    // (trails, marks, etc) will be present this frame
    le = cg_activeLocalEntities.prev;
    while le != addr_of_mut!(cg_activeLocalEntities) {
        // grab next now, so if the local entity is freed we
        // still have it
        next = (*le).prev;

        if cg.time >= (*le).endTime {
            CG_FreeLocalEntity(le);
            le = next;
            continue;
        }
        match (*le).leType {
            LE_MARK => {}

            LE_SPRITE_EXPLOSION => CG_AddSpriteExplosion(le),

            LE_EXPLOSION => CG_AddExplosion(le),

            // gibs and brass
            LE_FRAGMENT => CG_AddFragment(le),

            // water bubbles
            LE_MOVE_SCALE_FADE => CG_AddMoveScaleFade(le),

            // teleporters, railtrails
            LE_FADE_RGB => CG_AddFadeRGB(le),

            // gib blood trails
            LE_FALL_SCALE_FADE => CG_AddFallScaleFade(le),

            // rocket trails
            LE_SCALE_FADE => CG_AddScaleFade(le),

            LE_SCOREPLUM => CG_AddScorePlum(le),

            #[cfg(missionpack)]
            LE_KAMIKAZE => CG_AddKamikaze(le),
            #[cfg(missionpack)]
            LE_INVULIMPACT => CG_AddInvulnerabilityImpact(le),
            #[cfg(missionpack)]
            LE_INVULJUICED => CG_AddInvulnerabilityJuiced(le),
            #[cfg(missionpack)]
            LE_SHOWREFENTITY => CG_AddRefEntity(le),

            _ => CG_Error(c!("Bad leType: %i"), (*le).leType),
        }
        le = next;
    }
}
