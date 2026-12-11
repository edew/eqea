//! cg_ents.c: present snapshot entities, happens every single frame:
//! positioning models on tags, entity sound positions, looping sounds and
//! constant lights, interpolating and extrapolating entity positions
//! (riding movers), and adding each entity type to the scene (general
//! models, items, missiles, grapples, movers, beams, portals, speakers,
//! team bases; missionpack's obelisks and harvesters).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
//!
//! Found in the C: nothing undefined that the snapshot can reach (the
//! indexes into cgs and cg_weapons come from fields the protocol sends in
//! 8 bits; CG_Missile and CG_Grapple let `weapon == WP_NUM_WEAPONS`
//! through, which cg_weapons[MAX_WEAPONS] still holds).

use super::*;

/*
======================
CG_PositionEntityOnTag

Modifies the entities position and axis by the given
tag location
======================
*/
pub fn CG_PositionEntityOnTag(entity: &mut refEntity_t, parent: &refEntity_t, parentModel: qhandle_t, tagName: &CStr) {
    let mut lerped: orientation_t = orientation_t::default();

    // lerp the tag
    trap_R_LerpTag(&mut lerped, parentModel, parent.oldframe, parent.frame, 1.0 - parent.backlerp, tagName);

    // FIXME: allow origin offsets along tag?
    VectorCopy(&parent.origin, &mut entity.origin);
    for i in 0..3 {
        let o = entity.origin;
        VectorMA(&o, lerped.origin[i], &parent.axis[i], &mut entity.origin);
    }

    // had to cast away the const to avoid compiler problems...
    MatrixMultiply(&lerped.axis, &parent.axis, &mut entity.axis);
    entity.backlerp = parent.backlerp;
}

/*
======================
CG_PositionRotatedEntityOnTag

Modifies the entities position and axis by the given
tag location
======================
*/
pub fn CG_PositionRotatedEntityOnTag(
    entity: &mut refEntity_t,
    parent: &refEntity_t,
    parentModel: qhandle_t,
    tagName: &CStr,
) {
    let mut lerped: orientation_t = orientation_t::default();
    let mut tempAxis: [vec3_t; 3] = [[0.0; 3]; 3];

    //AxisClear( entity->axis );
    // lerp the tag
    trap_R_LerpTag(&mut lerped, parentModel, parent.oldframe, parent.frame, 1.0 - parent.backlerp, tagName);

    // FIXME: allow origin offsets along tag?
    VectorCopy(&parent.origin, &mut entity.origin);
    for i in 0..3 {
        let o = entity.origin;
        VectorMA(&o, lerped.origin[i], &parent.axis[i], &mut entity.origin);
    }

    // had to cast away the const to avoid compiler problems...
    MatrixMultiply(&entity.axis, &lerped.axis, &mut tempAxis);
    MatrixMultiply(&tempAxis, &parent.axis, &mut entity.axis);
}

/*
==========================================================================

FUNCTIONS CALLED EACH FRAME

==========================================================================
*/

/*
======================
CG_SetEntitySoundPosition

Also called by event processing code
======================
*/
pub fn CG_SetEntitySoundPosition(cx: &CgState, cent: EntRef) {
    let cent = cx.cent(cent);
    if cent.currentState.solid == SOLID_BMODEL {
        let mut origin: vec3_t = [0.0; 3];

        let v = &cx.cgs.inlineModelMidpoints[cent.currentState.modelindex as usize];
        VectorAdd(&cent.lerpOrigin, v, &mut origin);
        trap_S_UpdateEntityPosition(cent.currentState.number, &origin);
    } else {
        trap_S_UpdateEntityPosition(cent.currentState.number, &cent.lerpOrigin);
    }
}

/*
==================
CG_EntityEffects

Add continuous entity effects, like local entity emission and lighting
==================
*/
fn CG_EntityEffects(cx: Cx, cent: EntRef) {
    // update sound origins
    CG_SetEntitySoundPosition(cx, cent);

    let cent = cx.cent(cent);

    // add loop sound
    if cent.currentState.loopSound != 0 {
        if cent.currentState.eType != ET_SPEAKER {
            trap_S_AddLoopingSound(
                cent.currentState.number,
                &cent.lerpOrigin,
                &vec3_origin,
                cx.cgs.gameSounds[cent.currentState.loopSound as usize],
            );
        } else {
            trap_S_AddRealLoopingSound(
                cent.currentState.number,
                &cent.lerpOrigin,
                &vec3_origin,
                cx.cgs.gameSounds[cent.currentState.loopSound as usize],
            );
        }
    }

    // constant light glow
    if cent.currentState.constantLight != 0 {
        let cl: c_int;
        let i: c_int;
        let r: c_int;
        let g: c_int;
        let b: c_int;

        cl = cent.currentState.constantLight;
        r = cl & 255;
        g = (cl >> 8) & 255;
        b = (cl >> 16) & 255;
        i = ((cl >> 24) & 255) * 4;
        trap_R_AddLightToScene(&cent.lerpOrigin, i as f32, r as f32, g as f32, b as f32);
    }
}

/*
==================
CG_General
==================
*/
fn CG_General(cx: Cx, cent: EntRef) {
    let mut ent: refEntity_t;
    let cent = cx.cent(cent);
    let s1 = &cent.currentState;

    // if set to invisible, skip
    if s1.modelindex == 0 {
        return;
    }

    ent = refEntity_t::default();

    // set frame

    ent.frame = s1.frame;
    ent.oldframe = ent.frame;
    ent.backlerp = 0.0;

    VectorCopy(&cent.lerpOrigin, &mut ent.origin);
    VectorCopy(&cent.lerpOrigin, &mut ent.oldorigin);

    ent.hModel = cx.cgs.gameModels[s1.modelindex as usize];

    // player model
    if s1.number == cx.cg.snap().ps.clientNum {
        ent.renderfx |= RF_THIRD_PERSON; // only draw from mirrors
    }

    // convert angles to axis
    AnglesToAxis(&cent.lerpAngles, &mut ent.axis);

    // add to refresh list
    trap_R_AddRefEntityToScene(&ent);
}

/*
==================
CG_Speaker

Speaker entities can automatically play sounds
==================
*/
fn CG_Speaker(cx: Cx, cent: EntRef) {
    if cx.cent(cent).currentState.clientNum == 0 {
        // FIXME: use something other than clientNum...
        return; // not auto triggering
    }

    if cx.cg.time < cx.cent(cent).miscTime {
        return;
    }

    let c = cx.cent(cent);
    trap_S_StartSound(None, c.currentState.number, CHAN_ITEM as c_int, cx.cgs.gameSounds[c.currentState.eventParm as usize]);

    //	ent->s.frame = ent->wait * 10;
    //	ent->s.clientNum = ent->random * 10;
    let miscTime = c_ftoi(
        cx.cg.time.wrapping_add(c.currentState.frame.wrapping_mul(100)) as f32
            + c.currentState.clientNum.wrapping_mul(100) as f32 * crandom(),
    );
    cx.cent_mut(cent).miscTime = miscTime;
}

/*
==================
CG_Item
==================
*/
fn CG_Item(cx: Cx, cent: EntRef) {
    let mut ent: refEntity_t;
    let es: entityState_t;
    let item: &gitem_t;
    let msec: c_int;
    let frac: f32;
    let scale: f32;

    es = cx.cent(cent).currentState;
    if es.modelindex >= bg_numItems {
        cg_error!(c"Bad item index %i on entity", es.modelindex);
    }

    // if set to invisible, skip
    if es.modelindex == 0 || (es.eFlags & EF_NODRAW) != 0 {
        return;
    }

    item = &bg_itemlist[es.modelindex as usize];
    if cx.cv.cg_simpleItems.integer != 0 && item.giType != IT_TEAM {
        ent = refEntity_t::default();
        ent.reType = RT_SPRITE;
        VectorCopy(&cx.cent(cent).lerpOrigin, &mut ent.origin);
        ent.radius = 14.0;
        ent.customShader = cx.cg_items[es.modelindex as usize].icon;
        ent.shaderRGBA[0] = 255;
        ent.shaderRGBA[1] = 255;
        ent.shaderRGBA[2] = 255;
        ent.shaderRGBA[3] = 255;
        trap_R_AddRefEntityToScene(&ent);
        return;
    }

    // items bob up and down continuously
    scale = 0.005 + cx.cent(cent).currentState.number as f32 * 0.00001;
    let bob = 4.0 + cos(cx.cg.time.wrapping_add(1000) as f32 * scale) * 4.0;
    cx.cent_mut(cent).lerpOrigin[2] += bob;

    ent = refEntity_t::default();

    // autorotate at one of two speeds
    if item.giType == IT_HEALTH {
        cx.cent_mut(cent).lerpAngles = cx.cg.autoAnglesFast;
        AxisCopy(&cx.cg.autoAxisFast, &mut ent.axis);
    } else {
        cx.cent_mut(cent).lerpAngles = cx.cg.autoAngles;
        AxisCopy(&cx.cg.autoAxis, &mut ent.axis);
    }

    // the weapons have their origin where they attatch to player
    // models, so we need to offset them or they will rotate
    // eccentricly
    if item.giType == IT_WEAPON {
        let m = cx.cg_weapons[item.giTag as usize].weaponMidpoint;
        let lo = &mut cx.cent_mut(cent).lerpOrigin;
        lo[0] -= m[0] * ent.axis[0][0] + m[1] * ent.axis[1][0] + m[2] * ent.axis[2][0];
        lo[1] -= m[0] * ent.axis[0][1] + m[1] * ent.axis[1][1] + m[2] * ent.axis[2][1];
        lo[2] -= m[0] * ent.axis[0][2] + m[1] * ent.axis[1][2] + m[2] * ent.axis[2][2];

        lo[2] += 8.0; // an extra height boost
    }

    ent.hModel = cx.cg_items[es.modelindex as usize].models[0];

    let lerpOrigin = cx.cent(cent).lerpOrigin;
    VectorCopy(&lerpOrigin, &mut ent.origin);
    VectorCopy(&lerpOrigin, &mut ent.oldorigin);

    ent.nonNormalizedAxes = qfalse;

    // if just respawned, slowly scale up
    msec = cx.cg.time.wrapping_sub(cx.cent(cent).miscTime);
    if msec >= 0 && msec < ITEM_SCALEUP_TIME {
        frac = msec as f32 / ITEM_SCALEUP_TIME as f32;
        scale_axis(&mut ent.axis, frac);
        ent.nonNormalizedAxes = qtrue;
    } else {
        frac = 1.0;
    }

    // items without glow textures need to keep a minimum light value
    // so they are always visible
    if item.giType == IT_WEAPON || item.giType == IT_ARMOR {
        ent.renderfx |= RF_MINLIGHT;
    }

    // increase the size of the weapons when they are presented as items
    if item.giType == IT_WEAPON {
        scale_axis(&mut ent.axis, 1.5);
        ent.nonNormalizedAxes = qtrue;
        #[cfg(missionpack)]
        trap_S_AddLoopingSound(es.number, &lerpOrigin, &vec3_origin, cx.cgs.media.weaponHoverSound);
    }

    #[cfg(missionpack)]
    if item.giType == IT_HOLDABLE && item.giTag == HI_KAMIKAZE {
        scale_axis(&mut ent.axis, 2.0);
        ent.nonNormalizedAxes = qtrue;
    }

    // add to refresh list
    trap_R_AddRefEntityToScene(&ent);

    #[cfg(missionpack)]
    if item.giType == IT_WEAPON && cx.cg_weapons[item.giTag as usize].barrelModel != 0 {
        let wi = &cx.cg_weapons[item.giTag as usize];
        let mut barrel: refEntity_t;

        barrel = refEntity_t::default();

        barrel.hModel = wi.barrelModel;

        VectorCopy(&ent.lightingOrigin, &mut barrel.lightingOrigin);
        barrel.shadowPlane = ent.shadowPlane;
        barrel.renderfx = ent.renderfx;

        CG_PositionRotatedEntityOnTag(&mut barrel, &ent, wi.weaponModel, c"tag_barrel");

        AxisCopy(&ent.axis, &mut barrel.axis);
        barrel.nonNormalizedAxes = ent.nonNormalizedAxes;

        trap_R_AddRefEntityToScene(&barrel);
    }

    // accompanying rings / spheres for powerups
    if cx.cv.cg_simpleItems.integer == 0 {
        let mut spinAngles: vec3_t = [0.0; 3];

        VectorClear(&mut spinAngles);

        if item.giType == IT_HEALTH || item.giType == IT_POWERUP {
            ent.hModel = cx.cg_items[es.modelindex as usize].models[1];
            if ent.hModel != 0 {
                if item.giType == IT_POWERUP {
                    ent.origin[2] += 12.0;
                    spinAngles[1] = ((cx.cg.time & 1023) * 360) as f32 / -1024.0f32;
                }
                AnglesToAxis(&spinAngles, &mut ent.axis);

                // scale up if respawning
                if frac != 1.0 {
                    scale_axis(&mut ent.axis, frac);
                    ent.nonNormalizedAxes = qtrue;
                }
                trap_R_AddRefEntityToScene(&ent);
            }
        }
    }
}

/// `VectorScale(axis[k], s, axis[k])` for each of the three
fn scale_axis(axis: &mut [vec3_t; 3], s: f32) {
    for k in 0..3 {
        let a = axis[k];
        VectorScale(&a, s, &mut axis[k]);
    }
}

//============================================================================

/*
===============
CG_Missile
===============
*/
fn CG_Missile(cx: Cx, cent: EntRef) {
    let mut ent: refEntity_t;
    //	int	col;

    if cx.cent(cent).currentState.weapon > WP_NUM_WEAPONS {
        cx.cent_mut(cent).currentState.weapon = 0;
    }
    let weapon = cx.cent(cent).currentState.weapon as usize;

    // calculate the axis
    cx.cent_mut(cent).lerpAngles = cx.cent(cent).currentState.angles;

    // add trails
    if let Some(f) = cx.cg_weapons[weapon].missileTrailFunc {
        f(cx, cent, weapon);
    }
    /*
        (the per-team dlight colours, commented out in the C)
    */
    // add dynamic light
    let wi = &cx.cg_weapons[weapon];
    if wi.missileDlight != 0.0 {
        trap_R_AddLightToScene(
            &cx.cent(cent).lerpOrigin,
            wi.missileDlight,
            wi.missileDlightColor[0],
            wi.missileDlightColor[1],
            wi.missileDlightColor[2],
        );
    }

    // add missile sound
    if wi.missileSound != 0 {
        let mut velocity: vec3_t = [0.0; 3];

        BG_EvaluateTrajectoryDelta(&cx.cent(cent).currentState.pos, cx.cg.time, &mut velocity);

        trap_S_AddLoopingSound(
            cx.cent(cent).currentState.number,
            &cx.cent(cent).lerpOrigin,
            &velocity,
            wi.missileSound,
        );
    }

    // create the render entity
    ent = refEntity_t::default();
    VectorCopy(&cx.cent(cent).lerpOrigin, &mut ent.origin);
    VectorCopy(&cx.cent(cent).lerpOrigin, &mut ent.oldorigin);

    if cx.cent(cent).currentState.weapon == WP_PLASMAGUN {
        ent.reType = RT_SPRITE;
        ent.radius = 16.0;
        ent.rotation = 0.0;
        ent.customShader = cx.cgs.media.plasmaBallShader;
        trap_R_AddRefEntityToScene(&ent);
        return;
    }

    // flicker between two skins
    ent.skinNum = cx.cg.clientFrame & 1;
    ent.hModel = wi.missileModel;
    ent.renderfx = wi.missileRenderfx | RF_NOSHADOW;

    let s1 = cx.cent(cent).currentState;

    #[cfg(missionpack)]
    if s1.weapon == WP_PROX_LAUNCHER {
        if s1.generic1 == TEAM_BLUE {
            ent.hModel = cx.cgs.media.blueProxMine;
        }
    }

    // convert direction of travel into axis
    if VectorNormalize2(&s1.pos.trDelta, &mut ent.axis[0]) == 0.0 {
        ent.axis[0][2] = 1.0;
    }

    // spin as it moves
    if s1.pos.trType != TR_STATIONARY {
        RotateAroundDirection(&mut ent.axis, (cx.cg.time / 4) as f32);
    } else {
        #[cfg(missionpack)]
        let prox = s1.weapon == WP_PROX_LAUNCHER;
        #[cfg(not(missionpack))]
        let prox = false;
        if prox {
            AnglesToAxis(&cx.cent(cent).lerpAngles, &mut ent.axis);
        } else {
            RotateAroundDirection(&mut ent.axis, s1.time as f32);
        }
    }

    // add to refresh list, possibly with quad glow
    CG_AddRefEntityWithPowerups(cx, &mut ent, &s1, TEAM_FREE);
}

/*
===============
CG_Grapple

This is called when the grapple is sitting up against the wall
===============
*/
fn CG_Grapple(cx: Cx, cent: EntRef) {
    let mut ent: refEntity_t;

    if cx.cent(cent).currentState.weapon > WP_NUM_WEAPONS {
        cx.cent_mut(cent).currentState.weapon = 0;
    }
    let weapon = cx.cent(cent).currentState.weapon as usize;

    // calculate the axis
    cx.cent_mut(cent).lerpAngles = cx.cent(cent).currentState.angles;

    // (#if 0 in the C: the grapple pull sound)

    // Will draw cable if needed
    CG_GrappleTrail(cx, cent, weapon);

    // create the render entity
    ent = refEntity_t::default();
    VectorCopy(&cx.cent(cent).lerpOrigin, &mut ent.origin);
    VectorCopy(&cx.cent(cent).lerpOrigin, &mut ent.oldorigin);

    // flicker between two skins
    ent.skinNum = cx.cg.clientFrame & 1;
    ent.hModel = cx.cg_weapons[weapon].missileModel;
    ent.renderfx = cx.cg_weapons[weapon].missileRenderfx | RF_NOSHADOW;

    // convert direction of travel into axis
    if VectorNormalize2(&cx.cent(cent).currentState.pos.trDelta, &mut ent.axis[0]) == 0.0 {
        ent.axis[0][2] = 1.0;
    }

    trap_R_AddRefEntityToScene(&ent);
}

/*
===============
CG_Mover
===============
*/
fn CG_Mover(cx: Cx, cent: EntRef) {
    let mut ent: refEntity_t;
    let cent = cx.cent(cent);
    let s1 = &cent.currentState;

    // create the render entity
    ent = refEntity_t::default();
    VectorCopy(&cent.lerpOrigin, &mut ent.origin);
    VectorCopy(&cent.lerpOrigin, &mut ent.oldorigin);
    AnglesToAxis(&cent.lerpAngles, &mut ent.axis);

    ent.renderfx = RF_NOSHADOW;

    // flicker between two skins (FIXME?)
    ent.skinNum = (cx.cg.time >> 6) & 1;

    // get the model, either as a bmodel or a modelindex
    if s1.solid == SOLID_BMODEL {
        ent.hModel = cx.cgs.inlineDrawModel[s1.modelindex as usize];
    } else {
        ent.hModel = cx.cgs.gameModels[s1.modelindex as usize];
    }

    // add to refresh list
    trap_R_AddRefEntityToScene(&ent);

    // add the secondary model
    if s1.modelindex2 != 0 {
        ent.skinNum = 0;
        ent.hModel = cx.cgs.gameModels[s1.modelindex2 as usize];
        trap_R_AddRefEntityToScene(&ent);
    }
}

/*
===============
CG_Beam

Also called as an event
===============
*/
pub fn CG_Beam(cx: &CgState, cent: EntRef) {
    let mut ent: refEntity_t;
    let s1 = &cx.cent(cent).currentState;

    // create the render entity
    ent = refEntity_t::default();
    VectorCopy(&s1.pos.trBase, &mut ent.origin);
    VectorCopy(&s1.origin2, &mut ent.oldorigin);
    AxisClear(&mut ent.axis);
    ent.reType = RT_BEAM;

    ent.renderfx = RF_NOSHADOW;

    // add to refresh list
    trap_R_AddRefEntityToScene(&ent);
}

/*
===============
CG_Portal
===============
*/
fn CG_Portal(cx: Cx, cent: EntRef) {
    let mut ent: refEntity_t;
    let cent = cx.cent(cent);
    let s1 = &cent.currentState;

    // create the render entity
    ent = refEntity_t::default();
    VectorCopy(&cent.lerpOrigin, &mut ent.origin);
    VectorCopy(&s1.origin2, &mut ent.oldorigin);
    ByteToDir(s1.eventParm, &mut ent.axis[0]);
    let a0 = ent.axis[0];
    PerpendicularVector(&mut ent.axis[1], &a0);

    // negating this tends to get the directions like they want
    // we really should have a camera roll value
    let a1 = ent.axis[1];
    VectorSubtract(&vec3_origin, &a1, &mut ent.axis[1]);

    let (a0, a1) = (ent.axis[0], ent.axis[1]);
    CrossProduct(&a0, &a1, &mut ent.axis[2]);
    ent.reType = RT_PORTALSURFACE;
    ent.oldframe = s1.powerups;
    ent.frame = s1.frame; // rotation speed
    ent.skinNum = c_ftoi(s1.clientNum as f32 / 256.0 * 360.0); // roll offset

    // add to refresh list
    trap_R_AddRefEntityToScene(&ent);
}

/*
=========================
CG_AdjustPositionForMover

Also called by client movement prediction code
=========================
*/
pub fn CG_AdjustPositionForMover(
    cx: &CgState,
    in_: &vec3_t,
    moverNum: c_int,
    fromTime: c_int,
    toTime: c_int,
    out: &mut vec3_t,
) {
    let mut oldOrigin: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let mut deltaOrigin: vec3_t = [0.0; 3];
    let mut oldAngles: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    let mut deltaAngles: vec3_t = [0.0; 3];

    if moverNum <= 0 || moverNum >= ENTITYNUM_MAX_NORMAL {
        VectorCopy(in_, out);
        return;
    }

    let cent = &cx.cg_entities[moverNum as usize];
    if cent.currentState.eType != ET_MOVER {
        VectorCopy(in_, out);
        return;
    }

    BG_EvaluateTrajectory(&cent.currentState.pos, fromTime, &mut oldOrigin);
    BG_EvaluateTrajectory(&cent.currentState.apos, fromTime, &mut oldAngles);

    BG_EvaluateTrajectory(&cent.currentState.pos, toTime, &mut origin);
    BG_EvaluateTrajectory(&cent.currentState.apos, toTime, &mut angles);

    VectorSubtract(&origin, &oldOrigin, &mut deltaOrigin);
    VectorSubtract(&angles, &oldAngles, &mut deltaAngles);

    VectorAdd(in_, &deltaOrigin, out);

    // FIXME: origin change when on a rotating object
}

/*
=============================
CG_InterpolateEntityPosition
=============================
*/
fn CG_InterpolateEntityPosition(cx: Cx, cent: EntRef) {
    let mut current: vec3_t = [0.0; 3];
    let mut next: vec3_t = [0.0; 3];
    let f: f32;

    // it would be an internal error to find an entity that interpolates without
    // a snapshot ahead of the current one
    if cx.cg.nextSnap.is_none() {
        cg_error!(c"CG_InterpoateEntityPosition: cg.nextSnap == NULL");
    }

    f = cx.cg.frameInterpolation;

    let serverTime = cx.cg.snap().serverTime;
    let nextServerTime = cx.cg.next_snap().serverTime;
    let c = cx.cent_mut(cent);

    // this will linearize a sine or parabolic curve, but it is important
    // to not extrapolate player positions if more recent data is available
    BG_EvaluateTrajectory(&c.currentState.pos, serverTime, &mut current);
    BG_EvaluateTrajectory(&c.nextState.pos, nextServerTime, &mut next);

    c.lerpOrigin[0] = current[0] + f * (next[0] - current[0]);
    c.lerpOrigin[1] = current[1] + f * (next[1] - current[1]);
    c.lerpOrigin[2] = current[2] + f * (next[2] - current[2]);

    BG_EvaluateTrajectory(&c.currentState.apos, serverTime, &mut current);
    BG_EvaluateTrajectory(&c.nextState.apos, nextServerTime, &mut next);

    c.lerpAngles[0] = LerpAngle(current[0], next[0], f);
    c.lerpAngles[1] = LerpAngle(current[1], next[1], f);
    c.lerpAngles[2] = LerpAngle(current[2], next[2], f);
}

/*
===============
CG_CalcEntityLerpPositions

===============
*/
fn CG_CalcEntityLerpPositions(cx: Cx, cent: EntRef) {
    // if this player does not want to see extrapolated players
    if cx.cv.cg_smoothClients.integer == 0 {
        // make sure the clients use TR_INTERPOLATE
        if cx.cent(cent).currentState.number < MAX_CLIENTS {
            let c = cx.cent_mut(cent);
            c.currentState.pos.trType = TR_INTERPOLATE;
            c.nextState.pos.trType = TR_INTERPOLATE;
        }
    }

    if cx.cent(cent).interpolate != 0 && cx.cent(cent).currentState.pos.trType == TR_INTERPOLATE {
        CG_InterpolateEntityPosition(cx, cent);
        return;
    }

    // first see if we can interpolate between two snaps for
    // linear extrapolated clients
    if cx.cent(cent).interpolate != 0
        && cx.cent(cent).currentState.pos.trType == TR_LINEAR_STOP
        && cx.cent(cent).currentState.number < MAX_CLIENTS
    {
        CG_InterpolateEntityPosition(cx, cent);
        return;
    }

    // just use the current frame and evaluate as best we can
    let time = cx.cg.time;
    let c = cx.cent_mut(cent);
    BG_EvaluateTrajectory(&c.currentState.pos, time, &mut c.lerpOrigin);
    BG_EvaluateTrajectory(&c.currentState.apos, time, &mut c.lerpAngles);

    // adjust for riding a mover if it wasn't rolled into the predicted
    // player state
    if cent != EntRef::Predicted {
        let lerpOrigin = cx.cent(cent).lerpOrigin;
        let mut out: vec3_t = [0.0; 3];
        CG_AdjustPositionForMover(
            cx,
            &lerpOrigin,
            cx.cent(cent).currentState.groundEntityNum,
            cx.cg.snap().serverTime,
            cx.cg.time,
            &mut out,
        );
        cx.cent_mut(cent).lerpOrigin = out;
    }
}

/*
===============
CG_TeamBase
===============
*/
fn CG_TeamBase(cx: Cx, cent: EntRef) {
    let mut model: refEntity_t;

    #[cfg(missionpack)]
    let ctf = cx.cgs.gametype == GT_CTF || cx.cgs.gametype == GT_1FCTF;
    #[cfg(not(missionpack))]
    let ctf = cx.cgs.gametype == GT_CTF;

    if ctf {
        let cent = cx.cent(cent);
        // show the flag base
        model = refEntity_t::default();
        model.reType = RT_MODEL;
        VectorCopy(&cent.lerpOrigin, &mut model.lightingOrigin);
        VectorCopy(&cent.lerpOrigin, &mut model.origin);
        AnglesToAxis(&cent.currentState.angles, &mut model.axis);
        if cent.currentState.modelindex == TEAM_RED {
            model.hModel = cx.cgs.media.redFlagBaseModel;
        } else if cent.currentState.modelindex == TEAM_BLUE {
            model.hModel = cx.cgs.media.blueFlagBaseModel;
        } else {
            model.hModel = cx.cgs.media.neutralFlagBaseModel;
        }
        trap_R_AddRefEntityToScene(&model);
        return;
    }
    #[cfg(missionpack)]
    CG_TeamBase_mp(cx, cent);
}

/// The missionpack part of CG_TeamBase: obelisks and harvesters.
#[cfg(missionpack)]
fn CG_TeamBase_mp(cx: Cx, cent: EntRef) {
    let mut model: refEntity_t;
    let mut angles: vec3_t = [0.0; 3];
    let t: c_int;
    let h: c_int;
    let mut c: f32;

    if cx.cgs.gametype == GT_OBELISK {
        // show the obelisk
        model = refEntity_t::default();
        model.reType = RT_MODEL;
        VectorCopy(&cx.cent(cent).lerpOrigin, &mut model.lightingOrigin);
        VectorCopy(&cx.cent(cent).lerpOrigin, &mut model.origin);
        AnglesToAxis(&cx.cent(cent).currentState.angles, &mut model.axis);

        model.hModel = cx.cgs.media.overloadBaseModel;
        trap_R_AddRefEntityToScene(&model);
        // if hit
        if cx.cent(cent).currentState.frame == 1 {
            // show hit model
            // modelindex2 is the health value of the obelisk
            c = cx.cent(cent).currentState.modelindex2 as f32;
            model.shaderRGBA[0] = 0xff;
            model.shaderRGBA[1] = c_ftoi(c) as byte;
            model.shaderRGBA[2] = c_ftoi(c) as byte;
            model.shaderRGBA[3] = 0xff;
            //
            model.hModel = cx.cgs.media.overloadEnergyModel;
            trap_R_AddRefEntityToScene(&model);
        }
        // if respawning
        if cx.cent(cent).currentState.frame == 2 {
            if cx.cent(cent).miscTime == 0 {
                cx.cent_mut(cent).miscTime = cx.cg.time;
            }
            t = cx.cg.time.wrapping_sub(cx.cent(cent).miscTime);
            h = cx.cv.cg_obeliskRespawnDelay.integer.wrapping_sub(5).wrapping_mul(1000);
            //
            if t > h {
                c = t.wrapping_sub(h) as f32 / h as f32;
                if c > 1.0 {
                    c = 1.0;
                }
            } else {
                c = 0.0;
            }
            // show the lights
            AnglesToAxis(&cx.cent(cent).currentState.angles, &mut model.axis);
            //
            let v = c_ftoi(c * 255.0) as byte;
            model.shaderRGBA = [v; 4];

            model.hModel = cx.cgs.media.overloadLightsModel;
            trap_R_AddRefEntityToScene(&model);
            // show the target
            if t > h {
                if cx.cent(cent).muzzleFlashTime == 0 {
                    trap_S_StartSound(
                        Some(&cx.cent(cent).lerpOrigin),
                        ENTITYNUM_NONE,
                        CHAN_BODY as c_int,
                        cx.cgs.media.obeliskRespawnSound,
                    );
                    cx.cent_mut(cent).muzzleFlashTime = 1;
                }
                VectorCopy(&cx.cent(cent).currentState.angles, &mut angles);
                angles[YAW] += 16.0 * acos(1.0 - c) * 180.0 / M_PI as f32;
                AnglesToAxis(&angles, &mut model.axis);

                scale_axis(&mut model.axis, c);

                model.shaderRGBA = [0xff; 4];
                //
                model.origin[2] += 56.0;
                model.hModel = cx.cgs.media.overloadTargetModel;
                trap_R_AddRefEntityToScene(&model);
            } else {
                //FIXME: show animated smoke
            }
        } else {
            let ce = cx.cent_mut(cent);
            ce.miscTime = 0;
            ce.muzzleFlashTime = 0;
            // modelindex2 is the health value of the obelisk
            c = ce.currentState.modelindex2 as f32;
            model.shaderRGBA[0] = 0xff;
            model.shaderRGBA[1] = c_ftoi(c) as byte;
            model.shaderRGBA[2] = c_ftoi(c) as byte;
            model.shaderRGBA[3] = 0xff;
            // show the lights
            model.hModel = cx.cgs.media.overloadLightsModel;
            trap_R_AddRefEntityToScene(&model);
            // show the target
            model.origin[2] += 56.0;
            model.hModel = cx.cgs.media.overloadTargetModel;
            trap_R_AddRefEntityToScene(&model);
        }
    } else if cx.cgs.gametype == GT_HARVESTER {
        let cent = cx.cent(cent);
        // show harvester model
        model = refEntity_t::default();
        model.reType = RT_MODEL;
        VectorCopy(&cent.lerpOrigin, &mut model.lightingOrigin);
        VectorCopy(&cent.lerpOrigin, &mut model.origin);
        AnglesToAxis(&cent.currentState.angles, &mut model.axis);

        if cent.currentState.modelindex == TEAM_RED {
            model.hModel = cx.cgs.media.harvesterModel;
            model.customSkin = cx.cgs.media.harvesterRedSkin;
        } else if cent.currentState.modelindex == TEAM_BLUE {
            model.hModel = cx.cgs.media.harvesterModel;
            model.customSkin = cx.cgs.media.harvesterBlueSkin;
        } else {
            model.hModel = cx.cgs.media.harvesterNeutralModel;
            model.customSkin = 0;
        }
        trap_R_AddRefEntityToScene(&model);
    }
}

/*
===============
CG_AddCEntity

===============
*/
fn CG_AddCEntity(cx: Cx, cent: EntRef) {
    // event-only entities will have been dealt with already
    if cx.cent(cent).currentState.eType >= ET_EVENTS {
        return;
    }

    // calculate the current origin
    CG_CalcEntityLerpPositions(cx, cent);

    // add automatic effects
    CG_EntityEffects(cx, cent);

    match cx.cent(cent).currentState.eType {
        ET_INVISIBLE | ET_PUSH_TRIGGER | ET_TELEPORT_TRIGGER => {}
        ET_GENERAL => CG_General(cx, cent),
        ET_PLAYER => CG_Player(cx, cent),
        ET_ITEM => CG_Item(cx, cent),
        ET_MISSILE => CG_Missile(cx, cent),
        ET_MOVER => CG_Mover(cx, cent),
        ET_BEAM => CG_Beam(cx, cent),
        ET_PORTAL => CG_Portal(cx, cent),
        ET_SPEAKER => CG_Speaker(cx, cent),
        ET_GRAPPLE => CG_Grapple(cx, cent),
        ET_TEAM => CG_TeamBase(cx, cent),
        t => cg_error!(c"Bad entity type: %i\n", t),
    }
}

/*
===============
CG_AddPacketEntities

===============
*/
pub fn CG_AddPacketEntities(cx: Cx) {
    // set cg.frameInterpolation
    if cx.cg.nextSnap.is_some() {
        let delta: c_int;

        delta = cx.cg.next_snap().serverTime.wrapping_sub(cx.cg.snap().serverTime);
        if delta == 0 {
            cx.cg.frameInterpolation = 0.0;
        } else {
            cx.cg.frameInterpolation = cx.cg.time.wrapping_sub(cx.cg.snap().serverTime) as f32 / delta as f32;
        }
    } else {
        cx.cg.frameInterpolation = 0.0; // actually, it should never be used, because
                                        // no entities should be marked as interpolating
    }

    // the auto-rotating items will all have the same axis
    cx.cg.autoAngles[0] = 0.0;
    cx.cg.autoAngles[1] = ((cx.cg.time & 2047) * 360) as f32 / 2048.0;
    cx.cg.autoAngles[2] = 0.0;

    cx.cg.autoAnglesFast[0] = 0.0;
    cx.cg.autoAnglesFast[1] = ((cx.cg.time & 1023) * 360) as f32 / 1024.0f32;
    cx.cg.autoAnglesFast[2] = 0.0;

    AnglesToAxis(&cx.cg.autoAngles, &mut cx.cg.autoAxis);
    AnglesToAxis(&cx.cg.autoAnglesFast, &mut cx.cg.autoAxisFast);

    // generate and add the entity from the playerstate
    BG_PlayerStateToEntityState(&mut cx.cg.predictedPlayerState, &mut cx.cg.predictedPlayerEntity.currentState, false);
    CG_AddCEntity(cx, EntRef::Predicted);

    // lerp the non-predicted value for lightning gun origins
    let slot = cx.cg.snap().ps.clientNum as usize;
    CG_CalcEntityLerpPositions(cx, EntRef::Ent(slot));

    // add each entity sent over by the server
    for num in 0..cx.cg.snap().numEntities as usize {
        let slot = cx.cg.snap().entities[num].number as usize;
        CG_AddCEntity(cx, EntRef::Ent(slot));
    }
}
