//! ui_players.c: the animated player model of the player settings, player
//! model and controls menus (q3_ui), and of the player and team member
//! pictures of ui_main.c's owner draws (missionpack: q3ui-mp builds this
//! file with `cfg(missionpack)`, as q3bg-mp builds q3bg's), with Team
//! Arena's model lookups: models/players/characters/, separate head models
//! (models/players/heads/, "*name"), team skins.
//!
//! Found in the C (missionpack):
//! - UI_DrawPlayer positions the barrel and the muzzle flash on `gun`, and
//!   lights the flash at `flash.origin`, where those were never set (no
//!   current weapon, no flash model): the C reads uninitialised stack. Here
//!   both start zeroed.
//! - UI_ParseAnimationFile tests COM_Parse's token against NULL, which it
//!   never is: an animation.cfg that ends before its first frame number
//!   loops for ever on the empty token, printing "unknown token". Kept.
//!
//! The module's `Ui` has a `players: PlayersAnim`, `frametime()` and
//! `weapon_change_sound()`.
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

/// The player model's animation clock
#[derive(Clone)]
pub struct PlayersAnim {
    dp_realtime: c_int,
    jumpHeight: f32,
}

impl PlayersAnim {
    pub const fn new() -> PlayersAnim {
        PlayersAnim { dp_realtime: 0, jumpHeight: 0.0 }
    }
}

/// `MAKERGB(v, r, g, b)`
#[inline(always)]
fn MAKERGB(v: &mut vec3_t, r: f32, g: f32, b: f32) {
    v[0] = r;
    v[1] = g;
    v[2] = b;
}

/*
===============
UI_PlayerInfo_SetWeapon
===============
*/
fn UI_PlayerInfo_SetWeapon(pi: &mut playerInfo_t, mut weaponNum: weapon_t) {
    let mut item: usize;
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

        item = 1;
        while bg_itemlist[item].classname.is_some() {
            if bg_itemlist[item].giType != IT_WEAPON {
                item += 1;
                continue;
            }
            if bg_itemlist[item].giTag == weaponNum {
                break;
            }
            item += 1;
        }

        if bg_itemlist[item].classname.is_some() {
            pi.weaponModel = trap_R_RegisterModel(bg_itemlist[item].world_model[0].unwrap_or(c""));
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
        Q_strncpyz(&mut path, bg_itemlist[item].world_model[0].unwrap_or(c""));
        COM_StripExtension_in_place(&mut path);
        Q_strcat(&mut path, c"_barrel.md3");
        pi.barrelModel = trap_R_RegisterModel(&cstr(&path));
    }

    Q_strncpyz(&mut path, bg_itemlist[item].world_model[0].unwrap_or(c""));
    COM_StripExtension_in_place(&mut path);
    Q_strcat(&mut path, c"_flash.md3");
    pi.flashModel = trap_R_RegisterModel(&cstr(&path));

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
fn UI_ForceLegsAnim(pi: &mut playerInfo_t, anim: c_int) {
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
fn UI_SetLegsAnim(pi: &mut playerInfo_t, mut anim: c_int) {
    if pi.pendingLegsAnim != 0 {
        anim = pi.pendingLegsAnim;
        pi.pendingLegsAnim = 0;
    }
    UI_ForceLegsAnim(pi, anim);
}

/*
===============
UI_ForceTorsoAnim
===============
*/
fn UI_ForceTorsoAnim(pi: &mut playerInfo_t, anim: c_int) {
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
fn UI_SetTorsoAnim(pi: &mut playerInfo_t, mut anim: c_int) {
    if pi.pendingTorsoAnim != 0 {
        anim = pi.pendingTorsoAnim;
        pi.pendingTorsoAnim = 0;
    }

    UI_ForceTorsoAnim(pi, anim);
}

/*
===============
UI_TorsoSequencing
===============
*/
fn UI_TorsoSequencing(pi: &mut playerInfo_t) {
    let currentAnim = pi.torsoAnim & !ANIM_TOGGLEBIT;

    if pi.weapon != pi.currentWeapon {
        if currentAnim != TORSO_DROP {
            pi.torsoAnimationTimer = UI_TIMER_WEAPON_SWITCH;
            UI_ForceTorsoAnim(pi, TORSO_DROP);
        }
    }

    if pi.torsoAnimationTimer > 0 {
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
        UI_PlayerInfo_SetWeapon(pi, pi.weapon);
        pi.torsoAnimationTimer = UI_TIMER_WEAPON_SWITCH;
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
fn UI_LegsSequencing(ui: &mut Ui, pi: &mut playerInfo_t) {
    let currentAnim = pi.legsAnim & !ANIM_TOGGLEBIT;

    if pi.legsAnimationTimer > 0 {
        if currentAnim == LEGS_JUMP {
            ui.players.jumpHeight = JUMP_HEIGHT as f32
                * sin(M_PI as f32 * UI_TIMER_JUMP.wrapping_sub(pi.legsAnimationTimer) as f32 / UI_TIMER_JUMP as f32);
        }
        return;
    }

    if currentAnim == LEGS_JUMP {
        UI_ForceLegsAnim(pi, LEGS_LAND);
        pi.legsAnimationTimer = UI_TIMER_LAND;
        ui.players.jumpHeight = 0.0;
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
fn UI_PositionEntityOnTag(entity: &mut refEntity_t, parent: &refEntity_t, parentModel: clipHandle_t, tagName: &CStr) {
    let mut lerped: orientation_t = orientation_t::default();

    // lerp the tag
    trap_CM_LerpTag(&mut lerped, parentModel, parent.oldframe, parent.frame, 1.0 - parent.backlerp, tagName);

    // FIXME: allow origin offsets along tag?
    VectorCopy(&parent.origin, &mut entity.origin);
    for i in 0..3 {
        let origin = entity.origin;
        VectorMA(&origin, lerped.origin[i], &parent.axis[i], &mut entity.origin);
    }

    // cast away const because of compiler problems
    MatrixMultiply(&lerped.axis, &parent.axis, &mut entity.axis);
    entity.backlerp = parent.backlerp;
}

/*
======================
UI_PositionRotatedEntityOnTag
======================
*/
fn UI_PositionRotatedEntityOnTag(
    entity: &mut refEntity_t,
    parent: &refEntity_t,
    parentModel: clipHandle_t,
    tagName: &CStr,
) {
    let mut lerped: orientation_t = orientation_t::default();
    let mut tempAxis: [vec3_t; 3] = [[0.0; 3]; 3];

    // lerp the tag
    trap_CM_LerpTag(&mut lerped, parentModel, parent.oldframe, parent.frame, 1.0 - parent.backlerp, tagName);

    // FIXME: allow origin offsets along tag?
    VectorCopy(&parent.origin, &mut entity.origin);
    for i in 0..3 {
        let origin = entity.origin;
        VectorMA(&origin, lerped.origin[i], &parent.axis[i], &mut entity.origin);
    }

    // cast away const because of compiler problems
    MatrixMultiply(&entity.axis, &parent.axis, &mut tempAxis);
    MatrixMultiply(&lerped.axis, &tempAxis, &mut entity.axis);
}

/*
===============
UI_SetLerpFrameAnimation
===============
*/
/// `animations`: the playerInfo_t's (the C's `ci`), `lf` one of its lerpFrame_ts
fn UI_SetLerpFrameAnimation(animations: &[animation_t], lf: &mut lerpFrame_t, mut newAnimation: c_int) {
    lf.animationNumber = newAnimation;
    newAnimation &= !ANIM_TOGGLEBIT;

    if newAnimation < 0 || newAnimation >= MAX_ANIMATIONS {
        trap_Error(&va!(c"Bad animation number: %i", newAnimation));
    }

    let anim = &animations[newAnimation as usize];

    lf.animation = Idx::some(newAnimation as usize);
    lf.animationTime = lf.frameTime.wrapping_add(anim.initialLerp);
}

/*
===============
UI_RunLerpFrame
===============
*/
/// `animations`: the playerInfo_t's (the C's `ci`), `lf` one of its lerpFrame_ts
fn UI_RunLerpFrame(ui: &mut Ui, animations: &[animation_t], lf: &mut lerpFrame_t, newAnimation: c_int) {
    // see if the animation sequence is switching
    if newAnimation != lf.animationNumber || lf.animation.is_none() {
        UI_SetLerpFrameAnimation(animations, lf, newAnimation);
    }

    // if we have passed the current frame, move it to
    // oldFrame and calculate a new frame
    if ui.players.dp_realtime >= lf.frameTime {
        lf.oldFrame = lf.frame;
        lf.oldFrameTime = lf.frameTime;

        // get the next frame based on the animation
        let anim = &animations[lf.animation.get().unwrap()];
        if ui.players.dp_realtime < lf.animationTime {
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
                lf.frameTime = ui.players.dp_realtime;
            }
        }
        lf.frame = anim.firstFrame.wrapping_add(f);
        if ui.players.dp_realtime > lf.frameTime {
            lf.frameTime = ui.players.dp_realtime;
        }
    }

    if lf.frameTime > ui.players.dp_realtime.wrapping_add(200) {
        lf.frameTime = ui.players.dp_realtime;
    }

    if lf.oldFrameTime > ui.players.dp_realtime {
        lf.oldFrameTime = ui.players.dp_realtime;
    }
    // calculate current lerp value
    if lf.frameTime == lf.oldFrameTime {
        lf.backlerp = 0.0;
    } else {
        lf.backlerp = 1.0
            - ui.players.dp_realtime.wrapping_sub(lf.oldFrameTime) as f32
                / lf.frameTime.wrapping_sub(lf.oldFrameTime) as f32;
    }
}

/*
===============
UI_PlayerAnimation
===============
*/
fn UI_PlayerAnimation(
    ui: &mut Ui,
    pi: &mut playerInfo_t,
    legsOld: &mut c_int,
    legs: &mut c_int,
    legsBackLerp: &mut f32,
    torsoOld: &mut c_int,
    torso: &mut c_int,
    torsoBackLerp: &mut f32,
) {
    // legs animation
    pi.legsAnimationTimer = pi.legsAnimationTimer.wrapping_sub(ui.frametime());
    if pi.legsAnimationTimer < 0 {
        pi.legsAnimationTimer = 0;
    }

    UI_LegsSequencing(ui, pi);

    if pi.legs.yawing != 0 && (pi.legsAnim & !ANIM_TOGGLEBIT) == LEGS_IDLE {
        UI_RunLerpFrame(ui, &pi.animations, &mut pi.legs, LEGS_TURN);
    } else {
        UI_RunLerpFrame(ui, &pi.animations, &mut pi.legs, pi.legsAnim);
    }
    *legsOld = pi.legs.oldFrame;
    *legs = pi.legs.frame;
    *legsBackLerp = pi.legs.backlerp;

    // torso animation
    pi.torsoAnimationTimer = pi.torsoAnimationTimer.wrapping_sub(ui.frametime());
    if pi.torsoAnimationTimer < 0 {
        pi.torsoAnimationTimer = 0;
    }

    UI_TorsoSequencing(pi);

    UI_RunLerpFrame(ui, &pi.animations, &mut pi.torso, pi.torsoAnim);
    *torsoOld = pi.torso.oldFrame;
    *torso = pi.torso.frame;
    *torsoBackLerp = pi.torso.backlerp;
}

/*
==================
UI_SwingAngles
==================
*/
fn UI_SwingAngles(
    ui: &mut Ui,
    destination: f32,
    swingTolerance: f32,
    clampTolerance: f32,
    speed: f32,
    angle: &mut f32,
    swinging: &mut qboolean,
) {
    let mut swing: f32;
    let mut move_: f32;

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
    let s = swing.abs();
    let scale: f32 = if s < swingTolerance * 0.5 {
        0.5
    } else if s < swingTolerance {
        1.0
    } else {
        2.0
    };

    // swing towards the destination angle
    if swing >= 0.0 {
        move_ = ui.frametime() as f32 * scale * speed;
        if move_ >= swing {
            move_ = swing;
            *swinging = qfalse;
        }
        *angle = AngleMod(*angle + move_);
    } else if swing < 0.0 {
        move_ = ui.frametime() as f32 * scale * -speed;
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
fn UI_MovedirAdjustment(pi: &playerInfo_t) -> f32 {
    let mut relativeAngles: vec3_t = [0.0; 3];
    let mut moveVector: vec3_t = [0.0; 3];

    VectorSubtract(&pi.viewAngles, &pi.moveAngles, &mut relativeAngles);
    AngleVectors(&relativeAngles, Some(&mut moveVector), None, None);
    if Q_fabs(moveVector[0]) < 0.01 {
        moveVector[0] = 0.0;
    }
    if Q_fabs(moveVector[1]) < 0.01 {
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
fn UI_PlayerAngles(
    ui: &mut Ui,
    pi: &mut playerInfo_t,
    legs: &mut [vec3_t; 3],
    torso: &mut [vec3_t; 3],
    head: &mut [vec3_t; 3],
) {
    let mut legsAngles: vec3_t = [0.0; 3];
    let mut torsoAngles: vec3_t = [0.0; 3];
    let mut headAngles: vec3_t = [0.0; 3];

    VectorCopy(&pi.viewAngles, &mut headAngles);
    headAngles[YAW] = AngleMod(headAngles[YAW]);
    VectorClear(&mut legsAngles);
    VectorClear(&mut torsoAngles);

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
    torsoAngles[YAW] = headAngles[YAW] + 0.25 * adjust;

    // torso
    UI_SwingAngles(ui, torsoAngles[YAW], 25.0, 90.0, SWINGSPEED, &mut pi.torso.yawAngle, &mut pi.torso.yawing);
    UI_SwingAngles(ui, legsAngles[YAW], 40.0, 90.0, SWINGSPEED, &mut pi.legs.yawAngle, &mut pi.legs.yawing);

    torsoAngles[YAW] = pi.torso.yawAngle;
    legsAngles[YAW] = pi.legs.yawAngle;

    // --------- pitch -------------

    // only show a fraction of the pitch angle in the torso
    let dest: f32 =
        if headAngles[PITCH] > 180.0 { (-360.0 + headAngles[PITCH]) * 0.75 } else { headAngles[PITCH] * 0.75 };
    UI_SwingAngles(ui, dest, 15.0, 30.0, 0.1, &mut pi.torso.pitchAngle, &mut pi.torso.pitching);
    torsoAngles[PITCH] = pi.torso.pitchAngle;

    // pull the angles back out of the hierarchial chain
    let h = headAngles;
    AnglesSubtract(&h, &torsoAngles, &mut headAngles);
    let t = torsoAngles;
    AnglesSubtract(&t, &legsAngles, &mut torsoAngles);
    AnglesToAxis(&legsAngles, legs);
    AnglesToAxis(&torsoAngles, torso);
    AnglesToAxis(&headAngles, head);
}

/*
===============
UI_PlayerFloatSprite
===============
*/
fn UI_PlayerFloatSprite(_pi: &playerInfo_t, origin: &vec3_t, shader: qhandle_t) {
    let mut ent: refEntity_t = q3zero::zeroed();

    VectorCopy(origin, &mut ent.origin);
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
pub fn UI_MachinegunSpinAngle(ui: &mut Ui, pi: &mut playerInfo_t) -> f32 {

    let mut delta = ui.players.dp_realtime.wrapping_sub(pi.barrelTime);
    let angle: f32 = if pi.barrelSpinning != 0 {
        pi.barrelAngle + delta as f32 * SPIN_SPEED
    } else {
        if delta > COAST_TIME {
            delta = COAST_TIME;
        }

        let speed = 0.5 * (SPIN_SPEED + (COAST_TIME.wrapping_sub(delta)) as f32 / COAST_TIME as f32);
        pi.barrelAngle + delta as f32 * speed
    };

    let mut torsoAnim = pi.torsoAnim & !ANIM_TOGGLEBIT;
    if torsoAnim == TORSO_ATTACK2 {
        torsoAnim = TORSO_ATTACK;
    }
    if pi.barrelSpinning == (torsoAnim != TORSO_ATTACK) as qboolean {
        pi.barrelTime = ui.players.dp_realtime;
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
pub fn UI_DrawPlayer(ui: &mut Ui, mut x: f32, mut y: f32, mut w: f32, mut h: f32, pi: &mut playerInfo_t, time: c_int) {
    let mins: vec3_t = [-16.0, -16.0, -24.0];
    let maxs: vec3_t = [16.0, 16.0, 32.0];
    let mut origin: vec3_t = [0.0; 3];

    if pi.legsModel == 0 || pi.torsoModel == 0 || pi.headModel == 0 || pi.animations[0].numFrames == 0 {
        return;
    }

    // this allows the ui to cache the player model on the main menu
    #[cfg(missionpack)]
    if w == 0.0 || h == 0.0 {
        return;
    }

    ui.players.dp_realtime = time;

    if pi.pendingWeapon != -1 && ui.players.dp_realtime > pi.weaponTimer {
        pi.weapon = pi.pendingWeapon;
        pi.lastWeapon = pi.pendingWeapon;
        pi.pendingWeapon = -1;
        pi.weaponTimer = 0;
        if pi.currentWeapon != pi.weapon {
            trap_S_StartLocalSound(ui.weapon_change_sound(), CHAN_LOCAL as c_int);
        }
    }

    UI_AdjustFrom640(ui, &mut x, &mut y, &mut w, &mut h);

    y -= ui.players.jumpHeight;

    let mut refdef: refdef_t = refdef_t::default();
    let mut legs: refEntity_t = q3zero::zeroed();
    let mut torso: refEntity_t = q3zero::zeroed();
    let mut head: refEntity_t = q3zero::zeroed();
    // gun and flash are uninitialised in the C where they are not set
    let mut gun: refEntity_t = q3zero::zeroed();
    let mut barrel: refEntity_t;
    let mut flash: refEntity_t = q3zero::zeroed();

    refdef.rdflags = RDF_NOWORLDMODEL;

    AxisClear(&mut refdef.viewaxis);

    refdef.x = c_ftoi(x);
    refdef.y = c_ftoi(y);
    refdef.width = c_ftoi(w);
    refdef.height = c_ftoi(h);

    refdef.fov_x = c_ftoi(refdef.width as f32 / 640.0f32 * 90.0f32) as f32;
    let xx = refdef.width as f32 / tan(refdef.fov_x / 360.0 * M_PI as f32);
    refdef.fov_y = atan2(refdef.height as f32, xx);
    // 360 / M_PI folded
    refdef.fov_y *= (360.0 / M_PI) as f32;

    // calculate distance so the player nearly fills the box
    let len = 0.7 * (maxs[2] - mins[2]);
    origin[0] = len / tan(DEG2RAD(refdef.fov_x) * 0.5);
    origin[1] = 0.5 * (mins[1] + maxs[1]);
    origin[2] = -0.5 * (mins[2] + maxs[2]);

    refdef.time = ui.players.dp_realtime;

    trap_R_ClearScene();

    // get the rotation information
    UI_PlayerAngles(ui, pi, &mut legs.axis, &mut torso.axis, &mut head.axis);

    // get the animation state (after rotation, to allow feet shuffle)
    UI_PlayerAnimation(
        ui,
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
    legs.hModel = pi.legsModel;
    legs.customSkin = pi.legsSkin;

    VectorCopy(&origin, &mut legs.origin);

    VectorCopy(&origin, &mut legs.lightingOrigin);
    legs.renderfx = renderfx;
    legs.oldorigin = legs.origin;

    trap_R_AddRefEntityToScene(&legs);

    if legs.hModel == 0 {
        return;
    }

    //
    // add the torso
    //
    torso.hModel = pi.torsoModel;
    if torso.hModel == 0 {
        return;
    }

    torso.customSkin = pi.torsoSkin;

    VectorCopy(&origin, &mut torso.lightingOrigin);

    UI_PositionRotatedEntityOnTag(&mut torso, &legs, pi.legsModel, c"tag_torso");

    torso.renderfx = renderfx;

    trap_R_AddRefEntityToScene(&torso);

    //
    // add the head
    //
    head.hModel = pi.headModel;
    if head.hModel == 0 {
        return;
    }
    head.customSkin = pi.headSkin;

    VectorCopy(&origin, &mut head.lightingOrigin);

    UI_PositionRotatedEntityOnTag(&mut head, &torso, pi.torsoModel, c"tag_head");

    head.renderfx = renderfx;

    trap_R_AddRefEntityToScene(&head);

    //
    // add the gun
    //
    if pi.currentWeapon != WP_NONE {
        gun = q3zero::zeroed();
        gun.hModel = pi.weaponModel;
        VectorCopy(&origin, &mut gun.lightingOrigin);
        UI_PositionEntityOnTag(&mut gun, &torso, pi.torsoModel, c"tag_weapon");
        gun.renderfx = renderfx;
        trap_R_AddRefEntityToScene(&gun);
    }

    //
    // add the spinning barrel
    //
    if pi.realWeapon == WP_MACHINEGUN || pi.realWeapon == WP_GAUNTLET || pi.realWeapon == WP_BFG {
        let mut angles: vec3_t = [0.0; 3];

        barrel = q3zero::zeroed();
        VectorCopy(&origin, &mut barrel.lightingOrigin);
        barrel.renderfx = renderfx;

        barrel.hModel = pi.barrelModel;
        angles[YAW] = 0.0;
        angles[PITCH] = 0.0;
        angles[ROLL] = UI_MachinegunSpinAngle(ui, pi);
        if pi.realWeapon == WP_GAUNTLET || pi.realWeapon == WP_BFG {
            angles[PITCH] = angles[ROLL];
            angles[ROLL] = 0.0;
        }
        AnglesToAxis(&angles, &mut barrel.axis);

        UI_PositionRotatedEntityOnTag(&mut barrel, &gun, pi.weaponModel, c"tag_barrel");

        trap_R_AddRefEntityToScene(&barrel);
    }

    //
    // add muzzle flash
    //
    if ui.players.dp_realtime <= pi.muzzleFlashTime {
        if pi.flashModel != 0 {
            flash = q3zero::zeroed();
            flash.hModel = pi.flashModel;
            VectorCopy(&origin, &mut flash.lightingOrigin);
            UI_PositionEntityOnTag(&mut flash, &gun, pi.weaponModel, c"tag_flash");
            flash.renderfx = renderfx;
            trap_R_AddRefEntityToScene(&flash);
        }

        // make a dlight for the flash
        if pi.flashDlightColor[0] != 0.0 || pi.flashDlightColor[1] != 0.0 || pi.flashDlightColor[2] != 0.0 {
            trap_R_AddLightToScene(
                &flash.origin,
                (200 + (rand() & 31)) as f32,
                pi.flashDlightColor[0],
                pi.flashDlightColor[1],
                pi.flashDlightColor[2],
            );
        }
    }

    //
    // add the chat icon
    //
    if pi.chat != 0 {
        UI_PlayerFloatSprite(pi, &origin, trap_R_RegisterShaderNoMip(c"sprites/balloon3"));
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
#[cfg(missionpack)]
fn UI_FileExists(filename: &CStr) -> qboolean {

    let len: c_int = trap_FS_FOpenFile(filename, None, FS_READ);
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
#[cfg(missionpack)]
fn UI_FindClientHeadFile(
    filename: &mut [c_char],
    teamName: &CStr,
    headModelName: &CStr,
    headSkinName: &CStr,
    base: &CStr,
    ext: &CStr,
) -> qboolean {
    let team: &CStr = c"default";
    let mut headsFolder: &CStr;
    let mut headModelName: &CStr = headModelName;
    let mut i: c_int;
    let haveTeam = !teamName.to_bytes().is_empty();

    if headModelName.to_bytes().first() == Some(&b'*') {
        headsFolder = c"heads/";
        headModelName = CStr::from_bytes_with_nul(&headModelName.to_bytes_with_nul()[1..]).unwrap_or(c"");
    } else {
        headsFolder = c"";
    }
    loop {
        i = 0;
        while i < 2 {
            if i == 0 && haveTeam {
                com_sprintf!(
                    filename,
                    c"models/players/%s%s/%s/%s%s_%s.%s",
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
                    c"models/players/%s%s/%s/%s_%s.%s",
                    headsFolder,
                    headModelName,
                    headSkinName,
                    base,
                    team,
                    ext,
                );
            }
            if UI_FileExists(&cstr(filename)) != 0 {
                return qtrue;
            }
            if i == 0 && haveTeam {
                com_sprintf!(
                    filename,
                    c"models/players/%s%s/%s%s_%s.%s",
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
                    c"models/players/%s%s/%s_%s.%s",
                    headsFolder,
                    headModelName,
                    base,
                    headSkinName,
                    ext,
                );
            }
            if UI_FileExists(&cstr(filename)) != 0 {
                return qtrue;
            }
            if !haveTeam {
                break;
            }
            i += 1;
        }
        // if tried the heads folder first
        if !headsFolder.to_bytes().is_empty() {
            break;
        }
        headsFolder = c"heads/";
    }

    qfalse
}

/*
==========================
UI_RegisterClientSkin
==========================
*/
#[cfg(missionpack)]
fn UI_RegisterClientSkin(
    pi: &mut playerInfo_t,
    modelName: &CStr,
    skinName: &CStr,
    headModelName: &CStr,
    headSkinName: &CStr,
    teamName: &CStr,
) -> qboolean {
    let mut filename: [c_char; (MAX_QPATH * 2) as usize] = [0; (MAX_QPATH * 2) as usize];
    let haveTeam = !teamName.to_bytes().is_empty();

    if haveTeam {
        com_sprintf!(&mut filename, c"models/players/%s/%s/lower_%s.skin", modelName, teamName, skinName);
    } else {
        com_sprintf!(&mut filename, c"models/players/%s/lower_%s.skin", modelName, skinName);
    }
    pi.legsSkin = trap_R_RegisterSkin(&cstr(&filename));
    if pi.legsSkin == 0 {
        if haveTeam {
            com_sprintf!(&mut filename, c"models/players/characters/%s/%s/lower_%s.skin", modelName, teamName, skinName);
        } else {
            com_sprintf!(&mut filename, c"models/players/characters/%s/lower_%s.skin", modelName, skinName);
        }
        pi.legsSkin = trap_R_RegisterSkin(&cstr(&filename));
    }

    if haveTeam {
        com_sprintf!(&mut filename, c"models/players/%s/%s/upper_%s.skin", modelName, teamName, skinName);
    } else {
        com_sprintf!(&mut filename, c"models/players/%s/upper_%s.skin", modelName, skinName);
    }
    pi.torsoSkin = trap_R_RegisterSkin(&cstr(&filename));
    if pi.torsoSkin == 0 {
        if haveTeam {
            com_sprintf!(&mut filename, c"models/players/characters/%s/%s/upper_%s.skin", modelName, teamName, skinName);
        } else {
            com_sprintf!(&mut filename, c"models/players/characters/%s/upper_%s.skin", modelName, skinName);
        }
        pi.torsoSkin = trap_R_RegisterSkin(&cstr(&filename));
    }

    if UI_FindClientHeadFile(&mut filename, teamName, headModelName, headSkinName, c"head", c"skin") != 0 {
        pi.headSkin = trap_R_RegisterSkin(&cstr(&filename));
    }

    if pi.legsSkin == 0 || pi.torsoSkin == 0 || pi.headSkin == 0 {
        return qfalse;
    }

    qtrue
}

/*
==========================
UI_RegisterClientSkin
==========================
*/
#[cfg(not(missionpack))]
fn UI_RegisterClientSkin(pi: &mut playerInfo_t, modelName: &CStr, skinName: &CStr) -> qboolean {
    let mut filename: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];

    com_sprintf!(&mut filename, c"models/players/%s/lower_%s.skin", modelName, skinName);
    pi.legsSkin = trap_R_RegisterSkin(&cstr(&filename));

    com_sprintf!(&mut filename, c"models/players/%s/upper_%s.skin", modelName, skinName);
    pi.torsoSkin = trap_R_RegisterSkin(&cstr(&filename));

    com_sprintf!(&mut filename, c"models/players/%s/head_%s.skin", modelName, skinName);
    pi.headSkin = trap_R_RegisterSkin(&cstr(&filename));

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
fn UI_ParseAnimationFile(filename: &CStr, animations: &mut [animation_t]) -> qboolean {
    let mut fps: f32;
    let mut skip: c_int;
    let mut text: [c_char; 20000] = [0; 20000];
    let mut f: fileHandle_t = 0;

    for a in animations.iter_mut().take(MAX_ANIMATIONS as usize) {
        *a = animation_t {
            firstFrame: 0,
            numFrames: 0,
            loopFrames: 0,
            frameLerp: 0,
            initialLerp: 0,
            reversed: 0,
            flipflop: 0,
        };
    }

    // load the file
    let len = trap_FS_FOpenFile(filename, Some(&mut f), FS_READ);
    if len <= 0 {
        return qfalse;
    }
    if len as usize >= text.len() - 1 {
        com_printf!(c"File %s too long\n", filename);
        return qfalse;
    }
    q3shared::q_shared::with_bytes_mut(&mut text[..len as usize], |b| trap_FS_Read(b, f));
    text[len as usize] = 0;
    trap_FS_FCloseFile(f);

    #[cfg(missionpack)]
    COM_Compress(&mut text);

    // parse the text
    let mut text_p: Option<&[c_char]> = Some(&text[..]);
    skip = 0; // quite the compiler warning

    // read optional parameters
    loop {
        let prev = text_p; // so we can unget
        let token = COM_Parse(&mut text_p);
        // (the C tests the token for NULL, which COM_Parse never returns, and
        // goes round forever at the end of a file with no animations)
        if text_p.is_none() && token.as_bytes().is_empty() {
            break;
        }
        if Q_stricmp(&token, c"footsteps") == 0 {
            COM_Parse(&mut text_p);
            continue;
        } else if Q_stricmp(&token, c"headoffset") == 0 {
            for _ in 0..3 {
                COM_Parse(&mut text_p);
            }
            continue;
        } else if Q_stricmp(&token, c"sex") == 0 {
            COM_Parse(&mut text_p);
            continue;
        }

        // if it is a number, start parsing animations
        let c0 = token.as_bytes().first().copied().unwrap_or(0);
        if c0 >= b'0' && c0 <= b'9' {
            text_p = prev; // unget the token
            break;
        }

        com_printf!(c"unknown token '%s' is %s\n", &token, filename);
    }

    // read information for each frame
    let mut i: c_int = 0;
    while i < MAX_ANIMATIONS {
        // (the C's `if (!token) break;` never fires: an empty token reads as 0)
        let mut token = COM_Parse(&mut text_p);
        animations[i as usize].firstFrame = atoi(&token);
        // leg only frames are adjusted to not count the upper body only frames
        if i == LEGS_WALKCR {
            skip =
                animations[LEGS_WALKCR as usize].firstFrame.wrapping_sub(animations[TORSO_GESTURE as usize].firstFrame);
        }
        if i >= LEGS_WALKCR {
            animations[i as usize].firstFrame = animations[i as usize].firstFrame.wrapping_sub(skip);
        }

        token = COM_Parse(&mut text_p);
        animations[i as usize].numFrames = atoi(&token);

        token = COM_Parse(&mut text_p);
        animations[i as usize].loopFrames = atoi(&token);

        token = COM_Parse(&mut text_p);
        fps = atof(&token);
        if fps == 0.0 {
            fps = 1.0;
        }
        animations[i as usize].frameLerp = c_ftoi(1000.0 / fps);
        animations[i as usize].initialLerp = c_ftoi(1000.0 / fps);
        i += 1;
    }

    if i != MAX_ANIMATIONS {
        com_printf!(c"Error parsing animation file: %s", filename);
        return qfalse;
    }

    qtrue
}

/*
==========================
UI_RegisterClientModelname
==========================
*/
#[cfg(missionpack)]
pub fn UI_RegisterClientModelname(
    pi: &mut playerInfo_t,
    modelSkinName: &CStr,
    headModelSkinName: &CStr,
    teamName: &CStr,
) -> qboolean {
    let mut modelName: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut skinName: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut headModelName: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut headSkinName: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut filename: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];

    pi.torsoModel = 0;
    pi.headModel = 0;

    if modelSkinName.to_bytes().is_empty() {
        return qfalse;
    }

    Q_strncpyz(&mut modelName, modelSkinName);

    let slash = cstr(&modelName).to_bytes().iter().position(|&b| b == b'/');
    match slash {
        None => {
            // modelName did not include a skin name
            Q_strncpyz(&mut skinName, c"default");
        }
        Some(slash) => {
            Q_strncpyz(&mut skinName, &cstr(&modelName[slash + 1..]));
            modelName[slash] = 0;
        }
    }

    Q_strncpyz(&mut headModelName, headModelSkinName);
    let slash = cstr(&headModelName).to_bytes().iter().position(|&b| b == b'/');
    match slash {
        None => {
            // modelName did not include a skin name
            Q_strncpyz(&mut headSkinName, c"default");
        }
        Some(slash) => {
            Q_strncpyz(&mut headSkinName, &cstr(&headModelName[slash + 1..]));
            headModelName[slash] = 0;
        }
    }

    // load cmodels before models so filecache works

    com_sprintf!(&mut filename, c"models/players/%s/lower.md3", cstr(&modelName));
    pi.legsModel = trap_R_RegisterModel(&cstr(&filename));
    if pi.legsModel == 0 {
        com_sprintf!(&mut filename, c"models/players/characters/%s/lower.md3", cstr(&modelName));
        pi.legsModel = trap_R_RegisterModel(&cstr(&filename));
        if pi.legsModel == 0 {
            com_printf!(c"Failed to load model file %s\n", cstr(&filename));
            return qfalse;
        }
    }

    com_sprintf!(&mut filename, c"models/players/%s/upper.md3", cstr(&modelName));
    pi.torsoModel = trap_R_RegisterModel(&cstr(&filename));
    if pi.torsoModel == 0 {
        com_sprintf!(&mut filename, c"models/players/characters/%s/upper.md3", cstr(&modelName));
        pi.torsoModel = trap_R_RegisterModel(&cstr(&filename));
        if pi.torsoModel == 0 {
            com_printf!(c"Failed to load model file %s\n", cstr(&filename));
            return qfalse;
        }
    }

    if headModelName[0] == b'*' as c_char {
        com_sprintf!(
            &mut filename,
            c"models/players/heads/%s/%s.md3",
            cstr(&headModelName[1..]),
            cstr(&headModelName[1..]),
        );
    } else {
        com_sprintf!(&mut filename, c"models/players/%s/head.md3", cstr(&headModelName));
    }
    pi.headModel = trap_R_RegisterModel(&cstr(&filename));
    // if the head model could not be found and we didn't load from the heads folder try to load from there
    if pi.headModel == 0 && headModelName[0] != b'*' as c_char {
        com_sprintf!(&mut filename, c"models/players/heads/%s/%s.md3", cstr(&headModelName), cstr(&headModelName));
        pi.headModel = trap_R_RegisterModel(&cstr(&filename));
    }

    if pi.headModel == 0 {
        com_printf!(c"Failed to load model file %s\n", cstr(&filename));
        return qfalse;
    }

    // if any skins failed to load, fall back to default
    if UI_RegisterClientSkin(
        pi,
        &cstr(&modelName),
        &cstr(&skinName),
        &cstr(&headModelName),
        &cstr(&headSkinName),
        teamName,
    ) == 0
    {
        if UI_RegisterClientSkin(pi, &cstr(&modelName), c"default", &cstr(&headModelName), c"default", teamName) == 0 {
            com_printf!(c"Failed to load skin file: %s : %s\n", cstr(&modelName), cstr(&skinName));
            return qfalse;
        }
    }

    // load the animations
    com_sprintf!(&mut filename, c"models/players/%s/animation.cfg", cstr(&modelName));
    if UI_ParseAnimationFile(&cstr(&filename), &mut pi.animations) == 0 {
        com_sprintf!(&mut filename, c"models/players/characters/%s/animation.cfg", cstr(&modelName));
        if UI_ParseAnimationFile(&cstr(&filename), &mut pi.animations) == 0 {
            com_printf!(c"Failed to load animation file %s\n", cstr(&filename));
            return qfalse;
        }
    }

    qtrue
}

/*
==========================
UI_RegisterClientModelname
==========================
*/
#[cfg(not(missionpack))]
pub fn UI_RegisterClientModelname(pi: &mut playerInfo_t, modelSkinName: &CStr) -> qboolean {
    let mut modelName: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut skinName: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut filename: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];

    pi.torsoModel = 0;
    pi.headModel = 0;

    if modelSkinName.to_bytes().is_empty() {
        return qfalse;
    }

    Q_strncpyz(&mut modelName, modelSkinName);

    let slash = cstr(&modelName).to_bytes().iter().position(|&b| b == b'/');
    match slash {
        None => {
            // modelName did not include a skin name
            Q_strncpyz(&mut skinName, c"default");
        }
        Some(slash) => {
            Q_strncpyz(&mut skinName, &cstr(&modelName[slash + 1..]));
            // truncate modelName
            modelName[slash] = 0;
        }
    }

    // load cmodels before models so filecache works

    com_sprintf!(&mut filename, c"models/players/%s/lower.md3", cstr(&modelName));
    pi.legsModel = trap_R_RegisterModel(&cstr(&filename));
    if pi.legsModel == 0 {
        com_printf!(c"Failed to load model file %s\n", cstr(&filename));
        return qfalse;
    }

    com_sprintf!(&mut filename, c"models/players/%s/upper.md3", cstr(&modelName));
    pi.torsoModel = trap_R_RegisterModel(&cstr(&filename));
    if pi.torsoModel == 0 {
        com_printf!(c"Failed to load model file %s\n", cstr(&filename));
        return qfalse;
    }

    com_sprintf!(&mut filename, c"models/players/%s/head.md3", cstr(&modelName));
    pi.headModel = trap_R_RegisterModel(&cstr(&filename));
    if pi.headModel == 0 {
        com_printf!(c"Failed to load model file %s\n", cstr(&filename));
        return qfalse;
    }

    // if any skins failed to load, fall back to default
    if UI_RegisterClientSkin(pi, &cstr(&modelName), &cstr(&skinName)) == 0 {
        if UI_RegisterClientSkin(pi, &cstr(&modelName), c"default") == 0 {
            com_printf!(c"Failed to load skin file: %s : %s\n", cstr(&modelName), cstr(&skinName));
            return qfalse;
        }
    }

    // load the animations
    com_sprintf!(&mut filename, c"models/players/%s/animation.cfg", cstr(&modelName));
    if UI_ParseAnimationFile(&cstr(&filename), &mut pi.animations) == 0 {
        com_printf!(c"Failed to load animation file %s\n", cstr(&filename));
        return qfalse;
    }

    qtrue
}

/*
===============
UI_PlayerInfo_SetModel
===============
*/
#[cfg(missionpack)]
pub fn UI_PlayerInfo_SetModel(pi: &mut playerInfo_t, model: &CStr, headmodel: &CStr, teamName: &CStr) {
    *pi = q3zero::zeroed();
    UI_RegisterClientModelname(pi, model, headmodel, teamName);
    pi.weapon = WP_MACHINEGUN;
    pi.currentWeapon = pi.weapon;
    pi.lastWeapon = pi.weapon;
    pi.pendingWeapon = -1;
    pi.weaponTimer = 0;
    pi.chat = qfalse;
    pi.newModel = qtrue;
    UI_PlayerInfo_SetWeapon(pi, pi.weapon);
}

/*
===============
UI_PlayerInfo_SetModel
===============
*/
#[cfg(not(missionpack))]
pub fn UI_PlayerInfo_SetModel(pi: &mut playerInfo_t, model: &CStr) {
    *pi = q3zero::zeroed();
    UI_RegisterClientModelname(pi, model);
    pi.weapon = WP_MACHINEGUN;
    pi.currentWeapon = pi.weapon;
    pi.lastWeapon = pi.weapon;
    pi.pendingWeapon = -1;
    pi.weaponTimer = 0;
    pi.chat = qfalse;
    pi.newModel = qtrue;
    UI_PlayerInfo_SetWeapon(pi, pi.weapon);
}

/*
===============
UI_PlayerInfo_SetInfo
===============
*/
pub fn UI_PlayerInfo_SetInfo(
    ui: &mut Ui,
    pi: &mut playerInfo_t,
    mut legsAnim: c_int,
    mut torsoAnim: c_int,
    viewAngles: &vec3_t,
    moveAngles: &vec3_t,
    weaponNumber: weapon_t,
    chat: qboolean,
) {
    pi.chat = chat;

    // view angles
    VectorCopy(viewAngles, &mut pi.viewAngles);

    // move angles
    VectorCopy(moveAngles, &mut pi.moveAngles);

    if pi.newModel != 0 {
        pi.newModel = qfalse;

        ui.players.jumpHeight = 0.0;
        pi.pendingLegsAnim = 0;
        UI_ForceLegsAnim(pi, legsAnim);
        pi.legs.yawAngle = viewAngles[YAW];
        pi.legs.yawing = qfalse;

        pi.pendingTorsoAnim = 0;
        UI_ForceTorsoAnim(pi, torsoAnim);
        pi.torso.yawAngle = viewAngles[YAW];
        pi.torso.yawing = qfalse;

        if weaponNumber != -1 {
            pi.weapon = weaponNumber;
            pi.currentWeapon = weaponNumber;
            pi.lastWeapon = weaponNumber;
            pi.pendingWeapon = -1;
            pi.weaponTimer = 0;
            UI_PlayerInfo_SetWeapon(pi, pi.weapon);
        }

        return;
    }

    // weapon
    if weaponNumber == -1 {
        pi.pendingWeapon = -1;
        pi.weaponTimer = 0;
    } else if weaponNumber != WP_NONE {
        pi.pendingWeapon = weaponNumber;
        pi.weaponTimer = ui.players.dp_realtime.wrapping_add(UI_TIMER_WEAPON_DELAY);
    }
    let weaponNum = pi.lastWeapon;
    pi.weapon = weaponNum;

    if torsoAnim == BOTH_DEATH1 || legsAnim == BOTH_DEATH1 {
        legsAnim = BOTH_DEATH1;
        torsoAnim = legsAnim;
        pi.currentWeapon = WP_NONE;
        pi.weapon = pi.currentWeapon;
        UI_PlayerInfo_SetWeapon(pi, pi.weapon);

        ui.players.jumpHeight = 0.0;
        pi.pendingLegsAnim = 0;
        UI_ForceLegsAnim(pi, legsAnim);

        pi.pendingTorsoAnim = 0;
        UI_ForceTorsoAnim(pi, torsoAnim);

        return;
    }

    // leg animation
    let mut currentAnim = pi.legsAnim & !ANIM_TOGGLEBIT;
    if legsAnim != LEGS_JUMP && (currentAnim == LEGS_JUMP || currentAnim == LEGS_LAND) {
        pi.pendingLegsAnim = legsAnim;
    } else if legsAnim != currentAnim {
        ui.players.jumpHeight = 0.0;
        pi.pendingLegsAnim = 0;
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
        pi.muzzleFlashTime = ui.players.dp_realtime.wrapping_add(UI_TIMER_MUZZLE_FLASH);
        //FIXME play firing sound here
    }

    currentAnim = pi.torsoAnim & !ANIM_TOGGLEBIT;

    if weaponNum != pi.currentWeapon || currentAnim == TORSO_RAISE || currentAnim == TORSO_DROP {
        pi.pendingTorsoAnim = torsoAnim;
    } else if (currentAnim == TORSO_GESTURE || currentAnim == TORSO_ATTACK) && torsoAnim != currentAnim {
        pi.pendingTorsoAnim = torsoAnim;
    } else if torsoAnim != currentAnim {
        pi.pendingTorsoAnim = 0;
        UI_ForceTorsoAnim(pi, torsoAnim);
    }
}
