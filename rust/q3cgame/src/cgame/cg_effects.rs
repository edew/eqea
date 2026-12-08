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
#[no_mangle]
pub unsafe extern "C" fn CG_BubbleTrail(start: *mut vec_t, end: *mut vec_t, spacing: f32) {
    let mut move_: vec3_t = [0.0; 3];
    let mut vec: vec3_t = [0.0; 3];
    let len: f32;
    let mut i: c_int;

    if cg_noProjectileTrail.integer != 0 {
        return;
    }

    VectorCopy(start, move_.as_mut_ptr());
    VectorSubtract(end, start, vec.as_mut_ptr());
    len = VectorNormalize(vec.as_mut_ptr());

    // advance a random amount first
    i = rand() % c_ftoi(spacing);
    VectorMA(move_.as_ptr(), i as f32, vec.as_ptr(), move_.as_mut_ptr());

    VectorScale(vec.as_ptr(), spacing, vec.as_mut_ptr());

    while (i as f32) < len {
        let le: *mut localEntity_t;
        let re: *mut refEntity_t;

        le = CG_AllocLocalEntity();
        (*le).leFlags = LEF_PUFF_DONT_SCALE;
        (*le).leType = LE_MOVE_SCALE_FADE;
        (*le).startTime = cg.time;
        (*le).endTime = c_ftoi(cg.time.wrapping_add(1000) as f32 + random() * 250.0);
        (*le).lifeRate = (1.0 / (*le).endTime.wrapping_sub((*le).startTime) as f64) as f32;

        re = &mut (*le).refEntity;
        (*re).shaderTime = cg.time as f32 / 1000.0f32;

        (*re).reType = RT_SPRITE;
        (*re).rotation = 0.0;
        (*re).radius = 3.0;
        (*re).customShader = cgs.media.waterBubbleShader;
        (*re).shaderRGBA[0] = 0xff;
        (*re).shaderRGBA[1] = 0xff;
        (*re).shaderRGBA[2] = 0xff;
        (*re).shaderRGBA[3] = 0xff;

        (*le).color[3] = 1.0;

        (*le).pos.trType = TR_LINEAR;
        (*le).pos.trTime = cg.time;
        VectorCopy(move_.as_ptr(), (*le).pos.trBase.as_mut_ptr());
        (*le).pos.trDelta[0] = (crandom() * 5.0) as f32;
        (*le).pos.trDelta[1] = (crandom() * 5.0) as f32;
        (*le).pos.trDelta[2] = (crandom() * 5.0 + 6.0) as f32;

        VectorAdd(move_.as_ptr(), vec.as_ptr(), move_.as_mut_ptr());

        i = c_ftoi(i as f32 + spacing);
    }
}

/*
=====================
CG_SmokePuff

Adds a smoke puff or blood trail localEntity.
=====================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_SmokePuff(
    p: *const vec_t, vel: *const vec_t, radius: f32, r: f32, g: f32, b: f32, a: f32, duration: f32,
    startTime: c_int, fadeInTime: c_int, leFlags: c_int, hShader: qhandle_t,
) -> *mut localEntity_t {
    static mut seed: c_int = 0x92;
    let le: *mut localEntity_t;
    let re: *mut refEntity_t;
    //	int fadeInTime = startTime + duration / 2;

    le = CG_AllocLocalEntity();
    (*le).leFlags = leFlags;
    (*le).radius = radius;

    re = &mut (*le).refEntity;
    (*re).rotation = Q_random(addr_of_mut!(seed)) * 360.0;
    (*re).radius = radius;
    (*re).shaderTime = startTime as f32 / 1000.0f32;

    (*le).leType = LE_MOVE_SCALE_FADE;
    (*le).startTime = startTime;
    (*le).fadeInTime = fadeInTime;
    (*le).endTime = c_ftoi(startTime as f32 + duration);
    if fadeInTime > startTime {
        (*le).lifeRate = (1.0 / (*le).endTime.wrapping_sub((*le).fadeInTime) as f64) as f32;
    } else {
        (*le).lifeRate = (1.0 / (*le).endTime.wrapping_sub((*le).startTime) as f64) as f32;
    }
    (*le).color[0] = r;
    (*le).color[1] = g;
    (*le).color[2] = b;
    (*le).color[3] = a;

    (*le).pos.trType = TR_LINEAR;
    (*le).pos.trTime = startTime;
    VectorCopy(vel, (*le).pos.trDelta.as_mut_ptr());
    VectorCopy(p, (*le).pos.trBase.as_mut_ptr());

    VectorCopy(p, (*re).origin.as_mut_ptr());
    (*re).customShader = hShader;

    // rage pro can't alpha fade, so use a different shader
    if cgs.glconfig.hardwareType == GLHW_RAGEPRO {
        (*re).customShader = cgs.media.smokePuffRageProShader;
        (*re).shaderRGBA[0] = 0xff;
        (*re).shaderRGBA[1] = 0xff;
        (*re).shaderRGBA[2] = 0xff;
        (*re).shaderRGBA[3] = 0xff;
    } else {
        (*re).shaderRGBA[0] = c_ftoi((*le).color[0] * 255.0) as byte;
        (*re).shaderRGBA[1] = c_ftoi((*le).color[1] * 255.0) as byte;
        (*re).shaderRGBA[2] = c_ftoi((*le).color[2] * 255.0) as byte;
        (*re).shaderRGBA[3] = 0xff;
    }

    (*re).reType = RT_SPRITE;
    (*re).radius = (*le).radius;

    le
}

/*
==================
CG_SpawnEffect

Player teleporting in or out
==================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_SpawnEffect(org: *mut vec_t) {
    let le: *mut localEntity_t;
    let re: *mut refEntity_t;

    le = CG_AllocLocalEntity();
    (*le).leFlags = 0;
    (*le).leType = LE_FADE_RGB;
    (*le).startTime = cg.time;
    (*le).endTime = cg.time.wrapping_add(500);
    (*le).lifeRate = (1.0 / (*le).endTime.wrapping_sub((*le).startTime) as f64) as f32;

    (*le).color = [1.0; 4];

    re = &mut (*le).refEntity;

    (*re).reType = RT_MODEL;
    (*re).shaderTime = cg.time as f32 / 1000.0f32;

    #[cfg(not(missionpack))]
    {
        (*re).customShader = cgs.media.teleportEffectShader;
    }
    (*re).hModel = cgs.media.teleportEffectModel;
    AxisClear((*re).axis.as_mut_ptr());

    VectorCopy(org, (*re).origin.as_mut_ptr());
    #[cfg(missionpack)]
    {
        (*re).origin[2] += 16.0;
    }
    #[cfg(not(missionpack))]
    {
        (*re).origin[2] -= 24.0;
    }
}

/*
===============
CG_LightningBoltBeam
===============
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn CG_LightningBoltBeam(start: *mut vec_t, end: *mut vec_t) {
    let le: *mut localEntity_t;
    let beam: *mut refEntity_t;

    le = CG_AllocLocalEntity();
    (*le).leFlags = 0;
    (*le).leType = LE_SHOWREFENTITY;
    (*le).startTime = cg.time;
    (*le).endTime = cg.time.wrapping_add(50);

    beam = &mut (*le).refEntity;

    VectorCopy(start, (*beam).origin.as_mut_ptr());
    // this is the end point
    VectorCopy(end, (*beam).oldorigin.as_mut_ptr());

    (*beam).reType = RT_LIGHTNING;
    (*beam).customShader = cgs.media.lightningShader;
}

/*
==================
CG_KamikazeEffect
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn CG_KamikazeEffect(org: *mut vec_t) {
    let le: *mut localEntity_t;
    let re: *mut refEntity_t;

    le = CG_AllocLocalEntity();
    (*le).leFlags = 0;
    (*le).leType = LE_KAMIKAZE;
    (*le).startTime = cg.time;
    (*le).endTime = cg.time.wrapping_add(3000); //2250;
    (*le).lifeRate = (1.0 / (*le).endTime.wrapping_sub((*le).startTime) as f64) as f32;

    (*le).color = [1.0; 4];

    VectorClear((*le).angles.trBase.as_mut_ptr());

    re = &mut (*le).refEntity;

    (*re).reType = RT_MODEL;
    (*re).shaderTime = cg.time as f32 / 1000.0f32;

    (*re).hModel = cgs.media.kamikazeEffectModel;

    VectorCopy(org, (*re).origin.as_mut_ptr());
}

/*
==================
CG_ObeliskExplode
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn CG_ObeliskExplode(org: *mut vec_t, _entityNum: c_int) {
    let le: *mut localEntity_t;
    let mut origin: vec3_t = [0.0; 3];

    // create an explosion
    VectorCopy(org, origin.as_mut_ptr());
    origin[2] += 64.0;
    le = CG_MakeExplosion(
        origin.as_mut_ptr(),
        addr_of_mut!(vec3_origin) as *mut vec_t,
        cgs.media.dishFlashModel,
        cgs.media.rocketExplosionShader,
        600,
        qtrue,
    );
    (*le).light = 300.0;
    (*le).lightColor[0] = 1.0;
    (*le).lightColor[1] = 0.75;
    (*le).lightColor[2] = 0.0;
}

/*
==================
CG_ObeliskPain
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn CG_ObeliskPain(org: *mut vec_t) {
    let r: f32;
    let sfx: sfxHandle_t;

    // hit sound
    r = (rand() & 3) as f32;
    if r < 2.0 {
        sfx = cgs.media.obeliskHitSound1;
    } else if r == 2.0 {
        sfx = cgs.media.obeliskHitSound2;
    } else {
        sfx = cgs.media.obeliskHitSound3;
    }
    trap_S_StartSound(org, ENTITYNUM_NONE, CHAN_BODY, sfx);
}

/*
==================
CG_InvulnerabilityImpact
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn CG_InvulnerabilityImpact(org: *mut vec_t, angles: *mut vec_t) {
    let le: *mut localEntity_t;
    let re: *mut refEntity_t;
    let r: c_int;
    let sfx: sfxHandle_t;

    le = CG_AllocLocalEntity();
    (*le).leFlags = 0;
    (*le).leType = LE_INVULIMPACT;
    (*le).startTime = cg.time;
    (*le).endTime = cg.time.wrapping_add(1000);
    (*le).lifeRate = (1.0 / (*le).endTime.wrapping_sub((*le).startTime) as f64) as f32;

    (*le).color = [1.0; 4];

    re = &mut (*le).refEntity;

    (*re).reType = RT_MODEL;
    (*re).shaderTime = cg.time as f32 / 1000.0f32;

    (*re).hModel = cgs.media.invulnerabilityImpactModel;

    VectorCopy(org, (*re).origin.as_mut_ptr());
    AnglesToAxis(angles, (*re).axis.as_mut_ptr());

    r = rand() & 3;
    if r < 2 {
        sfx = cgs.media.invulnerabilityImpactSound1;
    } else if r == 2 {
        sfx = cgs.media.invulnerabilityImpactSound2;
    } else {
        sfx = cgs.media.invulnerabilityImpactSound3;
    }
    trap_S_StartSound(org, ENTITYNUM_NONE, CHAN_BODY, sfx);
}

/*
==================
CG_InvulnerabilityJuiced
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn CG_InvulnerabilityJuiced(org: *mut vec_t) {
    let le: *mut localEntity_t;
    let re: *mut refEntity_t;
    let mut angles: vec3_t = [0.0; 3];

    le = CG_AllocLocalEntity();
    (*le).leFlags = 0;
    (*le).leType = LE_INVULJUICED;
    (*le).startTime = cg.time;
    (*le).endTime = cg.time.wrapping_add(10000);
    (*le).lifeRate = (1.0 / (*le).endTime.wrapping_sub((*le).startTime) as f64) as f32;

    (*le).color = [1.0; 4];

    re = &mut (*le).refEntity;

    (*re).reType = RT_MODEL;
    (*re).shaderTime = cg.time as f32 / 1000.0f32;

    (*re).hModel = cgs.media.invulnerabilityJuicedModel;

    VectorCopy(org, (*re).origin.as_mut_ptr());
    VectorClear(angles.as_mut_ptr());
    AnglesToAxis(angles.as_ptr(), (*re).axis.as_mut_ptr());

    trap_S_StartSound(org, ENTITYNUM_NONE, CHAN_BODY, cgs.media.invulnerabilityJuicedSound);
}

/*
==================
CG_ScorePlum
==================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_ScorePlum(client: c_int, org: *mut vec_t, score: c_int) {
    let le: *mut localEntity_t;
    let re: *mut refEntity_t;
    let mut angles: vec3_t = [0.0; 3];
    static mut lastPos: vec3_t = [0.0; 3];

    // only visualize for the client that scored
    if client != cg.predictedPlayerState.clientNum || cg_scorePlum.integer == 0 {
        return;
    }

    le = CG_AllocLocalEntity();
    (*le).leFlags = 0;
    (*le).leType = LE_SCOREPLUM;
    (*le).startTime = cg.time;
    (*le).endTime = cg.time.wrapping_add(4000);
    (*le).lifeRate = (1.0 / (*le).endTime.wrapping_sub((*le).startTime) as f64) as f32;

    (*le).color = [1.0; 4];
    (*le).radius = score as f32;

    VectorCopy(org, (*le).pos.trBase.as_mut_ptr());
    if *org.add(2) >= lastPos[2] - 20.0 && *org.add(2) <= lastPos[2] + 20.0 {
        (*le).pos.trBase[2] -= 20.0;
    }

    //CG_Printf( "Plum origin %i %i %i -- %i\n", (int)org[0], (int)org[1], (int)org[2], (int)Distance(org, lastPos));
    VectorCopy(org, addr_of_mut!(lastPos) as *mut vec_t);

    re = &mut (*le).refEntity;

    (*re).reType = RT_SPRITE;
    (*re).radius = 16.0;

    VectorClear(angles.as_mut_ptr());
    AnglesToAxis(angles.as_ptr(), (*re).axis.as_mut_ptr());
}

/*
====================
CG_MakeExplosion
====================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_MakeExplosion(
    origin: *mut vec_t, dir: *mut vec_t, hModel: qhandle_t, shader: qhandle_t, msec: c_int, isSprite: qboolean,
) -> *mut localEntity_t {
    let ang: f32;
    let ex: *mut localEntity_t;
    let offset: c_int;
    let mut tmpVec: vec3_t = [0.0; 3];
    let mut newOrigin: vec3_t = [0.0; 3];

    if msec <= 0 {
        CG_Error(c!("CG_MakeExplosion: msec = %i"), msec);
    }

    // skew the time a bit so they aren't all in sync
    offset = rand() & 63;

    ex = CG_AllocLocalEntity();
    if isSprite != 0 {
        (*ex).leType = LE_SPRITE_EXPLOSION;

        // randomly rotate sprite orientation
        (*ex).refEntity.rotation = (rand() % 360) as f32;
        VectorScale(dir, 16.0, tmpVec.as_mut_ptr());
        VectorAdd(tmpVec.as_ptr(), origin, newOrigin.as_mut_ptr());
    } else {
        (*ex).leType = LE_EXPLOSION;
        VectorCopy(origin, newOrigin.as_mut_ptr());

        // set axis with random rotate
        if dir.is_null() {
            AxisClear((*ex).refEntity.axis.as_mut_ptr());
        } else {
            ang = (rand() % 360) as f32;
            VectorCopy(dir, (*ex).refEntity.axis[0].as_mut_ptr());
            RotateAroundDirection((*ex).refEntity.axis.as_mut_ptr(), ang);
        }
    }

    (*ex).startTime = cg.time.wrapping_sub(offset);
    (*ex).endTime = (*ex).startTime.wrapping_add(msec);

    // bias the time so all shader effects start correctly
    (*ex).refEntity.shaderTime = (*ex).startTime as f32 / 1000.0f32;

    (*ex).refEntity.hModel = hModel;
    (*ex).refEntity.customShader = shader;

    // set origin
    VectorCopy(newOrigin.as_ptr(), (*ex).refEntity.origin.as_mut_ptr());
    VectorCopy(newOrigin.as_ptr(), (*ex).refEntity.oldorigin.as_mut_ptr());

    (*ex).color[0] = 1.0;
    (*ex).color[1] = 1.0;
    (*ex).color[2] = 1.0;

    ex
}

/*
=================
CG_Bleed

This is the spurt of blood when a character gets hit
=================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_Bleed(origin: *mut vec_t, entityNum: c_int) {
    let ex: *mut localEntity_t;

    if cg_blood.integer == 0 {
        return;
    }

    ex = CG_AllocLocalEntity();
    (*ex).leType = LE_EXPLOSION;

    (*ex).startTime = cg.time;
    (*ex).endTime = (*ex).startTime.wrapping_add(500);

    VectorCopy(origin, (*ex).refEntity.origin.as_mut_ptr());
    (*ex).refEntity.reType = RT_SPRITE;
    (*ex).refEntity.rotation = (rand() % 360) as f32;
    (*ex).refEntity.radius = 24.0;

    (*ex).refEntity.customShader = cgs.media.bloodExplosionShader;

    // don't show player's own blood in view
    if entityNum == (*cg.snap).ps.clientNum {
        (*ex).refEntity.renderfx |= RF_THIRD_PERSON;
    }
}

/*
==================
CG_LaunchGib
==================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_LaunchGib(origin: *mut vec_t, velocity: *mut vec_t, hModel: qhandle_t) {
    let le: *mut localEntity_t;
    let re: *mut refEntity_t;

    le = CG_AllocLocalEntity();
    re = &mut (*le).refEntity;

    (*le).leType = LE_FRAGMENT;
    (*le).startTime = cg.time;
    (*le).endTime = c_ftoi((*le).startTime.wrapping_add(5000) as f32 + random() * 3000.0);

    VectorCopy(origin, (*re).origin.as_mut_ptr());
    AxisCopy(addr_of!(axisDefault) as *const _, (*re).axis.as_mut_ptr());
    (*re).hModel = hModel;

    (*le).pos.trType = TR_GRAVITY;
    VectorCopy(origin, (*le).pos.trBase.as_mut_ptr());
    VectorCopy(velocity, (*le).pos.trDelta.as_mut_ptr());
    (*le).pos.trTime = cg.time;

    (*le).bounceFactor = 0.6f32;

    (*le).leBounceSoundType = LEBS_BLOOD;
    (*le).leMarkType = LEMT_BLOOD;
}

/*
===================
CG_GibPlayer

Generated a bunch of gibs launching out from the bodies location
===================
*/
const GIB_VELOCITY: f64 = 250.0;
const GIB_JUMP: f64 = 250.0;

/// `velocity[0..2] = crandom()*GIB_VELOCITY, ..., GIB_JUMP + crandom()*GIB_VELOCITY`
unsafe fn gib_velocity(velocity: &mut vec3_t) {
    velocity[0] = (crandom() * GIB_VELOCITY) as f32;
    velocity[1] = (crandom() * GIB_VELOCITY) as f32;
    velocity[2] = (GIB_JUMP + crandom() * GIB_VELOCITY) as f32;
}

#[no_mangle]
pub unsafe extern "C" fn CG_GibPlayer(playerOrigin: *mut vec_t) {
    let mut origin: vec3_t = [0.0; 3];
    let mut velocity: vec3_t = [0.0; 3];

    if cg_blood.integer == 0 {
        return;
    }

    VectorCopy(playerOrigin, origin.as_mut_ptr());
    gib_velocity(&mut velocity);
    if rand() & 1 != 0 {
        CG_LaunchGib(origin.as_mut_ptr(), velocity.as_mut_ptr(), cgs.media.gibSkull);
    } else {
        CG_LaunchGib(origin.as_mut_ptr(), velocity.as_mut_ptr(), cgs.media.gibBrain);
    }

    // allow gibs to be turned off for speed
    if cg_gibs.integer == 0 {
        return;
    }

    for model in [
        cgs.media.gibAbdomen,
        cgs.media.gibArm,
        cgs.media.gibChest,
        cgs.media.gibFist,
        cgs.media.gibFoot,
        cgs.media.gibForearm,
        cgs.media.gibIntestine,
        cgs.media.gibLeg,
        cgs.media.gibLeg,
    ] {
        VectorCopy(playerOrigin, origin.as_mut_ptr());
        gib_velocity(&mut velocity);
        CG_LaunchGib(origin.as_mut_ptr(), velocity.as_mut_ptr(), model);
    }
}

/*
==================
CG_LaunchGib
==================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_LaunchExplode(origin: *mut vec_t, velocity: *mut vec_t, hModel: qhandle_t) {
    let le: *mut localEntity_t;
    let re: *mut refEntity_t;

    le = CG_AllocLocalEntity();
    re = &mut (*le).refEntity;

    (*le).leType = LE_FRAGMENT;
    (*le).startTime = cg.time;
    (*le).endTime = c_ftoi((*le).startTime.wrapping_add(10000) as f32 + random() * 6000.0);

    VectorCopy(origin, (*re).origin.as_mut_ptr());
    AxisCopy(addr_of!(axisDefault) as *const _, (*re).axis.as_mut_ptr());
    (*re).hModel = hModel;

    (*le).pos.trType = TR_GRAVITY;
    VectorCopy(origin, (*le).pos.trBase.as_mut_ptr());
    VectorCopy(velocity, (*le).pos.trDelta.as_mut_ptr());
    (*le).pos.trTime = cg.time;

    (*le).bounceFactor = 0.1f32;

    (*le).leBounceSoundType = LEBS_BRASS;
    (*le).leMarkType = LEMT_NONE;
}

const EXP_VELOCITY: f64 = 100.0;
const EXP_JUMP: f64 = 150.0;
/*
===================
CG_GibPlayer

Generated a bunch of gibs launching out from the bodies location
===================
*/
#[no_mangle]
pub unsafe extern "C" fn CG_BigExplode(playerOrigin: *mut vec_t) {
    let mut origin: vec3_t = [0.0; 3];
    let mut velocity: vec3_t = [0.0; 3];

    if cg_blood.integer == 0 {
        return;
    }

    // the horizontal scale of each of the five: crandom()*EXP_VELOCITY,
    // then *1.5, *2.0, *2.5
    for k in [None, None, Some(1.5), Some(2.0), Some(2.5)] {
        VectorCopy(playerOrigin, origin.as_mut_ptr());
        match k {
            None => {
                velocity[0] = (crandom() * EXP_VELOCITY) as f32;
                velocity[1] = (crandom() * EXP_VELOCITY) as f32;
            }
            Some(s) => {
                velocity[0] = (crandom() * EXP_VELOCITY * s) as f32;
                velocity[1] = (crandom() * EXP_VELOCITY * s) as f32;
            }
        }
        velocity[2] = (EXP_JUMP + crandom() * EXP_VELOCITY) as f32;
        CG_LaunchExplode(origin.as_mut_ptr(), velocity.as_mut_ptr(), cgs.media.smoke2);
    }
}
