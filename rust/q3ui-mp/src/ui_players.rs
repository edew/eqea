//! ui_players.c (missionpack): the animated player model the menus draw
//! (the player and team member pictures of ui_main.c's owner draws), with
//! Team Arena's model lookups: models/players/characters/, separate head
//! models (models/players/heads/, "*name"), team skins.
//!
//! Most of it is q3_ui's ui_players.c, ported in rust/q3ui/src/ui_players.rs;
//! this port starts from that one and follows code/ui's C where it differs.
//!
//! Found in the C:
//! - UI_DrawPlayer positions the barrel and the muzzle flash on `gun`, and
//!   lights the flash at `flash.origin`, where those were never set (no
//!   current weapon, no flash model): the C reads uninitialised stack. Here
//!   both start zeroed.
//! - UI_ParseAnimationFile tests COM_Parse's token against NULL, which it
//!   never is: an animation.cfg that ends before its first frame number
//!   loops for ever on the empty token, printing "unknown token". Kept.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const UI_TIMER_GESTURE: c_int = 2300;
const UI_TIMER_JUMP: c_int = 1000;
const UI_TIMER_LAND: c_int = 130;
const UI_TIMER_WEAPON_SWITCH: c_int = 300;
const UI_TIMER_ATTACK: c_int = 500;
const UI_TIMER_MUZZLE_FLASH: c_int = 20;
const UI_TIMER_WEAPON_DELAY: c_int = 250;

const JUMP_HEIGHT: c_int = 56;

const SWINGSPEED: f32 = 0.3;

const SPIN_SPEED: f32 = 0.9;
const COAST_TIME: c_int = 1000;

/// `MAKERGB(v, r, g, b)`
#[inline(always)]
unsafe fn MAKERGB(v: &mut vec3_t, r: f32, g: f32, b: f32) {
    v[0] = r;
    v[1] = g;
    v[2] = b;
}

/*
===============
UI_PlayerInfo_SetWeapon
===============
*/
unsafe fn UI_PlayerInfo_SetWeapon(pi: *mut playerInfo_t, mut weaponNum: weapon_t) {
    let pi = &mut *pi;
    let mut item: *mut gitem_t;
    let mut path: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];

    pi.currentWeapon = weaponNum;
    loop {
        // tryagain:
        pi.realWeapon = weaponNum;
        pi.weaponModel = 0;
        pi.barrelModel = 0;
        pi.flashModel = 0;

        if weaponNum == WP_NONE {
            return;
        }

        item = addr_of_mut!(bg_itemlist).cast::<gitem_t>().add(1);
        while !(*item).classname.is_null() {
            if (*item).giType != IT_WEAPON {
                item = item.add(1);
                continue;
            }
            if (*item).giTag == weaponNum {
                break;
            }
            item = item.add(1);
        }

        if !(*item).classname.is_null() {
            pi.weaponModel = trap_R_RegisterModel(cstr_ptr((*item).world_model[0]));
        }

        if pi.weaponModel == 0 {
            if weaponNum == WP_MACHINEGUN {
                weaponNum = WP_NONE;
                continue;
            }
            weaponNum = WP_MACHINEGUN;
            continue;
        }
        break;
    }

    if weaponNum == WP_MACHINEGUN || weaponNum == WP_GAUNTLET || weaponNum == WP_BFG {
        strcpy(path.as_mut_ptr(), (*item).world_model[0]);
        COM_StripExtension(path.as_ptr(), path.as_mut_ptr());
        strcat(path.as_mut_ptr(), c!("_barrel.md3"));
        pi.barrelModel = trap_R_RegisterModel(cstr(&path));
    }

    strcpy(path.as_mut_ptr(), (*item).world_model[0]);
    COM_StripExtension(path.as_ptr(), path.as_mut_ptr());
    strcat(path.as_mut_ptr(), c!("_flash.md3"));
    pi.flashModel = trap_R_RegisterModel(cstr(&path));

    let c = &mut pi.flashDlightColor;
    match weaponNum {
        WP_GAUNTLET => MAKERGB(c, 0.6, 0.6, 1.0),
        WP_MACHINEGUN => MAKERGB(c, 1.0, 1.0, 0.0),
        WP_SHOTGUN => MAKERGB(c, 1.0, 1.0, 0.0),
        WP_GRENADE_LAUNCHER => MAKERGB(c, 1.0, 0.7, 0.5),
        WP_ROCKET_LAUNCHER => MAKERGB(c, 1.0, 0.75, 0.0),
        WP_LIGHTNING => MAKERGB(c, 0.6, 0.6, 1.0),
        WP_RAILGUN => MAKERGB(c, 1.0, 0.5, 0.0),
        WP_PLASMAGUN => MAKERGB(c, 0.6, 0.6, 1.0),
        WP_BFG => MAKERGB(c, 1.0, 0.7, 1.0),
        WP_GRAPPLING_HOOK => MAKERGB(c, 0.6, 0.6, 1.0),
        _ => MAKERGB(c, 1.0, 1.0, 1.0),
    }
}

/*
===============
UI_ForceLegsAnim
===============
*/
unsafe fn UI_ForceLegsAnim(pi: *mut playerInfo_t, anim: c_int) {
    let pi = &mut *pi;
    pi.legsAnim = ((pi.legsAnim & ANIM_TOGGLEBIT) ^ ANIM_TOGGLEBIT) | anim;

    if anim == LEGS_JUMP {
        pi.legsAnimationTimer = UI_TIMER_JUMP;
    }
}

/*
===============
UI_SetLegsAnim
===============
*/
unsafe fn UI_SetLegsAnim(pi: *mut playerInfo_t, mut anim: c_int) {
    if (*pi).pendingLegsAnim != 0 {
        anim = (*pi).pendingLegsAnim;
        (*pi).pendingLegsAnim = 0;
    }
    UI_ForceLegsAnim(pi, anim);
}

/*
===============
UI_ForceTorsoAnim
===============
*/
unsafe fn UI_ForceTorsoAnim(pi: *mut playerInfo_t, anim: c_int) {
    let pi = &mut *pi;
    pi.torsoAnim = ((pi.torsoAnim & ANIM_TOGGLEBIT) ^ ANIM_TOGGLEBIT) | anim;

    if anim == TORSO_GESTURE {
        pi.torsoAnimationTimer = UI_TIMER_GESTURE;
    }

    if anim == TORSO_ATTACK || anim == TORSO_ATTACK2 {
        pi.torsoAnimationTimer = UI_TIMER_ATTACK;
    }
}

/*
===============
UI_SetTorsoAnim
===============
*/
unsafe fn UI_SetTorsoAnim(pi: *mut playerInfo_t, mut anim: c_int) {
    if (*pi).pendingTorsoAnim != 0 {
        anim = (*pi).pendingTorsoAnim;
        (*pi).pendingTorsoAnim = 0;
    }

    UI_ForceTorsoAnim(pi, anim);
}

/*
===============
UI_TorsoSequencing
===============
*/
unsafe fn UI_TorsoSequencing(pi: *mut playerInfo_t) {
    let currentAnim = (*pi).torsoAnim & !ANIM_TOGGLEBIT;

    if (*pi).weapon != (*pi).currentWeapon {
        if currentAnim != TORSO_DROP {
            (*pi).torsoAnimationTimer = UI_TIMER_WEAPON_SWITCH;
            UI_ForceTorsoAnim(pi, TORSO_DROP);
        }
    }

    if (*pi).torsoAnimationTimer > 0 {
        return;
    }

    if currentAnim == TORSO_GESTURE {
        UI_SetTorsoAnim(pi, TORSO_STAND);
        return;
    }

    if currentAnim == TORSO_ATTACK || currentAnim == TORSO_ATTACK2 {
        UI_SetTorsoAnim(pi, TORSO_STAND);
        return;
    }

    if currentAnim == TORSO_DROP {
        UI_PlayerInfo_SetWeapon(pi, (*pi).weapon);
        (*pi).torsoAnimationTimer = UI_TIMER_WEAPON_SWITCH;
        UI_ForceTorsoAnim(pi, TORSO_RAISE);
        return;
    }

    if currentAnim == TORSO_RAISE {
        UI_SetTorsoAnim(pi, TORSO_STAND);
        return;
    }
}

/*
===============
UI_LegsSequencing
===============
*/
unsafe fn UI_LegsSequencing(pi: *mut playerInfo_t) {
    let currentAnim = (*pi).legsAnim & !ANIM_TOGGLEBIT;

    if (*pi).legsAnimationTimer > 0 {
        if currentAnim == LEGS_JUMP {
            ui().jumpHeight = (JUMP_HEIGHT as f64
                * (M_PI * UI_TIMER_JUMP.wrapping_sub((*pi).legsAnimationTimer) as f64 / UI_TIMER_JUMP as f64).sin())
                as f32;
        }
        return;
    }

    if currentAnim == LEGS_JUMP {
        UI_ForceLegsAnim(pi, LEGS_LAND);
        (*pi).legsAnimationTimer = UI_TIMER_LAND;
        ui().jumpHeight = 0.0;
        return;
    }

    if currentAnim == LEGS_LAND {
        UI_SetLegsAnim(pi, LEGS_IDLE);
        return;
    }
}

/*
======================
UI_PositionEntityOnTag
======================
*/
unsafe fn UI_PositionEntityOnTag(
    entity: *mut refEntity_t,
    parent: *const refEntity_t,
    parentModel: clipHandle_t,
    tagName: *const c_char,
) {
    let mut lerped: orientation_t = std::mem::zeroed();

    // lerp the tag
    trap_CM_LerpTag(
        &mut lerped,
        parentModel,
        (*parent).oldframe,
        (*parent).frame,
        (1.0 - (*parent).backlerp as f64) as f32,
        cstr_ptr(tagName),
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

    // cast away const because of compiler problems
    MatrixMultiply(lerped.axis.as_ptr(), (*parent).axis.as_ptr(), (*entity).axis.as_mut_ptr());
    (*entity).backlerp = (*parent).backlerp;
}

/*
======================
UI_PositionRotatedEntityOnTag
======================
*/
unsafe fn UI_PositionRotatedEntityOnTag(
    entity: *mut refEntity_t,
    parent: *const refEntity_t,
    parentModel: clipHandle_t,
    tagName: *const c_char,
) {
    let mut lerped: orientation_t = std::mem::zeroed();
    let mut tempAxis: [vec3_t; 3] = [[0.0; 3]; 3];

    // lerp the tag
    trap_CM_LerpTag(
        &mut lerped,
        parentModel,
        (*parent).oldframe,
        (*parent).frame,
        (1.0 - (*parent).backlerp as f64) as f32,
        cstr_ptr(tagName),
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

    // cast away const because of compiler problems
    MatrixMultiply((*entity).axis.as_ptr(), (*parent).axis.as_ptr(), tempAxis.as_mut_ptr());
    MatrixMultiply(lerped.axis.as_ptr(), tempAxis.as_ptr(), (*entity).axis.as_mut_ptr());
}

/*
===============
UI_SetLerpFrameAnimation
===============
*/
unsafe fn UI_SetLerpFrameAnimation(ci: *mut playerInfo_t, lf: *mut lerpFrame_t, mut newAnimation: c_int) {
    (*lf).animationNumber = newAnimation;
    newAnimation &= !ANIM_TOGGLEBIT;

    if newAnimation < 0 || newAnimation >= MAX_ANIMATIONS {
        trap_Error(cstr_ptr(va!(c!("Bad animation number: %i"), newAnimation)));
    }

    let anim = addr_of_mut!((*ci).animations[newAnimation as usize]);

    (*lf).animation = Idx::some(newAnimation as usize);
    (*lf).animationTime = (*lf).frameTime.wrapping_add((*anim).initialLerp);
}

/*
===============
UI_RunLerpFrame
===============
*/
unsafe fn UI_RunLerpFrame(ci: *mut playerInfo_t, lf: *mut lerpFrame_t, newAnimation: c_int) {
    let lf = &mut *lf;

    // see if the animation sequence is switching
    if newAnimation != lf.animationNumber || lf.animation.is_none() {
        UI_SetLerpFrameAnimation(ci, lf, newAnimation);
    }

    // if we have passed the current frame, move it to
    // oldFrame and calculate a new frame
    if ui().dp_realtime >= lf.frameTime {
        lf.oldFrame = lf.frame;
        lf.oldFrameTime = lf.frameTime;

        // get the next frame based on the animation
        let anim = &(*ci).animations[lf.animation.get().unwrap()];
        if ui().dp_realtime < lf.animationTime {
            lf.frameTime = lf.animationTime; // initial lerp
        } else {
            lf.frameTime = lf.oldFrameTime.wrapping_add(anim.frameLerp);
        }
        let mut f = c_div(lf.frameTime.wrapping_sub(lf.animationTime), anim.frameLerp);
        if f >= anim.numFrames {
            f = f.wrapping_sub(anim.numFrames);
            if anim.loopFrames != 0 {
                f = c_rem(f, anim.loopFrames);
                f = f.wrapping_add(anim.numFrames.wrapping_sub(anim.loopFrames));
            } else {
                f = anim.numFrames.wrapping_sub(1);
                // the animation is stuck at the end, so it
                // can immediately transition to another sequence
                lf.frameTime = ui().dp_realtime;
            }
        }
        lf.frame = anim.firstFrame.wrapping_add(f);
        if ui().dp_realtime > lf.frameTime {
            lf.frameTime = ui().dp_realtime;
        }
    }

    if lf.frameTime > ui().dp_realtime.wrapping_add(200) {
        lf.frameTime = ui().dp_realtime;
    }

    if lf.oldFrameTime > ui().dp_realtime {
        lf.oldFrameTime = ui().dp_realtime;
    }
    // calculate current lerp value
    if lf.frameTime == lf.oldFrameTime {
        lf.backlerp = 0.0;
    } else {
        lf.backlerp = (1.0
            - (ui().dp_realtime.wrapping_sub(lf.oldFrameTime) as f32
                / lf.frameTime.wrapping_sub(lf.oldFrameTime) as f32) as f64) as f32;
    }
}

/*
===============
UI_PlayerAnimation
===============
*/
unsafe fn UI_PlayerAnimation(
    pi: *mut playerInfo_t,
    legsOld: *mut c_int,
    legs: *mut c_int,
    legsBackLerp: *mut f32,
    torsoOld: *mut c_int,
    torso: *mut c_int,
    torsoBackLerp: *mut f32,
) {
    // legs animation
    (*pi).legsAnimationTimer = (*pi).legsAnimationTimer.wrapping_sub(ui().uiInfo.uiDC.frameTime);
    if (*pi).legsAnimationTimer < 0 {
        (*pi).legsAnimationTimer = 0;
    }

    UI_LegsSequencing(pi);

    if (*pi).legs.yawing != 0 && ((*pi).legsAnim & !ANIM_TOGGLEBIT) == LEGS_IDLE {
        UI_RunLerpFrame(pi, addr_of_mut!((*pi).legs), LEGS_TURN);
    } else {
        UI_RunLerpFrame(pi, addr_of_mut!((*pi).legs), (*pi).legsAnim);
    }
    *legsOld = (*pi).legs.oldFrame;
    *legs = (*pi).legs.frame;
    *legsBackLerp = (*pi).legs.backlerp;

    // torso animation
    (*pi).torsoAnimationTimer = (*pi).torsoAnimationTimer.wrapping_sub(ui().uiInfo.uiDC.frameTime);
    if (*pi).torsoAnimationTimer < 0 {
        (*pi).torsoAnimationTimer = 0;
    }

    UI_TorsoSequencing(pi);

    UI_RunLerpFrame(pi, addr_of_mut!((*pi).torso), (*pi).torsoAnim);
    *torsoOld = (*pi).torso.oldFrame;
    *torso = (*pi).torso.frame;
    *torsoBackLerp = (*pi).torso.backlerp;
}

/*
==================
UI_SwingAngles
==================
*/
unsafe fn UI_SwingAngles(
    destination: f32,
    swingTolerance: f32,
    clampTolerance: f32,
    speed: f32,
    angle: *mut f32,
    swinging: *mut qboolean,
) {
    let mut swing: f32;
    let mut move_: f32;
    let scale: f32;

    if *swinging == 0 {
        // see if a swing should be started
        swing = AngleSubtract(*angle, destination);
        if swing > swingTolerance || swing < -swingTolerance {
            *swinging = qtrue;
        }
    }

    if *swinging == 0 {
        return;
    }

    // modify the speed depending on the delta
    // so it doesn't seem so linear
    swing = AngleSubtract(destination, *angle);
    let s = (swing as f64).abs() as f32;
    if (s as f64) < swingTolerance as f64 * 0.5 {
        scale = 0.5;
    } else if s < swingTolerance {
        scale = 1.0;
    } else {
        scale = 2.0;
    }

    // swing towards the destination angle
    if swing >= 0.0 {
        move_ = ui().uiInfo.uiDC.frameTime as f32 * scale * speed;
        if move_ >= swing {
            move_ = swing;
            *swinging = qfalse;
        }
        *angle = AngleMod(*angle + move_);
    } else if swing < 0.0 {
        move_ = ui().uiInfo.uiDC.frameTime as f32 * scale * -speed;
        if move_ <= swing {
            move_ = swing;
            *swinging = qfalse;
        }
        *angle = AngleMod(*angle + move_);
    }

    // clamp to no more than tolerance
    swing = AngleSubtract(destination, *angle);
    if swing > clampTolerance {
        *angle = AngleMod(destination - (clampTolerance - 1.0));
    } else if swing < -clampTolerance {
        *angle = AngleMod(destination + (clampTolerance - 1.0));
    }
}

/*
======================
UI_MovedirAdjustment
======================
*/
unsafe fn UI_MovedirAdjustment(pi: *mut playerInfo_t) -> f32 {
    let mut relativeAngles: vec3_t = [0.0; 3];
    let mut moveVector: vec3_t = [0.0; 3];

    VectorSubtract((*pi).viewAngles.as_ptr(), (*pi).moveAngles.as_ptr(), relativeAngles.as_mut_ptr());
    AngleVectors(relativeAngles.as_ptr(), moveVector.as_mut_ptr(), null_mut(), null_mut());
    if (Q_fabs(moveVector[0]) as f64) < 0.01 {
        moveVector[0] = 0.0;
    }
    if (Q_fabs(moveVector[1]) as f64) < 0.01 {
        moveVector[1] = 0.0;
    }

    if moveVector[1] == 0.0 && moveVector[0] > 0.0 {
        return 0.0;
    }
    if moveVector[1] < 0.0 && moveVector[0] > 0.0 {
        return 22.0;
    }
    if moveVector[1] < 0.0 && moveVector[0] == 0.0 {
        return 45.0;
    }
    if moveVector[1] < 0.0 && moveVector[0] < 0.0 {
        return -22.0;
    }
    if moveVector[1] == 0.0 && moveVector[0] < 0.0 {
        return 0.0;
    }
    if moveVector[1] > 0.0 && moveVector[0] < 0.0 {
        return 22.0;
    }
    if moveVector[1] > 0.0 && moveVector[0] == 0.0 {
        return -45.0;
    }

    -22.0
}

/*
===============
UI_PlayerAngles
===============
*/
unsafe fn UI_PlayerAngles(pi: *mut playerInfo_t, legs: *mut vec3_t, torso: *mut vec3_t, head: *mut vec3_t) {
    let pi = &mut *pi;
    let mut legsAngles: vec3_t = [0.0; 3];
    let mut torsoAngles: vec3_t = [0.0; 3];
    let mut headAngles: vec3_t = [0.0; 3];

    VectorCopy(pi.viewAngles.as_ptr(), headAngles.as_mut_ptr());
    headAngles[YAW] = AngleMod(headAngles[YAW]);
    VectorClear(legsAngles.as_mut_ptr());
    VectorClear(torsoAngles.as_mut_ptr());

    // --------- yaw -------------

    // allow yaw to drift a bit
    if (pi.legsAnim & !ANIM_TOGGLEBIT) != LEGS_IDLE || (pi.torsoAnim & !ANIM_TOGGLEBIT) != TORSO_STAND {
        // if not standing still, always point all in the same direction
        pi.torso.yawing = qtrue; // always center
        pi.torso.pitching = qtrue; // always center
        pi.legs.yawing = qtrue; // always center
    }

    // adjust legs for movement dir
    let adjust = UI_MovedirAdjustment(pi);
    legsAngles[YAW] = headAngles[YAW] + adjust;
    torsoAngles[YAW] = (headAngles[YAW] as f64 + 0.25 * adjust as f64) as f32;

    // torso
    UI_SwingAngles(torsoAngles[YAW], 25.0, 90.0, SWINGSPEED, &mut pi.torso.yawAngle, &mut pi.torso.yawing);
    UI_SwingAngles(legsAngles[YAW], 40.0, 90.0, SWINGSPEED, &mut pi.legs.yawAngle, &mut pi.legs.yawing);

    torsoAngles[YAW] = pi.torso.yawAngle;
    legsAngles[YAW] = pi.legs.yawAngle;

    // --------- pitch -------------

    // only show a fraction of the pitch angle in the torso
    let dest: f32 = if headAngles[PITCH] > 180.0 {
        ((-360.0 + headAngles[PITCH]) as f64 * 0.75) as f32
    } else {
        (headAngles[PITCH] as f64 * 0.75) as f32
    };
    UI_SwingAngles(dest, 15.0, 30.0, 0.1, &mut pi.torso.pitchAngle, &mut pi.torso.pitching);
    torsoAngles[PITCH] = pi.torso.pitchAngle;

    // pull the angles back out of the hierarchial chain
    AnglesSubtract(headAngles.as_ptr(), torsoAngles.as_ptr(), headAngles.as_mut_ptr());
    AnglesSubtract(torsoAngles.as_ptr(), legsAngles.as_ptr(), torsoAngles.as_mut_ptr());
    AnglesToAxis(legsAngles.as_ptr(), legs);
    AnglesToAxis(torsoAngles.as_ptr(), torso);
    AnglesToAxis(headAngles.as_ptr(), head);
}

/*
===============
UI_PlayerFloatSprite
===============
*/
unsafe fn UI_PlayerFloatSprite(_pi: *mut playerInfo_t, origin: *const vec_t, shader: qhandle_t) {
    let mut ent: refEntity_t = std::mem::zeroed();

    VectorCopy(origin, ent.origin.as_mut_ptr());
    ent.origin[2] += 48.0;
    ent.reType = RT_SPRITE;
    ent.customShader = shader;
    ent.radius = 10.0;
    ent.renderfx = 0;
    trap_R_AddRefEntityToScene(&ent);
}

/*
======================
UI_MachinegunSpinAngle
======================
*/
pub unsafe extern "C-unwind" fn UI_MachinegunSpinAngle(pi: *mut playerInfo_t) -> f32 {
    let pi = &mut *pi;
    let angle: f32;

    let mut delta = ui().dp_realtime.wrapping_sub(pi.barrelTime);
    if pi.barrelSpinning != 0 {
        angle = pi.barrelAngle + delta as f32 * SPIN_SPEED;
    } else {
        if delta > COAST_TIME {
            delta = COAST_TIME;
        }

        let speed = (0.5 * (SPIN_SPEED + (COAST_TIME.wrapping_sub(delta)) as f32 / COAST_TIME as f32) as f64) as f32;
        angle = pi.barrelAngle + delta as f32 * speed;
    }

    let mut torsoAnim = pi.torsoAnim & !ANIM_TOGGLEBIT;
    if torsoAnim == TORSO_ATTACK2 {
        torsoAnim = TORSO_ATTACK;
    }
    if pi.barrelSpinning == (torsoAnim != TORSO_ATTACK) as qboolean {
        pi.barrelTime = ui().dp_realtime;
        pi.barrelAngle = AngleMod(angle);
        pi.barrelSpinning = (torsoAnim == TORSO_ATTACK) as qboolean;
    }

    angle
}

/*
===============
UI_DrawPlayer
===============
*/
pub unsafe extern "C-unwind" fn UI_DrawPlayer(
    mut x: f32,
    mut y: f32,
    mut w: f32,
    mut h: f32,
    pi: *mut playerInfo_t,
    time: c_int,
) {
    let mins: vec3_t = [-16.0, -16.0, -24.0];
    let maxs: vec3_t = [16.0, 16.0, 32.0];
    let mut origin: vec3_t = [0.0; 3];

    if (*pi).legsModel == 0 || (*pi).torsoModel == 0 || (*pi).headModel == 0 || (*pi).animations[0].numFrames == 0 {
        return;
    }

    // this allows the ui to cache the player model on the main menu
    if w == 0.0 || h == 0.0 {
        return;
    }

    ui().dp_realtime = time;

    if (*pi).pendingWeapon != -1 && ui().dp_realtime > (*pi).weaponTimer {
        (*pi).weapon = (*pi).pendingWeapon;
        (*pi).lastWeapon = (*pi).pendingWeapon;
        (*pi).pendingWeapon = -1;
        (*pi).weaponTimer = 0;
        if (*pi).currentWeapon != (*pi).weapon {
            trap_S_StartLocalSound(ui().weaponChangeSound, CHAN_LOCAL as c_int);
        }
    }

    UI_AdjustFrom640(&mut x, &mut y, &mut w, &mut h);

    y -= ui().jumpHeight;

    let mut refdef: refdef_t = std::mem::zeroed();
    let mut legs: refEntity_t = std::mem::zeroed();
    let mut torso: refEntity_t = std::mem::zeroed();
    let mut head: refEntity_t = std::mem::zeroed();
    // gun and flash are uninitialised in the C where they are not set
    let mut gun: refEntity_t = std::mem::zeroed();
    let mut barrel: refEntity_t;
    let mut flash: refEntity_t = std::mem::zeroed();

    refdef.rdflags = RDF_NOWORLDMODEL;

    AxisClear(refdef.viewaxis.as_mut_ptr());

    refdef.x = c_ftoi(x);
    refdef.y = c_ftoi(y);
    refdef.width = c_ftoi(w);
    refdef.height = c_ftoi(h);

    refdef.fov_x = c_ftoi(refdef.width as f32 / 640.0f32 * 90.0f32) as f32;
    let xx = (refdef.width as f64 / ((refdef.fov_x / 360.0) as f64 * M_PI).tan()) as f32;
    refdef.fov_y = (refdef.height as f64).atan2(xx as f64) as f32;
    refdef.fov_y *= 360.0f32 / M_PI as f32;

    // calculate distance so the player nearly fills the box
    let len = (0.7 * (maxs[2] - mins[2]) as f64) as f32;
    origin[0] = (len as f64 / (DEG2RAD(refdef.fov_x as f64) * 0.5).tan()) as f32;
    origin[1] = (0.5 * (mins[1] + maxs[1]) as f64) as f32;
    origin[2] = (-0.5 * (mins[2] + maxs[2]) as f64) as f32;

    refdef.time = ui().dp_realtime;

    trap_R_ClearScene();

    // get the rotation information
    UI_PlayerAngles(pi, legs.axis.as_mut_ptr(), torso.axis.as_mut_ptr(), head.axis.as_mut_ptr());

    // get the animation state (after rotation, to allow feet shuffle)
    UI_PlayerAnimation(
        pi,
        &mut legs.oldframe,
        &mut legs.frame,
        &mut legs.backlerp,
        &mut torso.oldframe,
        &mut torso.frame,
        &mut torso.backlerp,
    );

    let renderfx = RF_LIGHTING_ORIGIN | RF_NOSHADOW;

    //
    // add the legs
    //
    legs.hModel = (*pi).legsModel;
    legs.customSkin = (*pi).legsSkin;

    VectorCopy(origin.as_ptr(), legs.origin.as_mut_ptr());

    VectorCopy(origin.as_ptr(), legs.lightingOrigin.as_mut_ptr());
    legs.renderfx = renderfx;
    VectorCopy(legs.origin.as_ptr(), legs.oldorigin.as_mut_ptr());

    trap_R_AddRefEntityToScene(&legs);

    if legs.hModel == 0 {
        return;
    }

    //
    // add the torso
    //
    torso.hModel = (*pi).torsoModel;
    if torso.hModel == 0 {
        return;
    }

    torso.customSkin = (*pi).torsoSkin;

    VectorCopy(origin.as_ptr(), torso.lightingOrigin.as_mut_ptr());

    UI_PositionRotatedEntityOnTag(&mut torso, &legs, (*pi).legsModel, c!("tag_torso"));

    torso.renderfx = renderfx;

    trap_R_AddRefEntityToScene(&torso);

    //
    // add the head
    //
    head.hModel = (*pi).headModel;
    if head.hModel == 0 {
        return;
    }
    head.customSkin = (*pi).headSkin;

    VectorCopy(origin.as_ptr(), head.lightingOrigin.as_mut_ptr());

    UI_PositionRotatedEntityOnTag(&mut head, &torso, (*pi).torsoModel, c!("tag_head"));

    head.renderfx = renderfx;

    trap_R_AddRefEntityToScene(&head);

    //
    // add the gun
    //
    if (*pi).currentWeapon != WP_NONE {
        gun = std::mem::zeroed();
        gun.hModel = (*pi).weaponModel;
        VectorCopy(origin.as_ptr(), gun.lightingOrigin.as_mut_ptr());
        UI_PositionEntityOnTag(&mut gun, &torso, (*pi).torsoModel, c!("tag_weapon"));
        gun.renderfx = renderfx;
        trap_R_AddRefEntityToScene(&gun);
    }

    //
    // add the spinning barrel
    //
    if (*pi).realWeapon == WP_MACHINEGUN || (*pi).realWeapon == WP_GAUNTLET || (*pi).realWeapon == WP_BFG {
        let mut angles: vec3_t = [0.0; 3];

        barrel = std::mem::zeroed();
        VectorCopy(origin.as_ptr(), barrel.lightingOrigin.as_mut_ptr());
        barrel.renderfx = renderfx;

        barrel.hModel = (*pi).barrelModel;
        angles[YAW] = 0.0;
        angles[PITCH] = 0.0;
        angles[ROLL] = UI_MachinegunSpinAngle(pi);
        if (*pi).realWeapon == WP_GAUNTLET || (*pi).realWeapon == WP_BFG {
            angles[PITCH] = angles[ROLL];
            angles[ROLL] = 0.0;
        }
        AnglesToAxis(angles.as_ptr(), barrel.axis.as_mut_ptr());

        UI_PositionRotatedEntityOnTag(&mut barrel, &gun, (*pi).weaponModel, c!("tag_barrel"));

        trap_R_AddRefEntityToScene(&barrel);
    }

    //
    // add muzzle flash
    //
    if ui().dp_realtime <= (*pi).muzzleFlashTime {
        if (*pi).flashModel != 0 {
            flash = std::mem::zeroed();
            flash.hModel = (*pi).flashModel;
            VectorCopy(origin.as_ptr(), flash.lightingOrigin.as_mut_ptr());
            UI_PositionEntityOnTag(&mut flash, &gun, (*pi).weaponModel, c!("tag_flash"));
            flash.renderfx = renderfx;
            trap_R_AddRefEntityToScene(&flash);
        }

        // make a dlight for the flash
        if (*pi).flashDlightColor[0] != 0.0 || (*pi).flashDlightColor[1] != 0.0 || (*pi).flashDlightColor[2] != 0.0 {
            trap_R_AddLightToScene(
                &flash.origin,
                (200 + (rand() & 31)) as f32,
                (*pi).flashDlightColor[0],
                (*pi).flashDlightColor[1],
                (*pi).flashDlightColor[2],
            );
        }
    }

    //
    // add the chat icon
    //
    if (*pi).chat != 0 {
        UI_PlayerFloatSprite(pi, origin.as_ptr(), trap_R_RegisterShaderNoMip(c"sprites/balloon3"));
    }

    //
    // add an accent light
    //
    origin[0] -= 100.0; // + = behind, - = in front
    origin[1] += 100.0; // + = left, - = right
    origin[2] += 100.0; // + = above, - = below
    trap_R_AddLightToScene(&origin, 500.0, 1.0, 1.0, 1.0);

    origin[0] -= 100.0;
    origin[1] -= 100.0;
    origin[2] -= 100.0;
    trap_R_AddLightToScene(&origin, 500.0, 1.0, 0.0, 0.0);

    trap_R_RenderScene(&refdef);
}

/*
==========================
UI_FileExists
==========================
*/
unsafe fn UI_FileExists(filename: *const c_char) -> qboolean {
    let len: c_int;

    len = trap_FS_FOpenFile(cstr_ptr(filename), None, FS_READ);
    if len > 0 {
        return qtrue;
    }
    qfalse
}

/*
==========================
UI_FindClientHeadFile
==========================
*/
unsafe fn UI_FindClientHeadFile(
    filename: *mut c_char,
    length: c_int,
    teamName: *const c_char,
    mut headModelName: *const c_char,
    headSkinName: *const c_char,
    base: *const c_char,
    ext: *const c_char,
) -> qboolean {
    let team: *const c_char;
    let mut headsFolder: *const c_char;
    let mut i: c_int;

    team = c!("default");

    if *headModelName == b'*' as c_char {
        headsFolder = c!("heads/");
        headModelName = headModelName.add(1);
    } else {
        headsFolder = c!("");
    }
    loop {
        i = 0;
        while i < 2 {
            if i == 0 && !teamName.is_null() && *teamName != 0 {
                com_sprintf!(
                    filename,
                    length,
                    c!("models/players/%s%s/%s/%s%s_%s.%s"),
                    headsFolder,
                    headModelName,
                    headSkinName,
                    teamName,
                    base,
                    team,
                    ext,
                );
            } else {
                com_sprintf!(
                    filename,
                    length,
                    c!("models/players/%s%s/%s/%s_%s.%s"),
                    headsFolder,
                    headModelName,
                    headSkinName,
                    base,
                    team,
                    ext,
                );
            }
            if UI_FileExists(filename) != 0 {
                return qtrue;
            }
            if i == 0 && !teamName.is_null() && *teamName != 0 {
                com_sprintf!(
                    filename,
                    length,
                    c!("models/players/%s%s/%s%s_%s.%s"),
                    headsFolder,
                    headModelName,
                    teamName,
                    base,
                    headSkinName,
                    ext,
                );
            } else {
                com_sprintf!(
                    filename,
                    length,
                    c!("models/players/%s%s/%s_%s.%s"),
                    headsFolder,
                    headModelName,
                    base,
                    headSkinName,
                    ext,
                );
            }
            if UI_FileExists(filename) != 0 {
                return qtrue;
            }
            if teamName.is_null() || *teamName == 0 {
                break;
            }
            i += 1;
        }
        // if tried the heads folder first
        if *headsFolder != 0 {
            break;
        }
        headsFolder = c!("heads/");
    }

    qfalse
}

/*
==========================
UI_RegisterClientSkin
==========================
*/
unsafe fn UI_RegisterClientSkin(
    pi: *mut playerInfo_t,
    modelName: *const c_char,
    skinName: *const c_char,
    headModelName: *const c_char,
    headSkinName: *const c_char,
    teamName: *const c_char,
) -> qboolean {
    let pi = &mut *pi;
    let mut filename: [c_char; (MAX_QPATH * 2) as usize] = [0; (MAX_QPATH * 2) as usize];
    let size = filename.len() as c_int;

    if !teamName.is_null() && *teamName != 0 {
        com_sprintf!(
            filename.as_mut_ptr(),
            size,
            c!("models/players/%s/%s/lower_%s.skin"),
            modelName,
            teamName,
            skinName
        );
    } else {
        com_sprintf!(filename.as_mut_ptr(), size, c!("models/players/%s/lower_%s.skin"), modelName, skinName);
    }
    pi.legsSkin = trap_R_RegisterSkin(cstr(&filename));
    if pi.legsSkin == 0 {
        if !teamName.is_null() && *teamName != 0 {
            com_sprintf!(
                filename.as_mut_ptr(),
                size,
                c!("models/players/characters/%s/%s/lower_%s.skin"),
                modelName,
                teamName,
                skinName,
            );
        } else {
            com_sprintf!(
                filename.as_mut_ptr(),
                size,
                c!("models/players/characters/%s/lower_%s.skin"),
                modelName,
                skinName
            );
        }
        pi.legsSkin = trap_R_RegisterSkin(cstr(&filename));
    }

    if !teamName.is_null() && *teamName != 0 {
        com_sprintf!(
            filename.as_mut_ptr(),
            size,
            c!("models/players/%s/%s/upper_%s.skin"),
            modelName,
            teamName,
            skinName
        );
    } else {
        com_sprintf!(filename.as_mut_ptr(), size, c!("models/players/%s/upper_%s.skin"), modelName, skinName);
    }
    pi.torsoSkin = trap_R_RegisterSkin(cstr(&filename));
    if pi.torsoSkin == 0 {
        if !teamName.is_null() && *teamName != 0 {
            com_sprintf!(
                filename.as_mut_ptr(),
                size,
                c!("models/players/characters/%s/%s/upper_%s.skin"),
                modelName,
                teamName,
                skinName,
            );
        } else {
            com_sprintf!(
                filename.as_mut_ptr(),
                size,
                c!("models/players/characters/%s/upper_%s.skin"),
                modelName,
                skinName
            );
        }
        pi.torsoSkin = trap_R_RegisterSkin(cstr(&filename));
    }

    if UI_FindClientHeadFile(filename.as_mut_ptr(), size, teamName, headModelName, headSkinName, c!("head"), c!("skin"))
        != 0
    {
        pi.headSkin = trap_R_RegisterSkin(cstr(&filename));
    }

    if pi.legsSkin == 0 || pi.torsoSkin == 0 || pi.headSkin == 0 {
        return qfalse;
    }

    qtrue
}

/*
======================
UI_ParseAnimationFile
======================
*/
unsafe fn UI_ParseAnimationFile(filename: *const c_char, animations: *mut animation_t) -> qboolean {
    let mut text_p: *mut c_char;
    let mut prev: *mut c_char;
    let mut token: *mut c_char;
    let mut fps: f32;
    let mut skip: c_int;
    let mut text: [c_char; 20000] = [0; 20000];
    let mut f: fileHandle_t = 0;

    std::ptr::write_bytes(animations, 0, MAX_ANIMATIONS as usize);

    // load the file
    let len = trap_FS_FOpenFile(cstr_ptr(filename), Some(&mut f), FS_READ);
    if len <= 0 {
        return qfalse;
    }
    if len as usize >= text.len() - 1 {
        com_printf!(c!("File %s too long\n"), filename);
        return qfalse;
    }
    trap_FS_Read(cbytes_mut(&mut text[..len as usize]), f);
    text[len as usize] = 0;
    trap_FS_FCloseFile(f);

    COM_Compress(text.as_mut_ptr());

    // parse the text
    text_p = text.as_mut_ptr();
    skip = 0; // quite the compiler warning

    // read optional parameters
    loop {
        prev = text_p; // so we can unget
        token = COM_Parse(&mut text_p);
        if token.is_null() {
            break;
        }
        if Q_stricmp(token, c!("footsteps")) == 0 {
            token = COM_Parse(&mut text_p);
            if token.is_null() {
                break;
            }
            continue;
        } else if Q_stricmp(token, c!("headoffset")) == 0 {
            for _ in 0..3 {
                token = COM_Parse(&mut text_p);
                if token.is_null() {
                    break;
                }
            }
            continue;
        } else if Q_stricmp(token, c!("sex")) == 0 {
            token = COM_Parse(&mut text_p);
            if token.is_null() {
                break;
            }
            continue;
        }

        // if it is a number, start parsing animations
        if *token >= b'0' as c_char && *token <= b'9' as c_char {
            text_p = prev; // unget the token
            break;
        }

        com_printf!(c!("unknown token '%s' is %s\n"), token, filename);
    }

    // read information for each frame
    let mut i: c_int = 0;
    while i < MAX_ANIMATIONS {
        let a = &mut *animations.offset(i as isize);

        token = COM_Parse(&mut text_p);
        if token.is_null() {
            break;
        }
        a.firstFrame = atoi(token);
        // leg only frames are adjusted to not count the upper body only frames
        if i == LEGS_WALKCR {
            skip = (*animations.offset(LEGS_WALKCR as isize))
                .firstFrame
                .wrapping_sub((*animations.offset(TORSO_GESTURE as isize)).firstFrame);
        }
        if i >= LEGS_WALKCR {
            a.firstFrame = a.firstFrame.wrapping_sub(skip);
        }

        token = COM_Parse(&mut text_p);
        if token.is_null() {
            break;
        }
        a.numFrames = atoi(token);

        token = COM_Parse(&mut text_p);
        if token.is_null() {
            break;
        }
        a.loopFrames = atoi(token);

        token = COM_Parse(&mut text_p);
        if token.is_null() {
            break;
        }
        fps = atof(token) as f32;
        if fps == 0.0 {
            fps = 1.0;
        }
        a.frameLerp = c_ftoi(1000.0 / fps);
        a.initialLerp = c_ftoi(1000.0 / fps);
        i += 1;
    }

    if i != MAX_ANIMATIONS {
        com_printf!(c!("Error parsing animation file: %s"), filename);
        return qfalse;
    }

    qtrue
}

/*
==========================
UI_RegisterClientModelname
==========================
*/
pub unsafe extern "C-unwind" fn UI_RegisterClientModelname(
    pi: *mut playerInfo_t,
    modelSkinName: *const c_char,
    headModelSkinName: *const c_char,
    teamName: *const c_char,
) -> qboolean {
    let mut modelName: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut skinName: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut headModelName: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut headSkinName: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut filename: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut slash: *mut c_char;
    let size = MAX_QPATH as c_int;

    (*pi).torsoModel = 0;
    (*pi).headModel = 0;

    if *modelSkinName == 0 {
        return qfalse;
    }

    Q_strncpyz(modelName.as_mut_ptr(), modelSkinName, size);

    slash = strchr(modelName.as_ptr(), b'/' as c_int);
    if slash.is_null() {
        // modelName did not include a skin name
        Q_strncpyz(skinName.as_mut_ptr(), c!("default"), size);
    } else {
        Q_strncpyz(skinName.as_mut_ptr(), slash.add(1), size);
        *slash = 0;
    }

    Q_strncpyz(headModelName.as_mut_ptr(), headModelSkinName, size);
    slash = strchr(headModelName.as_ptr(), b'/' as c_int);
    if slash.is_null() {
        // modelName did not include a skin name
        Q_strncpyz(headSkinName.as_mut_ptr(), c!("default"), size);
    } else {
        Q_strncpyz(headSkinName.as_mut_ptr(), slash.add(1), size);
        *slash = 0;
    }

    // load cmodels before models so filecache works

    com_sprintf!(filename.as_mut_ptr(), size, c!("models/players/%s/lower.md3"), modelName.as_ptr());
    (*pi).legsModel = trap_R_RegisterModel(cstr(&filename));
    if (*pi).legsModel == 0 {
        com_sprintf!(filename.as_mut_ptr(), size, c!("models/players/characters/%s/lower.md3"), modelName.as_ptr());
        (*pi).legsModel = trap_R_RegisterModel(cstr(&filename));
        if (*pi).legsModel == 0 {
            com_printf!(c!("Failed to load model file %s\n"), filename.as_ptr());
            return qfalse;
        }
    }

    com_sprintf!(filename.as_mut_ptr(), size, c!("models/players/%s/upper.md3"), modelName.as_ptr());
    (*pi).torsoModel = trap_R_RegisterModel(cstr(&filename));
    if (*pi).torsoModel == 0 {
        com_sprintf!(filename.as_mut_ptr(), size, c!("models/players/characters/%s/upper.md3"), modelName.as_ptr());
        (*pi).torsoModel = trap_R_RegisterModel(cstr(&filename));
        if (*pi).torsoModel == 0 {
            com_printf!(c!("Failed to load model file %s\n"), filename.as_ptr());
            return qfalse;
        }
    }

    if headModelName[0] == b'*' as c_char {
        com_sprintf!(
            filename.as_mut_ptr(),
            size,
            c!("models/players/heads/%s/%s.md3"),
            headModelName.as_ptr().add(1),
            headModelName.as_ptr().add(1),
        );
    } else {
        com_sprintf!(filename.as_mut_ptr(), size, c!("models/players/%s/head.md3"), headModelName.as_ptr());
    }
    (*pi).headModel = trap_R_RegisterModel(cstr(&filename));
    if (*pi).headModel == 0 && headModelName[0] != b'*' as c_char {
        com_sprintf!(
            filename.as_mut_ptr(),
            size,
            c!("models/players/heads/%s/%s.md3"),
            headModelName.as_ptr(),
            headModelName.as_ptr(),
        );
        (*pi).headModel = trap_R_RegisterModel(cstr(&filename));
    }

    if (*pi).headModel == 0 {
        com_printf!(c!("Failed to load model file %s\n"), filename.as_ptr());
        return qfalse;
    }

    // if any skins failed to load, fall back to default
    if UI_RegisterClientSkin(
        pi,
        modelName.as_ptr(),
        skinName.as_ptr(),
        headModelName.as_ptr(),
        headSkinName.as_ptr(),
        teamName,
    ) == 0
    {
        if UI_RegisterClientSkin(pi, modelName.as_ptr(), c!("default"), headModelName.as_ptr(), c!("default"), teamName)
            == 0
        {
            com_printf!(c!("Failed to load skin file: %s : %s\n"), modelName.as_ptr(), skinName.as_ptr());
            return qfalse;
        }
    }

    // load the animations
    com_sprintf!(filename.as_mut_ptr(), size, c!("models/players/%s/animation.cfg"), modelName.as_ptr());
    if UI_ParseAnimationFile(filename.as_ptr(), (*pi).animations.as_mut_ptr()) == 0 {
        com_sprintf!(filename.as_mut_ptr(), size, c!("models/players/characters/%s/animation.cfg"), modelName.as_ptr());
        if UI_ParseAnimationFile(filename.as_ptr(), (*pi).animations.as_mut_ptr()) == 0 {
            com_printf!(c!("Failed to load animation file %s\n"), filename.as_ptr());
            return qfalse;
        }
    }

    qtrue
}

/*
===============
UI_PlayerInfo_SetModel
===============
*/
pub unsafe extern "C-unwind" fn UI_PlayerInfo_SetModel(
    pi: *mut playerInfo_t,
    model: *const c_char,
    headmodel: *const c_char,
    teamName: *mut c_char,
) {
    std::ptr::write_bytes(pi, 0, 1);
    UI_RegisterClientModelname(pi, model, headmodel, teamName);
    (*pi).weapon = WP_MACHINEGUN;
    (*pi).currentWeapon = (*pi).weapon;
    (*pi).lastWeapon = (*pi).weapon;
    (*pi).pendingWeapon = -1;
    (*pi).weaponTimer = 0;
    (*pi).chat = qfalse;
    (*pi).newModel = qtrue;
    UI_PlayerInfo_SetWeapon(pi, (*pi).weapon);
}

/*
===============
UI_PlayerInfo_SetInfo
===============
*/
pub unsafe extern "C-unwind" fn UI_PlayerInfo_SetInfo(
    pi: *mut playerInfo_t,
    mut legsAnim: c_int,
    mut torsoAnim: c_int,
    viewAngles: *mut vec_t,
    moveAngles: *mut vec_t,
    weaponNumber: weapon_t,
    chat: qboolean,
) {
    (*pi).chat = chat;

    // view angles
    VectorCopy(viewAngles, (*pi).viewAngles.as_mut_ptr());

    // move angles
    VectorCopy(moveAngles, (*pi).moveAngles.as_mut_ptr());

    if (*pi).newModel != 0 {
        (*pi).newModel = qfalse;

        ui().jumpHeight = 0.0;
        (*pi).pendingLegsAnim = 0;
        UI_ForceLegsAnim(pi, legsAnim);
        (*pi).legs.yawAngle = *viewAngles.add(YAW);
        (*pi).legs.yawing = qfalse;

        (*pi).pendingTorsoAnim = 0;
        UI_ForceTorsoAnim(pi, torsoAnim);
        (*pi).torso.yawAngle = *viewAngles.add(YAW);
        (*pi).torso.yawing = qfalse;

        if weaponNumber != -1 {
            (*pi).weapon = weaponNumber;
            (*pi).currentWeapon = weaponNumber;
            (*pi).lastWeapon = weaponNumber;
            (*pi).pendingWeapon = -1;
            (*pi).weaponTimer = 0;
            UI_PlayerInfo_SetWeapon(pi, (*pi).weapon);
        }

        return;
    }

    // weapon
    if weaponNumber == -1 {
        (*pi).pendingWeapon = -1;
        (*pi).weaponTimer = 0;
    } else if weaponNumber != WP_NONE {
        (*pi).pendingWeapon = weaponNumber;
        (*pi).weaponTimer = ui().dp_realtime.wrapping_add(UI_TIMER_WEAPON_DELAY);
    }
    let weaponNum = (*pi).lastWeapon;
    (*pi).weapon = weaponNum;

    if torsoAnim == BOTH_DEATH1 || legsAnim == BOTH_DEATH1 {
        legsAnim = BOTH_DEATH1;
        torsoAnim = legsAnim;
        (*pi).currentWeapon = WP_NONE;
        (*pi).weapon = (*pi).currentWeapon;
        UI_PlayerInfo_SetWeapon(pi, (*pi).weapon);

        ui().jumpHeight = 0.0;
        (*pi).pendingLegsAnim = 0;
        UI_ForceLegsAnim(pi, legsAnim);

        (*pi).pendingTorsoAnim = 0;
        UI_ForceTorsoAnim(pi, torsoAnim);

        return;
    }

    // leg animation
    let mut currentAnim = (*pi).legsAnim & !ANIM_TOGGLEBIT;
    if legsAnim != LEGS_JUMP && (currentAnim == LEGS_JUMP || currentAnim == LEGS_LAND) {
        (*pi).pendingLegsAnim = legsAnim;
    } else if legsAnim != currentAnim {
        ui().jumpHeight = 0.0;
        (*pi).pendingLegsAnim = 0;
        UI_ForceLegsAnim(pi, legsAnim);
    }

    // torso animation
    if torsoAnim == TORSO_STAND || torsoAnim == TORSO_STAND2 {
        if weaponNum == WP_NONE || weaponNum == WP_GAUNTLET {
            torsoAnim = TORSO_STAND2;
        } else {
            torsoAnim = TORSO_STAND;
        }
    }

    if torsoAnim == TORSO_ATTACK || torsoAnim == TORSO_ATTACK2 {
        if weaponNum == WP_NONE || weaponNum == WP_GAUNTLET {
            torsoAnim = TORSO_ATTACK2;
        } else {
            torsoAnim = TORSO_ATTACK;
        }
        (*pi).muzzleFlashTime = ui().dp_realtime.wrapping_add(UI_TIMER_MUZZLE_FLASH);
        //FIXME play firing sound here
    }

    currentAnim = (*pi).torsoAnim & !ANIM_TOGGLEBIT;

    if weaponNum != (*pi).currentWeapon || currentAnim == TORSO_RAISE || currentAnim == TORSO_DROP {
        (*pi).pendingTorsoAnim = torsoAnim;
    } else if (currentAnim == TORSO_GESTURE || currentAnim == TORSO_ATTACK) && torsoAnim != currentAnim {
        (*pi).pendingTorsoAnim = torsoAnim;
    } else if torsoAnim != currentAnim {
        (*pi).pendingTorsoAnim = 0;
        UI_ForceTorsoAnim(pi, torsoAnim);
    }
}
