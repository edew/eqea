//! cg_effects.c: these functions generate localentities, usually as a
//! result of event processing: bubble trails, smoke puffs, the teleport
//! effect, score plums, explosions, blood spurts, gibs; missionpack's
//! lightning beam, kamikaze, obelisk and invulnerability effects.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
//!
//! Found in the C: nothing undefined.

use super::*;

/*
==================
CG_BubbleTrail

Bullets shot underwater
==================
*/
pub fn CG_BubbleTrail(cx: Cx, start: &vec3_t, end: &vec3_t, spacing: f32) {
    let mut move_: vec3_t = [0.0; 3];
    let mut vec: vec3_t = [0.0; 3];
    let len: f32;
    let mut i: c_int;

    if cx.cv.cg_noProjectileTrail.integer != 0 {
        return;
    }

    VectorCopy(start, &mut move_);
    VectorSubtract(end, start, &mut vec);
    len = VectorNormalize(&mut vec);

    // advance a random amount first
    i = rand() % c_ftoi(spacing);
    let m = move_;
    VectorMA(&m, i as f32, &vec, &mut move_);

    let v = vec;
    VectorScale(&v, spacing, &mut vec);

    while (i as f32) < len {
        let le: usize;

        le = CG_AllocLocalEntity(cx);
        let time = cx.cg.time;
        let bubble = cx.cgs.media.waterBubbleShader;
        let l = &mut cx.cg_localEntities[le];
        l.leFlags = LEF_PUFF_DONT_SCALE;
        l.leType = LE_MOVE_SCALE_FADE;
        l.startTime = time;
        l.endTime = c_ftoi(time.wrapping_add(1000) as f32 + random() * 250.0);
        l.lifeRate = 1.0 / l.endTime.wrapping_sub(l.startTime) as f32;

        let re = &mut l.refEntity;
        re.shaderTime = time as f32 / 1000.0f32;

        re.reType = RT_SPRITE;
        re.rotation = 0.0;
        re.radius = 3.0;
        re.customShader = bubble;
        re.shaderRGBA[0] = 0xff;
        re.shaderRGBA[1] = 0xff;
        re.shaderRGBA[2] = 0xff;
        re.shaderRGBA[3] = 0xff;

        l.color[3] = 1.0;

        l.pos.trType = TR_LINEAR;
        l.pos.trTime = time;
        VectorCopy(&move_, &mut l.pos.trBase);
        l.pos.trDelta[0] = crandom() * 5.0;
        l.pos.trDelta[1] = crandom() * 5.0;
        l.pos.trDelta[2] = crandom() * 5.0 + 6.0;

        let m = move_;
        VectorAdd(&m, &vec, &mut move_);

        i = c_ftoi(i as f32 + spacing);
    }
}

/*
=====================
CG_SmokePuff

Adds a smoke puff or blood trail localEntity.
=====================
*/

pub fn CG_SmokePuff(
    cx: Cx,
    p: &vec3_t,
    vel: &vec3_t,
    radius: f32,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
    duration: f32,
    startTime: c_int,
    fadeInTime: c_int,
    leFlags: c_int,
    hShader: qhandle_t,
) -> usize {
    let le: usize;
    //	int fadeInTime = startTime + duration / 2;

    le = CG_AllocLocalEntity(cx);
    let rotation = Q_random(&mut cx.CG_SmokePuff_seed) * 360.0;
    let l = &mut cx.cg_localEntities[le];
    l.leFlags = leFlags;
    l.radius = radius;

    l.refEntity.rotation = rotation;
    l.refEntity.radius = radius;
    l.refEntity.shaderTime = startTime as f32 / 1000.0f32;

    l.leType = LE_MOVE_SCALE_FADE;
    l.startTime = startTime;
    l.fadeInTime = fadeInTime;
    l.endTime = c_ftoi(startTime as f32 + duration);
    if fadeInTime > startTime {
        l.lifeRate = 1.0 / l.endTime.wrapping_sub(l.fadeInTime) as f32;
    } else {
        l.lifeRate = 1.0 / l.endTime.wrapping_sub(l.startTime) as f32;
    }
    l.color[0] = r;
    l.color[1] = g;
    l.color[2] = b;
    l.color[3] = a;

    l.pos.trType = TR_LINEAR;
    l.pos.trTime = startTime;
    VectorCopy(vel, &mut l.pos.trDelta);
    VectorCopy(p, &mut l.pos.trBase);

    VectorCopy(p, &mut l.refEntity.origin);
    l.refEntity.customShader = hShader;

    l.refEntity.shaderRGBA[0] = c_ftoi(l.color[0] * 255.0) as byte;
    l.refEntity.shaderRGBA[1] = c_ftoi(l.color[1] * 255.0) as byte;
    l.refEntity.shaderRGBA[2] = c_ftoi(l.color[2] * 255.0) as byte;
    l.refEntity.shaderRGBA[3] = 0xff;

    l.refEntity.reType = RT_SPRITE;
    l.refEntity.radius = l.radius;

    le
}

/*
==================
CG_SpawnEffect

Player teleporting in or out
==================
*/
pub fn CG_SpawnEffect(cx: Cx, org: &vec3_t) {
    let le: usize;

    le = CG_AllocLocalEntity(cx);
    let time = cx.cg.time;
    let l = &mut cx.cg_localEntities[le];
    l.leFlags = 0;
    l.leType = LE_FADE_RGB;
    l.startTime = time;
    l.endTime = time.wrapping_add(500);
    l.lifeRate = 1.0 / l.endTime.wrapping_sub(l.startTime) as f32;

    l.color = [1.0; 4];

    let re = &mut l.refEntity;

    re.reType = RT_MODEL;
    re.shaderTime = time as f32 / 1000.0f32;

    #[cfg(not(missionpack))]
    {
        re.customShader = cx.cgs.media.teleportEffectShader;
    }
    re.hModel = cx.cgs.media.teleportEffectModel;
    AxisClear(&mut re.axis);

    VectorCopy(org, &mut re.origin);
    #[cfg(missionpack)]
    {
        re.origin[2] += 16.0;
    }
    #[cfg(not(missionpack))]
    {
        re.origin[2] -= 24.0;
    }
}

/*
===============
CG_LightningBoltBeam
===============
*/
#[cfg(missionpack)]
pub fn CG_LightningBoltBeam(cx: Cx, start: &vec3_t, end: &vec3_t) {
    let le: usize;

    le = CG_AllocLocalEntity(cx);
    let time = cx.cg.time;
    let l = &mut cx.cg_localEntities[le];
    l.leFlags = 0;
    l.leType = LE_SHOWREFENTITY;
    l.startTime = time;
    l.endTime = time.wrapping_add(50);

    let beam = &mut l.refEntity;

    VectorCopy(start, &mut beam.origin);
    // this is the end point
    VectorCopy(end, &mut beam.oldorigin);

    beam.reType = RT_LIGHTNING;
    beam.customShader = cx.cgs.media.lightningShader;
}

/*
==================
CG_KamikazeEffect
==================
*/
#[cfg(missionpack)]
pub fn CG_KamikazeEffect(cx: Cx, org: &vec3_t) {
    let le: usize;

    le = CG_AllocLocalEntity(cx);
    let time = cx.cg.time;
    let l = &mut cx.cg_localEntities[le];
    l.leFlags = 0;
    l.leType = LE_KAMIKAZE;
    l.startTime = time;
    l.endTime = time.wrapping_add(3000); //2250;
    l.lifeRate = 1.0 / l.endTime.wrapping_sub(l.startTime) as f32;

    l.color = [1.0; 4];

    VectorClear(&mut l.angles.trBase);

    let re = &mut l.refEntity;

    re.reType = RT_MODEL;
    re.shaderTime = time as f32 / 1000.0f32;

    re.hModel = cx.cgs.media.kamikazeEffectModel;

    VectorCopy(org, &mut re.origin);
}

/*
==================
CG_ObeliskExplode
==================
*/
#[cfg(missionpack)]
pub fn CG_ObeliskExplode(cx: Cx, org: &vec3_t, _entityNum: c_int) {
    let le: usize;
    let mut origin: vec3_t = [0.0; 3];

    // create an explosion
    VectorCopy(org, &mut origin);
    origin[2] += 64.0;
    let (model, shader) = (cx.cgs.media.dishFlashModel, cx.cgs.media.rocketExplosionShader);
    le = CG_MakeExplosion(cx, &origin, Some(&vec3_origin), model, shader, 600, qtrue);
    let l = &mut cx.cg_localEntities[le];
    l.light = 300.0;
    l.lightColor[0] = 1.0;
    l.lightColor[1] = 0.75;
    l.lightColor[2] = 0.0;
}

/*
==================
CG_ObeliskPain
==================
*/
#[cfg(missionpack)]
pub fn CG_ObeliskPain(cx: Cx, org: &vec3_t) {
    let r: f32;
    let sfx: sfxHandle_t;

    // hit sound
    r = (rand() & 3) as f32;
    if r < 2.0 {
        sfx = cx.cgs.media.obeliskHitSound1;
    } else if r == 2.0 {
        sfx = cx.cgs.media.obeliskHitSound2;
    } else {
        sfx = cx.cgs.media.obeliskHitSound3;
    }
    trap_S_StartSound(Some(org), ENTITYNUM_NONE, CHAN_BODY as c_int, sfx);
}

/*
==================
CG_InvulnerabilityImpact
==================
*/
#[cfg(missionpack)]
pub fn CG_InvulnerabilityImpact(cx: Cx, org: &vec3_t, angles: &vec3_t) {
    let le: usize;
    let r: c_int;
    let sfx: sfxHandle_t;

    le = CG_AllocLocalEntity(cx);
    let time = cx.cg.time;
    let l = &mut cx.cg_localEntities[le];
    l.leFlags = 0;
    l.leType = LE_INVULIMPACT;
    l.startTime = time;
    l.endTime = time.wrapping_add(1000);
    l.lifeRate = 1.0 / l.endTime.wrapping_sub(l.startTime) as f32;

    l.color = [1.0; 4];

    let re = &mut l.refEntity;

    re.reType = RT_MODEL;
    re.shaderTime = time as f32 / 1000.0f32;

    re.hModel = cx.cgs.media.invulnerabilityImpactModel;

    VectorCopy(org, &mut re.origin);
    AnglesToAxis(angles, &mut re.axis);

    r = rand() & 3;
    if r < 2 {
        sfx = cx.cgs.media.invulnerabilityImpactSound1;
    } else if r == 2 {
        sfx = cx.cgs.media.invulnerabilityImpactSound2;
    } else {
        sfx = cx.cgs.media.invulnerabilityImpactSound3;
    }
    trap_S_StartSound(Some(org), ENTITYNUM_NONE, CHAN_BODY as c_int, sfx);
}

/*
==================
CG_InvulnerabilityJuiced
==================
*/
#[cfg(missionpack)]
pub fn CG_InvulnerabilityJuiced(cx: Cx, org: &vec3_t) {
    let le: usize;
    let mut angles: vec3_t = [0.0; 3];

    le = CG_AllocLocalEntity(cx);
    let time = cx.cg.time;
    let l = &mut cx.cg_localEntities[le];
    l.leFlags = 0;
    l.leType = LE_INVULJUICED;
    l.startTime = time;
    l.endTime = time.wrapping_add(10000);
    l.lifeRate = 1.0 / l.endTime.wrapping_sub(l.startTime) as f32;

    l.color = [1.0; 4];

    let re = &mut l.refEntity;

    re.reType = RT_MODEL;
    re.shaderTime = time as f32 / 1000.0f32;

    re.hModel = cx.cgs.media.invulnerabilityJuicedModel;

    VectorCopy(org, &mut re.origin);
    VectorClear(&mut angles);
    AnglesToAxis(&angles, &mut re.axis);

    trap_S_StartSound(Some(org), ENTITYNUM_NONE, CHAN_BODY as c_int, cx.cgs.media.invulnerabilityJuicedSound);
}

/*
==================
CG_ScorePlum
==================
*/

pub fn CG_ScorePlum(cx: Cx, client: c_int, org: &vec3_t, score: c_int) {
    let le: usize;
    let mut angles: vec3_t = [0.0; 3];

    // only visualize for the client that scored
    if client != cx.cg.predictedPlayerState.clientNum || cx.cv.cg_scorePlum.integer == 0 {
        return;
    }

    le = CG_AllocLocalEntity(cx);
    let time = cx.cg.time;
    let lastPos = cx.CG_ScorePlum_lastPos;
    let l = &mut cx.cg_localEntities[le];
    l.leFlags = 0;
    l.leType = LE_SCOREPLUM;
    l.startTime = time;
    l.endTime = time.wrapping_add(4000);
    l.lifeRate = 1.0 / l.endTime.wrapping_sub(l.startTime) as f32;

    l.color = [1.0; 4];
    l.radius = score as f32;

    VectorCopy(org, &mut l.pos.trBase);
    if org[2] >= lastPos[2] - 20.0 && org[2] <= lastPos[2] + 20.0 {
        l.pos.trBase[2] -= 20.0;
    }

    //CG_Printf( "Plum origin %i %i %i -- %i\n", (int)org[0], (int)org[1], (int)org[2], (int)Distance(org, lastPos));
    VectorCopy(org, &mut cx.CG_ScorePlum_lastPos);

    let re = &mut l.refEntity;

    re.reType = RT_SPRITE;
    re.radius = 16.0;

    VectorClear(&mut angles);
    AnglesToAxis(&angles, &mut re.axis);
}

/*
====================
CG_MakeExplosion
====================
*/
pub fn CG_MakeExplosion(
    cx: Cx,
    origin: &vec3_t,
    dir: Option<&vec3_t>,
    hModel: qhandle_t,
    shader: qhandle_t,
    msec: c_int,
    isSprite: qboolean,
) -> usize {
    let ang: f32;
    let ex: usize;
    let offset: c_int;
    let mut tmpVec: vec3_t = [0.0; 3];
    let mut newOrigin: vec3_t = [0.0; 3];

    if msec <= 0 {
        cg_error!(c"CG_MakeExplosion: msec = %i", msec);
    }

    // skew the time a bit so they aren't all in sync
    offset = rand() & 63;

    ex = CG_AllocLocalEntity(cx);
    let time = cx.cg.time;
    let e = &mut cx.cg_localEntities[ex];
    if isSprite != 0 {
        e.leType = LE_SPRITE_EXPLOSION;

        // randomly rotate sprite orientation
        e.refEntity.rotation = (rand() % 360) as f32;
        // the C dereferences dir here: a NULL one is a crash
        VectorScale(dir.unwrap_or(&vec3_origin), 16.0, &mut tmpVec);
        VectorAdd(&tmpVec, origin, &mut newOrigin);
    } else {
        e.leType = LE_EXPLOSION;
        VectorCopy(origin, &mut newOrigin);

        // set axis with random rotate
        match dir {
            None => AxisClear(&mut e.refEntity.axis),
            Some(dir) => {
                ang = (rand() % 360) as f32;
                VectorCopy(dir, &mut e.refEntity.axis[0]);
                RotateAroundDirection(&mut e.refEntity.axis, ang);
            }
        }
    }

    e.startTime = time.wrapping_sub(offset);
    e.endTime = e.startTime.wrapping_add(msec);

    // bias the time so all shader effects start correctly
    e.refEntity.shaderTime = e.startTime as f32 / 1000.0f32;

    e.refEntity.hModel = hModel;
    e.refEntity.customShader = shader;

    // set origin
    VectorCopy(&newOrigin, &mut e.refEntity.origin);
    VectorCopy(&newOrigin, &mut e.refEntity.oldorigin);

    e.color[0] = 1.0;
    e.color[1] = 1.0;
    e.color[2] = 1.0;

    ex
}

/*
=================
CG_Bleed

This is the spurt of blood when a character gets hit
=================
*/
pub fn CG_Bleed(cx: Cx, origin: &vec3_t, entityNum: c_int) {
    let ex: usize;

    if cx.cv.cg_blood.integer == 0 {
        return;
    }

    ex = CG_AllocLocalEntity(cx);
    let time = cx.cg.time;
    let clientNum = cx.cg.snap().ps.clientNum;
    let shader = cx.cgs.media.bloodExplosionShader;
    let e = &mut cx.cg_localEntities[ex];
    e.leType = LE_EXPLOSION;

    e.startTime = time;
    e.endTime = e.startTime.wrapping_add(500);

    VectorCopy(origin, &mut e.refEntity.origin);
    e.refEntity.reType = RT_SPRITE;
    e.refEntity.rotation = (rand() % 360) as f32;
    e.refEntity.radius = 24.0;

    e.refEntity.customShader = shader;

    // don't show player's own blood in view
    if entityNum == clientNum {
        e.refEntity.renderfx |= RF_THIRD_PERSON;
    }
}

/*
==================
CG_LaunchGib
==================
*/
pub fn CG_LaunchGib(cx: Cx, origin: &vec3_t, velocity: &vec3_t, hModel: qhandle_t) {
    let le: usize;

    le = CG_AllocLocalEntity(cx);
    let time = cx.cg.time;
    let l = &mut cx.cg_localEntities[le];
    let re = &mut l.refEntity;

    l.leType = LE_FRAGMENT;
    l.startTime = time;
    l.endTime = c_ftoi(l.startTime.wrapping_add(5000) as f32 + random() * 3000.0);

    VectorCopy(origin, &mut re.origin);
    AxisCopy(&axisDefault, &mut re.axis);
    re.hModel = hModel;

    l.pos.trType = TR_GRAVITY;
    VectorCopy(origin, &mut l.pos.trBase);
    VectorCopy(velocity, &mut l.pos.trDelta);
    l.pos.trTime = time;

    l.bounceFactor = 0.6f32;

    l.leBounceSoundType = LEBS_BLOOD;
    l.leMarkType = LEMT_BLOOD;
}

/*
===================
CG_GibPlayer

Generated a bunch of gibs launching out from the bodies location
===================
*/
const GIB_VELOCITY: f32 = 250.0;
const GIB_JUMP: f32 = 250.0;

/// `velocity[0..2] = crandom()*GIB_VELOCITY, ..., GIB_JUMP + crandom()*GIB_VELOCITY`
fn gib_velocity(velocity: &mut vec3_t) {
    velocity[0] = crandom() * GIB_VELOCITY;
    velocity[1] = crandom() * GIB_VELOCITY;
    velocity[2] = GIB_JUMP + crandom() * GIB_VELOCITY;
}

pub fn CG_GibPlayer(cx: Cx, playerOrigin: &vec3_t) {
    let mut origin: vec3_t = [0.0; 3];
    let mut velocity: vec3_t = [0.0; 3];

    if cx.cv.cg_blood.integer == 0 {
        return;
    }

    VectorCopy(playerOrigin, &mut origin);
    gib_velocity(&mut velocity);
    if rand() & 1 != 0 {
        let m = cx.cgs.media.gibSkull;
        CG_LaunchGib(cx, &origin, &velocity, m);
    } else {
        let m = cx.cgs.media.gibBrain;
        CG_LaunchGib(cx, &origin, &velocity, m);
    }

    // allow gibs to be turned off for speed
    if cx.cv.cg_gibs.integer == 0 {
        return;
    }

    for model in [
        cx.cgs.media.gibAbdomen,
        cx.cgs.media.gibArm,
        cx.cgs.media.gibChest,
        cx.cgs.media.gibFist,
        cx.cgs.media.gibFoot,
        cx.cgs.media.gibForearm,
        cx.cgs.media.gibIntestine,
        cx.cgs.media.gibLeg,
        cx.cgs.media.gibLeg,
    ] {
        VectorCopy(playerOrigin, &mut origin);
        gib_velocity(&mut velocity);
        CG_LaunchGib(cx, &origin, &velocity, model);
    }
}
