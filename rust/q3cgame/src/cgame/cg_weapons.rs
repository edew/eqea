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
//!   gcc converts it through int (cvttsd2si) and keeps the low byte, as
//!   `c_dtoi(..) as byte` does here.

use super::*;

/// `&cg_weapons[n]`, unchecked as in C
#[inline(always)]
unsafe fn weapon_info(mut cx: Cx, n: c_int) -> *mut weaponInfo_t {
    (addr_of_mut!(cx.cg_weapons) as *mut weaponInfo_t).offset(n as isize)
}

/// `&cg_entities[n]`
#[inline(always)]
unsafe fn entity(mut cx: Cx, n: c_int) -> *mut centity_t {
    (addr_of_mut!(cx.cg_entities) as *mut centity_t).offset(n as isize)
}

/// `&cgs.clientinfo[n]`
#[inline(always)]
unsafe fn clientinfo(mut cx: Cx, n: c_int) -> *mut clientInfo_t {
    (addr_of_mut!(cx.cgs.clientinfo) as *mut clientInfo_t).offset(n as isize)
}

/// `bg_itemlist + n`
#[inline(always)]
unsafe fn item_at(n: c_int) -> *mut gitem_t {
    (addr_of_mut!(bg_itemlist) as *mut gitem_t).offset(n as isize)
}

/// the head of a vec3_t inside a struct, as the C's array decays
macro_rules! v {
    ($e:expr) => {
        addr_of_mut!($e) as *mut vec_t
    };
}

/// `MAKERGB( v, r, g, b )`
#[inline(always)]
unsafe fn MAKERGB(v: *mut vec_t, r: f32, g: f32, b: f32) {
    *v = r;
    *v.add(1) = g;
    *v.add(2) = b;
}

/// `x[i] = o[0] * v[0][i] + o[1] * v[1][i] + o[2] * v[2][i]`, the
/// brass and trail offsets and velocities, in float
#[inline(always)]
fn rotate(o: &vec3_t, v: &[vec3_t; 3], x: &mut vec3_t) {
    x[0] = o[0] * v[0][0] + o[1] * v[1][0] + o[2] * v[2][0];
    x[1] = o[0] * v[0][1] + o[1] * v[1][1] + o[2] * v[2][1];
    x[2] = o[0] * v[0][2] + o[1] * v[1][2] + o[2] * v[2][2];
}

unsafe extern "C" fn CG_MachineGunEjectBrass(cx: Cx, cent: *mut centity_t) {
    let le: *mut localEntity_t;
    let re: *mut refEntity_t;
    let mut velocity: vec3_t = [0.0; 3];
    let mut xvelocity: vec3_t = [0.0; 3];
    let mut offset: vec3_t = [0.0; 3];
    let mut xoffset: vec3_t = [0.0; 3];
    let mut waterScale: f32 = 1.0;
    let mut v: [vec3_t; 3] = [[0.0; 3]; 3];

    if cx.cv.cg_brassTime.integer <= 0 {
        return;
    }

    le = CG_AllocLocalEntity(cx);
    re = addr_of_mut!((*le).refEntity);

    velocity[0] = 0.0;
    velocity[1] = (-50.0 + 40.0 * crandom()) as f32;
    velocity[2] = (100.0 + 50.0 * crandom()) as f32;

    (*le).leType = LE_FRAGMENT;
    (*le).startTime = cx.cg.time;
    (*le).endTime = c_ftoi(
        (*le).startTime.wrapping_add(cx.cv.cg_brassTime.integer) as f32
            + (cx.cv.cg_brassTime.integer / 4) as f32 * random(),
    );

    (*le).pos.trType = TR_GRAVITY;
    (*le).pos.trTime = cx.cg.time.wrapping_sub(rand() & 15);

    AnglesToAxis(v!((*cent).lerpAngles), v.as_mut_ptr());

    offset[0] = 8.0;
    offset[1] = -4.0;
    offset[2] = 24.0;

    rotate(&offset, &v, &mut xoffset);
    VectorAdd(v!((*cent).lerpOrigin), xoffset.as_ptr(), v!((*re).origin));

    VectorCopy(v!((*re).origin), v!((*le).pos.trBase));

    if CG_PointContents(cx, v!((*re).origin), -1) & CONTENTS_WATER != 0 {
        waterScale = 0.10;
    }

    rotate(&velocity, &v, &mut xvelocity);
    VectorScale(xvelocity.as_ptr(), waterScale, v!((*le).pos.trDelta));

    AxisCopy(addr_of!(axisDefault) as *const vec3_t, addr_of_mut!((*re).axis) as *mut vec3_t);
    (*re).hModel = cx.cgs.media.machinegunBrassModel;

    (*le).bounceFactor = (0.4 * waterScale as f64) as f32;

    (*le).angles.trType = TR_LINEAR;
    (*le).angles.trTime = cx.cg.time;
    (*le).angles.trBase[0] = (rand() & 31) as f32;
    (*le).angles.trBase[1] = (rand() & 31) as f32;
    (*le).angles.trBase[2] = (rand() & 31) as f32;
    (*le).angles.trDelta[0] = 2.0;
    (*le).angles.trDelta[1] = 1.0;
    (*le).angles.trDelta[2] = 0.0;

    (*le).leFlags = LEF_TUMBLE;
    (*le).leBounceSoundType = LEBS_BRASS;
    (*le).leMarkType = LEMT_NONE;
}

unsafe extern "C" fn CG_ShotgunEjectBrass(cx: Cx, cent: *mut centity_t) {
    let mut le: *mut localEntity_t;
    let mut re: *mut refEntity_t;
    let mut velocity: vec3_t = [0.0; 3];
    let mut xvelocity: vec3_t = [0.0; 3];
    let mut offset: vec3_t = [0.0; 3];
    let mut xoffset: vec3_t = [0.0; 3];
    let mut v: [vec3_t; 3] = [[0.0; 3]; 3];
    let mut i: c_int;

    if cx.cv.cg_brassTime.integer <= 0 {
        return;
    }

    i = 0;
    while i < 2 {
        let mut waterScale: f32 = 1.0;

        le = CG_AllocLocalEntity(cx);
        re = addr_of_mut!((*le).refEntity);

        velocity[0] = (60.0 + 60.0 * crandom()) as f32;
        if i == 0 {
            velocity[1] = (40.0 + 10.0 * crandom()) as f32;
        } else {
            velocity[1] = (-40.0 + 10.0 * crandom()) as f32;
        }
        velocity[2] = (100.0 + 50.0 * crandom()) as f32;

        (*le).leType = LE_FRAGMENT;
        (*le).startTime = cx.cg.time;
        (*le).endTime = c_ftoi(
            (*le).startTime.wrapping_add(cx.cv.cg_brassTime.integer.wrapping_mul(3)) as f32
                + cx.cv.cg_brassTime.integer as f32 * random(),
        );

        (*le).pos.trType = TR_GRAVITY;
        (*le).pos.trTime = cx.cg.time;

        AnglesToAxis(v!((*cent).lerpAngles), v.as_mut_ptr());

        offset[0] = 8.0;
        offset[1] = 0.0;
        offset[2] = 24.0;

        rotate(&offset, &v, &mut xoffset);
        VectorAdd(v!((*cent).lerpOrigin), xoffset.as_ptr(), v!((*re).origin));
        VectorCopy(v!((*re).origin), v!((*le).pos.trBase));
        if CG_PointContents(cx, v!((*re).origin), -1) & CONTENTS_WATER != 0 {
            waterScale = 0.10;
        }

        rotate(&velocity, &v, &mut xvelocity);
        VectorScale(xvelocity.as_ptr(), waterScale, v!((*le).pos.trDelta));

        AxisCopy(addr_of!(axisDefault) as *const vec3_t, addr_of_mut!((*re).axis) as *mut vec3_t);
        (*re).hModel = cx.cgs.media.shotgunBrassModel;
        (*le).bounceFactor = 0.3;

        (*le).angles.trType = TR_LINEAR;
        (*le).angles.trTime = cx.cg.time;
        (*le).angles.trBase[0] = (rand() & 31) as f32;
        (*le).angles.trBase[1] = (rand() & 31) as f32;
        (*le).angles.trBase[2] = (rand() & 31) as f32;
        (*le).angles.trDelta[0] = 1.0;
        (*le).angles.trDelta[1] = 0.5;
        (*le).angles.trDelta[2] = 0.0;

        (*le).leFlags = LEF_TUMBLE;
        (*le).leBounceSoundType = LEBS_BRASS;
        (*le).leMarkType = LEMT_NONE;
        i += 1;
    }
}

#[cfg(missionpack)]
unsafe extern "C" fn CG_NailgunEjectBrass(cx: Cx, cent: *mut centity_t) {
    let smoke: *mut localEntity_t;
    let mut origin: vec3_t = [0.0; 3];
    let mut v: [vec3_t; 3] = [[0.0; 3]; 3];
    let mut offset: vec3_t = [0.0; 3];
    let mut xoffset: vec3_t = [0.0; 3];
    let mut up: vec3_t = [0.0; 3];

    AnglesToAxis(v!((*cent).lerpAngles), v.as_mut_ptr());

    offset[0] = 0.0;
    offset[1] = -12.0;
    offset[2] = 24.0;

    rotate(&offset, &v, &mut xoffset);
    VectorAdd(v!((*cent).lerpOrigin), xoffset.as_ptr(), origin.as_mut_ptr());

    VectorSet(up.as_mut_ptr(), 0.0, 0.0, 64.0);

    smoke = CG_SmokePuff(
        cx,
        origin.as_ptr(),
        up.as_ptr(),
        32.0,
        1.0,
        1.0,
        1.0,
        0.33,
        700.0,
        cx.cg.time,
        0,
        0,
        cx.cgs.media.smokePuffShader,
    );
    // use the optimized local entity add
    (*smoke).leType = LE_SCALE_FADE;
}

const RADIUS: f32 = 4.0;
const ROTATION: c_int = 1;
const SPACING: c_int = 5;

pub unsafe extern "C" fn CG_RailTrail(cx: Cx, ci: *mut clientInfo_t, start: *mut vec_t, end: *mut vec_t) {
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

    let mut le: *mut localEntity_t;
    let mut re: *mut refEntity_t;

    *start.add(2) -= 4.0;
    VectorCopy(start, move_.as_mut_ptr());
    VectorSubtract(end, start, vec.as_mut_ptr());
    len = VectorNormalize(vec.as_mut_ptr());
    PerpendicularVector(temp.as_mut_ptr(), vec.as_ptr());
    i = 0;
    while i < 36 {
        RotatePointAroundVector(axis[i as usize].as_mut_ptr(), vec.as_ptr(), temp.as_ptr(), (i * 10) as f32); //banshee 2.4 was 10
        i += 1;
    }

    le = CG_AllocLocalEntity(cx);
    re = addr_of_mut!((*le).refEntity);

    (*le).leType = LE_FADE_RGB;
    (*le).startTime = cx.cg.time;
    (*le).endTime = c_ftoi(cx.cg.time as f32 + cx.cv.cg_railTrailTime.value);
    (*le).lifeRate = (1.0 / (*le).endTime.wrapping_sub((*le).startTime) as f64) as f32;

    (*re).shaderTime = cx.cg.time as f32 / 1000.0;
    (*re).reType = RT_RAIL_CORE;
    (*re).customShader = cx.cgs.media.railCoreShader;

    VectorCopy(start, v!((*re).origin));
    VectorCopy(end, v!((*re).oldorigin));

    (*re).shaderRGBA[0] = c_ftoi((*ci).color1[0] * 255.0) as byte;
    (*re).shaderRGBA[1] = c_ftoi((*ci).color1[1] * 255.0) as byte;
    (*re).shaderRGBA[2] = c_ftoi((*ci).color1[2] * 255.0) as byte;
    (*re).shaderRGBA[3] = 255;

    (*le).color[0] = ((*ci).color1[0] as f64 * 0.75) as f32;
    (*le).color[1] = ((*ci).color1[1] as f64 * 0.75) as f32;
    (*le).color[2] = ((*ci).color1[2] as f64 * 0.75) as f32;
    (*le).color[3] = 1.0;

    AxisClear(addr_of_mut!((*re).axis) as *mut vec3_t);

    VectorMA(move_.as_ptr(), 20.0, vec.as_ptr(), move_.as_mut_ptr());
    VectorCopy(move_.as_ptr(), next_move.as_mut_ptr());
    VectorScale(vec.as_ptr(), SPACING as f32, vec.as_mut_ptr());

    if cx.cv.cg_oldRail.integer != 0 {
        // nudge down a bit so it isn't exactly in center
        (*re).origin[2] -= 8.0;
        (*re).oldorigin[2] -= 8.0;
        return;
    }
    skip = -1;

    j = 18;
    i = 0;
    while (i as f32) < len {
        if i != skip {
            skip = i + SPACING;
            le = CG_AllocLocalEntity(cx);
            re = addr_of_mut!((*le).refEntity);
            (*le).leFlags = LEF_PUFF_DONT_SCALE;
            (*le).leType = LE_MOVE_SCALE_FADE;
            (*le).startTime = cx.cg.time;
            (*le).endTime = cx.cg.time.wrapping_add(i >> 1).wrapping_add(600);
            (*le).lifeRate = (1.0 / (*le).endTime.wrapping_sub((*le).startTime) as f64) as f32;

            (*re).shaderTime = cx.cg.time as f32 / 1000.0;
            (*re).reType = RT_SPRITE;
            (*re).radius = 1.1;
            (*re).customShader = cx.cgs.media.railRingsShader;

            (*re).shaderRGBA[0] = c_ftoi((*ci).color2[0] * 255.0) as byte;
            (*re).shaderRGBA[1] = c_ftoi((*ci).color2[1] * 255.0) as byte;
            (*re).shaderRGBA[2] = c_ftoi((*ci).color2[2] * 255.0) as byte;
            (*re).shaderRGBA[3] = 255;

            (*le).color[0] = ((*ci).color2[0] as f64 * 0.75) as f32;
            (*le).color[1] = ((*ci).color2[1] as f64 * 0.75) as f32;
            (*le).color[2] = ((*ci).color2[2] as f64 * 0.75) as f32;
            (*le).color[3] = 1.0;

            (*le).pos.trType = TR_LINEAR;
            (*le).pos.trTime = cx.cg.time;

            VectorCopy(move_.as_ptr(), move2.as_mut_ptr());
            VectorMA(move2.as_ptr(), RADIUS, axis[j as usize].as_ptr(), move2.as_mut_ptr());
            VectorCopy(move2.as_ptr(), v!((*le).pos.trBase));

            (*le).pos.trDelta[0] = axis[j as usize][0] * 6.0;
            (*le).pos.trDelta[1] = axis[j as usize][1] * 6.0;
            (*le).pos.trDelta[2] = axis[j as usize][2] * 6.0;
        }

        VectorAdd(move_.as_ptr(), vec.as_ptr(), move_.as_mut_ptr());

        j = if j + ROTATION < 36 { j + ROTATION } else { (j + ROTATION) % 36 };
        i += SPACING;
    }
}

unsafe extern "C" fn CG_RocketTrail(cx: Cx, ent: *mut centity_t, wi: *const weaponInfo_t) {
    let step: c_int;
    let mut origin: vec3_t = [0.0; 3];
    let mut lastPos: vec3_t = [0.0; 3];
    let mut t: c_int;
    let startTime: c_int;
    let contents: c_int;
    let lastContents: c_int;
    let es: *mut entityState_t;
    let mut up: vec3_t = [0.0; 3];
    let mut smoke: *mut localEntity_t;

    if cx.cv.cg_noProjectileTrail.integer != 0 {
        return;
    }

    up[0] = 0.0;
    up[1] = 0.0;
    up[2] = 0.0;

    step = 50;

    es = addr_of_mut!((*ent).currentState);
    startTime = (*ent).trailTime;
    t = step.wrapping_mul(startTime.wrapping_add(step) / step);

    BG_EvaluateTrajectory(addr_of!((*es).pos), cx.cg.time, origin.as_mut_ptr());
    contents = CG_PointContents(cx, origin.as_ptr(), -1);

    // if object (e.g. grenade) is stationary, don't toss up smoke
    if (*es).pos.trType == TR_STATIONARY {
        (*ent).trailTime = cx.cg.time;
        return;
    }

    BG_EvaluateTrajectory(addr_of!((*es).pos), (*ent).trailTime, lastPos.as_mut_ptr());
    lastContents = CG_PointContents(cx, lastPos.as_ptr(), -1);

    (*ent).trailTime = cx.cg.time;

    if contents & (CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA) != 0 {
        if contents & lastContents & CONTENTS_WATER != 0 {
            CG_BubbleTrail(cx, lastPos.as_mut_ptr(), origin.as_mut_ptr(), 8.0);
        }
        return;
    }

    while t <= (*ent).trailTime {
        BG_EvaluateTrajectory(addr_of!((*es).pos), t, lastPos.as_mut_ptr());

        smoke = CG_SmokePuff(
            cx,
            lastPos.as_ptr(),
            up.as_ptr(),
            (*wi).trailRadius,
            1.0,
            1.0,
            1.0,
            0.33,
            (*wi).wiTrailTime,
            t,
            0,
            0,
            cx.cgs.media.smokePuffShader,
        );
        // use the optimized local entity add
        (*smoke).leType = LE_SCALE_FADE;
        t = t.wrapping_add(step);
    }
}

#[cfg(missionpack)]
unsafe extern "C" fn CG_NailTrail(cx: Cx, ent: *mut centity_t, wi: *const weaponInfo_t) {
    let step: c_int;
    let mut origin: vec3_t = [0.0; 3];
    let mut lastPos: vec3_t = [0.0; 3];
    let mut t: c_int;
    let startTime: c_int;
    let contents: c_int;
    let lastContents: c_int;
    let es: *mut entityState_t;
    let mut up: vec3_t = [0.0; 3];
    let mut smoke: *mut localEntity_t;

    if cx.cv.cg_noProjectileTrail.integer != 0 {
        return;
    }

    up[0] = 0.0;
    up[1] = 0.0;
    up[2] = 0.0;

    step = 50;

    es = addr_of_mut!((*ent).currentState);
    startTime = (*ent).trailTime;
    t = step.wrapping_mul(startTime.wrapping_add(step) / step);

    BG_EvaluateTrajectory(addr_of!((*es).pos), cx.cg.time, origin.as_mut_ptr());
    contents = CG_PointContents(cx, origin.as_ptr(), -1);

    // if object (e.g. grenade) is stationary, don't toss up smoke
    if (*es).pos.trType == TR_STATIONARY {
        (*ent).trailTime = cx.cg.time;
        return;
    }

    BG_EvaluateTrajectory(addr_of!((*es).pos), (*ent).trailTime, lastPos.as_mut_ptr());
    lastContents = CG_PointContents(cx, lastPos.as_ptr(), -1);

    (*ent).trailTime = cx.cg.time;

    if contents & (CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA) != 0 {
        if contents & lastContents & CONTENTS_WATER != 0 {
            CG_BubbleTrail(cx, lastPos.as_mut_ptr(), origin.as_mut_ptr(), 8.0);
        }
        return;
    }

    while t <= (*ent).trailTime {
        BG_EvaluateTrajectory(addr_of!((*es).pos), t, lastPos.as_mut_ptr());

        smoke = CG_SmokePuff(
            cx,
            lastPos.as_ptr(),
            up.as_ptr(),
            (*wi).trailRadius,
            1.0,
            1.0,
            1.0,
            0.33,
            (*wi).wiTrailTime,
            t,
            0,
            0,
            cx.cgs.media.nailPuffShader,
        );
        // use the optimized local entity add
        (*smoke).leType = LE_SCALE_FADE;
        t = t.wrapping_add(step);
    }
}

unsafe extern "C" fn CG_PlasmaTrail(cx: Cx, cent: *mut centity_t, wi: *const weaponInfo_t) {
    let le: *mut localEntity_t;
    let re: *mut refEntity_t;
    let es: *mut entityState_t;
    let mut velocity: vec3_t = [0.0; 3];
    let mut xvelocity: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let mut offset: vec3_t = [0.0; 3];
    let mut xoffset: vec3_t = [0.0; 3];
    let mut v: [vec3_t; 3] = [[0.0; 3]; 3];
    let _t: c_int;
    let startTime: c_int;
    let step: c_int;

    let mut waterScale: f32 = 1.0;

    if cx.cv.cg_noProjectileTrail.integer != 0 || cx.cv.cg_oldPlasma.integer != 0 {
        return;
    }

    step = 50;

    es = addr_of_mut!((*cent).currentState);
    startTime = (*cent).trailTime;
    _t = step.wrapping_mul(startTime.wrapping_add(step) / step);

    BG_EvaluateTrajectory(addr_of!((*es).pos), cx.cg.time, origin.as_mut_ptr());

    le = CG_AllocLocalEntity(cx);
    re = addr_of_mut!((*le).refEntity);

    velocity[0] = (60.0 - 120.0 * crandom()) as f32;
    velocity[1] = (40.0 - 80.0 * crandom()) as f32;
    velocity[2] = (100.0 - 200.0 * crandom()) as f32;

    (*le).leType = LE_MOVE_SCALE_FADE;
    (*le).leFlags = LEF_TUMBLE;
    (*le).leBounceSoundType = LEBS_NONE;
    (*le).leMarkType = LEMT_NONE;

    (*le).startTime = cx.cg.time;
    (*le).endTime = (*le).startTime.wrapping_add(600);

    (*le).pos.trType = TR_GRAVITY;
    (*le).pos.trTime = cx.cg.time;

    AnglesToAxis(v!((*cent).lerpAngles), v.as_mut_ptr());

    offset[0] = 2.0;
    offset[1] = 2.0;
    offset[2] = 2.0;

    rotate(&offset, &v, &mut xoffset);

    VectorAdd(origin.as_ptr(), xoffset.as_ptr(), v!((*re).origin));
    VectorCopy(v!((*re).origin), v!((*le).pos.trBase));

    if CG_PointContents(cx, v!((*re).origin), -1) & CONTENTS_WATER != 0 {
        waterScale = 0.10;
    }

    rotate(&velocity, &v, &mut xvelocity);
    VectorScale(xvelocity.as_ptr(), waterScale, v!((*le).pos.trDelta));

    AxisCopy(addr_of!(axisDefault) as *const vec3_t, addr_of_mut!((*re).axis) as *mut vec3_t);
    (*re).shaderTime = cx.cg.time as f32 / 1000.0;
    (*re).reType = RT_SPRITE;
    (*re).radius = 0.25;
    (*re).customShader = cx.cgs.media.railRingsShader;
    (*le).bounceFactor = 0.3;

    (*re).shaderRGBA[0] = c_ftoi((*wi).flashDlightColor[0] * 63.0) as byte;
    (*re).shaderRGBA[1] = c_ftoi((*wi).flashDlightColor[1] * 63.0) as byte;
    (*re).shaderRGBA[2] = c_ftoi((*wi).flashDlightColor[2] * 63.0) as byte;
    (*re).shaderRGBA[3] = 63;

    (*le).color[0] = ((*wi).flashDlightColor[0] as f64 * 0.2) as f32;
    (*le).color[1] = ((*wi).flashDlightColor[1] as f64 * 0.2) as f32;
    (*le).color[2] = ((*wi).flashDlightColor[2] as f64 * 0.2) as f32;
    (*le).color[3] = 0.25;

    (*le).angles.trType = TR_LINEAR;
    (*le).angles.trTime = cx.cg.time;
    (*le).angles.trBase[0] = (rand() & 31) as f32;
    (*le).angles.trBase[1] = (rand() & 31) as f32;
    (*le).angles.trBase[2] = (rand() & 31) as f32;
    (*le).angles.trDelta[0] = 1.0;
    (*le).angles.trDelta[1] = 0.5;
    (*le).angles.trDelta[2] = 0.0;
}

pub unsafe extern "C" fn CG_GrappleTrail(cx: Cx, ent: *mut centity_t, _wi: *const weaponInfo_t) {
    let mut origin: vec3_t = [0.0; 3];
    let es: *mut entityState_t;
    let mut forward: vec3_t = [0.0; 3];
    let mut up: vec3_t = [0.0; 3];
    let mut beam: refEntity_t;

    es = addr_of_mut!((*ent).currentState);

    BG_EvaluateTrajectory(addr_of!((*es).pos), cx.cg.time, origin.as_mut_ptr());
    (*ent).trailTime = cx.cg.time;

    beam = core::mem::zeroed();
    //FIXME adjust for muzzle position
    VectorCopy(v!((*entity(cx, (*ent).currentState.otherEntityNum)).lerpOrigin), beam.origin.as_mut_ptr());
    beam.origin[2] += 26.0;
    AngleVectors(
        v!((*entity(cx, (*ent).currentState.otherEntityNum)).lerpAngles),
        forward.as_mut_ptr(),
        null_mut(),
        up.as_mut_ptr(),
    );
    VectorMA(beam.origin.as_ptr(), -6.0, up.as_ptr(), beam.origin.as_mut_ptr());
    VectorCopy(origin.as_ptr(), beam.oldorigin.as_mut_ptr());

    if Distance(beam.origin.as_ptr(), beam.oldorigin.as_ptr()) < 64.0 {
        return; // Don't draw if close
    }

    beam.reType = RT_LIGHTNING;
    beam.customShader = cx.cgs.media.lightningShader;

    AxisClear(beam.axis.as_mut_ptr());
    beam.shaderRGBA[0] = 0xff;
    beam.shaderRGBA[1] = 0xff;
    beam.shaderRGBA[2] = 0xff;
    beam.shaderRGBA[3] = 0xff;
    trap_R_AddRefEntityToScene(&beam);
}

unsafe extern "C" fn CG_GrenadeTrail(cx: Cx, ent: *mut centity_t, wi: *const weaponInfo_t) {
    CG_RocketTrail(cx, ent, wi);
}

/// The server says this item is used on this level
pub unsafe extern "C" fn CG_RegisterWeapon(mut cx: Cx, weaponNum: c_int) {
    let weaponInfo: *mut weaponInfo_t;
    let mut item: *mut gitem_t;
    let mut ammo: *mut gitem_t;
    let mut path = [0 as c_char; MAX_QPATH as usize];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut i: c_int;

    weaponInfo = weapon_info(cx, weaponNum);

    if weaponNum == 0 {
        return;
    }

    if (*weaponInfo).registered != 0 {
        return;
    }

    memset(weaponInfo as *mut c_void, 0, size_of::<weaponInfo_t>());
    (*weaponInfo).registered = qtrue;

    item = item_at(1);
    while !(*item).classname.is_null() {
        if (*item).giType == IT_WEAPON && (*item).giTag == weaponNum {
            (*weaponInfo).item = item;
            break;
        }
        item = item.add(1);
    }
    if (*item).classname.is_null() {
        cg_error!(c!("Couldn't find weapon %i"), weaponNum);
    }
    CG_RegisterItemVisuals(cx, item.offset_from(item_at(0)) as c_int);

    // load cmodel before model so filecache works
    (*weaponInfo).weaponModel = trap_R_RegisterModel(cstr((*item).world_model[0]));

    // calc midpoint for rotation
    trap_R_ModelBounds((*weaponInfo).weaponModel, &mut mins, &mut maxs);
    i = 0;
    while i < 3 {
        let k = i as usize;
        (*weaponInfo).weaponMidpoint[k] = (mins[k] as f64 + 0.5 * (maxs[k] - mins[k]) as f64) as f32;
        i += 1;
    }

    (*weaponInfo).weaponIcon = trap_R_RegisterShader(cstr((*item).icon));
    (*weaponInfo).ammoIcon = trap_R_RegisterShader(cstr((*item).icon));

    ammo = item_at(1);
    while !(*ammo).classname.is_null() {
        if (*ammo).giType == IT_AMMO && (*ammo).giTag == weaponNum {
            break;
        }
        ammo = ammo.add(1);
    }
    if !(*ammo).classname.is_null() && !(*ammo).world_model[0].is_null() {
        (*weaponInfo).ammoModel = trap_R_RegisterModel(cstr((*ammo).world_model[0]));
    }

    strcpy(path.as_mut_ptr(), (*item).world_model[0]);
    COM_StripExtension(path.as_ptr(), path.as_mut_ptr());
    strcat(path.as_mut_ptr(), c!("_flash.md3"));
    (*weaponInfo).flashModel = trap_R_RegisterModel(cstr(path.as_ptr()));

    strcpy(path.as_mut_ptr(), (*item).world_model[0]);
    COM_StripExtension(path.as_ptr(), path.as_mut_ptr());
    strcat(path.as_mut_ptr(), c!("_barrel.md3"));
    (*weaponInfo).barrelModel = trap_R_RegisterModel(cstr(path.as_ptr()));

    strcpy(path.as_mut_ptr(), (*item).world_model[0]);
    COM_StripExtension(path.as_ptr(), path.as_mut_ptr());
    strcat(path.as_mut_ptr(), c!("_hand.md3"));
    (*weaponInfo).handsModel = trap_R_RegisterModel(cstr(path.as_ptr()));

    if (*weaponInfo).handsModel == 0 {
        (*weaponInfo).handsModel = trap_R_RegisterModel(c"models/weapons2/shotgun/shotgun_hand.md3");
    }

    (*weaponInfo).loopFireSound = qfalse;

    let wi = weaponInfo;
    let flashColor = v!((*wi).flashDlightColor);
    match weaponNum {
        WP_GAUNTLET => {
            MAKERGB(flashColor, 0.6, 0.6, 1.0);
            (*wi).firingSound = trap_S_RegisterSound(c"sound/weapons/melee/fstrun.wav", false);
            (*wi).flashSound[0] = trap_S_RegisterSound(c"sound/weapons/melee/fstatck.wav", false);
        }

        WP_LIGHTNING => {
            MAKERGB(flashColor, 0.6, 0.6, 1.0);
            (*wi).readySound = trap_S_RegisterSound(c"sound/weapons/melee/fsthum.wav", false);
            (*wi).firingSound = trap_S_RegisterSound(c"sound/weapons/lightning/lg_hum.wav", false);

            (*wi).flashSound[0] = trap_S_RegisterSound(c"sound/weapons/lightning/lg_fire.wav", false);
            cx.cgs.media.lightningShader = trap_R_RegisterShader(c"lightningBoltNew");
            cx.cgs.media.lightningExplosionModel = trap_R_RegisterModel(c"models/weaphits/crackle.md3");
            cx.cgs.media.sfx_lghit1 = trap_S_RegisterSound(c"sound/weapons/lightning/lg_hit.wav", false);
            cx.cgs.media.sfx_lghit2 = trap_S_RegisterSound(c"sound/weapons/lightning/lg_hit2.wav", false);
            cx.cgs.media.sfx_lghit3 = trap_S_RegisterSound(c"sound/weapons/lightning/lg_hit3.wav", false);
        }

        WP_GRAPPLING_HOOK => {
            MAKERGB(flashColor, 0.6, 0.6, 1.0);
            (*wi).missileModel = trap_R_RegisterModel(c"models/ammo/rocket/rocket.md3");
            (*wi).missileTrailFunc = Some(CG_GrappleTrail);
            (*wi).missileDlight = 200.0;
            (*wi).wiTrailTime = 2000.0;
            (*wi).trailRadius = 64.0;
            MAKERGB(v!((*wi).missileDlightColor), 1.0, 0.75, 0.0);
            (*wi).readySound = trap_S_RegisterSound(c"sound/weapons/melee/fsthum.wav", false);
            (*wi).firingSound = trap_S_RegisterSound(c"sound/weapons/melee/fstrun.wav", false);
        }

        #[cfg(missionpack)]
        WP_CHAINGUN => {
            (*wi).firingSound = trap_S_RegisterSound(c"sound/weapons/vulcan/wvulfire.wav", false);
            (*wi).loopFireSound = qtrue;
            MAKERGB(flashColor, 1.0, 1.0, 0.0);
            (*wi).flashSound[0] = trap_S_RegisterSound(c"sound/weapons/vulcan/vulcanf1b.wav", false);
            (*wi).flashSound[1] = trap_S_RegisterSound(c"sound/weapons/vulcan/vulcanf2b.wav", false);
            (*wi).flashSound[2] = trap_S_RegisterSound(c"sound/weapons/vulcan/vulcanf3b.wav", false);
            (*wi).flashSound[3] = trap_S_RegisterSound(c"sound/weapons/vulcan/vulcanf4b.wav", false);
            (*wi).ejectBrassFunc = Some(CG_MachineGunEjectBrass);
            cx.cgs.media.bulletExplosionShader = trap_R_RegisterShader(c"bulletExplosion");
        }

        WP_MACHINEGUN => {
            MAKERGB(flashColor, 1.0, 1.0, 0.0);
            (*wi).flashSound[0] = trap_S_RegisterSound(c"sound/weapons/machinegun/machgf1b.wav", false);
            (*wi).flashSound[1] = trap_S_RegisterSound(c"sound/weapons/machinegun/machgf2b.wav", false);
            (*wi).flashSound[2] = trap_S_RegisterSound(c"sound/weapons/machinegun/machgf3b.wav", false);
            (*wi).flashSound[3] = trap_S_RegisterSound(c"sound/weapons/machinegun/machgf4b.wav", false);
            (*wi).ejectBrassFunc = Some(CG_MachineGunEjectBrass);
            cx.cgs.media.bulletExplosionShader = trap_R_RegisterShader(c"bulletExplosion");
        }

        WP_SHOTGUN => {
            MAKERGB(flashColor, 1.0, 1.0, 0.0);
            (*wi).flashSound[0] = trap_S_RegisterSound(c"sound/weapons/shotgun/sshotf1b.wav", false);
            (*wi).ejectBrassFunc = Some(CG_ShotgunEjectBrass);
        }

        WP_ROCKET_LAUNCHER => {
            (*wi).missileModel = trap_R_RegisterModel(c"models/ammo/rocket/rocket.md3");
            (*wi).missileSound = trap_S_RegisterSound(c"sound/weapons/rocket/rockfly.wav", false);
            (*wi).missileTrailFunc = Some(CG_RocketTrail);
            (*wi).missileDlight = 200.0;
            (*wi).wiTrailTime = 2000.0;
            (*wi).trailRadius = 64.0;

            MAKERGB(v!((*wi).missileDlightColor), 1.0, 0.75, 0.0);
            MAKERGB(flashColor, 1.0, 0.75, 0.0);

            (*wi).flashSound[0] = trap_S_RegisterSound(c"sound/weapons/rocket/rocklf1a.wav", false);
            cx.cgs.media.rocketExplosionShader = trap_R_RegisterShader(c"rocketExplosion");
        }

        #[cfg(missionpack)]
        WP_PROX_LAUNCHER => {
            (*wi).missileModel = trap_R_RegisterModel(c"models/weaphits/proxmine.md3");
            (*wi).missileTrailFunc = Some(CG_GrenadeTrail);
            (*wi).wiTrailTime = 700.0;
            (*wi).trailRadius = 32.0;
            MAKERGB(flashColor, 1.0, 0.70, 0.0);
            (*wi).flashSound[0] = trap_S_RegisterSound(c"sound/weapons/proxmine/wstbfire.wav", false);
            cx.cgs.media.grenadeExplosionShader = trap_R_RegisterShader(c"grenadeExplosion");
        }

        WP_GRENADE_LAUNCHER => {
            (*wi).missileModel = trap_R_RegisterModel(c"models/ammo/grenade1.md3");
            (*wi).missileTrailFunc = Some(CG_GrenadeTrail);
            (*wi).wiTrailTime = 700.0;
            (*wi).trailRadius = 32.0;
            MAKERGB(flashColor, 1.0, 0.70, 0.0);
            (*wi).flashSound[0] = trap_S_RegisterSound(c"sound/weapons/grenade/grenlf1a.wav", false);
            cx.cgs.media.grenadeExplosionShader = trap_R_RegisterShader(c"grenadeExplosion");
        }

        #[cfg(missionpack)]
        WP_NAILGUN => {
            (*wi).ejectBrassFunc = Some(CG_NailgunEjectBrass);
            (*wi).missileTrailFunc = Some(CG_NailTrail);
            //		weaponInfo->missileSound = trap_S_RegisterSound( "sound/weapons/nailgun/wnalflit.wav", qfalse );
            (*wi).trailRadius = 16.0;
            (*wi).wiTrailTime = 250.0;
            (*wi).missileModel = trap_R_RegisterModel(c"models/weaphits/nail.md3");
            MAKERGB(flashColor, 1.0, 0.75, 0.0);
            (*wi).flashSound[0] = trap_S_RegisterSound(c"sound/weapons/nailgun/wnalfire.wav", false);
        }

        WP_PLASMAGUN => {
            //		weaponInfo->missileModel = cgs.media.invulnerabilityPowerupModel;
            (*wi).missileTrailFunc = Some(CG_PlasmaTrail);
            (*wi).missileSound = trap_S_RegisterSound(c"sound/weapons/plasma/lasfly.wav", false);
            MAKERGB(flashColor, 0.6, 0.6, 1.0);
            (*wi).flashSound[0] = trap_S_RegisterSound(c"sound/weapons/plasma/hyprbf1a.wav", false);
            cx.cgs.media.plasmaExplosionShader = trap_R_RegisterShader(c"plasmaExplosion");
            cx.cgs.media.railRingsShader = trap_R_RegisterShader(c"railDisc");
        }

        WP_RAILGUN => {
            (*wi).readySound = trap_S_RegisterSound(c"sound/weapons/railgun/rg_hum.wav", false);
            MAKERGB(flashColor, 1.0, 0.5, 0.0);
            (*wi).flashSound[0] = trap_S_RegisterSound(c"sound/weapons/railgun/railgf1a.wav", false);
            cx.cgs.media.railExplosionShader = trap_R_RegisterShader(c"railExplosion");
            cx.cgs.media.railRingsShader = trap_R_RegisterShader(c"railDisc");
            cx.cgs.media.railCoreShader = trap_R_RegisterShader(c"railCore");
        }

        WP_BFG => {
            (*wi).readySound = trap_S_RegisterSound(c"sound/weapons/bfg/bfg_hum.wav", false);
            MAKERGB(flashColor, 1.0, 0.7, 1.0);
            (*wi).flashSound[0] = trap_S_RegisterSound(c"sound/weapons/bfg/bfg_fire.wav", false);
            cx.cgs.media.bfgExplosionShader = trap_R_RegisterShader(c"bfgExplosion");
            (*wi).missileModel = trap_R_RegisterModel(c"models/weaphits/bfg.md3");
            (*wi).missileSound = trap_S_RegisterSound(c"sound/weapons/rocket/rockfly.wav", false);
        }

        _ => {
            MAKERGB(flashColor, 1.0, 1.0, 1.0);
            (*wi).flashSound[0] = trap_S_RegisterSound(c"sound/weapons/rocket/rocklf1a.wav", false);
        }
    }
}

/// The server says this item is used on this level
pub unsafe extern "C" fn CG_RegisterItemVisuals(mut cx: Cx, itemNum: c_int) {
    let itemInfo: *mut itemInfo_t;
    let item: *mut gitem_t;

    if itemNum < 0 || itemNum >= bg_numItems {
        cg_error!(
            c!("CG_RegisterItemVisuals: itemNum %d out of range [0-%d]"),
            itemNum,
            bg_numItems.wrapping_sub(1),
        );
    }

    itemInfo = (addr_of_mut!(cx.cg_items) as *mut itemInfo_t).offset(itemNum as isize);
    if (*itemInfo).registered != 0 {
        return;
    }

    item = item_at(itemNum);

    // sizeof( &itemInfo ): a pointer's size (see the module's doc)
    memset(itemInfo as *mut c_void, 0, size_of::<*mut *mut itemInfo_t>());
    (*itemInfo).registered = qtrue;

    (*itemInfo).models[0] = trap_R_RegisterModel(cstr((*item).world_model[0]));

    (*itemInfo).icon = trap_R_RegisterShader(cstr((*item).icon));

    if (*item).giType == IT_WEAPON {
        CG_RegisterWeapon(cx, (*item).giTag);
    }

    //
    // powerups have an accompanying ring or sphere
    //
    if (*item).giType == IT_POWERUP
        || (*item).giType == IT_HEALTH
        || (*item).giType == IT_ARMOR
        || (*item).giType == IT_HOLDABLE
    {
        if !(*item).world_model[1].is_null() {
            (*itemInfo).models[1] = trap_R_RegisterModel(cstr((*item).world_model[1]));
        }
    }
}

/*
========================================================================================

VIEW WEAPON

========================================================================================
*/

unsafe fn CG_MapTorsoToWeaponFrame(ci: *mut clientInfo_t, frame: c_int) -> c_int {
    let first = |a: c_int| (*ci).animations[a as usize].firstFrame;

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

unsafe fn CG_CalculateWeaponPosition(mut cx: Cx, origin: *mut vec_t, angles: *mut vec_t) {
    let mut scale: f32;
    let delta: c_int;
    let fracsin: f32;

    VectorCopy(v!(cx.cg.refdef.vieworg), origin);
    VectorCopy(v!(cx.cg.refdefViewAngles), angles);

    // on odd legs, invert some angles
    if cx.cg.bobcycle & 1 != 0 {
        scale = -cx.cg.xyspeed;
    } else {
        scale = cx.cg.xyspeed;
    }

    // gun angles from bobbing
    *angles.add(ROLL) = (*angles.add(ROLL) as f64 + (scale * cx.cg.bobfracsin) as f64 * 0.005) as f32;
    *angles.add(YAW) = (*angles.add(YAW) as f64 + (scale * cx.cg.bobfracsin) as f64 * 0.01) as f32;
    *angles.add(PITCH) = (*angles.add(PITCH) as f64 + (cx.cg.xyspeed * cx.cg.bobfracsin) as f64 * 0.005) as f32;

    // drop the weapon when landing
    delta = cx.cg.time.wrapping_sub(cx.cg.landTime);
    if delta < LAND_DEFLECT_TIME {
        *origin.add(2) =
            (*origin.add(2) as f64 + cx.cg.landChange as f64 * 0.25 * delta as f64 / LAND_DEFLECT_TIME as f64) as f32;
    } else if delta < LAND_DEFLECT_TIME + LAND_RETURN_TIME {
        *origin.add(2) = (*origin.add(2) as f64
            + cx.cg.landChange as f64 * 0.25 * (LAND_DEFLECT_TIME + LAND_RETURN_TIME - delta) as f64
                / LAND_RETURN_TIME as f64) as f32;
    }

    // idle drift
    scale = cx.cg.xyspeed + 40.0;
    fracsin = (cx.cg.time as f64 * 0.001).sin() as f32;
    *angles.add(ROLL) = (*angles.add(ROLL) as f64 + (scale * fracsin) as f64 * 0.01) as f32;
    *angles.add(YAW) = (*angles.add(YAW) as f64 + (scale * fracsin) as f64 * 0.01) as f32;
    *angles.add(PITCH) = (*angles.add(PITCH) as f64 + (scale * fracsin) as f64 * 0.01) as f32;
}

/// Origin will be the exact tag point, which is slightly
/// different than the muzzle point used for determining hits.
/// The cent should be the non-predicted cent if it is from the player,
/// so the endpoint will reflect the simulated strike (lagging the predicted
/// angle)
unsafe fn CG_LightningBolt(cx: Cx, cent: *mut centity_t, origin: *mut vec_t) {
    let mut trace: trace_t = core::mem::zeroed();
    let mut beam: refEntity_t;
    let mut forward: vec3_t = [0.0; 3];
    let mut muzzlePoint: vec3_t = [0.0; 3];
    let mut endPoint: vec3_t = [0.0; 3];

    if (*cent).currentState.weapon != WP_LIGHTNING {
        return;
    }

    beam = core::mem::zeroed();

    // CPMA  "true" lightning
    if (*cent).currentState.number == cx.cg.predictedPlayerState.clientNum && cx.cv.cg_trueLightning.value != 0.0 {
        let mut angle: vec3_t = [0.0; 3];
        let mut i: usize;

        i = 0;
        while i < 3 {
            let mut a: f32 = (*cent).lerpAngles[i] - cx.cg.refdefViewAngles[i];
            if a > 180.0 {
                a -= 360.0;
            }
            if a < -180.0 {
                a += 360.0;
            }

            angle[i] =
                (cx.cg.refdefViewAngles[i] as f64 + a as f64 * (1.0 - cx.cv.cg_trueLightning.value as f64)) as f32;
            if angle[i] < 0.0 {
                angle[i] += 360.0;
            }
            if angle[i] > 360.0 {
                angle[i] -= 360.0;
            }
            i += 1;
        }

        AngleVectors(angle.as_ptr(), forward.as_mut_ptr(), null_mut(), null_mut());
        VectorCopy(v!((*cent).lerpOrigin), muzzlePoint.as_mut_ptr());
    //		VectorCopy(cg.refdef.vieworg, muzzlePoint );
    } else {
        // !CPMA
        AngleVectors(v!((*cent).lerpAngles), forward.as_mut_ptr(), null_mut(), null_mut());
        VectorCopy(v!((*cent).lerpOrigin), muzzlePoint.as_mut_ptr());
    }

    // FIXME: crouch
    muzzlePoint[2] += DEFAULT_VIEWHEIGHT as f32;

    VectorMA(muzzlePoint.as_ptr(), 14.0, forward.as_ptr(), muzzlePoint.as_mut_ptr());

    // project forward by the lightning range
    VectorMA(muzzlePoint.as_ptr(), LIGHTNING_RANGE as f32, forward.as_ptr(), endPoint.as_mut_ptr());

    // see if it hit a wall
    CG_Trace(
        cx,
        &mut trace,
        muzzlePoint.as_ptr(),
        addr_of!(vec3_origin) as *const vec_t,
        addr_of!(vec3_origin) as *const vec_t,
        endPoint.as_ptr(),
        (*cent).currentState.number,
        MASK_SHOT,
    );

    // this is the endpoint
    VectorCopy(trace.endpos.as_ptr(), beam.oldorigin.as_mut_ptr());

    // use the provided origin, even though it may be slightly
    // different than the muzzle origin
    VectorCopy(origin, beam.origin.as_mut_ptr());

    beam.reType = RT_LIGHTNING;
    beam.customShader = cx.cgs.media.lightningShader;
    trap_R_AddRefEntityToScene(&beam);

    // add the impact flare if it hit something
    if trace.fraction < 1.0 {
        let mut angles: vec3_t = [0.0; 3];
        let mut dir: vec3_t = [0.0; 3];

        VectorSubtract(beam.oldorigin.as_ptr(), beam.origin.as_ptr(), dir.as_mut_ptr());
        VectorNormalize(dir.as_mut_ptr());

        beam = core::mem::zeroed();
        beam.hModel = cx.cgs.media.lightningExplosionModel;

        VectorMA(trace.endpos.as_ptr(), -16.0, dir.as_ptr(), beam.origin.as_mut_ptr());

        // make a random orientation
        angles[0] = (rand() % 360) as f32;
        angles[1] = (rand() % 360) as f32;
        angles[2] = (rand() % 360) as f32;
        AnglesToAxis(angles.as_ptr(), beam.axis.as_mut_ptr());
        trap_R_AddRefEntityToScene(&beam);
    }
}

/// Origin will be the exact tag point, which is slightly
/// different than the muzzle point used for determining hits.
unsafe fn CG_SpawnRailTrail(cx: Cx, cent: *mut centity_t, origin: *mut vec_t) {
    let ci: *mut clientInfo_t;

    if (*cent).currentState.weapon != WP_RAILGUN {
        return;
    }
    if (*cent).pe.railgunFlash == 0 {
        return;
    }
    (*cent).pe.railgunFlash = qtrue;
    ci = clientinfo(cx, (*cent).currentState.clientNum);
    CG_RailTrail(cx, ci, origin, v!((*cent).pe.railgunImpact));
}

const SPIN_SPEED: f64 = 0.9;
const COAST_TIME: c_int = 1000;

unsafe fn CG_MachinegunSpinAngle(cx: Cx, cent: *mut centity_t) -> f32 {
    let mut delta: c_int;
    let angle: f32;
    let speed: f32;

    delta = cx.cg.time.wrapping_sub((*cent).pe.barrelTime);
    if (*cent).pe.barrelSpinning != 0 {
        angle = ((*cent).pe.barrelAngle as f64 + delta as f64 * SPIN_SPEED) as f32;
    } else {
        if delta > COAST_TIME {
            delta = COAST_TIME;
        }

        speed = (0.5 * (SPIN_SPEED + ((COAST_TIME - delta) as f32 / COAST_TIME as f32) as f64)) as f32;
        angle = (*cent).pe.barrelAngle + delta as f32 * speed;
    }

    if (*cent).pe.barrelSpinning == ((*cent).currentState.eFlags & EF_FIRING == 0) as qboolean {
        (*cent).pe.barrelTime = cx.cg.time;
        (*cent).pe.barrelAngle = AngleMod(angle);
        (*cent).pe.barrelSpinning = ((*cent).currentState.eFlags & EF_FIRING != 0) as qboolean;
        #[cfg(missionpack)]
        {
            if (*cent).currentState.weapon == WP_CHAINGUN && (*cent).pe.barrelSpinning == 0 {
                trap_S_StartSound(
                    None,
                    (*cent).currentState.number,
                    CHAN_WEAPON as c_int,
                    trap_S_RegisterSound(c"sound/weapons/vulcan/wvulwind.wav", false),
                );
            }
        }
    }

    angle
}

unsafe fn CG_AddWeaponWithPowerups(cx: Cx, gun: *mut refEntity_t, powerups: c_int) {
    // add powerup effects
    if powerups & (1 << PW_INVIS) != 0 {
        (*gun).customShader = cx.cgs.media.invisShader;
        trap_R_AddRefEntityToScene(&*gun);
    } else {
        trap_R_AddRefEntityToScene(&*gun);

        if powerups & (1 << PW_BATTLESUIT) != 0 {
            (*gun).customShader = cx.cgs.media.battleWeaponShader;
            trap_R_AddRefEntityToScene(&*gun);
        }
        if powerups & (1 << PW_QUAD) != 0 {
            (*gun).customShader = cx.cgs.media.quadWeaponShader;
            trap_R_AddRefEntityToScene(&*gun);
        }
    }
}

/// Used for both the view weapon (ps is valid) and the world modelother character models (ps is NULL)
/// The main player will have this called for BOTH cases, so effects like light and
/// sound should only be done on the world model case.
pub unsafe extern "C" fn CG_AddPlayerWeapon(
    cx: Cx,
    parent: *mut refEntity_t,
    ps: *mut playerState_t,
    cent: *mut centity_t,
    _team: c_int,
) {
    let mut gun: refEntity_t;
    let mut barrel: refEntity_t;
    let mut flash: refEntity_t;
    let mut angles: vec3_t = [0.0; 3];
    let weaponNum: weapon_t;
    let weapon: *mut weaponInfo_t;
    let mut nonPredictedCent: *mut centity_t;
    //	int	col;

    weaponNum = (*cent).currentState.weapon;

    CG_RegisterWeapon(cx, weaponNum);
    weapon = weapon_info(cx, weaponNum);

    // add the weapon
    gun = core::mem::zeroed();
    VectorCopy(v!((*parent).lightingOrigin), gun.lightingOrigin.as_mut_ptr());
    gun.shadowPlane = (*parent).shadowPlane;
    gun.renderfx = (*parent).renderfx;

    // set custom shading for railgun refire rate
    if !ps.is_null() {
        if cx.cg.predictedPlayerState.weapon == WP_RAILGUN && cx.cg.predictedPlayerState.weaponstate == WEAPON_FIRING {
            let f: f32;

            f = cx.cg.predictedPlayerState.weaponTime as f32 / 1500.0;
            gun.shaderRGBA[1] = 0;
            // out of range for a negative weaponTime (see the module's doc)
            gun.shaderRGBA[2] = c_dtoi(255.0 * (1.0 - f as f64)) as byte;
            gun.shaderRGBA[0] = gun.shaderRGBA[2];
        } else {
            gun.shaderRGBA[0] = 255;
            gun.shaderRGBA[1] = 255;
            gun.shaderRGBA[2] = 255;
            gun.shaderRGBA[3] = 255;
        }
    }

    gun.hModel = (*weapon).weaponModel;
    if gun.hModel == 0 {
        return;
    }

    if ps.is_null() {
        // add weapon ready sound
        (*cent).pe.lightningFiring = qfalse as c_int;
        if ((*cent).currentState.eFlags & EF_FIRING) != 0 && (*weapon).firingSound != 0 {
            // lightning gun and guantlet make a different sound when fire is held down
            trap_S_AddLoopingSound(
                (*cent).currentState.number,
                &(*cent).lerpOrigin,
                &vec3_origin,
                (*weapon).firingSound,
            );
            (*cent).pe.lightningFiring = qtrue as c_int;
        } else if (*weapon).readySound != 0 {
            trap_S_AddLoopingSound(
                (*cent).currentState.number,
                &(*cent).lerpOrigin,
                &vec3_origin,
                (*weapon).readySound,
            );
        }
    }

    CG_PositionEntityOnTag(&mut gun, parent, (*parent).hModel, c!("tag_weapon") as *mut c_char);

    CG_AddWeaponWithPowerups(cx, &mut gun, (*cent).currentState.powerups);

    // add the spinning barrel
    if (*weapon).barrelModel != 0 {
        barrel = core::mem::zeroed();
        VectorCopy(v!((*parent).lightingOrigin), barrel.lightingOrigin.as_mut_ptr());
        barrel.shadowPlane = (*parent).shadowPlane;
        barrel.renderfx = (*parent).renderfx;

        barrel.hModel = (*weapon).barrelModel;
        angles[YAW] = 0.0;
        angles[PITCH] = 0.0;
        angles[ROLL] = CG_MachinegunSpinAngle(cx, cent);
        AnglesToAxis(angles.as_ptr(), barrel.axis.as_mut_ptr());

        CG_PositionRotatedEntityOnTag(&mut barrel, &gun, (*weapon).weaponModel, c!("tag_barrel") as *mut c_char);

        CG_AddWeaponWithPowerups(cx, &mut barrel, (*cent).currentState.powerups);
    }

    // make sure we aren't looking at cg.predictedPlayerEntity for LG
    nonPredictedCent = entity(cx, (*cent).currentState.clientNum);

    // if the index of the nonPredictedCent is not the same as the clientNum
    // then this is a fake player (like on teh single player podiums), so
    // go ahead and use the cent
    if nonPredictedCent.offset_from(entity(cx, 0)) != (*cent).currentState.clientNum as isize {
        nonPredictedCent = cent;
    }

    // add the flash
    if (weaponNum == WP_LIGHTNING || weaponNum == WP_GAUNTLET || weaponNum == WP_GRAPPLING_HOOK)
        && ((*nonPredictedCent).currentState.eFlags & EF_FIRING) != 0
    {
        // continuous flash
    } else {
        // impulse flash
        if cx.cg.time.wrapping_sub((*cent).muzzleFlashTime) > MUZZLE_FLASH_TIME && (*cent).pe.railgunFlash == 0 {
            return;
        }
    }

    flash = core::mem::zeroed();
    VectorCopy(v!((*parent).lightingOrigin), flash.lightingOrigin.as_mut_ptr());
    flash.shadowPlane = (*parent).shadowPlane;
    flash.renderfx = (*parent).renderfx;

    flash.hModel = (*weapon).flashModel;
    if flash.hModel == 0 {
        return;
    }
    angles[YAW] = 0.0;
    angles[PITCH] = 0.0;
    angles[ROLL] = (crandom() * 10.0) as f32;
    AnglesToAxis(angles.as_ptr(), flash.axis.as_mut_ptr());

    // colorize the railgun blast
    if weaponNum == WP_RAILGUN {
        let ci: *mut clientInfo_t;

        ci = clientinfo(cx, (*cent).currentState.clientNum);
        flash.shaderRGBA[0] = c_ftoi(255.0 * (*ci).color1[0]) as byte;
        flash.shaderRGBA[1] = c_ftoi(255.0 * (*ci).color1[1]) as byte;
        flash.shaderRGBA[2] = c_ftoi(255.0 * (*ci).color1[2]) as byte;
    }

    CG_PositionRotatedEntityOnTag(&mut flash, &gun, (*weapon).weaponModel, c!("tag_flash") as *mut c_char);
    trap_R_AddRefEntityToScene(&flash);

    if !ps.is_null()
        || cx.cg.renderingThirdPerson != 0
        || (*cent).currentState.number != cx.cg.predictedPlayerState.clientNum
    {
        // add lightning bolt
        CG_LightningBolt(cx, nonPredictedCent, flash.origin.as_mut_ptr());

        // add rail trail
        CG_SpawnRailTrail(cx, cent, flash.origin.as_mut_ptr());

        if (*weapon).flashDlightColor[0] != 0.0
            || (*weapon).flashDlightColor[1] != 0.0
            || (*weapon).flashDlightColor[2] != 0.0
        {
            trap_R_AddLightToScene(
                &flash.origin,
                (300 + (rand() & 31)) as f32,
                (*weapon).flashDlightColor[0],
                (*weapon).flashDlightColor[1],
                (*weapon).flashDlightColor[2],
            );
        }
    }
}

/// Add the weapon, and flash for the player's view
pub unsafe extern "C" fn CG_AddViewWeapon(mut cx: Cx, ps: *mut playerState_t) {
    let mut hand: refEntity_t;
    let cent: *mut centity_t;
    let ci: *mut clientInfo_t;
    let fovOffset: f32;
    let mut angles: vec3_t = [0.0; 3];
    let weapon: *mut weaponInfo_t;

    if (*ps).persistant[PERS_TEAM as usize] == TEAM_SPECTATOR {
        return;
    }

    if (*ps).pm_type == PM_INTERMISSION {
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
            VectorCopy(v!(cx.cg.refdef.vieworg), origin.as_mut_ptr());
            VectorMA(origin.as_ptr(), -8.0, v!(cx.cg.refdef.viewaxis[2]), origin.as_mut_ptr());
            CG_LightningBolt(cx, entity(cx, (*ps).clientNum), origin.as_mut_ptr());
        }
        return;
    }

    // don't draw if testing a gun model
    if cx.cg.testGun != 0 {
        return;
    }

    // drop gun lower at higher fov
    if cx.cv.cg_fov.integer > 90 {
        fovOffset = (-0.2 * cx.cv.cg_fov.integer.wrapping_sub(90) as f64) as f32;
    } else {
        fovOffset = 0.0;
    }

    cent = addr_of_mut!(cx.cg.predictedPlayerEntity); // &cg_entities[cg.snap->ps.clientNum];
    CG_RegisterWeapon(cx, (*ps).weapon);
    weapon = weapon_info(cx, (*ps).weapon);

    hand = core::mem::zeroed();

    // set up gun position
    CG_CalculateWeaponPosition(cx, hand.origin.as_mut_ptr(), angles.as_mut_ptr());

    VectorMA(hand.origin.as_ptr(), cx.cv.cg_gun_x.value, v!(cx.cg.refdef.viewaxis[0]), hand.origin.as_mut_ptr());
    VectorMA(hand.origin.as_ptr(), cx.cv.cg_gun_y.value, v!(cx.cg.refdef.viewaxis[1]), hand.origin.as_mut_ptr());
    VectorMA(
        hand.origin.as_ptr(),
        cx.cv.cg_gun_z.value + fovOffset,
        v!(cx.cg.refdef.viewaxis[2]),
        hand.origin.as_mut_ptr(),
    );

    AnglesToAxis(angles.as_ptr(), hand.axis.as_mut_ptr());

    // map torso animations to weapon animations
    if cx.cv.cg_gun_frame.integer != 0 {
        // development tool
        hand.oldframe = cx.cv.cg_gun_frame.integer;
        hand.frame = hand.oldframe;
        hand.backlerp = 0.0;
    } else {
        // get clientinfo for animation map
        ci = clientinfo(cx, (*cent).currentState.clientNum);
        hand.frame = CG_MapTorsoToWeaponFrame(ci, (*cent).pe.torso.frame);
        hand.oldframe = CG_MapTorsoToWeaponFrame(ci, (*cent).pe.torso.oldFrame);
        hand.backlerp = (*cent).pe.torso.backlerp;
    }

    hand.hModel = (*weapon).handsModel;
    hand.renderfx = RF_DEPTHHACK | RF_FIRST_PERSON | RF_MINLIGHT;

    // add everything onto the hand
    CG_AddPlayerWeapon(
        cx,
        &mut hand,
        ps,
        addr_of_mut!(cx.cg.predictedPlayerEntity),
        (*ps).persistant[PERS_TEAM as usize],
    );
}

/*
==============================================================================

WEAPON SELECTION

==============================================================================
*/

pub unsafe extern "C" fn CG_DrawWeaponSelect(mut cx: Cx) {
    let mut i: c_int;
    let bits: c_int;
    let mut count: c_int;
    let mut x: c_int;
    let y: c_int;
    let w: c_int;
    let name: *mut c_char;
    let color: *mut f32;

    // don't display if dead
    if cx.cg.predictedPlayerState.stats[STAT_HEALTH as usize] <= 0 {
        return;
    }

    color = CG_FadeColor(cx, cx.cg.weaponSelectTime, WEAPON_SELECT_TIME);
    if color.is_null() {
        return;
    }
    trap_R_SetColor(vec4_opt(color));

    // showing weapon select clears pickup item display, but not the blend blob
    cx.cg.itemPickupTime = 0;

    // count the number of weapons owned
    bits = (*cx.cg.snap).ps.stats[STAT_WEAPONS as usize];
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
        CG_DrawPic(cx, x as f32, y as f32, 32.0, 32.0, (*weapon_info(cx, i)).weaponIcon);

        // draw selection marker
        if i == cx.cg.weaponSelect {
            CG_DrawPic(cx, (x - 4) as f32, (y - 4) as f32, 40.0, 40.0, cx.cgs.media.selectShader);
        }

        // no ammo cross on top
        if (*cx.cg.snap).ps.ammo[i as usize] == 0 {
            CG_DrawPic(cx, x as f32, y as f32, 32.0, 32.0, cx.cgs.media.noammoShader);
        }

        x += 40;
        i += 1;
    }

    // draw the selected name
    if !(*weapon_info(cx, cx.cg.weaponSelect)).item.is_null() {
        name = (*(*weapon_info(cx, cx.cg.weaponSelect)).item).pickup_name;
        if !name.is_null() {
            w = CG_DrawStrlen(name).wrapping_mul(BIGCHAR_WIDTH);
            x = (SCREEN_WIDTH - w) / 2;
            CG_DrawBigStringColor(cx, x, y - 22, name, color);
        }
    }

    trap_R_SetColor(None);
}

unsafe fn CG_WeaponSelectable(cx: Cx, i: c_int) -> qboolean {
    if (*cx.cg.snap).ps.ammo[i as usize] == 0 {
        return qfalse;
    }
    if (*cx.cg.snap).ps.stats[STAT_WEAPONS as usize] & (1 << i) == 0 {
        return qfalse;
    }

    qtrue
}

pub unsafe extern "C" fn CG_NextWeapon_f(mut cx: Cx) {
    let mut i: c_int;
    let original: c_int;

    if cx.cg.snap.is_null() {
        return;
    }
    if (*cx.cg.snap).ps.pm_flags & PMF_FOLLOW != 0 {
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
        if CG_WeaponSelectable(cx, cx.cg.weaponSelect) != 0 {
            break;
        }
        i += 1;
    }
    if i == 16 {
        cx.cg.weaponSelect = original;
    }
}

pub unsafe extern "C" fn CG_PrevWeapon_f(mut cx: Cx) {
    let mut i: c_int;
    let original: c_int;

    if cx.cg.snap.is_null() {
        return;
    }
    if (*cx.cg.snap).ps.pm_flags & PMF_FOLLOW != 0 {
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
        if CG_WeaponSelectable(cx, cx.cg.weaponSelect) != 0 {
            break;
        }
        i += 1;
    }
    if i == 16 {
        cx.cg.weaponSelect = original;
    }
}

pub unsafe extern "C" fn CG_Weapon_f(mut cx: Cx) {
    let num: c_int;

    if cx.cg.snap.is_null() {
        return;
    }
    if (*cx.cg.snap).ps.pm_flags & PMF_FOLLOW != 0 {
        return;
    }

    num = atoi(CG_Argv(cx, 1));

    if num < 1 || num > 15 {
        return;
    }

    cx.cg.weaponSelectTime = cx.cg.time;

    if (*cx.cg.snap).ps.stats[STAT_WEAPONS as usize] & (1 << num) == 0 {
        return; // don't have the weapon
    }

    cx.cg.weaponSelect = num;
}

/// The current weapon has just run out of ammo
pub unsafe extern "C" fn CG_OutOfAmmoChange(mut cx: Cx) {
    let mut i: c_int;

    cx.cg.weaponSelectTime = cx.cg.time;

    i = 15;
    while i > 0 {
        if CG_WeaponSelectable(cx, i) != 0 {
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
pub unsafe extern "C" fn CG_FireWeapon(cx: Cx, cent: *mut centity_t) {
    let ent: *mut entityState_t;
    let mut c: c_int;
    let weap: *mut weaponInfo_t;

    ent = addr_of_mut!((*cent).currentState);
    if (*ent).weapon == WP_NONE {
        return;
    }
    if (*ent).weapon >= WP_NUM_WEAPONS {
        cg_error!(c!("CG_FireWeapon: ent->weapon >= WP_NUM_WEAPONS"));
        return;
    }
    weap = weapon_info(cx, (*ent).weapon);

    // mark the entity as muzzle flashing, so when it is added it will
    // append the flash to the weapon model
    (*cent).muzzleFlashTime = cx.cg.time;

    // lightning gun only does this this on initial press
    if (*ent).weapon == WP_LIGHTNING {
        if (*cent).pe.lightningFiring != 0 {
            return;
        }
    }

    // play quad sound if needed
    if (*cent).currentState.powerups & (1 << PW_QUAD) != 0 {
        trap_S_StartSound(None, (*cent).currentState.number, CHAN_ITEM as c_int, cx.cgs.media.quadSound);
    }

    // play a sound
    c = 0;
    while c < 4 {
        if (*weap).flashSound[c as usize] == 0 {
            break;
        }
        c += 1;
    }
    if c > 0 {
        c = rand() % c;
        if (*weap).flashSound[c as usize] != 0 {
            trap_S_StartSound(None, (*ent).number, CHAN_WEAPON as c_int, (*weap).flashSound[c as usize]);
        }
    }

    // do brass ejection
    if let Some(eject) = (*weap).ejectBrassFunc {
        if cx.cv.cg_brassTime.integer > 0 {
            eject(cx, cent);
        }
    }
}

/// The lightning gun's impact (and baseq3's default): sfx, mark, radius
unsafe fn lightning_hit(cx: Cx) -> (sfxHandle_t, qhandle_t, f32) {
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
pub unsafe extern "C" fn CG_MissileHitWall(
    cx: Cx,
    weapon: c_int,
    clientNum: c_int,
    origin: *mut vec_t,
    dir: *mut vec_t,
    soundType: impactSound_t,
) {
    let mut mod_: qhandle_t;
    let mut mark: qhandle_t;
    let mut shader: qhandle_t;
    let mut sfx: sfxHandle_t;
    let mut radius: f32;
    let mut light: f32;
    let mut lightColor: vec3_t = [0.0; 3];
    let le: *mut localEntity_t;
    let r: c_int;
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
                VectorMA(origin, 24.0, dir, sprOrg.as_mut_ptr());
                VectorScale(dir, 64.0, sprVel.as_mut_ptr());

                CG_ParticleExplosion(
                    cx,
                    c!("explode1") as *mut c_char,
                    sprOrg.as_mut_ptr(),
                    sprVel.as_mut_ptr(),
                    1400,
                    20,
                    30,
                );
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

            r = rand() & 3;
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

            r = rand() & 3;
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
        trap_S_StartSound(vec3_opt(origin), ENTITYNUM_WORLD, CHAN_AUTO as c_int, sfx);
    }

    //
    // create the explosion
    //
    if mod_ != 0 {
        le = CG_MakeExplosion(cx, origin, dir, mod_, shader, duration, isSprite);
        (*le).light = light;
        VectorCopy(lightColor.as_ptr(), v!((*le).lightColor));
        if weapon == WP_RAILGUN {
            // colorize with client color
            VectorCopy(v!((*clientinfo(cx, clientNum)).color1), addr_of_mut!((*le).color) as *mut vec_t);
        }
    }

    //
    // impact mark
    //
    alphaFade = (mark == cx.cgs.media.energyMarkShader) as qboolean; // plasma fades alpha, all others fade color
    if weapon == WP_RAILGUN {
        let color: *mut f32;

        // colorize with client color
        color = v!((*clientinfo(cx, clientNum)).color2);
        CG_ImpactMark(
            cx,
            mark,
            origin,
            dir,
            random() * 360.0,
            *color,
            *color.add(1),
            *color.add(2),
            1.0,
            alphaFade,
            radius,
            qfalse,
        );
    } else {
        CG_ImpactMark(cx, mark, origin, dir, random() * 360.0, 1.0, 1.0, 1.0, 1.0, alphaFade, radius, qfalse);
    }
}

pub unsafe extern "C" fn CG_MissileHitPlayer(
    cx: Cx,
    weapon: c_int,
    origin: *mut vec_t,
    dir: *mut vec_t,
    entityNum: c_int,
) {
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

unsafe fn CG_ShotgunPellet(cx: Cx, start: *mut vec_t, end: *mut vec_t, skipNum: c_int) {
    let mut tr: trace_t = core::mem::zeroed();
    let sourceContentType: c_int;
    let destContentType: c_int;

    CG_Trace(cx, &mut tr, start, null(), null(), end, skipNum, MASK_SHOT);

    sourceContentType = trap_CM_PointContents(vec3(start), 0);
    destContentType = trap_CM_PointContents(&tr.endpos, 0);

    // FIXME: should probably move this cruft into CG_BubbleTrail
    if sourceContentType == destContentType {
        if sourceContentType & CONTENTS_WATER != 0 {
            CG_BubbleTrail(cx, start, tr.endpos.as_mut_ptr(), 32.0);
        }
    } else if sourceContentType & CONTENTS_WATER != 0 {
        let mut trace: trace_t = core::mem::zeroed();

        trap_CM_BoxTrace(&mut trace, vec3(end), vec3(start), None, None, 0, CONTENTS_WATER);
        CG_BubbleTrail(cx, start, trace.endpos.as_mut_ptr(), 32.0);
    } else if destContentType & CONTENTS_WATER != 0 {
        let mut trace: trace_t = core::mem::zeroed();

        trap_CM_BoxTrace(&mut trace, vec3(start), vec3(end), None, None, 0, CONTENTS_WATER);
        CG_BubbleTrail(cx, tr.endpos.as_mut_ptr(), trace.endpos.as_mut_ptr(), 32.0);
    }

    if tr.surfaceFlags & SURF_NOIMPACT != 0 {
        return;
    }

    if (*entity(cx, tr.entityNum)).currentState.eType == ET_PLAYER {
        CG_MissileHitPlayer(cx, WP_SHOTGUN, tr.endpos.as_mut_ptr(), tr.plane.normal.as_mut_ptr(), tr.entityNum);
    } else {
        if tr.surfaceFlags & SURF_NOIMPACT != 0 {
            // SURF_NOIMPACT will not make a flame puff or a mark
            return;
        }
        if tr.surfaceFlags & SURF_METALSTEPS != 0 {
            CG_MissileHitWall(
                cx,
                WP_SHOTGUN,
                0,
                tr.endpos.as_mut_ptr(),
                tr.plane.normal.as_mut_ptr(),
                IMPACTSOUND_METAL,
            );
        } else {
            CG_MissileHitWall(
                cx,
                WP_SHOTGUN,
                0,
                tr.endpos.as_mut_ptr(),
                tr.plane.normal.as_mut_ptr(),
                IMPACTSOUND_DEFAULT,
            );
        }
    }
}

/// Perform the same traces the server did to locate the
/// hit splashes
unsafe fn CG_ShotgunPattern(cx: Cx, origin: *mut vec_t, origin2: *mut vec_t, mut seed: c_int, otherEntNum: c_int) {
    let mut i: c_int;
    let mut r: f32;
    let mut u: f32;
    let mut end: vec3_t = [0.0; 3];
    let mut forward: vec3_t = [0.0; 3];
    let mut right: vec3_t = [0.0; 3];
    let mut up: vec3_t = [0.0; 3];

    // derive the right and up vectors from the forward vector, because
    // the client won't have any other information
    VectorNormalize2(origin2, forward.as_mut_ptr());
    PerpendicularVector(right.as_mut_ptr(), forward.as_ptr());
    CrossProduct(forward.as_ptr(), right.as_ptr(), up.as_mut_ptr());

    // generate the "random" spread pattern
    i = 0;
    while i < DEFAULT_SHOTGUN_COUNT {
        r = Q_crandom(&mut seed) * DEFAULT_SHOTGUN_SPREAD as f32 * 16.0;
        u = Q_crandom(&mut seed) * DEFAULT_SHOTGUN_SPREAD as f32 * 16.0;
        VectorMA(origin, (8192 * 16) as f32, forward.as_ptr(), end.as_mut_ptr());
        VectorMA(end.as_ptr(), r, right.as_ptr(), end.as_mut_ptr());
        VectorMA(end.as_ptr(), u, up.as_ptr(), end.as_mut_ptr());

        CG_ShotgunPellet(cx, origin, end.as_mut_ptr(), otherEntNum);
        i += 1;
    }
}

pub unsafe extern "C" fn CG_ShotgunFire(cx: Cx, es: *mut entityState_t) {
    let mut v: vec3_t = [0.0; 3];
    let contents: c_int;

    VectorSubtract(v!((*es).origin2), v!((*es).pos.trBase), v.as_mut_ptr());
    VectorNormalize(v.as_mut_ptr());
    VectorScale(v.as_ptr(), 32.0, v.as_mut_ptr());
    VectorAdd(v!((*es).pos.trBase), v.as_ptr(), v.as_mut_ptr());
    if cx.cgs.glconfig.hardwareType != GLHW_RAGEPRO {
        // ragepro can't alpha fade, so don't even bother with smoke
        let mut up: vec3_t = [0.0; 3];

        contents = trap_CM_PointContents(&(*es).pos.trBase, 0);
        if contents & CONTENTS_WATER == 0 {
            VectorSet(up.as_mut_ptr(), 0.0, 0.0, 8.0);
            CG_SmokePuff(
                cx,
                v.as_ptr(),
                up.as_ptr(),
                32.0,
                1.0,
                1.0,
                1.0,
                0.33,
                900.0,
                cx.cg.time,
                0,
                LEF_PUFF_DONT_SCALE,
                cx.cgs.media.shotgunSmokePuffShader,
            );
        }
    }
    CG_ShotgunPattern(cx, v!((*es).pos.trBase), v!((*es).origin2), (*es).eventParm, (*es).otherEntityNum);
}

/*
============================================================================

BULLETS

============================================================================
*/

pub unsafe extern "C" fn CG_Tracer(mut cx: Cx, source: *mut vec_t, dest: *mut vec_t) {
    let mut forward: vec3_t = [0.0; 3];
    let mut right: vec3_t = [0.0; 3];
    let mut verts: [polyVert_t; 4] = core::mem::zeroed();
    let mut line: vec3_t = [0.0; 3];
    let len: f32;
    let begin: f32;
    let mut end: f32;
    let mut start: vec3_t = [0.0; 3];
    let mut finish: vec3_t = [0.0; 3];
    let mut midpoint: vec3_t = [0.0; 3];

    // tracer
    VectorSubtract(dest, source, forward.as_mut_ptr());
    len = VectorNormalize(forward.as_mut_ptr());

    // start at least a little ways from the muzzle
    if len < 100.0 {
        return;
    }
    begin = 50.0 + random() * (len - 60.0);
    end = begin + cx.cv.cg_tracerLength.value;
    if end > len {
        end = len;
    }
    VectorMA(source, begin, forward.as_ptr(), start.as_mut_ptr());
    VectorMA(source, end, forward.as_ptr(), finish.as_mut_ptr());

    line[0] = DotProduct(forward.as_ptr(), v!(cx.cg.refdef.viewaxis[1]));
    line[1] = DotProduct(forward.as_ptr(), v!(cx.cg.refdef.viewaxis[2]));

    VectorScale(v!(cx.cg.refdef.viewaxis[1]), line[1], right.as_mut_ptr());
    VectorMA(right.as_ptr(), -line[0], v!(cx.cg.refdef.viewaxis[2]), right.as_mut_ptr());
    VectorNormalize(right.as_mut_ptr());

    VectorMA(finish.as_ptr(), cx.cv.cg_tracerWidth.value, right.as_ptr(), verts[0].xyz.as_mut_ptr());
    verts[0].st[0] = 0.0;
    verts[0].st[1] = 1.0;
    verts[0].modulate[0] = 255;
    verts[0].modulate[1] = 255;
    verts[0].modulate[2] = 255;
    verts[0].modulate[3] = 255;

    VectorMA(finish.as_ptr(), -cx.cv.cg_tracerWidth.value, right.as_ptr(), verts[1].xyz.as_mut_ptr());
    verts[1].st[0] = 1.0;
    verts[1].st[1] = 0.0;
    verts[1].modulate[0] = 255;
    verts[1].modulate[1] = 255;
    verts[1].modulate[2] = 255;
    verts[1].modulate[3] = 255;

    VectorMA(start.as_ptr(), -cx.cv.cg_tracerWidth.value, right.as_ptr(), verts[2].xyz.as_mut_ptr());
    verts[2].st[0] = 1.0;
    verts[2].st[1] = 1.0;
    verts[2].modulate[0] = 255;
    verts[2].modulate[1] = 255;
    verts[2].modulate[2] = 255;
    verts[2].modulate[3] = 255;

    VectorMA(start.as_ptr(), cx.cv.cg_tracerWidth.value, right.as_ptr(), verts[3].xyz.as_mut_ptr());
    verts[3].st[0] = 0.0;
    verts[3].st[1] = 0.0;
    verts[3].modulate[0] = 255;
    verts[3].modulate[1] = 255;
    verts[3].modulate[2] = 255;
    verts[3].modulate[3] = 255;

    trap_R_AddPolyToScene(cx.cgs.media.tracerShader, &verts);

    midpoint[0] = ((start[0] + finish[0]) as f64 * 0.5) as f32;
    midpoint[1] = ((start[1] + finish[1]) as f64 * 0.5) as f32;
    midpoint[2] = ((start[2] + finish[2]) as f64 * 0.5) as f32;

    // add the tracer sound
    trap_S_StartSound(Some(&midpoint), ENTITYNUM_WORLD, CHAN_AUTO as c_int, cx.cgs.media.tracerSound);
}

unsafe fn CG_CalcMuzzlePoint(mut cx: Cx, entityNum: c_int, muzzle: *mut vec_t) -> qboolean {
    let mut forward: vec3_t = [0.0; 3];
    let cent: *mut centity_t;
    let anim: c_int;

    if entityNum == (*cx.cg.snap).ps.clientNum {
        VectorCopy(v!((*cx.cg.snap).ps.origin), muzzle);
        *muzzle.add(2) += (*cx.cg.snap).ps.viewheight as f32;
        AngleVectors(v!((*cx.cg.snap).ps.viewangles), forward.as_mut_ptr(), null_mut(), null_mut());
        VectorMA(muzzle, 14.0, forward.as_ptr(), muzzle);
        return qtrue;
    }

    cent = entity(cx, entityNum);
    if (*cent).currentValid == 0 {
        return qfalse;
    }

    VectorCopy(v!((*cent).currentState.pos.trBase), muzzle);

    AngleVectors(v!((*cent).currentState.apos.trBase), forward.as_mut_ptr(), null_mut(), null_mut());
    anim = (*cent).currentState.legsAnim & !ANIM_TOGGLEBIT;
    if anim == LEGS_WALKCR || anim == LEGS_IDLECR {
        *muzzle.add(2) += CROUCH_VIEWHEIGHT as f32;
    } else {
        *muzzle.add(2) += DEFAULT_VIEWHEIGHT as f32;
    }

    VectorMA(muzzle, 14.0, forward.as_ptr(), muzzle);

    qtrue
}

/// Renders bullet effects.
pub unsafe extern "C" fn CG_Bullet(
    cx: Cx,
    end: *mut vec_t,
    sourceEntityNum: c_int,
    normal: *mut vec_t,
    flesh: qboolean,
    fleshEntityNum: c_int,
) {
    let mut trace: trace_t = core::mem::zeroed();
    let sourceContentType: c_int;
    let destContentType: c_int;
    let mut start: vec3_t = [0.0; 3];

    // if the shooter is currently valid, calc a source point and possibly
    // do trail effects
    if sourceEntityNum >= 0 && cx.cv.cg_tracerChance.value > 0.0 {
        if CG_CalcMuzzlePoint(cx, sourceEntityNum, start.as_mut_ptr()) != 0 {
            sourceContentType = trap_CM_PointContents(&start, 0);
            destContentType = trap_CM_PointContents(vec3(end), 0);

            // do a complete bubble trail if necessary
            if (sourceContentType == destContentType) && (sourceContentType & CONTENTS_WATER) != 0 {
                CG_BubbleTrail(cx, start.as_mut_ptr(), end, 32.0);
            }
            // bubble trail from water into air
            else if (sourceContentType & CONTENTS_WATER) != 0 {
                trap_CM_BoxTrace(&mut trace, vec3(end), &start, None, None, 0, CONTENTS_WATER);
                CG_BubbleTrail(cx, start.as_mut_ptr(), trace.endpos.as_mut_ptr(), 32.0);
            }
            // bubble trail from air into water
            else if (destContentType & CONTENTS_WATER) != 0 {
                trap_CM_BoxTrace(&mut trace, &start, vec3(end), None, None, 0, CONTENTS_WATER);
                CG_BubbleTrail(cx, trace.endpos.as_mut_ptr(), end, 32.0);
            }

            // draw a tracer
            if random() < cx.cv.cg_tracerChance.value {
                CG_Tracer(cx, start.as_mut_ptr(), end);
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
