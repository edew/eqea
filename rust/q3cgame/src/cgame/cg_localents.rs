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
//! Found in the C: CG_AddScorePlum writes the digits of the score into
//! `digits[10]`, which a negative score of ten digits overflows (the minus
//! sign is the eleventh), and negates the score in int, which leaves
//! INT_MIN negative (with -fwrapv; undefined without) so that its digits
//! are negative and index `numberShaders` before its start. A score of
//! 2^31 or more becomes INT_MIN too, through the float `radius` it is kept
//! in. The port has eleven digits and takes the magnitude in unsigned.

use super::*;

pub const MAX_LOCAL_ENTITIES: usize = 512;

/*
===================
CG_InitLocalEntities

This is called at startup and for tournement restarts
===================
*/
pub fn CG_InitLocalEntities(cx: Cx) {
    cx.cg_localEntities.fill(zero_local_entity());
    cx.cg_localEntityList = ListPool::new();
}

/*
==================
CG_FreeLocalEntity
==================
*/
pub fn CG_FreeLocalEntity(cx: Cx, le: usize) {
    if !cx.cg_localEntityList.is_live(le) {
        cg_error!(c"CG_FreeLocalEntity: not active");
    }
    cx.cg_localEntityList.free(le);
}

/*
===================
CG_AllocLocalEntity

Will allways succeed, even if it requires freeing an old active entity
===================
*/
pub fn CG_AllocLocalEntity(cx: Cx) -> usize {
    if !cx.cg_localEntityList.has_free() {
        // no free entities, so free the one at the end of the chain
        // remove the oldest active entity
        let oldest = cx.cg_localEntityList.oldest().unwrap();
        cx.cg_localEntityList.free(oldest);
    }

    let i = cx.cg_localEntityList.alloc().unwrap();
    cx.cg_localEntities[i] = zero_local_entity();
    i
}

/// a local entity with every field zero (memset 0)
fn zero_local_entity() -> localEntity_t {
    localEntity_t {
        leType: 0,
        leFlags: 0,
        startTime: 0,
        endTime: 0,
        fadeInTime: 0,
        lifeRate: 0.0,
        pos: trajectory_t::default(),
        angles: trajectory_t::default(),
        bounceFactor: 0.0,
        color: [0.0; 4],
        radius: 0.0,
        light: 0.0,
        lightColor: [0.0; 3],
        leMarkType: 0,
        leBounceSoundType: 0,
        refEntity: refEntity_t::default(),
    }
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
pub fn CG_BloodTrail(cx: Cx, le: usize) {
    let mut t: c_int;
    let t2: c_int;
    let step: c_int;
    let mut newOrigin: vec3_t = [0.0; 3];

    step = 150;
    t = step.wrapping_mul((cx.cg.time.wrapping_sub(cx.cg.frametime).wrapping_add(step)) / step);
    t2 = step.wrapping_mul(cx.cg.time / step);

    while t <= t2 {
        let pos = cx.cg_localEntities[le].pos;
        BG_EvaluateTrajectory(&pos, t, &mut newOrigin);

        let shader = cx.cgs.media.bloodTrailShader;
        let blood = CG_SmokePuff(
            cx,
            &newOrigin,
            &vec3_origin,
            20.0, // radius
            1.0,
            1.0,
            1.0,
            1.0,    // color
            2000.0, // trailTime
            t,      // startTime
            0,      // fadeInTime
            0,      // flags
            shader,
        );
        // use the optimized version
        cx.cg_localEntities[blood].leType = LE_FALL_SCALE_FADE;
        // drop a total of 40 units over its lifetime
        cx.cg_localEntities[blood].pos.trDelta[2] = 40.0;
        t = t.wrapping_add(step);
    }
}

/*
================
CG_FragmentBounceMark
================
*/
pub fn CG_FragmentBounceMark(cx: Cx, le: usize, trace: &trace_t) {
    let radius: c_int;

    if cx.cg_localEntities[le].leMarkType == LEMT_BLOOD {
        radius = 16 + (rand() & 31);
        let shader = cx.cgs.media.bloodMarkShader;
        CG_ImpactMark(
            cx,
            shader,
            &trace.endpos,
            &trace.plane.normal,
            random() * 360.0,
            1.0,
            1.0,
            1.0,
            1.0,
            qtrue,
            radius as f32,
            qfalse,
        );
    } else if cx.cg_localEntities[le].leMarkType == LEMT_BURN {
        radius = 8 + (rand() & 15);
        let shader = cx.cgs.media.burnMarkShader;
        CG_ImpactMark(
            cx,
            shader,
            &trace.endpos,
            &trace.plane.normal,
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
    cx.cg_localEntities[le].leMarkType = LEMT_NONE;
}

/*
================
CG_FragmentBounceSound
================
*/
pub fn CG_FragmentBounceSound(cx: Cx, le: usize, trace: &trace_t) {
    if cx.cg_localEntities[le].leBounceSoundType == LEBS_BLOOD {
        // half the gibs will make splat sounds
        if rand() & 1 != 0 {
            let r = rand() & 3;
            let s: sfxHandle_t;

            if r == 0 {
                s = cx.cgs.media.gibBounce1Sound;
            } else if r == 1 {
                s = cx.cgs.media.gibBounce2Sound;
            } else {
                s = cx.cgs.media.gibBounce3Sound;
            }
            trap_S_StartSound(Some(&trace.endpos), ENTITYNUM_WORLD, CHAN_AUTO as c_int, s);
        }
    } else if cx.cg_localEntities[le].leBounceSoundType == LEBS_BRASS {
    }

    // don't allow a fragment to make multiple bounce sounds,
    // or it gets too noisy as they settle
    cx.cg_localEntities[le].leBounceSoundType = LEBS_NONE;
}

/*
================
CG_ReflectVelocity
================
*/
pub fn CG_ReflectVelocity(cx: Cx, le: usize, trace: &trace_t) {
    let mut velocity: vec3_t = [0.0; 3];
    let dot: f32;
    let hitTime: c_int;

    // reflect the velocity on the trace plane
    hitTime = c_ftoi(cx.cg.time.wrapping_sub(cx.cg.frametime) as f32 + cx.cg.frametime as f32 * trace.fraction);
    let pos = cx.cg_localEntities[le].pos;
    BG_EvaluateTrajectoryDelta(&pos, hitTime, &mut velocity);
    dot = DotProduct(&velocity, &trace.plane.normal);
    let l = &mut cx.cg_localEntities[le];
    VectorMA(&velocity, -2.0 * dot, &trace.plane.normal, &mut l.pos.trDelta);

    let d = l.pos.trDelta;
    VectorScale(&d, l.bounceFactor, &mut l.pos.trDelta);

    VectorCopy(&trace.endpos, &mut l.pos.trBase);
    l.pos.trTime = cx.cg.time;

    // check for stop, making sure that even on low FPS systems it doesn't bobble
    if trace.allsolid != 0
        || (trace.plane.normal[2] > 0.0
            && (l.pos.trDelta[2] < 40.0 || l.pos.trDelta[2] < cx.cg.frametime.wrapping_neg() as f32 * l.pos.trDelta[2]))
    {
        l.pos.trType = TR_STATIONARY;
    } else {
    }
}

/*
================
CG_AddFragment
================
*/
pub fn CG_AddFragment(cx: Cx, le: usize) {
    let mut newOrigin: vec3_t = [0.0; 3];
    let mut trace: trace_t;

    if cx.cg_localEntities[le].pos.trType == TR_STATIONARY {
        // sink into the ground if near the removal time
        let t: c_int;
        let oldZ: f32;

        t = cx.cg_localEntities[le].endTime.wrapping_sub(cx.cg.time);
        if t < SINK_TIME {
            // we must use an explicit lighting origin, otherwise the
            // lighting would be lost as soon as the origin went
            // into the ground
            let l = &mut cx.cg_localEntities[le];
            let origin = l.refEntity.origin;
            VectorCopy(&origin, &mut l.refEntity.lightingOrigin);
            l.refEntity.renderfx |= RF_LIGHTING_ORIGIN;
            oldZ = l.refEntity.origin[2];
            l.refEntity.origin[2] -= 16.0 * (1.0 - t as f32 / SINK_TIME as f32);
            trap_R_AddRefEntityToScene(&l.refEntity);
            l.refEntity.origin[2] = oldZ;
        } else {
            trap_R_AddRefEntityToScene(&cx.cg_localEntities[le].refEntity);
        }

        return;
    }

    // calculate new position
    let pos = cx.cg_localEntities[le].pos;
    BG_EvaluateTrajectory(&pos, cx.cg.time, &mut newOrigin);

    // trace a line from previous position to new position
    let origin = cx.cg_localEntities[le].refEntity.origin;
    trace = CG_Trace(cx, &origin, None, None, &newOrigin, -1, CONTENTS_SOLID);
    if trace.fraction == 1.0 {
        // still in free fall
        VectorCopy(&newOrigin, &mut cx.cg_localEntities[le].refEntity.origin);

        if cx.cg_localEntities[le].leFlags & LEF_TUMBLE != 0 {
            let mut angles: vec3_t = [0.0; 3];

            let la = cx.cg_localEntities[le].angles;
            BG_EvaluateTrajectory(&la, cx.cg.time, &mut angles);
            AnglesToAxis(&angles, &mut cx.cg_localEntities[le].refEntity.axis);
        }

        trap_R_AddRefEntityToScene(&cx.cg_localEntities[le].refEntity);

        // add a blood trail
        if cx.cg_localEntities[le].leBounceSoundType == LEBS_BLOOD {
            CG_BloodTrail(cx, le);
        }

        return;
    }

    // if it is in a nodrop zone, remove it
    // this keeps gibs from waiting at the bottom of pits of death
    // and floating levels
    if trap_CM_PointContents(&trace.endpos, 0) as u32 & CONTENTS_NODROP as u32 != 0 {
        CG_FreeLocalEntity(cx, le);
        return;
    }

    // leave a mark
    CG_FragmentBounceMark(cx, le, &trace);

    // do a bouncy sound
    CG_FragmentBounceSound(cx, le, &trace);

    // reflect the velocity on the trace plane
    CG_ReflectVelocity(cx, le, &trace);

    trap_R_AddRefEntityToScene(&cx.cg_localEntities[le].refEntity);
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
pub fn CG_AddFadeRGB(cx: Cx, le: usize) {
    let mut c: f32;

    let l = &mut cx.cg_localEntities[le];

    c = l.endTime.wrapping_sub(cx.cg.time) as f32 * l.lifeRate;
    c *= 255.0;

    l.refEntity.shaderRGBA[0] = c_ftoi(l.color[0] * c) as byte;
    l.refEntity.shaderRGBA[1] = c_ftoi(l.color[1] * c) as byte;
    l.refEntity.shaderRGBA[2] = c_ftoi(l.color[2] * c) as byte;
    l.refEntity.shaderRGBA[3] = c_ftoi(l.color[3] * c) as byte;

    trap_R_AddRefEntityToScene(&l.refEntity);
}

/*
==================
CG_AddMoveScaleFade
==================
*/
fn CG_AddMoveScaleFade(cx: Cx, le: usize) {
    let c: f32;
    let mut delta: vec3_t = [0.0; 3];
    let len: f32;

    let l = &mut cx.cg_localEntities[le];

    if l.fadeInTime > l.startTime && cx.cg.time < l.fadeInTime {
        // fade / grow time
        c = 1.0 - l.fadeInTime.wrapping_sub(cx.cg.time) as f32 / l.fadeInTime.wrapping_sub(l.startTime) as f32;
    } else {
        // fade / grow time
        c = l.endTime.wrapping_sub(cx.cg.time) as f32 * l.lifeRate;
    }

    l.refEntity.shaderRGBA[3] = c_ftoi(255.0 * c * l.color[3]) as byte;

    if l.leFlags & LEF_PUFF_DONT_SCALE == 0 {
        l.refEntity.radius = l.radius * (1.0 - c) + 8.0;
    }

    let pos = l.pos;
    BG_EvaluateTrajectory(&pos, cx.cg.time, &mut l.refEntity.origin);

    // if the view would be "inside" the sprite, kill the sprite
    // so it doesn't add too much overdraw
    VectorSubtract(&l.refEntity.origin, &cx.cg.refdef.vieworg, &mut delta);
    len = VectorLength(&delta);
    if len < l.radius {
        CG_FreeLocalEntity(cx, le);
        return;
    }

    trap_R_AddRefEntityToScene(&l.refEntity);
}

/*
===================
CG_AddScaleFade

For rocket smokes that hang in place, fade out, and are
removed if the view passes through them.
There are often many of these, so it needs to be simple.
===================
*/
fn CG_AddScaleFade(cx: Cx, le: usize) {
    let c: f32;
    let mut delta: vec3_t = [0.0; 3];
    let len: f32;

    let l = &mut cx.cg_localEntities[le];

    // fade / grow time
    c = l.endTime.wrapping_sub(cx.cg.time) as f32 * l.lifeRate;

    l.refEntity.shaderRGBA[3] = c_ftoi(255.0 * c * l.color[3]) as byte;
    l.refEntity.radius = l.radius * (1.0 - c) + 8.0;

    // if the view would be "inside" the sprite, kill the sprite
    // so it doesn't add too much overdraw
    VectorSubtract(&l.refEntity.origin, &cx.cg.refdef.vieworg, &mut delta);
    len = VectorLength(&delta);
    if len < l.radius {
        CG_FreeLocalEntity(cx, le);
        return;
    }

    trap_R_AddRefEntityToScene(&l.refEntity);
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
fn CG_AddFallScaleFade(cx: Cx, le: usize) {
    let c: f32;
    let mut delta: vec3_t = [0.0; 3];
    let len: f32;

    let l = &mut cx.cg_localEntities[le];

    // fade time
    c = l.endTime.wrapping_sub(cx.cg.time) as f32 * l.lifeRate;

    l.refEntity.shaderRGBA[3] = c_ftoi(255.0 * c * l.color[3]) as byte;

    l.refEntity.origin[2] = l.pos.trBase[2] - (1.0 - c) * l.pos.trDelta[2];

    l.refEntity.radius = l.radius * (1.0 - c) + 16.0;

    // if the view would be "inside" the sprite, kill the sprite
    // so it doesn't add too much overdraw
    VectorSubtract(&l.refEntity.origin, &cx.cg.refdef.vieworg, &mut delta);
    len = VectorLength(&delta);
    if len < l.radius {
        CG_FreeLocalEntity(cx, le);
        return;
    }

    trap_R_AddRefEntityToScene(&l.refEntity);
}

/// The dlight of an explosion: full for the first half of its life, then
/// fading. `light = (float)(cg.time - startTime) / (endTime - startTime)`.
fn explosion_light(cx: &CgState, le: usize) -> f32 {
    let mut light: f32;
    let l = &cx.cg_localEntities[le];

    light = cx.cg.time.wrapping_sub(l.startTime) as f32 / l.endTime.wrapping_sub(l.startTime) as f32;
    if light < 0.5 {
        light = 1.0;
    } else {
        light = 1.0 - (light - 0.5) * 2.0;
    }
    l.light * light
}

/*
================
CG_AddExplosion
================
*/
fn CG_AddExplosion(cx: Cx, ex: usize) {
    // add the entity
    trap_R_AddRefEntityToScene(&cx.cg_localEntities[ex].refEntity);

    // add the dlight
    if cx.cg_localEntities[ex].light != 0.0 {
        let light = explosion_light(cx, ex);
        let l = &cx.cg_localEntities[ex];
        trap_R_AddLightToScene(&l.refEntity.origin, light, l.lightColor[0], l.lightColor[1], l.lightColor[2]);
    }
}

/*
================
CG_AddSpriteExplosion
================
*/
fn CG_AddSpriteExplosion(cx: Cx, le: usize) {
    let mut re: refEntity_t;
    let mut c: f32;

    re = cx.cg_localEntities[le].refEntity;

    let l = &cx.cg_localEntities[le];
    c = l.endTime.wrapping_sub(cx.cg.time) as f32 / l.endTime.wrapping_sub(l.startTime) as f32;
    if c > 1.0 {
        c = 1.0; // can happen during connection problems
    }

    re.shaderRGBA[0] = 0xff;
    re.shaderRGBA[1] = 0xff;
    re.shaderRGBA[2] = 0xff;
    re.shaderRGBA[3] = c_ftoi(255.0 * c * 0.33) as byte;

    re.reType = RT_SPRITE;
    re.radius = 42.0 * (1.0 - c) + 30.0;

    trap_R_AddRefEntityToScene(&re);

    // add the dlight
    if l.light != 0.0 {
        let light = explosion_light(cx, le);
        let l = &cx.cg_localEntities[le];
        trap_R_AddLightToScene(&re.origin, light, l.lightColor[0], l.lightColor[1], l.lightColor[2]);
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
pub fn CG_AddKamikaze(cx: Cx, le: usize) {
    let mut re: refEntity_t;
    let mut shockwave: refEntity_t;
    let mut c: f32;
    let mut test: vec3_t = [0.0; 3];
    let mut axis: [vec3_t; 3] = [[0.0; 3]; 3];
    let t: c_int;

    re = cx.cg_localEntities[le].refEntity;

    t = cx.cg.time.wrapping_sub(cx.cg_localEntities[le].startTime);
    VectorClear(&mut test);
    AnglesToAxis(&test, &mut axis);

    if t > KAMI_SHOCKWAVE_STARTTIME && t < KAMI_SHOCKWAVE_ENDTIME {
        if cx.cg_localEntities[le].leFlags & LEF_SOUND1 == 0 {
            //			trap_S_StartSound (re->origin, ENTITYNUM_WORLD, CHAN_AUTO, cgs.media.kamikazeExplodeSound );
            trap_S_StartLocalSound(cx.cgs.media.kamikazeExplodeSound, CHAN_AUTO as c_int);
            cx.cg_localEntities[le].leFlags |= LEF_SOUND1;
        }
        // 1st kamikaze shockwave
        shockwave = refEntity_t::default();
        shockwave.hModel = cx.cgs.media.kamikazeShockWave;
        shockwave.reType = RT_MODEL;
        shockwave.shaderTime = re.shaderTime;
        VectorCopy(&re.origin, &mut shockwave.origin);

        c = (t - KAMI_SHOCKWAVE_STARTTIME) as f32 / (KAMI_SHOCKWAVE_ENDTIME - KAMI_SHOCKWAVE_STARTTIME) as f32;
        let s = c * KAMI_SHOCKWAVE_MAXRADIUS as f32 / KAMI_SHOCKWAVEMODEL_RADIUS as f32;
        VectorScale(&axis[0], s, &mut shockwave.axis[0]);
        VectorScale(&axis[1], s, &mut shockwave.axis[1]);
        VectorScale(&axis[2], s, &mut shockwave.axis[2]);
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
        let l = &mut cx.cg_localEntities[le];
        c = l.endTime.wrapping_sub(cx.cg.time) as f32 * l.lifeRate;
        c *= 255.0;
        re.shaderRGBA[0] = c_ftoi(l.color[0] * c) as byte;
        re.shaderRGBA[1] = c_ftoi(l.color[1] * c) as byte;
        re.shaderRGBA[2] = c_ftoi(l.color[2] * c) as byte;
        re.shaderRGBA[3] = c_ftoi(l.color[3] * c) as byte;

        if t < KAMI_IMPLODE_STARTTIME {
            c = (t - KAMI_EXPLODE_STARTTIME) as f32 / (KAMI_IMPLODE_STARTTIME - KAMI_EXPLODE_STARTTIME) as f32;
        } else {
            if l.leFlags & LEF_SOUND2 == 0 {
                //				trap_S_StartSound (re->origin, ENTITYNUM_WORLD, CHAN_AUTO, cgs.media.kamikazeImplodeSound );
                trap_S_StartLocalSound(cx.cgs.media.kamikazeImplodeSound, CHAN_AUTO as c_int);
                l.leFlags |= LEF_SOUND2;
            }
            c = (KAMI_IMPLODE_ENDTIME - t) as f32 / (KAMI_IMPLODE_ENDTIME - KAMI_IMPLODE_STARTTIME) as f32;
        }
        let s = c * KAMI_BOOMSPHERE_MAXRADIUS as f32 / KAMI_BOOMSPHEREMODEL_RADIUS as f32;
        VectorScale(&axis[0], s, &mut re.axis[0]);
        VectorScale(&axis[1], s, &mut re.axis[1]);
        VectorScale(&axis[2], s, &mut re.axis[2]);
        re.nonNormalizedAxes = qtrue;

        trap_R_AddRefEntityToScene(&re);
        // add the dlight
        trap_R_AddLightToScene(&re.origin, c * 1000.0, 1.0, 1.0, c);
    }
    cx.cg_localEntities[le].refEntity = re;

    if t > KAMI_SHOCKWAVE2_STARTTIME && t < KAMI_SHOCKWAVE2_ENDTIME {
        // 2nd kamikaze shockwave
        let l = &mut cx.cg_localEntities[le];
        if l.angles.trBase[0] == 0.0 && l.angles.trBase[1] == 0.0 && l.angles.trBase[2] == 0.0 {
            l.angles.trBase[0] = random() * 360.0;
            l.angles.trBase[1] = random() * 360.0;
            l.angles.trBase[2] = random() * 360.0;
        } else {
            // c = 0 in the C, overwritten below
        }
        shockwave = refEntity_t::default();
        shockwave.hModel = cx.cgs.media.kamikazeShockWave;
        shockwave.reType = RT_MODEL;
        shockwave.shaderTime = re.shaderTime;
        VectorCopy(&re.origin, &mut shockwave.origin);

        test[0] = l.angles.trBase[0];
        test[1] = l.angles.trBase[1];
        test[2] = l.angles.trBase[2];
        AnglesToAxis(&test, &mut axis);

        c = (t - KAMI_SHOCKWAVE2_STARTTIME) as f32 / (KAMI_SHOCKWAVE2_ENDTIME - KAMI_SHOCKWAVE2_STARTTIME) as f32;
        let s = c * KAMI_SHOCKWAVE2_MAXRADIUS as f32 / KAMI_SHOCKWAVEMODEL_RADIUS as f32;
        VectorScale(&axis[0], s, &mut shockwave.axis[0]);
        VectorScale(&axis[1], s, &mut shockwave.axis[1]);
        VectorScale(&axis[2], s, &mut shockwave.axis[2]);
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
pub fn CG_AddInvulnerabilityImpact(cx: Cx, le: usize) {
    trap_R_AddRefEntityToScene(&cx.cg_localEntities[le].refEntity);
}

/*
===================
CG_AddInvulnerabilityJuiced
===================
*/
#[cfg(missionpack)]
pub fn CG_AddInvulnerabilityJuiced(cx: Cx, le: usize) {
    let t: c_int;

    t = cx.cg.time.wrapping_sub(cx.cg_localEntities[le].startTime);
    if t > 3000 {
        let l = &mut cx.cg_localEntities[le];
        l.refEntity.axis[0][0] = 1.0 + 0.3 * (t - 3000) as f32 / 2000.0;
        l.refEntity.axis[1][1] = 1.0 + 0.3 * (t - 3000) as f32 / 2000.0;
        l.refEntity.axis[2][2] = 0.7 + 0.3 * (2000 - (t - 3000)) as f32 / 2000.0;
    }
    if t > 5000 {
        cx.cg_localEntities[le].endTime = 0;
        let origin = cx.cg_localEntities[le].refEntity.origin;
        CG_GibPlayer(cx, &origin);
    } else {
        trap_R_AddRefEntityToScene(&cx.cg_localEntities[le].refEntity);
    }
}

/*
===================
CG_AddRefEntity
===================
*/
#[cfg(missionpack)]
pub fn CG_AddRefEntity(cx: Cx, le: usize) {
    if cx.cg_localEntities[le].endTime < cx.cg.time {
        CG_FreeLocalEntity(cx, le);
        return;
    }
    trap_R_AddRefEntityToScene(&cx.cg_localEntities[le].refEntity);
}

/*
===================
CG_AddScorePlum
===================
*/
const NUMBER_SIZE: c_int = 8;

pub fn CG_AddScorePlum(cx: Cx, le: usize) {
    let mut re: refEntity_t;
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

    re = cx.cg_localEntities[le].refEntity;

    c = cx.cg_localEntities[le].endTime.wrapping_sub(cx.cg.time) as f32 * cx.cg_localEntities[le].lifeRate;

    score = c_ftoi(cx.cg_localEntities[le].radius);
    if score < 0 {
        re.shaderRGBA[0] = 0xff;
        re.shaderRGBA[1] = 0x11;
        re.shaderRGBA[2] = 0x11;
    } else {
        re.shaderRGBA[0] = 0xff;
        re.shaderRGBA[1] = 0xff;
        re.shaderRGBA[2] = 0xff;
        if score >= 50 {
            re.shaderRGBA[1] = 0;
        } else if score >= 20 {
            re.shaderRGBA[0] = 0;
            re.shaderRGBA[1] = 0;
        } else if score >= 10 {
            re.shaderRGBA[2] = 0;
        } else if score >= 2 {
            re.shaderRGBA[0] = 0;
            re.shaderRGBA[2] = 0;
        }
    }
    if c < 0.25 {
        re.shaderRGBA[3] = c_ftoi((255 * 4) as f32 * c) as byte;
    } else {
        re.shaderRGBA[3] = 0xff;
    }

    re.radius = (NUMBER_SIZE / 2) as f32;

    VectorCopy(&cx.cg_localEntities[le].pos.trBase, &mut origin);
    origin[2] += 110.0 - c * 100.0;

    VectorSubtract(&cx.cg.refdef.vieworg, &origin, &mut dir);
    CrossProduct(&dir, &up, &mut vec);
    VectorNormalize(&mut vec);

    let o = origin;
    VectorMA(&o, -10.0 + 20.0 * sin(c * 2.0 * M_PI as f32), &vec, &mut origin);

    // if the view would be "inside" the sprite, kill the sprite
    // so it doesn't add too much overdraw
    VectorSubtract(&origin, &cx.cg.refdef.vieworg, &mut delta);
    len = VectorLength(&delta);
    if len < 20.0 {
        CG_FreeLocalEntity(cx, le);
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
        VectorMA(&origin, (numdigits as f32 / 2.0 - i as f32) * NUMBER_SIZE as f32, &vec, &mut re.origin);
        re.customShader = cx.cgs.media.numberShaders[digits[numdigits - 1 - i] as usize];
        trap_R_AddRefEntityToScene(&re);
    }
    cx.cg_localEntities[le].refEntity = re;
}

//==============================================================================

/*
===================
CG_AddLocalEntities

===================
*/
pub fn CG_AddLocalEntities(cx: Cx) {
    // walk the list backwards, so any new local entities generated
    // (trails, marks, etc) will be present this frame
    let mut i = cx.cg_localEntityList.oldest();
    while let Some(n) = i {
        // grab next now, so if the local entity is freed we
        // still have it
        i = cx.cg_localEntityList.newer(n);
        let le = n;

        if cx.cg.time >= cx.cg_localEntities[le].endTime {
            cx.cg_localEntityList.free(n);
            continue;
        }
        match cx.cg_localEntities[le].leType {
            LE_MARK => {}

            LE_SPRITE_EXPLOSION => CG_AddSpriteExplosion(cx, le),

            LE_EXPLOSION => CG_AddExplosion(cx, le),

            // gibs and brass
            LE_FRAGMENT => CG_AddFragment(cx, le),

            // water bubbles
            LE_MOVE_SCALE_FADE => CG_AddMoveScaleFade(cx, le),

            // teleporters, railtrails
            LE_FADE_RGB => CG_AddFadeRGB(cx, le),

            // gib blood trails
            LE_FALL_SCALE_FADE => CG_AddFallScaleFade(cx, le),

            // rocket trails
            LE_SCALE_FADE => CG_AddScaleFade(cx, le),

            LE_SCOREPLUM => CG_AddScorePlum(cx, le),

            #[cfg(missionpack)]
            LE_KAMIKAZE => CG_AddKamikaze(cx, le),
            #[cfg(missionpack)]
            LE_INVULIMPACT => CG_AddInvulnerabilityImpact(cx, le),
            #[cfg(missionpack)]
            LE_INVULJUICED => CG_AddInvulnerabilityJuiced(cx, le),
            #[cfg(missionpack)]
            LE_SHOWREFENTITY => CG_AddRefEntity(cx, le),

            _ => {
                let t = cx.cg_localEntities[le].leType;
                cg_error!(c"Bad leType: %i", t)
            }
        }
    }
}
