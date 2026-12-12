//! cg_weapons.c: events and effects dealing with weapons. Registering the
//! weapons' and items' media; the brass, smoke, rail and plasma trails; the
//! weapon on a player model and in the player's view (barrel spin, flash,
//! lightning bolt); weapon selection; and the fire, impact, shotgun and
//! bullet events.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
//!
//! Found in the C (ported as they are):
//! - CG_RegisterItemVisuals clears `sizeof( &itemInfo )` bytes, a pointer's
//!   8, not the itemInfo_t: only `registered` and `models[0]`.
//! - CG_MissileHitWall's `default:` is the case before WP_LIGHTNING: in
//!   baseq3 an unknown weapon hits like the lightning gun, in missionpack
//!   like the nailgun. Missionpack's chaingun picks a hit sound by the
//!   impact type and then overwrites it with a ricochet.
//! - CG_SpawnRailTrail sets `railgunFlash` to true only once it is true.
//! - CG_RailTrail lowers its `start` in place: CG_AddPlayerWeapon's flash
//!   origin, which the flash's dlight then uses.
//! - The railgun refire shading in CG_AddPlayerWeapon puts
//!   `255 * ( 1.0 - f )` in a byte, out of range for a negative weaponTime;
//!   the QVM converts it through int (OP_CVFI) and keeps the low byte, as
//!   `c_ftoi(..) as byte` does here.

use super::*;

/// `MAKERGB( v, r, g, b )`
#[inline(always)]
fn MAKERGB(v: &mut vec3_t, r: f32, g: f32, b: f32) {
    v[0] = r;
    v[1] = g;
    v[2] = b;
}

/// `x[i] = o[0] * v[0][i] + o[1] * v[1][i] + o[2] * v[2][i]`, the
/// brass and trail offsets and velocities, in float
#[inline(always)]
fn rotate(o: &vec3_t, v: &[vec3_t; 3], x: &mut vec3_t) {
    x[0] = o[0] * v[0][0] + o[1] * v[1][0] + o[2] * v[2][0];
    x[1] = o[0] * v[0][1] + o[1] * v[1][1] + o[2] * v[2][1];
    x[2] = o[0] * v[0][2] + o[1] * v[1][2] + o[2] * v[2][2];
}

/// the all-zero weaponInfo_t (the C's memset)
const ZERO_WEAPON_INFO: weaponInfo_t = weaponInfo_t {
    registered: 0,
    item: Idx::NONE,
    handsModel: 0,
    weaponModel: 0,
    barrelModel: 0,
    flashModel: 0,
    weaponMidpoint: [0.0; 3],
    flashDlight: 0.0,
    flashDlightColor: [0.0; 3],
    flashSound: [0; 4],
    weaponIcon: 0,
    ammoIcon: 0,
    ammoModel: 0,
    missileModel: 0,
    missileSound: 0,
    missileTrailFunc: None,
    missileDlight: 0.0,
    missileDlightColor: [0.0; 3],
    missileRenderfx: 0,
    ejectBrassFunc: None,
    trailRadius: 0.0,
    wiTrailTime: 0.0,
    readySound: 0,
    firingSound: 0,
    loopFireSound: 0,
};

fn CG_MachineGunEjectBrass(cx: Cx, cent: EntRef) {
    let mut velocity: vec3_t = [0.0; 3];
    let mut xvelocity: vec3_t = [0.0; 3];
    let mut offset: vec3_t = [0.0; 3];
    let mut xoffset: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let mut delta: vec3_t = [0.0; 3];
    let mut waterScale: f32 = 1.0;
    let mut v: [vec3_t; 3] = [[0.0; 3]; 3];

    if cx.cv.cg_brassTime.integer <= 0 {
        return;
    }

    let le = CG_AllocLocalEntity(cx);
    let time = cx.cg.time;
    let brassTime = cx.cv.cg_brassTime.integer;

    velocity[0] = 0.0;
    velocity[1] = -50.0 + 40.0 * crandom();
    velocity[2] = 100.0 + 50.0 * crandom();

    {
        let l = &mut cx.cg_localEntities[le];
        l.leType = LE_FRAGMENT;
        l.startTime = time;
        l.endTime = c_ftoi(l.startTime.wrapping_add(brassTime) as f32 + (brassTime / 4) as f32 * random());

        l.pos.trType = TR_GRAVITY;
        l.pos.trTime = time.wrapping_sub(rand() & 15);
    }

    let (lerpAngles, lerpOrigin) = {
        let c = cx.cent(cent);
        (c.lerpAngles, c.lerpOrigin)
    };
    AnglesToAxis(&lerpAngles, &mut v);

    offset[0] = 8.0;
    offset[1] = -4.0;
    offset[2] = 24.0;

    rotate(&offset, &v, &mut xoffset);
    VectorAdd(&lerpOrigin, &xoffset, &mut origin);

    if CG_PointContents(cx, &origin, -1) & CONTENTS_WATER != 0 {
        waterScale = 0.10;
    }

    rotate(&velocity, &v, &mut xvelocity);
    VectorScale(&xvelocity, waterScale, &mut delta);

    let hModel = cx.cgs.media.machinegunBrassModel;
    let l = &mut cx.cg_localEntities[le];
    l.refEntity.origin = origin;
    l.pos.trBase = origin;
    l.pos.trDelta = delta;

    AxisCopy(&axisDefault, &mut l.refEntity.axis);
    l.refEntity.hModel = hModel;

    l.bounceFactor = 0.4 * waterScale;

    l.angles.trType = TR_LINEAR;
    l.angles.trTime = time;
    l.angles.trBase[0] = (rand() & 31) as f32;
    l.angles.trBase[1] = (rand() & 31) as f32;
    l.angles.trBase[2] = (rand() & 31) as f32;
    l.angles.trDelta[0] = 2.0;
    l.angles.trDelta[1] = 1.0;
    l.angles.trDelta[2] = 0.0;

    l.leFlags = LEF_TUMBLE;
    l.leBounceSoundType = LEBS_BRASS;
    l.leMarkType = LEMT_NONE;
}

fn CG_ShotgunEjectBrass(cx: Cx, cent: EntRef) {
    let mut velocity: vec3_t = [0.0; 3];
    let mut xvelocity: vec3_t = [0.0; 3];
    let mut offset: vec3_t = [0.0; 3];
    let mut xoffset: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let mut delta: vec3_t = [0.0; 3];
    let mut v: [vec3_t; 3] = [[0.0; 3]; 3];
    let mut i: c_int;

    if cx.cv.cg_brassTime.integer <= 0 {
        return;
    }

    i = 0;
    while i < 2 {
        let mut waterScale: f32 = 1.0;

        let le = CG_AllocLocalEntity(cx);
        let time = cx.cg.time;
        let brassTime = cx.cv.cg_brassTime.integer;

        velocity[0] = 60.0 + 60.0 * crandom();
        if i == 0 {
            velocity[1] = 40.0 + 10.0 * crandom();
        } else {
            velocity[1] = -40.0 + 10.0 * crandom();
        }
        velocity[2] = 100.0 + 50.0 * crandom();

        {
            let l = &mut cx.cg_localEntities[le];
            l.leType = LE_FRAGMENT;
            l.startTime = time;
            l.endTime =
                c_ftoi(l.startTime.wrapping_add(brassTime.wrapping_mul(3)) as f32 + brassTime as f32 * random());

            l.pos.trType = TR_GRAVITY;
            l.pos.trTime = time;
        }

        let (lerpAngles, lerpOrigin) = {
            let c = cx.cent(cent);
            (c.lerpAngles, c.lerpOrigin)
        };
        AnglesToAxis(&lerpAngles, &mut v);

        offset[0] = 8.0;
        offset[1] = 0.0;
        offset[2] = 24.0;

        rotate(&offset, &v, &mut xoffset);
        VectorAdd(&lerpOrigin, &xoffset, &mut origin);
        if CG_PointContents(cx, &origin, -1) & CONTENTS_WATER != 0 {
            waterScale = 0.10;
        }

        rotate(&velocity, &v, &mut xvelocity);
        VectorScale(&xvelocity, waterScale, &mut delta);

        let hModel = cx.cgs.media.shotgunBrassModel;
        let l = &mut cx.cg_localEntities[le];
        l.refEntity.origin = origin;
        l.pos.trBase = origin;
        l.pos.trDelta = delta;

        AxisCopy(&axisDefault, &mut l.refEntity.axis);
        l.refEntity.hModel = hModel;
        l.bounceFactor = 0.3;

        l.angles.trType = TR_LINEAR;
        l.angles.trTime = time;
        l.angles.trBase[0] = (rand() & 31) as f32;
        l.angles.trBase[1] = (rand() & 31) as f32;
        l.angles.trBase[2] = (rand() & 31) as f32;
        l.angles.trDelta[0] = 1.0;
        l.angles.trDelta[1] = 0.5;
        l.angles.trDelta[2] = 0.0;

        l.leFlags = LEF_TUMBLE;
        l.leBounceSoundType = LEBS_BRASS;
        l.leMarkType = LEMT_NONE;
        i += 1;
    }
}

#[cfg(missionpack)]
fn CG_NailgunEjectBrass(cx: Cx, cent: EntRef) {
    let mut origin: vec3_t = [0.0; 3];
    let mut v: [vec3_t; 3] = [[0.0; 3]; 3];
    let mut offset: vec3_t = [0.0; 3];
    let mut xoffset: vec3_t = [0.0; 3];
    let mut up: vec3_t = [0.0; 3];

    let (lerpAngles, lerpOrigin) = {
        let c = cx.cent(cent);
        (c.lerpAngles, c.lerpOrigin)
    };
    AnglesToAxis(&lerpAngles, &mut v);

    offset[0] = 0.0;
    offset[1] = -12.0;
    offset[2] = 24.0;

    rotate(&offset, &v, &mut xoffset);
    VectorAdd(&lerpOrigin, &xoffset, &mut origin);

    VectorSet(&mut up, 0.0, 0.0, 64.0);

    let time = cx.cg.time;
    let shader = cx.cgs.media.smokePuffShader;
    let smoke = CG_SmokePuff(cx, &origin, &up, 32.0, 1.0, 1.0, 1.0, 0.33, 700.0, time, 0, 0, shader);
    // use the optimized local entity add
    cx.cg_localEntities[smoke].leType = LE_SCALE_FADE;
}

const RADIUS: f32 = 4.0;
const ROTATION: c_int = 1;
const SPACING: c_int = 5;

/// `ci` is the client number (a slot of cgs.clientinfo); `start` is lowered
/// in place, as the C does
pub fn CG_RailTrail(cx: Cx, ci: usize, start: &mut vec3_t, end: &vec3_t) {
    let mut axis: [vec3_t; 36] = [[0.0; 3]; 36];
    let mut move_: vec3_t = [0.0; 3];
    let mut move2: vec3_t = [0.0; 3];
    let mut next_move: vec3_t = [0.0; 3];
    let mut vec: vec3_t = [0.0; 3];
    let mut temp: vec3_t = [0.0; 3];
    let len: f32;
    let mut i: c_int;
    let mut j: c_int;
    let mut skip: c_int;

    start[2] -= 4.0;
    VectorCopy(start, &mut move_);
    VectorSubtract(end, start, &mut vec);
    len = VectorNormalize(&mut vec);
    PerpendicularVector(&mut temp, &vec);
    i = 0;
    while i < 36 {
        RotatePointAroundVector(&mut axis[i as usize], &vec, &temp, (i * 10) as f32); //banshee 2.4 was 10
        i += 1;
    }

    let color1 = cx.cgs.clientinfo[ci].color1;
    let color2 = cx.cgs.clientinfo[ci].color2;
    let time = cx.cg.time;

    let mut le = CG_AllocLocalEntity(cx);

    let railTrailTime = cx.cv.cg_railTrailTime.value;
    let railCoreShader = cx.cgs.media.railCoreShader;
    let railRingsShader = cx.cgs.media.railRingsShader;
    {
        let l = &mut cx.cg_localEntities[le];
        l.leType = LE_FADE_RGB;
        l.startTime = time;
        l.endTime = c_ftoi(time as f32 + railTrailTime);
        l.lifeRate = 1.0 / l.endTime.wrapping_sub(l.startTime) as f32;

        let re = &mut l.refEntity;
        re.shaderTime = time as f32 / 1000.0;
        re.reType = RT_RAIL_CORE;
        re.customShader = railCoreShader;

        VectorCopy(start, &mut re.origin);
        VectorCopy(end, &mut re.oldorigin);

        re.shaderRGBA[0] = c_ftoi(color1[0] * 255.0) as byte;
        re.shaderRGBA[1] = c_ftoi(color1[1] * 255.0) as byte;
        re.shaderRGBA[2] = c_ftoi(color1[2] * 255.0) as byte;
        re.shaderRGBA[3] = 255;

        l.color[0] = color1[0] * 0.75;
        l.color[1] = color1[1] * 0.75;
        l.color[2] = color1[2] * 0.75;
        l.color[3] = 1.0;

        AxisClear(&mut l.refEntity.axis);
    }

    let m = move_;
    VectorMA(&m, 20.0, &vec, &mut move_);
    VectorCopy(&move_, &mut next_move);
    let vv = vec;
    VectorScale(&vv, SPACING as f32, &mut vec);

    if cx.cv.cg_oldRail.integer != 0 {
        // nudge down a bit so it isn't exactly in center
        let re = &mut cx.cg_localEntities[le].refEntity;
        re.origin[2] -= 8.0;
        re.oldorigin[2] -= 8.0;
        return;
    }
    skip = -1;

    j = 18;
    i = 0;
    while (i as f32) < len {
        if i != skip {
            skip = i + SPACING;
            le = CG_AllocLocalEntity(cx);
            let l = &mut cx.cg_localEntities[le];
            l.leFlags = LEF_PUFF_DONT_SCALE;
            l.leType = LE_MOVE_SCALE_FADE;
            l.startTime = time;
            l.endTime = time.wrapping_add(i >> 1).wrapping_add(600);
            l.lifeRate = 1.0 / l.endTime.wrapping_sub(l.startTime) as f32;

            let re = &mut l.refEntity;
            re.shaderTime = time as f32 / 1000.0;
            re.reType = RT_SPRITE;
            re.radius = 1.1;
            re.customShader = railRingsShader;

            re.shaderRGBA[0] = c_ftoi(color2[0] * 255.0) as byte;
            re.shaderRGBA[1] = c_ftoi(color2[1] * 255.0) as byte;
            re.shaderRGBA[2] = c_ftoi(color2[2] * 255.0) as byte;
            re.shaderRGBA[3] = 255;

            l.color[0] = color2[0] * 0.75;
            l.color[1] = color2[1] * 0.75;
            l.color[2] = color2[2] * 0.75;
            l.color[3] = 1.0;

            l.pos.trType = TR_LINEAR;
            l.pos.trTime = time;

            VectorCopy(&move_, &mut move2);
            let m2 = move2;
            VectorMA(&m2, RADIUS, &axis[j as usize], &mut move2);
            VectorCopy(&move2, &mut l.pos.trBase);

            l.pos.trDelta[0] = axis[j as usize][0] * 6.0;
            l.pos.trDelta[1] = axis[j as usize][1] * 6.0;
            l.pos.trDelta[2] = axis[j as usize][2] * 6.0;
        }

        let m = move_;
        VectorAdd(&m, &vec, &mut move_);

        j = if j + ROTATION < 36 { j + ROTATION } else { (j + ROTATION) % 36 };
        i += SPACING;
    }
}

/// `wi` is the weapon's slot in cg_weapons
fn CG_RocketTrail(cx: Cx, ent: EntRef, wi: usize) {
    let step: c_int;
    let mut origin: vec3_t = [0.0; 3];
    let mut lastPos: vec3_t = [0.0; 3];
    let mut t: c_int;
    let startTime: c_int;
    let contents: c_int;
    let lastContents: c_int;
    let up: vec3_t = [0.0; 3];

    if cx.cv.cg_noProjectileTrail.integer != 0 {
        return;
    }

    step = 50;

    let pos = cx.cent(ent).currentState.pos;
    startTime = cx.cent(ent).trailTime;
    t = step.wrapping_mul(startTime.wrapping_add(step) / step);

    let time = cx.cg.time;
    BG_EvaluateTrajectory(&pos, time, &mut origin);
    contents = CG_PointContents(cx, &origin, -1);

    // if object (e.g. grenade) is stationary, don't toss up smoke
    if pos.trType == TR_STATIONARY {
        cx.cent_mut(ent).trailTime = time;
        return;
    }

    BG_EvaluateTrajectory(&pos, startTime, &mut lastPos);
    lastContents = CG_PointContents(cx, &lastPos, -1);

    cx.cent_mut(ent).trailTime = time;

    if contents & (CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA) != 0 {
        if contents & lastContents & CONTENTS_WATER != 0 {
            CG_BubbleTrail(cx, &lastPos, &origin, 8.0);
        }
        return;
    }

    let trailRadius = cx.cg_weapons[wi].trailRadius;
    let wiTrailTime = cx.cg_weapons[wi].wiTrailTime;
    while t <= time {
        BG_EvaluateTrajectory(&pos, t, &mut lastPos);

        let shader = cx.cgs.media.smokePuffShader;
        let smoke = CG_SmokePuff(cx, &lastPos, &up, trailRadius, 1.0, 1.0, 1.0, 0.33, wiTrailTime, t, 0, 0, shader);
        // use the optimized local entity add
        cx.cg_localEntities[smoke].leType = LE_SCALE_FADE;
        t = t.wrapping_add(step);
    }
}

#[cfg(missionpack)]
fn CG_NailTrail(cx: Cx, ent: EntRef, wi: usize) {
    let step: c_int;
    let mut origin: vec3_t = [0.0; 3];
    let mut lastPos: vec3_t = [0.0; 3];
    let mut t: c_int;
    let startTime: c_int;
    let contents: c_int;
    let lastContents: c_int;
    let up: vec3_t = [0.0; 3];

    if cx.cv.cg_noProjectileTrail.integer != 0 {
        return;
    }

    step = 50;

    let pos = cx.cent(ent).currentState.pos;
    startTime = cx.cent(ent).trailTime;
    t = step.wrapping_mul(startTime.wrapping_add(step) / step);

    let time = cx.cg.time;
    BG_EvaluateTrajectory(&pos, time, &mut origin);
    contents = CG_PointContents(cx, &origin, -1);

    // if object (e.g. grenade) is stationary, don't toss up smoke
    if pos.trType == TR_STATIONARY {
        cx.cent_mut(ent).trailTime = time;
        return;
    }

    BG_EvaluateTrajectory(&pos, startTime, &mut lastPos);
    lastContents = CG_PointContents(cx, &lastPos, -1);

    cx.cent_mut(ent).trailTime = time;

    if contents & (CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA) != 0 {
        if contents & lastContents & CONTENTS_WATER != 0 {
            CG_BubbleTrail(cx, &lastPos, &origin, 8.0);
        }
        return;
    }

    let trailRadius = cx.cg_weapons[wi].trailRadius;
    let wiTrailTime = cx.cg_weapons[wi].wiTrailTime;
    while t <= time {
        BG_EvaluateTrajectory(&pos, t, &mut lastPos);

        let shader = cx.cgs.media.nailPuffShader;
        let smoke = CG_SmokePuff(cx, &lastPos, &up, trailRadius, 1.0, 1.0, 1.0, 0.33, wiTrailTime, t, 0, 0, shader);
        // use the optimized local entity add
        cx.cg_localEntities[smoke].leType = LE_SCALE_FADE;
        t = t.wrapping_add(step);
    }
}

fn CG_PlasmaTrail(cx: Cx, cent: EntRef, wi: usize) {
    let mut velocity: vec3_t = [0.0; 3];
    let mut xvelocity: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let mut reOrigin: vec3_t = [0.0; 3];
    let mut delta: vec3_t = [0.0; 3];
    let mut offset: vec3_t = [0.0; 3];
    let mut xoffset: vec3_t = [0.0; 3];
    let mut v: [vec3_t; 3] = [[0.0; 3]; 3];

    let mut waterScale: f32 = 1.0;

    if cx.cv.cg_noProjectileTrail.integer != 0 || cx.cv.cg_oldPlasma.integer != 0 {
        return;
    }

    let time = cx.cg.time;
    let (pos, lerpAngles) = {
        let c = cx.cent(cent);
        (c.currentState.pos, c.lerpAngles)
    };

    BG_EvaluateTrajectory(&pos, time, &mut origin);

    let le = CG_AllocLocalEntity(cx);

    velocity[0] = 60.0 - 120.0 * crandom();
    velocity[1] = 40.0 - 80.0 * crandom();
    velocity[2] = 100.0 - 200.0 * crandom();

    {
        let l = &mut cx.cg_localEntities[le];
        l.leType = LE_MOVE_SCALE_FADE;
        l.leFlags = LEF_TUMBLE;
        l.leBounceSoundType = LEBS_NONE;
        l.leMarkType = LEMT_NONE;

        l.startTime = time;
        l.endTime = l.startTime.wrapping_add(600);

        l.pos.trType = TR_GRAVITY;
        l.pos.trTime = time;
    }

    AnglesToAxis(&lerpAngles, &mut v);

    offset[0] = 2.0;
    offset[1] = 2.0;
    offset[2] = 2.0;

    rotate(&offset, &v, &mut xoffset);

    VectorAdd(&origin, &xoffset, &mut reOrigin);

    if CG_PointContents(cx, &reOrigin, -1) & CONTENTS_WATER != 0 {
        waterScale = 0.10;
    }

    rotate(&velocity, &v, &mut xvelocity);
    VectorScale(&xvelocity, waterScale, &mut delta);

    let railRingsShader = cx.cgs.media.railRingsShader;
    let flashDlightColor = cx.cg_weapons[wi].flashDlightColor;
    let l = &mut cx.cg_localEntities[le];
    l.refEntity.origin = reOrigin;
    l.pos.trBase = reOrigin;
    l.pos.trDelta = delta;

    AxisCopy(&axisDefault, &mut l.refEntity.axis);
    l.refEntity.shaderTime = time as f32 / 1000.0;
    l.refEntity.reType = RT_SPRITE;
    l.refEntity.radius = 0.25;
    l.refEntity.customShader = railRingsShader;
    l.bounceFactor = 0.3;

    l.refEntity.shaderRGBA[0] = c_ftoi(flashDlightColor[0] * 63.0) as byte;
    l.refEntity.shaderRGBA[1] = c_ftoi(flashDlightColor[1] * 63.0) as byte;
    l.refEntity.shaderRGBA[2] = c_ftoi(flashDlightColor[2] * 63.0) as byte;
    l.refEntity.shaderRGBA[3] = 63;

    l.color[0] = flashDlightColor[0] * 0.2;
    l.color[1] = flashDlightColor[1] * 0.2;
    l.color[2] = flashDlightColor[2] * 0.2;
    l.color[3] = 0.25;

    l.angles.trType = TR_LINEAR;
    l.angles.trTime = time;
    l.angles.trBase[0] = (rand() & 31) as f32;
    l.angles.trBase[1] = (rand() & 31) as f32;
    l.angles.trBase[2] = (rand() & 31) as f32;
    l.angles.trDelta[0] = 1.0;
    l.angles.trDelta[1] = 0.5;
    l.angles.trDelta[2] = 0.0;
}

pub fn CG_GrappleTrail(cx: Cx, ent: EntRef, _wi: usize) {
    let mut origin: vec3_t = [0.0; 3];
    let mut forward: vec3_t = [0.0; 3];
    let mut up: vec3_t = [0.0; 3];
    let mut beam: refEntity_t = q3zero::zeroed();

    let time = cx.cg.time;
    let pos = cx.cent(ent).currentState.pos;
    BG_EvaluateTrajectory(&pos, time, &mut origin);
    cx.cent_mut(ent).trailTime = time;

    //FIXME adjust for muzzle position
    let other = cx.cent(EntRef::Ent(cx.cent(ent).currentState.otherEntityNum as usize));
    VectorCopy(&other.lerpOrigin, &mut beam.origin);
    beam.origin[2] += 26.0;
    AngleVectors(&other.lerpAngles, Some(&mut forward), None, Some(&mut up));
    let o = beam.origin;
    VectorMA(&o, -6.0, &up, &mut beam.origin);
    VectorCopy(&origin, &mut beam.oldorigin);

    if Distance(&beam.origin, &beam.oldorigin) < 64.0 {
        return; // Don't draw if close
    }

    beam.reType = RT_LIGHTNING;
    beam.customShader = cx.cgs.media.lightningShader;

    AxisClear(&mut beam.axis);
    beam.shaderRGBA[0] = 0xff;
    beam.shaderRGBA[1] = 0xff;
    beam.shaderRGBA[2] = 0xff;
    beam.shaderRGBA[3] = 0xff;
    trap_R_AddRefEntityToScene(&beam);
}

fn CG_GrenadeTrail(cx: Cx, ent: EntRef, wi: usize) {
    CG_RocketTrail(cx, ent, wi);
}

/// The server says this item is used on this level
pub fn CG_RegisterWeapon(cx: Cx, weaponNum: c_int) {
    let mut path = [0 as c_char; MAX_QPATH as usize];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut i: c_int;

    let w = weaponNum as usize;

    if weaponNum == 0 {
        return;
    }

    if cx.cg_weapons[w].registered != 0 {
        return;
    }

    cx.cg_weapons[w] = ZERO_WEAPON_INFO;
    cx.cg_weapons[w].registered = qtrue;

    let mut item: usize = 1;
    while bg_itemlist[item].classname.is_some() {
        if bg_itemlist[item].giType == IT_WEAPON && bg_itemlist[item].giTag == weaponNum {
            cx.cg_weapons[w].item = Idx::some(item);
            break;
        }
        item += 1;
    }
    if bg_itemlist[item].classname.is_none() {
        cg_error!(c"Couldn't find weapon %i", weaponNum);
    }
    CG_RegisterItemVisuals(cx, item as c_int);

    let item = &bg_itemlist[item];
    let world_model = item.world_model[0].expect("weapon without a world model");

    // load cmodel before model so filecache works
    cx.cg_weapons[w].weaponModel = trap_R_RegisterModel(world_model);

    // calc midpoint for rotation
    trap_R_ModelBounds(cx.cg_weapons[w].weaponModel, &mut mins, &mut maxs);
    i = 0;
    while i < 3 {
        let k = i as usize;
        cx.cg_weapons[w].weaponMidpoint[k] = mins[k] + 0.5 * (maxs[k] - mins[k]);
        i += 1;
    }

    let icon = item.icon.expect("weapon without an icon");
    cx.cg_weapons[w].weaponIcon = trap_R_RegisterShader(icon);
    cx.cg_weapons[w].ammoIcon = trap_R_RegisterShader(icon);

    let mut ammo: usize = 1;
    while bg_itemlist[ammo].classname.is_some() {
        if bg_itemlist[ammo].giType == IT_AMMO && bg_itemlist[ammo].giTag == weaponNum {
            break;
        }
        ammo += 1;
    }
    if bg_itemlist[ammo].classname.is_some() {
        if let Some(model) = bg_itemlist[ammo].world_model[0] {
            cx.cg_weapons[w].ammoModel = trap_R_RegisterModel(model);
        }
    }

    COM_StripExtension(world_model, &mut path);
    Q_strcat(&mut path, c"_flash.md3");
    cx.cg_weapons[w].flashModel = trap_R_RegisterModel(&cstr(&path));

    COM_StripExtension(world_model, &mut path);
    Q_strcat(&mut path, c"_barrel.md3");
    cx.cg_weapons[w].barrelModel = trap_R_RegisterModel(&cstr(&path));

    COM_StripExtension(world_model, &mut path);
    Q_strcat(&mut path, c"_hand.md3");
    cx.cg_weapons[w].handsModel = trap_R_RegisterModel(&cstr(&path));

    if cx.cg_weapons[w].handsModel == 0 {
        cx.cg_weapons[w].handsModel = trap_R_RegisterModel(c"models/weapons2/shotgun/shotgun_hand.md3");
    }

    cx.cg_weapons[w].loopFireSound = qfalse;

    let wi = &mut cx.cg_weapons[w];
    let media = &mut cx.cgs.media;
    match weaponNum {
        WP_GAUNTLET => {
            MAKERGB(&mut wi.flashDlightColor, 0.6, 0.6, 1.0);
            wi.firingSound = trap_S_RegisterSound(c"sound/weapons/melee/fstrun.wav", false);
            wi.flashSound[0] = trap_S_RegisterSound(c"sound/weapons/melee/fstatck.wav", false);
        }

        WP_LIGHTNING => {
            MAKERGB(&mut wi.flashDlightColor, 0.6, 0.6, 1.0);
            wi.readySound = trap_S_RegisterSound(c"sound/weapons/melee/fsthum.wav", false);
            wi.firingSound = trap_S_RegisterSound(c"sound/weapons/lightning/lg_hum.wav", false);

            wi.flashSound[0] = trap_S_RegisterSound(c"sound/weapons/lightning/lg_fire.wav", false);
            media.lightningShader = trap_R_RegisterShader(c"lightningBoltNew");
            media.lightningExplosionModel = trap_R_RegisterModel(c"models/weaphits/crackle.md3");
            media.sfx_lghit1 = trap_S_RegisterSound(c"sound/weapons/lightning/lg_hit.wav", false);
            media.sfx_lghit2 = trap_S_RegisterSound(c"sound/weapons/lightning/lg_hit2.wav", false);
            media.sfx_lghit3 = trap_S_RegisterSound(c"sound/weapons/lightning/lg_hit3.wav", false);
        }

        WP_GRAPPLING_HOOK => {
            MAKERGB(&mut wi.flashDlightColor, 0.6, 0.6, 1.0);
            wi.missileModel = trap_R_RegisterModel(c"models/ammo/rocket/rocket.md3");
            wi.missileTrailFunc = Some(CG_GrappleTrail);
            wi.missileDlight = 200.0;
            wi.wiTrailTime = 2000.0;
            wi.trailRadius = 64.0;
            MAKERGB(&mut wi.missileDlightColor, 1.0, 0.75, 0.0);
            wi.readySound = trap_S_RegisterSound(c"sound/weapons/melee/fsthum.wav", false);
            wi.firingSound = trap_S_RegisterSound(c"sound/weapons/melee/fstrun.wav", false);
        }

        #[cfg(missionpack)]
        WP_CHAINGUN => {
            wi.firingSound = trap_S_RegisterSound(c"sound/weapons/vulcan/wvulfire.wav", false);
            wi.loopFireSound = qtrue;
            MAKERGB(&mut wi.flashDlightColor, 1.0, 1.0, 0.0);
            wi.flashSound[0] = trap_S_RegisterSound(c"sound/weapons/vulcan/vulcanf1b.wav", false);
            wi.flashSound[1] = trap_S_RegisterSound(c"sound/weapons/vulcan/vulcanf2b.wav", false);
            wi.flashSound[2] = trap_S_RegisterSound(c"sound/weapons/vulcan/vulcanf3b.wav", false);
            wi.flashSound[3] = trap_S_RegisterSound(c"sound/weapons/vulcan/vulcanf4b.wav", false);
            wi.ejectBrassFunc = Some(CG_MachineGunEjectBrass);
            media.bulletExplosionShader = trap_R_RegisterShader(c"bulletExplosion");
        }

        WP_MACHINEGUN => {
            MAKERGB(&mut wi.flashDlightColor, 1.0, 1.0, 0.0);
            wi.flashSound[0] = trap_S_RegisterSound(c"sound/weapons/machinegun/machgf1b.wav", false);
            wi.flashSound[1] = trap_S_RegisterSound(c"sound/weapons/machinegun/machgf2b.wav", false);
            wi.flashSound[2] = trap_S_RegisterSound(c"sound/weapons/machinegun/machgf3b.wav", false);
            wi.flashSound[3] = trap_S_RegisterSound(c"sound/weapons/machinegun/machgf4b.wav", false);
            wi.ejectBrassFunc = Some(CG_MachineGunEjectBrass);
            media.bulletExplosionShader = trap_R_RegisterShader(c"bulletExplosion");
        }

        WP_SHOTGUN => {
            MAKERGB(&mut wi.flashDlightColor, 1.0, 1.0, 0.0);
            wi.flashSound[0] = trap_S_RegisterSound(c"sound/weapons/shotgun/sshotf1b.wav", false);
            wi.ejectBrassFunc = Some(CG_ShotgunEjectBrass);
        }

        WP_ROCKET_LAUNCHER => {
            wi.missileModel = trap_R_RegisterModel(c"models/ammo/rocket/rocket.md3");
            wi.missileSound = trap_S_RegisterSound(c"sound/weapons/rocket/rockfly.wav", false);
            wi.missileTrailFunc = Some(CG_RocketTrail);
            wi.missileDlight = 200.0;
            wi.wiTrailTime = 2000.0;
            wi.trailRadius = 64.0;

            MAKERGB(&mut wi.missileDlightColor, 1.0, 0.75, 0.0);
            MAKERGB(&mut wi.flashDlightColor, 1.0, 0.75, 0.0);

            wi.flashSound[0] = trap_S_RegisterSound(c"sound/weapons/rocket/rocklf1a.wav", false);
            media.rocketExplosionShader = trap_R_RegisterShader(c"rocketExplosion");
        }

        #[cfg(missionpack)]
        WP_PROX_LAUNCHER => {
            wi.missileModel = trap_R_RegisterModel(c"models/weaphits/proxmine.md3");
            wi.missileTrailFunc = Some(CG_GrenadeTrail);
            wi.wiTrailTime = 700.0;
            wi.trailRadius = 32.0;
            MAKERGB(&mut wi.flashDlightColor, 1.0, 0.70, 0.0);
            wi.flashSound[0] = trap_S_RegisterSound(c"sound/weapons/proxmine/wstbfire.wav", false);
            media.grenadeExplosionShader = trap_R_RegisterShader(c"grenadeExplosion");
        }

        WP_GRENADE_LAUNCHER => {
            wi.missileModel = trap_R_RegisterModel(c"models/ammo/grenade1.md3");
            wi.missileTrailFunc = Some(CG_GrenadeTrail);
            wi.wiTrailTime = 700.0;
            wi.trailRadius = 32.0;
            MAKERGB(&mut wi.flashDlightColor, 1.0, 0.70, 0.0);
            wi.flashSound[0] = trap_S_RegisterSound(c"sound/weapons/grenade/grenlf1a.wav", false);
            media.grenadeExplosionShader = trap_R_RegisterShader(c"grenadeExplosion");
        }

        #[cfg(missionpack)]
        WP_NAILGUN => {
            wi.ejectBrassFunc = Some(CG_NailgunEjectBrass);
            wi.missileTrailFunc = Some(CG_NailTrail);
            //		weaponInfo->missileSound = trap_S_RegisterSound( "sound/weapons/nailgun/wnalflit.wav", qfalse );
            wi.trailRadius = 16.0;
            wi.wiTrailTime = 250.0;
            wi.missileModel = trap_R_RegisterModel(c"models/weaphits/nail.md3");
            MAKERGB(&mut wi.flashDlightColor, 1.0, 0.75, 0.0);
            wi.flashSound[0] = trap_S_RegisterSound(c"sound/weapons/nailgun/wnalfire.wav", false);
        }

        WP_PLASMAGUN => {
            //		weaponInfo->missileModel = cgs.media.invulnerabilityPowerupModel;
            wi.missileTrailFunc = Some(CG_PlasmaTrail);
            wi.missileSound = trap_S_RegisterSound(c"sound/weapons/plasma/lasfly.wav", false);
            MAKERGB(&mut wi.flashDlightColor, 0.6, 0.6, 1.0);
            wi.flashSound[0] = trap_S_RegisterSound(c"sound/weapons/plasma/hyprbf1a.wav", false);
            media.plasmaExplosionShader = trap_R_RegisterShader(c"plasmaExplosion");
            media.railRingsShader = trap_R_RegisterShader(c"railDisc");
        }

        WP_RAILGUN => {
            wi.readySound = trap_S_RegisterSound(c"sound/weapons/railgun/rg_hum.wav", false);
            MAKERGB(&mut wi.flashDlightColor, 1.0, 0.5, 0.0);
            wi.flashSound[0] = trap_S_RegisterSound(c"sound/weapons/railgun/railgf1a.wav", false);
            media.railExplosionShader = trap_R_RegisterShader(c"railExplosion");
            media.railRingsShader = trap_R_RegisterShader(c"railDisc");
            media.railCoreShader = trap_R_RegisterShader(c"railCore");
        }

        WP_BFG => {
            wi.readySound = trap_S_RegisterSound(c"sound/weapons/bfg/bfg_hum.wav", false);
            MAKERGB(&mut wi.flashDlightColor, 1.0, 0.7, 1.0);
            wi.flashSound[0] = trap_S_RegisterSound(c"sound/weapons/bfg/bfg_fire.wav", false);
            media.bfgExplosionShader = trap_R_RegisterShader(c"bfgExplosion");
            wi.missileModel = trap_R_RegisterModel(c"models/weaphits/bfg.md3");
            wi.missileSound = trap_S_RegisterSound(c"sound/weapons/rocket/rockfly.wav", false);
        }

        _ => {
            MAKERGB(&mut wi.flashDlightColor, 1.0, 1.0, 1.0);
            wi.flashSound[0] = trap_S_RegisterSound(c"sound/weapons/rocket/rocklf1a.wav", false);
        }
    }
}

/// The server says this item is used on this level
pub fn CG_RegisterItemVisuals(cx: Cx, itemNum: c_int) {
    if itemNum < 0 || itemNum >= bg_numItems {
        cg_error!(c"CG_RegisterItemVisuals: itemNum %d out of range [0-%d]", itemNum, bg_numItems.wrapping_sub(1));
    }

    let n = itemNum as usize;
    if cx.cg_items[n].registered != 0 {
        return;
    }

    let item = &bg_itemlist[n];

    // sizeof( &itemInfo ): a pointer's size, which clears `registered` and
    // `models[0]` only (see the module's doc)
    cx.cg_items[n].models[0] = 0;
    cx.cg_items[n].registered = qtrue;

    cx.cg_items[n].models[0] = trap_R_RegisterModel(item.world_model[0].expect("item without a world model"));

    cx.cg_items[n].icon = trap_R_RegisterShader(item.icon.expect("item without an icon"));

    if item.giType == IT_WEAPON {
        CG_RegisterWeapon(cx, item.giTag);
    }

    //
    // powerups have an accompanying ring or sphere
    //
    if item.giType == IT_POWERUP || item.giType == IT_HEALTH || item.giType == IT_ARMOR || item.giType == IT_HOLDABLE {
        if let Some(model) = item.world_model[1] {
            cx.cg_items[n].models[1] = trap_R_RegisterModel(model);
        }
    }
}

/*
========================================================================================

VIEW WEAPON

========================================================================================
*/

fn CG_MapTorsoToWeaponFrame(ci: &clientInfo_t, frame: c_int) -> c_int {
    let first = |a: c_int| ci.animations[a as usize].firstFrame;

    // change weapon
    if frame >= first(TORSO_DROP) && frame < first(TORSO_DROP).wrapping_add(9) {
        return frame.wrapping_sub(first(TORSO_DROP)).wrapping_add(6);
    }

    // stand attack
    if frame >= first(TORSO_ATTACK) && frame < first(TORSO_ATTACK).wrapping_add(6) {
        return 1i32.wrapping_add(frame).wrapping_sub(first(TORSO_ATTACK));
    }

    // stand attack 2
    if frame >= first(TORSO_ATTACK2) && frame < first(TORSO_ATTACK2).wrapping_add(6) {
        return 1i32.wrapping_add(frame).wrapping_sub(first(TORSO_ATTACK2));
    }

    0
}

fn CG_CalculateWeaponPosition(cx: &CgState, origin: &mut vec3_t, angles: &mut vec3_t) {
    let mut scale: f32;
    let delta: c_int;
    let fracsin: f32;

    VectorCopy(&cx.cg.refdef.vieworg, origin);
    VectorCopy(&cx.cg.refdefViewAngles, angles);

    // on odd legs, invert some angles
    if cx.cg.bobcycle & 1 != 0 {
        scale = -cx.cg.xyspeed;
    } else {
        scale = cx.cg.xyspeed;
    }

    // gun angles from bobbing
    angles[ROLL] += scale * cx.cg.bobfracsin * 0.005;
    angles[YAW] += scale * cx.cg.bobfracsin * 0.01;
    angles[PITCH] += cx.cg.xyspeed * cx.cg.bobfracsin * 0.005;

    // drop the weapon when landing
    delta = cx.cg.time.wrapping_sub(cx.cg.landTime);
    if delta < LAND_DEFLECT_TIME {
        origin[2] += cx.cg.landChange * 0.25 * delta as f32 / LAND_DEFLECT_TIME as f32;
    } else if delta < LAND_DEFLECT_TIME + LAND_RETURN_TIME {
        origin[2] +=
            cx.cg.landChange * 0.25 * (LAND_DEFLECT_TIME + LAND_RETURN_TIME - delta) as f32 / LAND_RETURN_TIME as f32;
    }

    // idle drift
    scale = cx.cg.xyspeed + 40.0;
    fracsin = sin(cx.cg.time as f32 * 0.001);
    angles[ROLL] += scale * fracsin * 0.01;
    angles[YAW] += scale * fracsin * 0.01;
    angles[PITCH] += scale * fracsin * 0.01;
}

/// Origin will be the exact tag point, which is slightly
/// different than the muzzle point used for determining hits.
/// The cent should be the non-predicted cent if it is from the player,
/// so the endpoint will reflect the simulated strike (lagging the predicted
/// angle)
fn CG_LightningBolt(cx: Cx, cent: EntRef, origin: &vec3_t) {
    let trace: trace_t;
    let mut beam: refEntity_t;
    let mut forward: vec3_t = [0.0; 3];
    let mut muzzlePoint: vec3_t = [0.0; 3];
    let mut endPoint: vec3_t = [0.0; 3];

    let (weapon, number, lerpAngles, lerpOrigin) = {
        let c = cx.cent(cent);
        (c.currentState.weapon, c.currentState.number, c.lerpAngles, c.lerpOrigin)
    };

    if weapon != WP_LIGHTNING {
        return;
    }

    beam = q3zero::zeroed();

    // CPMA  "true" lightning
    if number == cx.cg.predictedPlayerState.clientNum && cx.cv.cg_trueLightning.value != 0.0 {
        let mut angle: vec3_t = [0.0; 3];
        let mut i: usize;

        i = 0;
        while i < 3 {
            let mut a: f32 = lerpAngles[i] - cx.cg.refdefViewAngles[i];
            if a > 180.0 {
                a -= 360.0;
            }
            if a < -180.0 {
                a += 360.0;
            }

            angle[i] = cx.cg.refdefViewAngles[i] + a * (1.0 - cx.cv.cg_trueLightning.value);
            if angle[i] < 0.0 {
                angle[i] += 360.0;
            }
            if angle[i] > 360.0 {
                angle[i] -= 360.0;
            }
            i += 1;
        }

        AngleVectors(&angle, Some(&mut forward), None, None);
        VectorCopy(&lerpOrigin, &mut muzzlePoint);
    //		VectorCopy(cg.refdef.vieworg, muzzlePoint );
    } else {
        // !CPMA
        AngleVectors(&lerpAngles, Some(&mut forward), None, None);
        VectorCopy(&lerpOrigin, &mut muzzlePoint);
    }

    // FIXME: crouch
    muzzlePoint[2] += DEFAULT_VIEWHEIGHT as f32;

    let m = muzzlePoint;
    VectorMA(&m, 14.0, &forward, &mut muzzlePoint);

    // project forward by the lightning range
    VectorMA(&muzzlePoint, LIGHTNING_RANGE as f32, &forward, &mut endPoint);

    // see if it hit a wall
    trace = CG_Trace(cx, &muzzlePoint, Some(&vec3_origin), Some(&vec3_origin), &endPoint, number, MASK_SHOT);

    // this is the endpoint
    VectorCopy(&trace.endpos, &mut beam.oldorigin);

    // use the provided origin, even though it may be slightly
    // different than the muzzle origin
    VectorCopy(origin, &mut beam.origin);

    beam.reType = RT_LIGHTNING;
    beam.customShader = cx.cgs.media.lightningShader;
    trap_R_AddRefEntityToScene(&beam);

    // add the impact flare if it hit something
    if trace.fraction < 1.0 {
        let mut angles: vec3_t = [0.0; 3];
        let mut dir: vec3_t = [0.0; 3];

        VectorSubtract(&beam.oldorigin, &beam.origin, &mut dir);
        VectorNormalize(&mut dir);

        beam = q3zero::zeroed();
        beam.hModel = cx.cgs.media.lightningExplosionModel;

        VectorMA(&trace.endpos, -16.0, &dir, &mut beam.origin);

        // make a random orientation
        angles[0] = (rand() % 360) as f32;
        angles[1] = (rand() % 360) as f32;
        angles[2] = (rand() % 360) as f32;
        AnglesToAxis(&angles, &mut beam.axis);
        trap_R_AddRefEntityToScene(&beam);
    }
}

/// Origin will be the exact tag point, which is slightly
/// different than the muzzle point used for determining hits.
fn CG_SpawnRailTrail(cx: Cx, cent: EntRef, origin: &mut vec3_t) {
    let c = cx.cent_mut(cent);
    if c.currentState.weapon != WP_RAILGUN {
        return;
    }
    if c.pe.railgunFlash == 0 {
        return;
    }
    c.pe.railgunFlash = qtrue;
    let ci = c.currentState.clientNum as usize;
    let impact = c.pe.railgunImpact;
    CG_RailTrail(cx, ci, origin, &impact);
}

const SPIN_SPEED: f32 = 0.9;
const COAST_TIME: c_int = 1000;

fn CG_MachinegunSpinAngle(cx: Cx, cent: EntRef) -> f32 {
    let mut delta: c_int;
    let angle: f32;
    let speed: f32;

    let time = cx.cg.time;
    let c = cx.cent_mut(cent);
    delta = time.wrapping_sub(c.pe.barrelTime);
    if c.pe.barrelSpinning != 0 {
        angle = c.pe.barrelAngle + delta as f32 * SPIN_SPEED;
    } else {
        if delta > COAST_TIME {
            delta = COAST_TIME;
        }

        speed = 0.5 * (SPIN_SPEED + (COAST_TIME - delta) as f32 / COAST_TIME as f32);
        angle = c.pe.barrelAngle + delta as f32 * speed;
    }

    if c.pe.barrelSpinning == (c.currentState.eFlags & EF_FIRING == 0) as qboolean {
        c.pe.barrelTime = time;
        c.pe.barrelAngle = AngleMod(angle);
        c.pe.barrelSpinning = (c.currentState.eFlags & EF_FIRING != 0) as qboolean;
        #[cfg(missionpack)]
        {
            if c.currentState.weapon == WP_CHAINGUN && c.pe.barrelSpinning == 0 {
                trap_S_StartSound(
                    None,
                    c.currentState.number,
                    CHAN_WEAPON as c_int,
                    trap_S_RegisterSound(c"sound/weapons/vulcan/wvulwind.wav", false),
                );
            }
        }
    }

    angle
}

fn CG_AddWeaponWithPowerups(cx: Cx, gun: &mut refEntity_t, powerups: c_int) {
    // add powerup effects
    if powerups & (1 << PW_INVIS) != 0 {
        gun.customShader = cx.cgs.media.invisShader;
        trap_R_AddRefEntityToScene(gun);
    } else {
        trap_R_AddRefEntityToScene(gun);

        if powerups & (1 << PW_BATTLESUIT) != 0 {
            gun.customShader = cx.cgs.media.battleWeaponShader;
            trap_R_AddRefEntityToScene(gun);
        }
        if powerups & (1 << PW_QUAD) != 0 {
            gun.customShader = cx.cgs.media.quadWeaponShader;
            trap_R_AddRefEntityToScene(gun);
        }
    }
}

/// Used for both the view weapon (ps is valid) and the world modelother character models (ps is NULL)
/// The main player will have this called for BOTH cases, so effects like light and
/// sound should only be done on the world model case.
pub fn CG_AddPlayerWeapon(cx: Cx, parent: &refEntity_t, ps: Option<&playerState_t>, cent: EntRef, _team: c_int) {
    let mut gun: refEntity_t;
    let mut barrel: refEntity_t;
    let mut flash: refEntity_t;
    let mut angles: vec3_t = [0.0; 3];
    let weaponNum: weapon_t;
    let weapon: weaponInfo_t;
    let nonPredictedCent: EntRef;
    //	int	col;

    let (number, clientNum, powerups, eFlags, lerpOrigin) = {
        let c = cx.cent(cent);
        (c.currentState.number, c.currentState.clientNum, c.currentState.powerups, c.currentState.eFlags, c.lerpOrigin)
    };
    weaponNum = cx.cent(cent).currentState.weapon;

    CG_RegisterWeapon(cx, weaponNum);
    weapon = cx.cg_weapons[weaponNum as usize];

    // add the weapon
    gun = q3zero::zeroed();
    VectorCopy(&parent.lightingOrigin, &mut gun.lightingOrigin);
    gun.shadowPlane = parent.shadowPlane;
    gun.renderfx = parent.renderfx;

    // set custom shading for railgun refire rate
    if ps.is_some() {
        if cx.cg.predictedPlayerState.weapon == WP_RAILGUN && cx.cg.predictedPlayerState.weaponstate == WEAPON_FIRING {
            let f: f32;

            f = cx.cg.predictedPlayerState.weaponTime as f32 / 1500.0;
            gun.shaderRGBA[1] = 0;
            // out of range for a negative weaponTime (see the module's doc)
            gun.shaderRGBA[2] = c_ftoi(255.0 * (1.0 - f)) as byte;
            gun.shaderRGBA[0] = gun.shaderRGBA[2];
        } else {
            gun.shaderRGBA[0] = 255;
            gun.shaderRGBA[1] = 255;
            gun.shaderRGBA[2] = 255;
            gun.shaderRGBA[3] = 255;
        }
    }

    gun.hModel = weapon.weaponModel;
    if gun.hModel == 0 {
        return;
    }

    if ps.is_none() {
        // add weapon ready sound
        cx.cent_mut(cent).pe.lightningFiring = qfalse as c_int;
        if (eFlags & EF_FIRING) != 0 && weapon.firingSound != 0 {
            // lightning gun and guantlet make a different sound when fire is held down
            trap_S_AddLoopingSound(number, &lerpOrigin, &vec3_origin, weapon.firingSound);
            cx.cent_mut(cent).pe.lightningFiring = qtrue as c_int;
        } else if weapon.readySound != 0 {
            trap_S_AddLoopingSound(number, &lerpOrigin, &vec3_origin, weapon.readySound);
        }
    }

    CG_PositionEntityOnTag(&mut gun, parent, parent.hModel, c"tag_weapon");

    CG_AddWeaponWithPowerups(cx, &mut gun, powerups);

    // add the spinning barrel
    if weapon.barrelModel != 0 {
        barrel = q3zero::zeroed();
        VectorCopy(&parent.lightingOrigin, &mut barrel.lightingOrigin);
        barrel.shadowPlane = parent.shadowPlane;
        barrel.renderfx = parent.renderfx;

        barrel.hModel = weapon.barrelModel;
        angles[YAW] = 0.0;
        angles[PITCH] = 0.0;
        angles[ROLL] = CG_MachinegunSpinAngle(cx, cent);
        AnglesToAxis(&angles, &mut barrel.axis);

        CG_PositionRotatedEntityOnTag(&mut barrel, &gun, weapon.weaponModel, c"tag_barrel");

        CG_AddWeaponWithPowerups(cx, &mut barrel, powerups);
    }

    // make sure we aren't looking at cg.predictedPlayerEntity for LG
    // (cg_entities[clientNum] is always the entity numbered clientNum, so the
    // C's "fake player" test, on the pointer's offset, never fires)
    nonPredictedCent = EntRef::Ent(clientNum as usize);

    // add the flash
    if (weaponNum == WP_LIGHTNING || weaponNum == WP_GAUNTLET || weaponNum == WP_GRAPPLING_HOOK)
        && (cx.cent(nonPredictedCent).currentState.eFlags & EF_FIRING) != 0
    {
        // continuous flash
    } else {
        // impulse flash
        if cx.cg.time.wrapping_sub(cx.cent(cent).muzzleFlashTime) > MUZZLE_FLASH_TIME
            && cx.cent(cent).pe.railgunFlash == 0
        {
            return;
        }
    }

    flash = q3zero::zeroed();
    VectorCopy(&parent.lightingOrigin, &mut flash.lightingOrigin);
    flash.shadowPlane = parent.shadowPlane;
    flash.renderfx = parent.renderfx;

    flash.hModel = weapon.flashModel;
    if flash.hModel == 0 {
        return;
    }
    angles[YAW] = 0.0;
    angles[PITCH] = 0.0;
    angles[ROLL] = crandom() * 10.0;
    AnglesToAxis(&angles, &mut flash.axis);

    // colorize the railgun blast
    if weaponNum == WP_RAILGUN {
        let color1 = cx.cgs.clientinfo[clientNum as usize].color1;
        flash.shaderRGBA[0] = c_ftoi(255.0 * color1[0]) as byte;
        flash.shaderRGBA[1] = c_ftoi(255.0 * color1[1]) as byte;
        flash.shaderRGBA[2] = c_ftoi(255.0 * color1[2]) as byte;
    }

    CG_PositionRotatedEntityOnTag(&mut flash, &gun, weapon.weaponModel, c"tag_flash");
    trap_R_AddRefEntityToScene(&flash);

    if ps.is_some() || cx.cg.renderingThirdPerson != 0 || number != cx.cg.predictedPlayerState.clientNum {
        // add lightning bolt
        CG_LightningBolt(cx, nonPredictedCent, &flash.origin);

        // add rail trail
        CG_SpawnRailTrail(cx, cent, &mut flash.origin);

        if weapon.flashDlightColor[0] != 0.0 || weapon.flashDlightColor[1] != 0.0 || weapon.flashDlightColor[2] != 0.0 {
            trap_R_AddLightToScene(
                &flash.origin,
                (300 + (rand() & 31)) as f32,
                weapon.flashDlightColor[0],
                weapon.flashDlightColor[1],
                weapon.flashDlightColor[2],
            );
        }
    }
}

/// Add the weapon, and flash for the player's view: of `cg.predictedPlayerState`,
/// the only `ps` the C's callers pass
pub fn CG_AddViewWeapon(cx: Cx) {
    let mut hand: refEntity_t;
    let fovOffset: f32;
    let mut angles: vec3_t = [0.0; 3];
    let weapon: weaponInfo_t;

    let ps = cx.cg.predictedPlayerState;

    if ps.persistant[PERS_TEAM as usize] == TEAM_SPECTATOR {
        return;
    }

    if ps.pm_type == PM_INTERMISSION {
        return;
    }

    // no gun if in third person view or a camera is active
    //if ( cg.renderingThirdPerson || cg.cameraMode) {
    if cx.cg.renderingThirdPerson != 0 {
        return;
    }

    // allow the gun to be completely removed
    if cx.cv.cg_drawGun.integer == 0 {
        let mut origin: vec3_t = [0.0; 3];

        if cx.cg.predictedPlayerState.eFlags & EF_FIRING != 0 {
            // special hack for lightning gun...
            VectorCopy(&cx.cg.refdef.vieworg, &mut origin);
            let o = origin;
            VectorMA(&o, -8.0, &cx.cg.refdef.viewaxis[2], &mut origin);
            CG_LightningBolt(cx, EntRef::Ent(ps.clientNum as usize), &origin);
        }
        return;
    }

    // don't draw if testing a gun model
    if cx.cg.testGun != 0 {
        return;
    }

    // drop gun lower at higher fov
    if cx.cv.cg_fov.integer > 90 {
        fovOffset = -0.2 * cx.cv.cg_fov.integer.wrapping_sub(90) as f32;
    } else {
        fovOffset = 0.0;
    }

    let cent = EntRef::Predicted; // &cg_entities[cg.snap->ps.clientNum];
    CG_RegisterWeapon(cx, ps.weapon);
    weapon = cx.cg_weapons[ps.weapon as usize];

    hand = q3zero::zeroed();

    // set up gun position
    CG_CalculateWeaponPosition(cx, &mut hand.origin, &mut angles);

    let viewaxis = cx.cg.refdef.viewaxis;
    let o = hand.origin;
    VectorMA(&o, cx.cv.cg_gun_x.value, &viewaxis[0], &mut hand.origin);
    let o = hand.origin;
    VectorMA(&o, cx.cv.cg_gun_y.value, &viewaxis[1], &mut hand.origin);
    let o = hand.origin;
    VectorMA(&o, cx.cv.cg_gun_z.value + fovOffset, &viewaxis[2], &mut hand.origin);

    AnglesToAxis(&angles, &mut hand.axis);

    // map torso animations to weapon animations
    if cx.cv.cg_gun_frame.integer != 0 {
        // development tool
        hand.oldframe = cx.cv.cg_gun_frame.integer;
        hand.frame = hand.oldframe;
        hand.backlerp = 0.0;
    } else {
        // get clientinfo for animation map
        let c = cx.cent(cent);
        let (clientNum, torso) = (c.currentState.clientNum, c.pe.torso);
        let ci = &cx.cgs.clientinfo[clientNum as usize];
        hand.frame = CG_MapTorsoToWeaponFrame(ci, torso.frame);
        hand.oldframe = CG_MapTorsoToWeaponFrame(ci, torso.oldFrame);
        hand.backlerp = torso.backlerp;
    }

    hand.hModel = weapon.handsModel;
    hand.renderfx = RF_DEPTHHACK | RF_FIRST_PERSON | RF_MINLIGHT;

    // add everything onto the hand
    CG_AddPlayerWeapon(cx, &hand, Some(&ps), EntRef::Predicted, ps.persistant[PERS_TEAM as usize]);
}

/*
==============================================================================

WEAPON SELECTION

==============================================================================
*/

pub fn CG_DrawWeaponSelect(cx: Cx) {
    let mut i: c_int;
    let bits: c_int;
    let mut count: c_int;
    let mut x: c_int;
    let y: c_int;
    let w: c_int;

    // don't display if dead
    if cx.cg.predictedPlayerState.stats[STAT_HEALTH as usize] <= 0 {
        return;
    }

    let Some(color) = CG_FadeColor(cx, cx.cg.weaponSelectTime, WEAPON_SELECT_TIME) else {
        return;
    };
    trap_R_SetColor(Some(&color));

    // showing weapon select clears pickup item display, but not the blend blob
    cx.cg.itemPickupTime = 0;

    // count the number of weapons owned
    bits = cx.cg.snap().ps.stats[STAT_WEAPONS as usize];
    count = 0;
    i = 1;
    while i < 16 {
        if bits & (1 << i) != 0 {
            count += 1;
        }
        i += 1;
    }

    x = 320 - count * 20;
    y = 380;

    i = 1;
    while i < 16 {
        if bits & (1 << i) == 0 {
            i += 1;
            continue;
        }

        CG_RegisterWeapon(cx, i);

        // draw weapon icon
        CG_DrawPic(cx, x as f32, y as f32, 32.0, 32.0, cx.cg_weapons[i as usize].weaponIcon);

        // draw selection marker
        if i == cx.cg.weaponSelect {
            CG_DrawPic(cx, (x - 4) as f32, (y - 4) as f32, 40.0, 40.0, cx.cgs.media.selectShader);
        }

        // no ammo cross on top
        if cx.cg.snap().ps.ammo[i as usize] == 0 {
            CG_DrawPic(cx, x as f32, y as f32, 32.0, 32.0, cx.cgs.media.noammoShader);
        }

        x += 40;
        i += 1;
    }

    // draw the selected name
    if let Some(item) = cx.cg_weapons[cx.cg.weaponSelect as usize].item.get() {
        if let Some(name) = bg_itemlist[item].pickup_name {
            w = CG_DrawStrlen(name).wrapping_mul(BIGCHAR_WIDTH);
            x = (SCREEN_WIDTH - w) / 2;
            CG_DrawBigStringColor(cx, x, y - 22, name, &color);
        }
    }

    trap_R_SetColor(None);
}

fn CG_WeaponSelectable(cx: Cx, i: c_int) -> bool {
    if cx.cg.snap().ps.ammo[i as usize] == 0 {
        return false;
    }
    if cx.cg.snap().ps.stats[STAT_WEAPONS as usize] & (1 << i) == 0 {
        return false;
    }

    true
}

pub fn CG_NextWeapon_f(cx: Cx) {
    let mut i: c_int;
    let original: c_int;

    if cx.cg.snap.is_none() {
        return;
    }
    if cx.cg.snap().ps.pm_flags & PMF_FOLLOW != 0 {
        return;
    }

    cx.cg.weaponSelectTime = cx.cg.time;
    original = cx.cg.weaponSelect;

    i = 0;
    while i < 16 {
        cx.cg.weaponSelect += 1;
        if cx.cg.weaponSelect == 16 {
            cx.cg.weaponSelect = 0;
        }
        if cx.cg.weaponSelect == WP_GAUNTLET {
            i += 1;
            continue; // never cycle to gauntlet
        }
        if CG_WeaponSelectable(cx, cx.cg.weaponSelect) {
            break;
        }
        i += 1;
    }
    if i == 16 {
        cx.cg.weaponSelect = original;
    }
}

pub fn CG_PrevWeapon_f(cx: Cx) {
    let mut i: c_int;
    let original: c_int;

    if cx.cg.snap.is_none() {
        return;
    }
    if cx.cg.snap().ps.pm_flags & PMF_FOLLOW != 0 {
        return;
    }

    cx.cg.weaponSelectTime = cx.cg.time;
    original = cx.cg.weaponSelect;

    i = 0;
    while i < 16 {
        cx.cg.weaponSelect -= 1;
        if cx.cg.weaponSelect == -1 {
            cx.cg.weaponSelect = 15;
        }
        if cx.cg.weaponSelect == WP_GAUNTLET {
            i += 1;
            continue; // never cycle to gauntlet
        }
        if CG_WeaponSelectable(cx, cx.cg.weaponSelect) {
            break;
        }
        i += 1;
    }
    if i == 16 {
        cx.cg.weaponSelect = original;
    }
}

pub fn CG_Weapon_f(cx: Cx) {
    let num: c_int;

    if cx.cg.snap.is_none() {
        return;
    }
    if cx.cg.snap().ps.pm_flags & PMF_FOLLOW != 0 {
        return;
    }

    num = atoi(&CG_Argv(cx, 1));

    if num < 1 || num > 15 {
        return;
    }

    cx.cg.weaponSelectTime = cx.cg.time;

    if cx.cg.snap().ps.stats[STAT_WEAPONS as usize] & (1 << num) == 0 {
        return; // don't have the weapon
    }

    cx.cg.weaponSelect = num;
}

/// The current weapon has just run out of ammo
pub fn CG_OutOfAmmoChange(cx: Cx) {
    let mut i: c_int;

    cx.cg.weaponSelectTime = cx.cg.time;

    i = 15;
    while i > 0 {
        if CG_WeaponSelectable(cx, i) {
            cx.cg.weaponSelect = i;
            break;
        }
        i -= 1;
    }
}

/*
===================================================================================================

WEAPON EVENTS

===================================================================================================
*/

/// Caused by an EV_FIRE_WEAPON event
pub fn CG_FireWeapon(cx: Cx, cent: EntRef) {
    let mut c: c_int;

    let (weapon, number, powerups) = {
        let e = cx.cent(cent);
        (e.currentState.weapon, e.currentState.number, e.currentState.powerups)
    };
    if weapon == WP_NONE {
        return;
    }
    if weapon >= WP_NUM_WEAPONS {
        cg_error!(c"CG_FireWeapon: ent->weapon >= WP_NUM_WEAPONS");
        return;
    }
    let weap = cx.cg_weapons[weapon as usize];

    // mark the entity as muzzle flashing, so when it is added it will
    // append the flash to the weapon model
    cx.cent_mut(cent).muzzleFlashTime = cx.cg.time;

    // lightning gun only does this this on initial press
    if weapon == WP_LIGHTNING {
        if cx.cent(cent).pe.lightningFiring != 0 {
            return;
        }
    }

    // play quad sound if needed
    if powerups & (1 << PW_QUAD) != 0 {
        trap_S_StartSound(None, number, CHAN_ITEM as c_int, cx.cgs.media.quadSound);
    }

    // play a sound
    c = 0;
    while c < 4 {
        if weap.flashSound[c as usize] == 0 {
            break;
        }
        c += 1;
    }
    if c > 0 {
        c = rand() % c;
        if weap.flashSound[c as usize] != 0 {
            trap_S_StartSound(None, number, CHAN_WEAPON as c_int, weap.flashSound[c as usize]);
        }
    }

    // do brass ejection
    if let Some(eject) = weap.ejectBrassFunc {
        if cx.cv.cg_brassTime.integer > 0 {
            eject(cx, cent);
        }
    }
}

/// The lightning gun's impact (and baseq3's default): sfx, mark, radius
fn lightning_hit(cx: Cx) -> (sfxHandle_t, qhandle_t, f32) {
    let sfx: sfxHandle_t;
    // no explosion at LG impact, it is added with the beam
    let r = rand() & 3;
    if r < 2 {
        sfx = cx.cgs.media.sfx_lghit2;
    } else if r == 2 {
        sfx = cx.cgs.media.sfx_lghit1;
    } else {
        sfx = cx.cgs.media.sfx_lghit3;
    }
    (sfx, cx.cgs.media.holeMarkShader, 12.0)
}

/// Caused by an EV_MISSILE_MISS event, or directly by local bullet tracing
#[allow(unused_assignments)]
#[cfg_attr(not(missionpack), allow(unused_variables))]
pub fn CG_MissileHitWall(
    cx: Cx,
    weapon: c_int,
    clientNum: c_int,
    origin: &vec3_t,
    dir: &vec3_t,
    soundType: impactSound_t,
) {
    let mut mod_: qhandle_t;
    let mut mark: qhandle_t;
    let mut shader: qhandle_t;
    let mut sfx: sfxHandle_t;
    let mut radius: f32;
    let mut light: f32;
    let mut lightColor: vec3_t = [0.0; 3];
    let alphaFade: qboolean;
    let mut isSprite: qboolean;
    let mut duration: c_int;
    let mut sprOrg: vec3_t = [0.0; 3];
    let mut sprVel: vec3_t = [0.0; 3];

    mark = 0;
    radius = 32.0;
    sfx = 0;
    mod_ = 0;
    shader = 0;
    light = 0.0;
    lightColor[0] = 1.0;
    lightColor[1] = 1.0;
    lightColor[2] = 0.0;

    // set defaults
    isSprite = qfalse;
    duration = 600;

    match weapon {
        #[cfg(missionpack)]
        WP_LIGHTNING => {
            (sfx, mark, radius) = lightning_hit(cx);
        }
        #[cfg(missionpack)]
        WP_PROX_LAUNCHER => {
            mod_ = cx.cgs.media.dishFlashModel;
            shader = cx.cgs.media.grenadeExplosionShader;
            sfx = cx.cgs.media.sfx_proxexp;
            mark = cx.cgs.media.burnMarkShader;
            radius = 64.0;
            light = 300.0;
            isSprite = qtrue;
        }
        WP_GRENADE_LAUNCHER => {
            mod_ = cx.cgs.media.dishFlashModel;
            shader = cx.cgs.media.grenadeExplosionShader;
            sfx = cx.cgs.media.sfx_rockexp;
            mark = cx.cgs.media.burnMarkShader;
            radius = 64.0;
            light = 300.0;
            isSprite = qtrue;
        }
        WP_ROCKET_LAUNCHER => {
            mod_ = cx.cgs.media.dishFlashModel;
            shader = cx.cgs.media.rocketExplosionShader;
            sfx = cx.cgs.media.sfx_rockexp;
            mark = cx.cgs.media.burnMarkShader;
            radius = 64.0;
            light = 300.0;
            isSprite = qtrue;
            duration = 1000;
            lightColor[0] = 1.0;
            lightColor[1] = 0.75;
            lightColor[2] = 0.0;
            if cx.cv.cg_oldRocket.integer == 0 {
                // explosion sprite animation
                VectorMA(origin, 24.0, dir, &mut sprOrg);
                VectorScale(dir, 64.0, &mut sprVel);

                CG_ParticleExplosion(cx, c"explode1", &sprOrg, &sprVel, 1400, 20, 30);
            }
        }
        WP_RAILGUN => {
            mod_ = cx.cgs.media.ringFlashModel;
            shader = cx.cgs.media.railExplosionShader;
            sfx = cx.cgs.media.sfx_plasmaexp;
            mark = cx.cgs.media.energyMarkShader;
            radius = 24.0;
        }
        WP_PLASMAGUN => {
            mod_ = cx.cgs.media.ringFlashModel;
            shader = cx.cgs.media.plasmaExplosionShader;
            sfx = cx.cgs.media.sfx_plasmaexp;
            mark = cx.cgs.media.energyMarkShader;
            radius = 16.0;
        }
        WP_BFG => {
            mod_ = cx.cgs.media.dishFlashModel;
            shader = cx.cgs.media.bfgExplosionShader;
            sfx = cx.cgs.media.sfx_rockexp;
            mark = cx.cgs.media.burnMarkShader;
            radius = 32.0;
            isSprite = qtrue;
        }
        WP_SHOTGUN => {
            mod_ = cx.cgs.media.bulletFlashModel;
            shader = cx.cgs.media.bulletExplosionShader;
            mark = cx.cgs.media.bulletMarkShader;
            sfx = 0;
            radius = 4.0;
        }

        #[cfg(missionpack)]
        WP_CHAINGUN => {
            mod_ = cx.cgs.media.bulletFlashModel;
            if soundType == IMPACTSOUND_FLESH {
                sfx = cx.cgs.media.sfx_chghitflesh;
            } else if soundType == IMPACTSOUND_METAL {
                sfx = cx.cgs.media.sfx_chghitmetal;
            } else {
                sfx = cx.cgs.media.sfx_chghit;
            }
            mark = cx.cgs.media.bulletMarkShader;

            let r = rand() & 3;
            if r < 2 {
                sfx = cx.cgs.media.sfx_ric1;
            } else if r == 2 {
                sfx = cx.cgs.media.sfx_ric2;
            } else {
                sfx = cx.cgs.media.sfx_ric3;
            }

            radius = 8.0;
        }

        WP_MACHINEGUN => {
            mod_ = cx.cgs.media.bulletFlashModel;
            shader = cx.cgs.media.bulletExplosionShader;
            mark = cx.cgs.media.bulletMarkShader;

            let r = rand() & 3;
            if r == 0 {
                sfx = cx.cgs.media.sfx_ric1;
            } else if r == 1 {
                sfx = cx.cgs.media.sfx_ric2;
            } else {
                sfx = cx.cgs.media.sfx_ric3;
            }

            radius = 8.0;
        }

        // default: falls into the case after it (see the module's doc)
        #[cfg(missionpack)]
        _ => {
            // WP_NAILGUN
            if soundType == IMPACTSOUND_FLESH {
                sfx = cx.cgs.media.sfx_nghitflesh;
            } else if soundType == IMPACTSOUND_METAL {
                sfx = cx.cgs.media.sfx_nghitmetal;
            } else {
                sfx = cx.cgs.media.sfx_nghit;
            }
            mark = cx.cgs.media.holeMarkShader;
            radius = 12.0;
        }
        #[cfg(not(missionpack))]
        _ => {
            // WP_LIGHTNING
            (sfx, mark, radius) = lightning_hit(cx);
        }
    }

    if sfx != 0 {
        trap_S_StartSound(Some(origin), ENTITYNUM_WORLD, CHAN_AUTO as c_int, sfx);
    }

    //
    // create the explosion
    //
    if mod_ != 0 {
        let le = CG_MakeExplosion(cx, origin, Some(dir), mod_, shader, duration, isSprite);
        let color1 = cx.cgs.clientinfo[clientNum as usize].color1;
        let l = &mut cx.cg_localEntities[le];
        l.light = light;
        VectorCopy(&lightColor, &mut l.lightColor);
        if weapon == WP_RAILGUN {
            // colorize with client color
            l.color[0] = color1[0];
            l.color[1] = color1[1];
            l.color[2] = color1[2];
        }
    }

    //
    // impact mark
    //
    alphaFade = (mark == cx.cgs.media.energyMarkShader) as qboolean; // plasma fades alpha, all others fade color
    if weapon == WP_RAILGUN {
        // colorize with client color
        let color = cx.cgs.clientinfo[clientNum as usize].color2;
        CG_ImpactMark(
            cx,
            mark,
            origin,
            dir,
            random() * 360.0,
            color[0],
            color[1],
            color[2],
            1.0,
            alphaFade,
            radius,
            qfalse,
        );
    } else {
        CG_ImpactMark(cx, mark, origin, dir, random() * 360.0, 1.0, 1.0, 1.0, 1.0, alphaFade, radius, qfalse);
    }
}

pub fn CG_MissileHitPlayer(cx: Cx, weapon: c_int, origin: &vec3_t, dir: &vec3_t, entityNum: c_int) {
    CG_Bleed(cx, origin, entityNum);

    // some weapons will make an explosion with the blood, while
    // others will just make the blood
    match weapon {
        WP_GRENADE_LAUNCHER | WP_ROCKET_LAUNCHER => {
            CG_MissileHitWall(cx, weapon, 0, origin, dir, IMPACTSOUND_FLESH);
        }
        #[cfg(missionpack)]
        WP_NAILGUN | WP_CHAINGUN | WP_PROX_LAUNCHER => {
            CG_MissileHitWall(cx, weapon, 0, origin, dir, IMPACTSOUND_FLESH);
        }
        _ => {}
    }
}

/*
============================================================================

SHOTGUN TRACING

============================================================================
*/

fn CG_ShotgunPellet(cx: Cx, start: &vec3_t, end: &vec3_t, skipNum: c_int) {
    let tr: trace_t;
    let sourceContentType: c_int;
    let destContentType: c_int;

    tr = CG_Trace(cx, start, None, None, end, skipNum, MASK_SHOT);

    sourceContentType = trap_CM_PointContents(start, 0);
    destContentType = trap_CM_PointContents(&tr.endpos, 0);

    // FIXME: should probably move this cruft into CG_BubbleTrail
    if sourceContentType == destContentType {
        if sourceContentType & CONTENTS_WATER != 0 {
            CG_BubbleTrail(cx, start, &tr.endpos, 32.0);
        }
    } else if sourceContentType & CONTENTS_WATER != 0 {
        let mut trace: trace_t = q3zero::zeroed();

        trap_CM_BoxTrace(&mut trace, end, start, None, None, 0, CONTENTS_WATER);
        CG_BubbleTrail(cx, start, &trace.endpos, 32.0);
    } else if destContentType & CONTENTS_WATER != 0 {
        let mut trace: trace_t = q3zero::zeroed();

        trap_CM_BoxTrace(&mut trace, start, end, None, None, 0, CONTENTS_WATER);
        CG_BubbleTrail(cx, &tr.endpos, &trace.endpos, 32.0);
    }

    if tr.surfaceFlags & SURF_NOIMPACT != 0 {
        return;
    }

    if cx.cg_entities[tr.entityNum as usize].currentState.eType == ET_PLAYER {
        CG_MissileHitPlayer(cx, WP_SHOTGUN, &tr.endpos, &tr.plane.normal, tr.entityNum);
    } else {
        if tr.surfaceFlags & SURF_NOIMPACT != 0 {
            // SURF_NOIMPACT will not make a flame puff or a mark
            return;
        }
        if tr.surfaceFlags & SURF_METALSTEPS != 0 {
            CG_MissileHitWall(cx, WP_SHOTGUN, 0, &tr.endpos, &tr.plane.normal, IMPACTSOUND_METAL);
        } else {
            CG_MissileHitWall(cx, WP_SHOTGUN, 0, &tr.endpos, &tr.plane.normal, IMPACTSOUND_DEFAULT);
        }
    }
}

/// Perform the same traces the server did to locate the
/// hit splashes
fn CG_ShotgunPattern(cx: Cx, origin: &vec3_t, origin2: &vec3_t, mut seed: c_int, otherEntNum: c_int) {
    let mut i: c_int;
    let mut r: f32;
    let mut u: f32;
    let mut end: vec3_t = [0.0; 3];
    let mut forward: vec3_t = [0.0; 3];
    let mut right: vec3_t = [0.0; 3];
    let mut up: vec3_t = [0.0; 3];

    // derive the right and up vectors from the forward vector, because
    // the client won't have any other information
    VectorNormalize2(origin2, &mut forward);
    PerpendicularVector(&mut right, &forward);
    CrossProduct(&forward, &right, &mut up);

    // generate the "random" spread pattern
    i = 0;
    while i < DEFAULT_SHOTGUN_COUNT {
        r = Q_crandom(&mut seed) * DEFAULT_SHOTGUN_SPREAD as f32 * 16.0;
        u = Q_crandom(&mut seed) * DEFAULT_SHOTGUN_SPREAD as f32 * 16.0;
        VectorMA(origin, (8192 * 16) as f32, &forward, &mut end);
        let e = end;
        VectorMA(&e, r, &right, &mut end);
        let e = end;
        VectorMA(&e, u, &up, &mut end);

        CG_ShotgunPellet(cx, origin, &end, otherEntNum);
        i += 1;
    }
}

pub fn CG_ShotgunFire(cx: Cx, es: &entityState_t) {
    let mut v: vec3_t = [0.0; 3];

    VectorSubtract(&es.origin2, &es.pos.trBase, &mut v);
    VectorNormalize(&mut v);
    let vv = v;
    VectorScale(&vv, 32.0, &mut v);
    let vv = v;
    VectorAdd(&es.pos.trBase, &vv, &mut v);

    if trap_CM_PointContents(&es.pos.trBase, 0) & CONTENTS_WATER == 0 {
        let up: vec3_t = [0.0, 0.0, 8.0];
        let time = cx.cg.time;
        let shader = cx.cgs.media.shotgunSmokePuffShader;
        CG_SmokePuff(cx, &v, &up, 32.0, 1.0, 1.0, 1.0, 0.33, 900.0, time, 0, LEF_PUFF_DONT_SCALE, shader);
    }
    CG_ShotgunPattern(cx, &es.pos.trBase, &es.origin2, es.eventParm, es.otherEntityNum);
}

/*
============================================================================

BULLETS

============================================================================
*/

pub fn CG_Tracer(cx: Cx, source: &vec3_t, dest: &vec3_t) {
    let mut forward: vec3_t = [0.0; 3];
    let mut right: vec3_t = [0.0; 3];
    let mut verts: [polyVert_t; 4] = [polyVert_t::default(); 4];
    let mut line: vec3_t = [0.0; 3];
    let len: f32;
    let begin: f32;
    let mut end: f32;
    let mut start: vec3_t = [0.0; 3];
    let mut finish: vec3_t = [0.0; 3];
    let mut midpoint: vec3_t = [0.0; 3];

    // tracer
    VectorSubtract(dest, source, &mut forward);
    len = VectorNormalize(&mut forward);

    // start at least a little ways from the muzzle
    if len < 100.0 {
        return;
    }
    begin = 50.0 + random() * (len - 60.0);
    end = begin + cx.cv.cg_tracerLength.value;
    if end > len {
        end = len;
    }
    VectorMA(source, begin, &forward, &mut start);
    VectorMA(source, end, &forward, &mut finish);

    let viewaxis = cx.cg.refdef.viewaxis;
    let tracerWidth = cx.cv.cg_tracerWidth.value;
    line[0] = DotProduct(&forward, &viewaxis[1]);
    line[1] = DotProduct(&forward, &viewaxis[2]);

    VectorScale(&viewaxis[1], line[1], &mut right);
    let rr = right;
    VectorMA(&rr, -line[0], &viewaxis[2], &mut right);
    VectorNormalize(&mut right);

    VectorMA(&finish, tracerWidth, &right, &mut verts[0].xyz);
    verts[0].st[0] = 0.0;
    verts[0].st[1] = 1.0;
    verts[0].modulate[0] = 255;
    verts[0].modulate[1] = 255;
    verts[0].modulate[2] = 255;
    verts[0].modulate[3] = 255;

    VectorMA(&finish, -tracerWidth, &right, &mut verts[1].xyz);
    verts[1].st[0] = 1.0;
    verts[1].st[1] = 0.0;
    verts[1].modulate[0] = 255;
    verts[1].modulate[1] = 255;
    verts[1].modulate[2] = 255;
    verts[1].modulate[3] = 255;

    VectorMA(&start, -tracerWidth, &right, &mut verts[2].xyz);
    verts[2].st[0] = 1.0;
    verts[2].st[1] = 1.0;
    verts[2].modulate[0] = 255;
    verts[2].modulate[1] = 255;
    verts[2].modulate[2] = 255;
    verts[2].modulate[3] = 255;

    VectorMA(&start, tracerWidth, &right, &mut verts[3].xyz);
    verts[3].st[0] = 0.0;
    verts[3].st[1] = 0.0;
    verts[3].modulate[0] = 255;
    verts[3].modulate[1] = 255;
    verts[3].modulate[2] = 255;
    verts[3].modulate[3] = 255;

    trap_R_AddPolyToScene(cx.cgs.media.tracerShader, &verts);

    midpoint[0] = (start[0] + finish[0]) * 0.5;
    midpoint[1] = (start[1] + finish[1]) * 0.5;
    midpoint[2] = (start[2] + finish[2]) * 0.5;

    // add the tracer sound
    trap_S_StartSound(Some(&midpoint), ENTITYNUM_WORLD, CHAN_AUTO as c_int, cx.cgs.media.tracerSound);
}

fn CG_CalcMuzzlePoint(cx: Cx, entityNum: c_int, muzzle: &mut vec3_t) -> bool {
    let mut forward: vec3_t = [0.0; 3];
    let anim: c_int;

    if entityNum == cx.cg.snap().ps.clientNum {
        let ps = &cx.cg.snap().ps;
        VectorCopy(&ps.origin, muzzle);
        muzzle[2] += ps.viewheight as f32;
        AngleVectors(&ps.viewangles, Some(&mut forward), None, None);
        let m = *muzzle;
        VectorMA(&m, 14.0, &forward, muzzle);
        return true;
    }

    let cent = &cx.cg_entities[entityNum as usize];
    if cent.currentValid == 0 {
        return false;
    }

    VectorCopy(&cent.currentState.pos.trBase, muzzle);

    AngleVectors(&cent.currentState.apos.trBase, Some(&mut forward), None, None);
    anim = cent.currentState.legsAnim & !ANIM_TOGGLEBIT;
    if anim == LEGS_WALKCR || anim == LEGS_IDLECR {
        muzzle[2] += CROUCH_VIEWHEIGHT as f32;
    } else {
        muzzle[2] += DEFAULT_VIEWHEIGHT as f32;
    }

    let m = *muzzle;
    VectorMA(&m, 14.0, &forward, muzzle);

    true
}

/// Renders bullet effects.
pub fn CG_Bullet(
    cx: Cx,
    end: &vec3_t,
    sourceEntityNum: c_int,
    normal: &vec3_t,
    flesh: qboolean,
    fleshEntityNum: c_int,
) {
    let mut trace: trace_t = q3zero::zeroed();
    let sourceContentType: c_int;
    let destContentType: c_int;
    let mut start: vec3_t = [0.0; 3];

    // if the shooter is currently valid, calc a source point and possibly
    // do trail effects
    if sourceEntityNum >= 0 && cx.cv.cg_tracerChance.value > 0.0 {
        if CG_CalcMuzzlePoint(cx, sourceEntityNum, &mut start) {
            sourceContentType = trap_CM_PointContents(&start, 0);
            destContentType = trap_CM_PointContents(end, 0);

            // do a complete bubble trail if necessary
            if (sourceContentType == destContentType) && (sourceContentType & CONTENTS_WATER) != 0 {
                CG_BubbleTrail(cx, &start, end, 32.0);
            }
            // bubble trail from water into air
            else if (sourceContentType & CONTENTS_WATER) != 0 {
                trap_CM_BoxTrace(&mut trace, end, &start, None, None, 0, CONTENTS_WATER);
                CG_BubbleTrail(cx, &start, &trace.endpos, 32.0);
            }
            // bubble trail from air into water
            else if (destContentType & CONTENTS_WATER) != 0 {
                trap_CM_BoxTrace(&mut trace, &start, end, None, None, 0, CONTENTS_WATER);
                CG_BubbleTrail(cx, &trace.endpos, end, 32.0);
            }

            // draw a tracer
            if random() < cx.cv.cg_tracerChance.value {
                CG_Tracer(cx, &start, end);
            }
        }
    }

    // impact splash and mark
    if flesh != 0 {
        CG_Bleed(cx, end, fleshEntityNum);
    } else {
        CG_MissileHitWall(cx, WP_MACHINEGUN, 0, end, normal, IMPACTSOUND_DEFAULT);
    }
}
