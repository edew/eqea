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
pub unsafe extern "C" fn CG_PositionEntityOnTag(
    entity: *mut refEntity_t, parent: *const refEntity_t, parentModel: qhandle_t, tagName: *mut c_char,
) {
    let mut lerped: orientation_t = std::mem::zeroed();

    // lerp the tag
    trap_R_LerpTag(
        &mut lerped,
        parentModel,
        (*parent).oldframe,
        (*parent).frame,
        (1.0 - (*parent).backlerp as f64) as f32,
        cstr(tagName),
    );

    // FIXME: allow origin offsets along tag?
    VectorCopy((*parent).origin.as_ptr(), (*entity).origin.as_mut_ptr());
    for i in 0..3 {
        VectorMA(
            (*entity).origin.as_ptr(),
            lerped.origin[i],
            (*parent).axis[i].as_ptr(),
            (*entity).origin.as_mut_ptr(),
        );
    }

    // had to cast away the const to avoid compiler problems...
    MatrixMultiply(lerped.axis.as_ptr(), (*parent).axis.as_ptr(), (*entity).axis.as_mut_ptr());
    (*entity).backlerp = (*parent).backlerp;
}

/*
======================
CG_PositionRotatedEntityOnTag

Modifies the entities position and axis by the given
tag location
======================
*/
pub unsafe extern "C" fn CG_PositionRotatedEntityOnTag(
    entity: *mut refEntity_t, parent: *const refEntity_t, parentModel: qhandle_t, tagName: *mut c_char,
) {
    let mut lerped: orientation_t = std::mem::zeroed();
    let mut tempAxis: [vec3_t; 3] = [[0.0; 3]; 3];

    //AxisClear( entity->axis );
    // lerp the tag
    trap_R_LerpTag(
        &mut lerped,
        parentModel,
        (*parent).oldframe,
        (*parent).frame,
        (1.0 - (*parent).backlerp as f64) as f32,
        cstr(tagName),
    );

    // FIXME: allow origin offsets along tag?
    VectorCopy((*parent).origin.as_ptr(), (*entity).origin.as_mut_ptr());
    for i in 0..3 {
        VectorMA(
            (*entity).origin.as_ptr(),
            lerped.origin[i],
            (*parent).axis[i].as_ptr(),
            (*entity).origin.as_mut_ptr(),
        );
    }

    // had to cast away the const to avoid compiler problems...
    MatrixMultiply((*entity).axis.as_ptr(), lerped.axis.as_ptr(), tempAxis.as_mut_ptr());
    MatrixMultiply(tempAxis.as_ptr(), (*parent).axis.as_ptr(), (*entity).axis.as_mut_ptr());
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
pub unsafe extern "C" fn CG_SetEntitySoundPosition(mut cx: Cx, cent: *mut centity_t) {
    if (*cent).currentState.solid == SOLID_BMODEL {
        let mut origin: vec3_t = [0.0; 3];
        let v: *mut f32;

        v = cx.cgs.inlineModelMidpoints[(*cent).currentState.modelindex as usize].as_mut_ptr();
        VectorAdd((*cent).lerpOrigin.as_ptr(), v, origin.as_mut_ptr());
        trap_S_UpdateEntityPosition((*cent).currentState.number, &origin);
    } else {
        trap_S_UpdateEntityPosition((*cent).currentState.number, &(*cent).lerpOrigin);
    }
}

/*
==================
CG_EntityEffects

Add continuous entity effects, like local entity emission and lighting
==================
*/
unsafe fn CG_EntityEffects(cx: Cx, cent: *mut centity_t) {
    // update sound origins
    CG_SetEntitySoundPosition(cx, cent);

    // add loop sound
    if (*cent).currentState.loopSound != 0 {
        if (*cent).currentState.eType != ET_SPEAKER {
            trap_S_AddLoopingSound(
                (*cent).currentState.number,
                &(*cent).lerpOrigin,
                &vec3_origin,
                cx.cgs.gameSounds[(*cent).currentState.loopSound as usize],
            );
        } else {
            trap_S_AddRealLoopingSound(
                (*cent).currentState.number,
                &(*cent).lerpOrigin,
                &vec3_origin,
                cx.cgs.gameSounds[(*cent).currentState.loopSound as usize],
            );
        }
    }

    // constant light glow
    if (*cent).currentState.constantLight != 0 {
        let cl: c_int;
        let i: c_int;
        let r: c_int;
        let g: c_int;
        let b: c_int;

        cl = (*cent).currentState.constantLight;
        r = cl & 255;
        g = (cl >> 8) & 255;
        b = (cl >> 16) & 255;
        i = ((cl >> 24) & 255) * 4;
        trap_R_AddLightToScene(&(*cent).lerpOrigin, i as f32, r as f32, g as f32, b as f32);
    }
}

/*
==================
CG_General
==================
*/
unsafe fn CG_General(cx: Cx, cent: *mut centity_t) {
    let mut ent: refEntity_t;
    let s1: *mut entityState_t;

    s1 = &mut (*cent).currentState;

    // if set to invisible, skip
    if (*s1).modelindex == 0 {
        return;
    }

    ent = std::mem::zeroed();

    // set frame

    ent.frame = (*s1).frame;
    ent.oldframe = ent.frame;
    ent.backlerp = 0.0;

    VectorCopy((*cent).lerpOrigin.as_ptr(), ent.origin.as_mut_ptr());
    VectorCopy((*cent).lerpOrigin.as_ptr(), ent.oldorigin.as_mut_ptr());

    ent.hModel = cx.cgs.gameModels[(*s1).modelindex as usize];

    // player model
    if (*s1).number == (*cx.cg.snap).ps.clientNum {
        ent.renderfx |= RF_THIRD_PERSON; // only draw from mirrors
    }

    // convert angles to axis
    AnglesToAxis((*cent).lerpAngles.as_ptr(), ent.axis.as_mut_ptr());

    // add to refresh list
    trap_R_AddRefEntityToScene(&ent);
}

/*
==================
CG_Speaker

Speaker entities can automatically play sounds
==================
*/
unsafe fn CG_Speaker(cx: Cx, cent: *mut centity_t) {
    if (*cent).currentState.clientNum == 0 {
        // FIXME: use something other than clientNum...
        return; // not auto triggering
    }

    if cx.cg.time < (*cent).miscTime {
        return;
    }

    trap_S_StartSound(
        None,
        (*cent).currentState.number,
        CHAN_ITEM as c_int,
        cx.cgs.gameSounds[(*cent).currentState.eventParm as usize],
    );

    //	ent->s.frame = ent->wait * 10;
    //	ent->s.clientNum = ent->random * 10;
    (*cent).miscTime = c_dtoi(
        cx.cg.time.wrapping_add((*cent).currentState.frame.wrapping_mul(100)) as f64
            + (*cent).currentState.clientNum.wrapping_mul(100) as f64 * crandom(),
    );
}

/*
==================
CG_Item
==================
*/
unsafe fn CG_Item(mut cx: Cx, cent: *mut centity_t) {
    let mut ent: refEntity_t;
    let es: *mut entityState_t;
    let item: *mut gitem_t;
    let msec: c_int;
    let frac: f32;
    let scale: f32;
    let mut wi: *mut weaponInfo_t;

    es = &mut (*cent).currentState;
    if (*es).modelindex >= bg_numItems {
        cg_error!(c!("Bad item index %i on entity"), (*es).modelindex);
    }

    // if set to invisible, skip
    if (*es).modelindex == 0 || ((*es).eFlags & EF_NODRAW) != 0 {
        return;
    }

    item = addr_of_mut!(bg_itemlist[(*es).modelindex as usize]);
    if cx.cv.cg_simpleItems.integer != 0 && (*item).giType != IT_TEAM {
        ent = std::mem::zeroed();
        ent.reType = RT_SPRITE;
        VectorCopy((*cent).lerpOrigin.as_ptr(), ent.origin.as_mut_ptr());
        ent.radius = 14.0;
        ent.customShader = cx.cg_items[(*es).modelindex as usize].icon;
        ent.shaderRGBA[0] = 255;
        ent.shaderRGBA[1] = 255;
        ent.shaderRGBA[2] = 255;
        ent.shaderRGBA[3] = 255;
        trap_R_AddRefEntityToScene(&ent);
        return;
    }

    // items bob up and down continuously
    scale = (0.005 + (*cent).currentState.number as f64 * 0.00001) as f32;
    (*cent).lerpOrigin[2] = ((*cent).lerpOrigin[2] as f64
        + (4.0 + ((cx.cg.time.wrapping_add(1000) as f32 * scale) as f64).cos() * 4.0))
        as f32;

    ent = std::mem::zeroed();

    // autorotate at one of two speeds
    if (*item).giType == IT_HEALTH {
        VectorCopy(cx.cg.autoAnglesFast.as_ptr(), (*cent).lerpAngles.as_mut_ptr());
        AxisCopy(cx.cg.autoAxisFast.as_ptr(), ent.axis.as_mut_ptr());
    } else {
        VectorCopy(cx.cg.autoAngles.as_ptr(), (*cent).lerpAngles.as_mut_ptr());
        AxisCopy(cx.cg.autoAxis.as_ptr(), ent.axis.as_mut_ptr());
    }

    wi = null_mut();
    // the weapons have their origin where they attatch to player
    // models, so we need to offset them or they will rotate
    // eccentricly
    if (*item).giType == IT_WEAPON {
        wi = addr_of_mut!(cx.cg_weapons[(*item).giTag as usize]);
        let m = &(*wi).weaponMidpoint;
        (*cent).lerpOrigin[0] -= m[0] * ent.axis[0][0] + m[1] * ent.axis[1][0] + m[2] * ent.axis[2][0];
        (*cent).lerpOrigin[1] -= m[0] * ent.axis[0][1] + m[1] * ent.axis[1][1] + m[2] * ent.axis[2][1];
        (*cent).lerpOrigin[2] -= m[0] * ent.axis[0][2] + m[1] * ent.axis[1][2] + m[2] * ent.axis[2][2];

        (*cent).lerpOrigin[2] += 8.0; // an extra height boost
    }

    ent.hModel = cx.cg_items[(*es).modelindex as usize].models[0];

    VectorCopy((*cent).lerpOrigin.as_ptr(), ent.origin.as_mut_ptr());
    VectorCopy((*cent).lerpOrigin.as_ptr(), ent.oldorigin.as_mut_ptr());

    ent.nonNormalizedAxes = qfalse;

    // if just respawned, slowly scale up
    msec = cx.cg.time.wrapping_sub((*cent).miscTime);
    if msec >= 0 && msec < ITEM_SCALEUP_TIME {
        frac = msec as f32 / ITEM_SCALEUP_TIME as f32;
        VectorScale(ent.axis[0].as_ptr(), frac, ent.axis[0].as_mut_ptr());
        VectorScale(ent.axis[1].as_ptr(), frac, ent.axis[1].as_mut_ptr());
        VectorScale(ent.axis[2].as_ptr(), frac, ent.axis[2].as_mut_ptr());
        ent.nonNormalizedAxes = qtrue;
    } else {
        frac = 1.0;
    }

    // items without glow textures need to keep a minimum light value
    // so they are always visible
    if (*item).giType == IT_WEAPON || (*item).giType == IT_ARMOR {
        ent.renderfx |= RF_MINLIGHT;
    }

    // increase the size of the weapons when they are presented as items
    if (*item).giType == IT_WEAPON {
        VectorScale_d(ent.axis[0].as_ptr(), 1.5, ent.axis[0].as_mut_ptr());
        VectorScale_d(ent.axis[1].as_ptr(), 1.5, ent.axis[1].as_mut_ptr());
        VectorScale_d(ent.axis[2].as_ptr(), 1.5, ent.axis[2].as_mut_ptr());
        ent.nonNormalizedAxes = qtrue;
        #[cfg(missionpack)]
        trap_S_AddLoopingSound(
            (*cent).currentState.number,
            &(*cent).lerpOrigin,
            &vec3_origin,
            cx.cgs.media.weaponHoverSound,
        );
    }

    #[cfg(missionpack)]
    if (*item).giType == IT_HOLDABLE && (*item).giTag == HI_KAMIKAZE {
        VectorScale(ent.axis[0].as_ptr(), 2.0, ent.axis[0].as_mut_ptr());
        VectorScale(ent.axis[1].as_ptr(), 2.0, ent.axis[1].as_mut_ptr());
        VectorScale(ent.axis[2].as_ptr(), 2.0, ent.axis[2].as_mut_ptr());
        ent.nonNormalizedAxes = qtrue;
    }

    // add to refresh list
    trap_R_AddRefEntityToScene(&ent);

    #[cfg(missionpack)]
    if (*item).giType == IT_WEAPON && (*wi).barrelModel != 0 {
        let mut barrel: refEntity_t;

        barrel = std::mem::zeroed();

        barrel.hModel = (*wi).barrelModel;

        VectorCopy(ent.lightingOrigin.as_ptr(), barrel.lightingOrigin.as_mut_ptr());
        barrel.shadowPlane = ent.shadowPlane;
        barrel.renderfx = ent.renderfx;

        CG_PositionRotatedEntityOnTag(&mut barrel, &ent, (*wi).weaponModel, c!("tag_barrel") as *mut c_char);

        AxisCopy(ent.axis.as_ptr(), barrel.axis.as_mut_ptr());
        barrel.nonNormalizedAxes = ent.nonNormalizedAxes;

        trap_R_AddRefEntityToScene(&barrel);
    }
    let _ = wi;

    // accompanying rings / spheres for powerups
    if cx.cv.cg_simpleItems.integer == 0 {
        let mut spinAngles: vec3_t = [0.0; 3];

        VectorClear(spinAngles.as_mut_ptr());

        if (*item).giType == IT_HEALTH || (*item).giType == IT_POWERUP {
            ent.hModel = cx.cg_items[(*es).modelindex as usize].models[1];
            if ent.hModel != 0 {
                if (*item).giType == IT_POWERUP {
                    ent.origin[2] += 12.0;
                    spinAngles[1] = ((cx.cg.time & 1023) * 360) as f32 / -1024.0f32;
                }
                AnglesToAxis(spinAngles.as_ptr(), ent.axis.as_mut_ptr());

                // scale up if respawning
                if frac != 1.0 {
                    VectorScale(ent.axis[0].as_ptr(), frac, ent.axis[0].as_mut_ptr());
                    VectorScale(ent.axis[1].as_ptr(), frac, ent.axis[1].as_mut_ptr());
                    VectorScale(ent.axis[2].as_ptr(), frac, ent.axis[2].as_mut_ptr());
                    ent.nonNormalizedAxes = qtrue;
                }
                trap_R_AddRefEntityToScene(&ent);
            }
        }
    }
}

//============================================================================

/*
===============
CG_Missile
===============
*/
unsafe fn CG_Missile(cx: Cx, cent: *mut centity_t) {
    let mut ent: refEntity_t;
    let s1: *mut entityState_t;
    let weapon: *const weaponInfo_t;
    //	int	col;

    s1 = &mut (*cent).currentState;
    if (*s1).weapon > WP_NUM_WEAPONS {
        (*s1).weapon = 0;
    }
    weapon = addr_of!(cx.cg_weapons[(*s1).weapon as usize]);

    // calculate the axis
    VectorCopy((*s1).angles.as_ptr(), (*cent).lerpAngles.as_mut_ptr());

    // add trails
    if let Some(f) = (*weapon).missileTrailFunc {
        f(cx, cent, weapon);
    }
    /*
        (the per-team dlight colours, commented out in the C)
    */
    // add dynamic light
    if (*weapon).missileDlight != 0.0 {
        trap_R_AddLightToScene(
            &(*cent).lerpOrigin,
            (*weapon).missileDlight,
            (*weapon).missileDlightColor[0],
            (*weapon).missileDlightColor[1],
            (*weapon).missileDlightColor[2],
        );
    }

    // add missile sound
    if (*weapon).missileSound != 0 {
        let mut velocity: vec3_t = [0.0; 3];

        BG_EvaluateTrajectoryDelta(&(*cent).currentState.pos, cx.cg.time, velocity.as_mut_ptr());

        trap_S_AddLoopingSound(
            (*cent).currentState.number,
            &(*cent).lerpOrigin,
            &velocity,
            (*weapon).missileSound,
        );
    }

    // create the render entity
    ent = std::mem::zeroed();
    VectorCopy((*cent).lerpOrigin.as_ptr(), ent.origin.as_mut_ptr());
    VectorCopy((*cent).lerpOrigin.as_ptr(), ent.oldorigin.as_mut_ptr());

    if (*cent).currentState.weapon == WP_PLASMAGUN {
        ent.reType = RT_SPRITE;
        ent.radius = 16.0;
        ent.rotation = 0.0;
        ent.customShader = cx.cgs.media.plasmaBallShader;
        trap_R_AddRefEntityToScene(&ent);
        return;
    }

    // flicker between two skins
    ent.skinNum = cx.cg.clientFrame & 1;
    ent.hModel = (*weapon).missileModel;
    ent.renderfx = (*weapon).missileRenderfx | RF_NOSHADOW;

    #[cfg(missionpack)]
    if (*cent).currentState.weapon == WP_PROX_LAUNCHER {
        if (*s1).generic1 == TEAM_BLUE {
            ent.hModel = cx.cgs.media.blueProxMine;
        }
    }

    // convert direction of travel into axis
    if VectorNormalize2((*s1).pos.trDelta.as_ptr(), ent.axis[0].as_mut_ptr()) == 0.0 {
        ent.axis[0][2] = 1.0;
    }

    // spin as it moves
    if (*s1).pos.trType != TR_STATIONARY {
        RotateAroundDirection(ent.axis.as_mut_ptr(), (cx.cg.time / 4) as f32);
    } else {
        #[cfg(missionpack)]
        let prox = (*s1).weapon == WP_PROX_LAUNCHER;
        #[cfg(not(missionpack))]
        let prox = false;
        if prox {
            AnglesToAxis((*cent).lerpAngles.as_ptr(), ent.axis.as_mut_ptr());
        } else {
            RotateAroundDirection(ent.axis.as_mut_ptr(), (*s1).time as f32);
        }
    }

    // add to refresh list, possibly with quad glow
    CG_AddRefEntityWithPowerups(cx, &mut ent, s1, TEAM_FREE);
}

/*
===============
CG_Grapple

This is called when the grapple is sitting up against the wall
===============
*/
unsafe fn CG_Grapple(cx: Cx, cent: *mut centity_t) {
    let mut ent: refEntity_t;
    let s1: *mut entityState_t;
    let weapon: *const weaponInfo_t;

    s1 = &mut (*cent).currentState;
    if (*s1).weapon > WP_NUM_WEAPONS {
        (*s1).weapon = 0;
    }
    weapon = addr_of!(cx.cg_weapons[(*s1).weapon as usize]);

    // calculate the axis
    VectorCopy((*s1).angles.as_ptr(), (*cent).lerpAngles.as_mut_ptr());

    // (#if 0 in the C: the grapple pull sound)

    // Will draw cable if needed
    CG_GrappleTrail(cx, cent, weapon);

    // create the render entity
    ent = std::mem::zeroed();
    VectorCopy((*cent).lerpOrigin.as_ptr(), ent.origin.as_mut_ptr());
    VectorCopy((*cent).lerpOrigin.as_ptr(), ent.oldorigin.as_mut_ptr());

    // flicker between two skins
    ent.skinNum = cx.cg.clientFrame & 1;
    ent.hModel = (*weapon).missileModel;
    ent.renderfx = (*weapon).missileRenderfx | RF_NOSHADOW;

    // convert direction of travel into axis
    if VectorNormalize2((*s1).pos.trDelta.as_ptr(), ent.axis[0].as_mut_ptr()) == 0.0 {
        ent.axis[0][2] = 1.0;
    }

    trap_R_AddRefEntityToScene(&ent);
}

/*
===============
CG_Mover
===============
*/
unsafe fn CG_Mover(cx: Cx, cent: *mut centity_t) {
    let mut ent: refEntity_t;
    let s1: *mut entityState_t;

    s1 = &mut (*cent).currentState;

    // create the render entity
    ent = std::mem::zeroed();
    VectorCopy((*cent).lerpOrigin.as_ptr(), ent.origin.as_mut_ptr());
    VectorCopy((*cent).lerpOrigin.as_ptr(), ent.oldorigin.as_mut_ptr());
    AnglesToAxis((*cent).lerpAngles.as_ptr(), ent.axis.as_mut_ptr());

    ent.renderfx = RF_NOSHADOW;

    // flicker between two skins (FIXME?)
    ent.skinNum = (cx.cg.time >> 6) & 1;

    // get the model, either as a bmodel or a modelindex
    if (*s1).solid == SOLID_BMODEL {
        ent.hModel = cx.cgs.inlineDrawModel[(*s1).modelindex as usize];
    } else {
        ent.hModel = cx.cgs.gameModels[(*s1).modelindex as usize];
    }

    // add to refresh list
    trap_R_AddRefEntityToScene(&ent);

    // add the secondary model
    if (*s1).modelindex2 != 0 {
        ent.skinNum = 0;
        ent.hModel = cx.cgs.gameModels[(*s1).modelindex2 as usize];
        trap_R_AddRefEntityToScene(&ent);
    }
}

/*
===============
CG_Beam

Also called as an event
===============
*/
pub unsafe extern "C" fn CG_Beam(cent: *mut centity_t) {
    let mut ent: refEntity_t;
    let s1: *mut entityState_t;

    s1 = &mut (*cent).currentState;

    // create the render entity
    ent = std::mem::zeroed();
    VectorCopy((*s1).pos.trBase.as_ptr(), ent.origin.as_mut_ptr());
    VectorCopy((*s1).origin2.as_ptr(), ent.oldorigin.as_mut_ptr());
    AxisClear(ent.axis.as_mut_ptr());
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
unsafe fn CG_Portal(cent: *mut centity_t) {
    let mut ent: refEntity_t;
    let s1: *mut entityState_t;

    s1 = &mut (*cent).currentState;

    // create the render entity
    ent = std::mem::zeroed();
    VectorCopy((*cent).lerpOrigin.as_ptr(), ent.origin.as_mut_ptr());
    VectorCopy((*s1).origin2.as_ptr(), ent.oldorigin.as_mut_ptr());
    ByteToDir((*s1).eventParm, ent.axis[0].as_mut_ptr());
    PerpendicularVector(ent.axis[1].as_mut_ptr(), ent.axis[0].as_ptr());

    // negating this tends to get the directions like they want
    // we really should have a camera roll value
    VectorSubtract(addr_of!(vec3_origin) as *const vec_t, ent.axis[1].as_ptr(), ent.axis[1].as_mut_ptr());

    CrossProduct(ent.axis[0].as_ptr(), ent.axis[1].as_ptr(), ent.axis[2].as_mut_ptr());
    ent.reType = RT_PORTALSURFACE;
    ent.oldframe = (*s1).powerups;
    ent.frame = (*s1).frame; // rotation speed
    ent.skinNum = c_dtoi((*s1).clientNum as f64 / 256.0 * 360.0); // roll offset

    // add to refresh list
    trap_R_AddRefEntityToScene(&ent);
}

/*
=========================
CG_AdjustPositionForMover

Also called by client movement prediction code
=========================
*/
pub unsafe extern "C" fn CG_AdjustPositionForMover(
    mut cx: Cx,
    in_: *const vec_t,
    moverNum: c_int,
    fromTime: c_int,
    toTime: c_int,
    out: *mut vec_t,
) {
    let cent: *mut centity_t;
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

    cent = addr_of_mut!(cx.cg_entities[moverNum as usize]);
    if (*cent).currentState.eType != ET_MOVER {
        VectorCopy(in_, out);
        return;
    }

    BG_EvaluateTrajectory(&(*cent).currentState.pos, fromTime, oldOrigin.as_mut_ptr());
    BG_EvaluateTrajectory(&(*cent).currentState.apos, fromTime, oldAngles.as_mut_ptr());

    BG_EvaluateTrajectory(&(*cent).currentState.pos, toTime, origin.as_mut_ptr());
    BG_EvaluateTrajectory(&(*cent).currentState.apos, toTime, angles.as_mut_ptr());

    VectorSubtract(origin.as_ptr(), oldOrigin.as_ptr(), deltaOrigin.as_mut_ptr());
    VectorSubtract(angles.as_ptr(), oldAngles.as_ptr(), deltaAngles.as_mut_ptr());

    VectorAdd(in_, deltaOrigin.as_ptr(), out);

    // FIXME: origin change when on a rotating object
}

/*
=============================
CG_InterpolateEntityPosition
=============================
*/
unsafe fn CG_InterpolateEntityPosition(cx: Cx, cent: *mut centity_t) {
    let mut current: vec3_t = [0.0; 3];
    let mut next: vec3_t = [0.0; 3];
    let f: f32;

    // it would be an internal error to find an entity that interpolates without
    // a snapshot ahead of the current one
    if cx.cg.nextSnap.is_null() {
        cg_error!(c!("CG_InterpoateEntityPosition: cg.nextSnap == NULL"));
    }

    f = cx.cg.frameInterpolation;

    // this will linearize a sine or parabolic curve, but it is important
    // to not extrapolate player positions if more recent data is available
    BG_EvaluateTrajectory(&(*cent).currentState.pos, (*cx.cg.snap).serverTime, current.as_mut_ptr());
    BG_EvaluateTrajectory(&(*cent).nextState.pos, (*cx.cg.nextSnap).serverTime, next.as_mut_ptr());

    (*cent).lerpOrigin[0] = current[0] + f * (next[0] - current[0]);
    (*cent).lerpOrigin[1] = current[1] + f * (next[1] - current[1]);
    (*cent).lerpOrigin[2] = current[2] + f * (next[2] - current[2]);

    BG_EvaluateTrajectory(&(*cent).currentState.apos, (*cx.cg.snap).serverTime, current.as_mut_ptr());
    BG_EvaluateTrajectory(&(*cent).nextState.apos, (*cx.cg.nextSnap).serverTime, next.as_mut_ptr());

    (*cent).lerpAngles[0] = LerpAngle(current[0], next[0], f);
    (*cent).lerpAngles[1] = LerpAngle(current[1], next[1], f);
    (*cent).lerpAngles[2] = LerpAngle(current[2], next[2], f);
}

/*
===============
CG_CalcEntityLerpPositions

===============
*/
unsafe fn CG_CalcEntityLerpPositions(mut cx: Cx, cent: *mut centity_t) {
    // if this player does not want to see extrapolated players
    if cx.cv.cg_smoothClients.integer == 0 {
        // make sure the clients use TR_INTERPOLATE
        if (*cent).currentState.number < MAX_CLIENTS {
            (*cent).currentState.pos.trType = TR_INTERPOLATE;
            (*cent).nextState.pos.trType = TR_INTERPOLATE;
        }
    }

    if (*cent).interpolate != 0 && (*cent).currentState.pos.trType == TR_INTERPOLATE {
        CG_InterpolateEntityPosition(cx, cent);
        return;
    }

    // first see if we can interpolate between two snaps for
    // linear extrapolated clients
    if (*cent).interpolate != 0
        && (*cent).currentState.pos.trType == TR_LINEAR_STOP
        && (*cent).currentState.number < MAX_CLIENTS
    {
        CG_InterpolateEntityPosition(cx, cent);
        return;
    }

    // just use the current frame and evaluate as best we can
    BG_EvaluateTrajectory(&(*cent).currentState.pos, cx.cg.time, (*cent).lerpOrigin.as_mut_ptr());
    BG_EvaluateTrajectory(&(*cent).currentState.apos, cx.cg.time, (*cent).lerpAngles.as_mut_ptr());

    // adjust for riding a mover if it wasn't rolled into the predicted
    // player state
    if cent != addr_of_mut!(cx.cg.predictedPlayerEntity) {
        CG_AdjustPositionForMover(
            cx,
            (*cent).lerpOrigin.as_ptr(),
            (*cent).currentState.groundEntityNum,
            (*cx.cg.snap).serverTime,
            cx.cg.time,
            (*cent).lerpOrigin.as_mut_ptr(),
        );
    }
}

/*
===============
CG_TeamBase
===============
*/
unsafe fn CG_TeamBase(cx: Cx, cent: *mut centity_t) {
    let mut model: refEntity_t;

    #[cfg(missionpack)]
    let ctf = cx.cgs.gametype == GT_CTF || cx.cgs.gametype == GT_1FCTF;
    #[cfg(not(missionpack))]
    let ctf = cx.cgs.gametype == GT_CTF;

    if ctf {
        // show the flag base
        model = std::mem::zeroed();
        model.reType = RT_MODEL;
        VectorCopy((*cent).lerpOrigin.as_ptr(), model.lightingOrigin.as_mut_ptr());
        VectorCopy((*cent).lerpOrigin.as_ptr(), model.origin.as_mut_ptr());
        AnglesToAxis((*cent).currentState.angles.as_ptr(), model.axis.as_mut_ptr());
        if (*cent).currentState.modelindex == TEAM_RED {
            model.hModel = cx.cgs.media.redFlagBaseModel;
        } else if (*cent).currentState.modelindex == TEAM_BLUE {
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
unsafe fn CG_TeamBase_mp(cx: Cx, cent: *mut centity_t) {
    let mut model: refEntity_t;
    let mut angles: vec3_t = [0.0; 3];
    let t: c_int;
    let h: c_int;
    let mut c: f32;

    if cx.cgs.gametype == GT_OBELISK {
        // show the obelisk
        model = std::mem::zeroed();
        model.reType = RT_MODEL;
        VectorCopy((*cent).lerpOrigin.as_ptr(), model.lightingOrigin.as_mut_ptr());
        VectorCopy((*cent).lerpOrigin.as_ptr(), model.origin.as_mut_ptr());
        AnglesToAxis((*cent).currentState.angles.as_ptr(), model.axis.as_mut_ptr());

        model.hModel = cx.cgs.media.overloadBaseModel;
        trap_R_AddRefEntityToScene(&model);
        // if hit
        if (*cent).currentState.frame == 1 {
            // show hit model
            // modelindex2 is the health value of the obelisk
            c = (*cent).currentState.modelindex2 as f32;
            model.shaderRGBA[0] = 0xff;
            model.shaderRGBA[1] = c_ftoi(c) as byte;
            model.shaderRGBA[2] = c_ftoi(c) as byte;
            model.shaderRGBA[3] = 0xff;
            //
            model.hModel = cx.cgs.media.overloadEnergyModel;
            trap_R_AddRefEntityToScene(&model);
        }
        // if respawning
        if (*cent).currentState.frame == 2 {
            if (*cent).miscTime == 0 {
                (*cent).miscTime = cx.cg.time;
            }
            t = cx.cg.time.wrapping_sub((*cent).miscTime);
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
            AnglesToAxis((*cent).currentState.angles.as_ptr(), model.axis.as_mut_ptr());
            //
            let v = c_ftoi(c * 255.0) as byte;
            model.shaderRGBA = [v; 4];

            model.hModel = cx.cgs.media.overloadLightsModel;
            trap_R_AddRefEntityToScene(&model);
            // show the target
            if t > h {
                if (*cent).muzzleFlashTime == 0 {
                    trap_S_StartSound(
                        Some(&(*cent).lerpOrigin),
                        ENTITYNUM_NONE,
                        CHAN_BODY as c_int,
                        cx.cgs.media.obeliskRespawnSound,
                    );
                    (*cent).muzzleFlashTime = 1;
                }
                VectorCopy((*cent).currentState.angles.as_ptr(), angles.as_mut_ptr());
                angles[YAW] =
                    (angles[YAW] as f64 + 16.0f32 as f64 * ((1.0 - c) as f64).acos() * 180.0 / M_PI) as f32;
                AnglesToAxis(angles.as_ptr(), model.axis.as_mut_ptr());

                VectorScale(model.axis[0].as_ptr(), c, model.axis[0].as_mut_ptr());
                VectorScale(model.axis[1].as_ptr(), c, model.axis[1].as_mut_ptr());
                VectorScale(model.axis[2].as_ptr(), c, model.axis[2].as_mut_ptr());

                model.shaderRGBA = [0xff; 4];
                //
                model.origin[2] += 56.0;
                model.hModel = cx.cgs.media.overloadTargetModel;
                trap_R_AddRefEntityToScene(&model);
            } else {
                //FIXME: show animated smoke
            }
        } else {
            (*cent).miscTime = 0;
            (*cent).muzzleFlashTime = 0;
            // modelindex2 is the health value of the obelisk
            c = (*cent).currentState.modelindex2 as f32;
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
        // show harvester model
        model = std::mem::zeroed();
        model.reType = RT_MODEL;
        VectorCopy((*cent).lerpOrigin.as_ptr(), model.lightingOrigin.as_mut_ptr());
        VectorCopy((*cent).lerpOrigin.as_ptr(), model.origin.as_mut_ptr());
        AnglesToAxis((*cent).currentState.angles.as_ptr(), model.axis.as_mut_ptr());

        if (*cent).currentState.modelindex == TEAM_RED {
            model.hModel = cx.cgs.media.harvesterModel;
            model.customSkin = cx.cgs.media.harvesterRedSkin;
        } else if (*cent).currentState.modelindex == TEAM_BLUE {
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
unsafe fn CG_AddCEntity(cx: Cx, cent: *mut centity_t) {
    // event-only entities will have been dealt with already
    if (*cent).currentState.eType >= ET_EVENTS {
        return;
    }

    // calculate the current origin
    CG_CalcEntityLerpPositions(cx, cent);

    // add automatic effects
    CG_EntityEffects(cx, cent);

    match (*cent).currentState.eType {
        ET_INVISIBLE | ET_PUSH_TRIGGER | ET_TELEPORT_TRIGGER => {}
        ET_GENERAL => CG_General(cx, cent),
        ET_PLAYER => CG_Player(cx, cent),
        ET_ITEM => CG_Item(cx, cent),
        ET_MISSILE => CG_Missile(cx, cent),
        ET_MOVER => CG_Mover(cx, cent),
        ET_BEAM => CG_Beam(cent),
        ET_PORTAL => CG_Portal(cent),
        ET_SPEAKER => CG_Speaker(cx, cent),
        ET_GRAPPLE => CG_Grapple(cx, cent),
        ET_TEAM => CG_TeamBase(cx, cent),
        _ => cg_error!(c!("Bad entity type: %i\n"), (*cent).currentState.eType),
    }
}

/*
===============
CG_AddPacketEntities

===============
*/
pub unsafe extern "C" fn CG_AddPacketEntities(mut cx: Cx) {
    let mut cent: *mut centity_t;
    let ps: *mut playerState_t;

    // set cg.frameInterpolation
    if !cx.cg.nextSnap.is_null() {
        let delta: c_int;

        delta = (*cx.cg.nextSnap).serverTime.wrapping_sub((*cx.cg.snap).serverTime);
        if delta == 0 {
            cx.cg.frameInterpolation = 0.0;
        } else {
            cx.cg.frameInterpolation = cx.cg.time.wrapping_sub((*cx.cg.snap).serverTime) as f32 / delta as f32;
        }
    } else {
        cx.cg.frameInterpolation = 0.0; // actually, it should never be used, because
                                     // no entities should be marked as interpolating
    }

    // the auto-rotating items will all have the same axis
    cx.cg.autoAngles[0] = 0.0;
    cx.cg.autoAngles[1] = (((cx.cg.time & 2047) * 360) as f64 / 2048.0) as f32;
    cx.cg.autoAngles[2] = 0.0;

    cx.cg.autoAnglesFast[0] = 0.0;
    cx.cg.autoAnglesFast[1] = ((cx.cg.time & 1023) * 360) as f32 / 1024.0f32;
    cx.cg.autoAnglesFast[2] = 0.0;

    AnglesToAxis(cx.cg.autoAngles.as_ptr(), cx.cg.autoAxis.as_mut_ptr());
    AnglesToAxis(cx.cg.autoAnglesFast.as_ptr(), cx.cg.autoAxisFast.as_mut_ptr());

    // generate and add the entity from the playerstate
    ps = addr_of_mut!(cx.cg.predictedPlayerState);
    BG_PlayerStateToEntityState(ps, addr_of_mut!(cx.cg.predictedPlayerEntity.currentState), qfalse);
    CG_AddCEntity(cx, addr_of_mut!(cx.cg.predictedPlayerEntity));

    // lerp the non-predicted value for lightning gun origins
    let slot = (*cx.cg.snap).ps.clientNum as usize;
    CG_CalcEntityLerpPositions(cx, addr_of_mut!(cx.cg_entities[slot]));

    // add each entity sent over by the server
    for num in 0..(*cx.cg.snap).numEntities as usize {
        let slot = (*cx.cg.snap).entities[num].number as usize;
        cent = addr_of_mut!(cx.cg_entities[slot]);
        CG_AddCEntity(cx, cent);
    }
}
