//! cg_view.c: setup all the parameters (position, angle, etc) for a 3D
//! rendering: the model testing commands (testmodel, testgun, next/prev
//! frame and skin), the view rectangle, the first and third person view
//! offsets (bob, kicks, damage, landing, ducking, stairs), the field of
//! view and zoom, the damage blob, buffered announcer sounds, powerup
//! timer warnings, and CG_DrawActiveFrame, the module's frame.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
//!
//! Found in the C: nothing undefined.

use super::*;

/*
=============================================================================

  MODEL TESTING

The viewthing and gun positioning tools from Q2 have been integrated and
enhanced into a single model testing facility.

Model viewing can begin with either "testmodel <modelname>" or "testgun <modelname>".

The names must be the full pathname after the basedir, like
"models/weapons/v_launch/tris.md3" or "players/male/tris.md3"

Testmodel will create a fake entity 100 units in front of the current view
position, directly facing the viewer.  It will remain immobile, so you can
move around it to view it from different angles.

Testgun will cause the model to follow the player around and supress the real
view weapon model.  The default frame 0 of most guns is completely off screen,
so you will probably have to cycle a couple frames to see it.

"nextframe", "prevframe", "nextskin", and "prevskin" commands will change the
frame or skin of the testmodel.  These are bound to F5, F6, F7, and F8 in
q3default.cfg.

If a gun is being tested, the "gun_x", "gun_y", and "gun_z" variables will let
you adjust the positioning.

Note that none of the model testing features update while the game is paused, so
it may be convenient to test with deathmatch set to 1 so that bringing down the
console doesn't pause the game.

=============================================================================
*/

/*
=================
CG_TestModel_f

Creates an entity in front of the current position, which
can then be moved around
=================
*/
pub unsafe extern "C" fn CG_TestModel_f(mut cx: Cx) {
    let mut angles: vec3_t = [0.0; 3];

    memset(addr_of_mut!(cx.cg.testModelEntity) as *mut c_void, 0, size_of::<refEntity_t>());
    if trap_Argc() < 2 {
        return;
    }

    Q_strncpyz(cx.cg.testModelName.as_mut_ptr(), CG_Argv(cx, 1), MAX_QPATH as c_int);
    cx.cg.testModelEntity.hModel = trap_R_RegisterModel(cstr(cx.cg.testModelName.as_ptr()));

    if trap_Argc() == 3 {
        cx.cg.testModelEntity.backlerp = atof(CG_Argv(cx, 2)) as f32;
        cx.cg.testModelEntity.frame = 1;
        cx.cg.testModelEntity.oldframe = 0;
    }
    if cx.cg.testModelEntity.hModel == 0 {
        cg_printf!(c!("Can't register model\n"));
        return;
    }

    VectorMA(
        cx.cg.refdef.vieworg.as_ptr(),
        100.0,
        cx.cg.refdef.viewaxis[0].as_ptr(),
        cx.cg.testModelEntity.origin.as_mut_ptr(),
    );

    angles[PITCH] = 0.0;
    angles[YAW] = 180.0 + cx.cg.refdefViewAngles[1];
    angles[ROLL] = 0.0;

    AnglesToAxis(angles.as_ptr(), cx.cg.testModelEntity.axis.as_mut_ptr());
    cx.cg.testGun = qfalse;
}

/*
=================
CG_TestGun_f

Replaces the current view weapon with the given model
=================
*/
pub unsafe extern "C" fn CG_TestGun_f(mut cx: Cx) {
    CG_TestModel_f(cx);
    cx.cg.testGun = qtrue;
    cx.cg.testModelEntity.renderfx = RF_MINLIGHT | RF_DEPTHHACK | RF_FIRST_PERSON;
}

pub unsafe extern "C" fn CG_TestModelNextFrame_f(mut cx: Cx) {
    cx.cg.testModelEntity.frame = cx.cg.testModelEntity.frame.wrapping_add(1);
    cg_printf!(c!("frame %i\n"), cx.cg.testModelEntity.frame);
}

pub unsafe extern "C" fn CG_TestModelPrevFrame_f(mut cx: Cx) {
    cx.cg.testModelEntity.frame = cx.cg.testModelEntity.frame.wrapping_sub(1);
    if cx.cg.testModelEntity.frame < 0 {
        cx.cg.testModelEntity.frame = 0;
    }
    cg_printf!(c!("frame %i\n"), cx.cg.testModelEntity.frame);
}

pub unsafe extern "C" fn CG_TestModelNextSkin_f(mut cx: Cx) {
    cx.cg.testModelEntity.skinNum = cx.cg.testModelEntity.skinNum.wrapping_add(1);
    cg_printf!(c!("skin %i\n"), cx.cg.testModelEntity.skinNum);
}

pub unsafe extern "C" fn CG_TestModelPrevSkin_f(mut cx: Cx) {
    cx.cg.testModelEntity.skinNum = cx.cg.testModelEntity.skinNum.wrapping_sub(1);
    if cx.cg.testModelEntity.skinNum < 0 {
        cx.cg.testModelEntity.skinNum = 0;
    }
    cg_printf!(c!("skin %i\n"), cx.cg.testModelEntity.skinNum);
}

unsafe fn CG_AddTestModel(mut cx: Cx) {
    // re-register the model, because the level may have changed
    cx.cg.testModelEntity.hModel = trap_R_RegisterModel(cstr(cx.cg.testModelName.as_ptr()));
    if cx.cg.testModelEntity.hModel == 0 {
        cg_printf!(c!("Can't register model\n"));
        return;
    }

    // if testing a gun, set the origin reletive to the view origin
    if cx.cg.testGun != 0 {
        VectorCopy(cx.cg.refdef.vieworg.as_ptr(), cx.cg.testModelEntity.origin.as_mut_ptr());
        VectorCopy(cx.cg.refdef.viewaxis[0].as_ptr(), cx.cg.testModelEntity.axis[0].as_mut_ptr());
        VectorCopy(cx.cg.refdef.viewaxis[1].as_ptr(), cx.cg.testModelEntity.axis[1].as_mut_ptr());
        VectorCopy(cx.cg.refdef.viewaxis[2].as_ptr(), cx.cg.testModelEntity.axis[2].as_mut_ptr());

        // allow the position to be adjusted
        for i in 0..3 {
            cx.cg.testModelEntity.origin[i] += cx.cg.refdef.viewaxis[0][i] * cx.cv.cg_gun_x.value;
            cx.cg.testModelEntity.origin[i] += cx.cg.refdef.viewaxis[1][i] * cx.cv.cg_gun_y.value;
            cx.cg.testModelEntity.origin[i] += cx.cg.refdef.viewaxis[2][i] * cx.cv.cg_gun_z.value;
        }
    }

    trap_R_AddRefEntityToScene(&cx.cg.testModelEntity);
}

//============================================================================

/*
=================
CG_CalcVrect

Sets the coordinates of the rendered window
=================
*/
unsafe fn CG_CalcVrect(mut cx: Cx) {
    let size: c_int;

    // the intermission should allways be full screen
    if (*cx.cg.snap).ps.pm_type == PM_INTERMISSION {
        size = 100;
    } else {
        // bound normal viewsize
        if cx.cv.cg_viewsize.integer < 30 {
            trap_Cvar_Set(c"cg_viewsize", c"30");
            size = 30;
        } else if cx.cv.cg_viewsize.integer > 100 {
            trap_Cvar_Set(c"cg_viewsize", c"100");
            size = 100;
        } else {
            size = cx.cv.cg_viewsize.integer;
        }
    }
    cx.cg.refdef.width = cx.cgs.glconfig.vidWidth.wrapping_mul(size) / 100;
    cx.cg.refdef.width &= !1;

    cx.cg.refdef.height = cx.cgs.glconfig.vidHeight.wrapping_mul(size) / 100;
    cx.cg.refdef.height &= !1;

    cx.cg.refdef.x = cx.cgs.glconfig.vidWidth.wrapping_sub(cx.cg.refdef.width) / 2;
    cx.cg.refdef.y = cx.cgs.glconfig.vidHeight.wrapping_sub(cx.cg.refdef.height) / 2;
}

//==============================================================================

/*
===============
CG_OffsetThirdPersonView

===============
*/
const FOCUS_DISTANCE: c_int = 512;
unsafe fn CG_OffsetThirdPersonView(mut cx: Cx) {
    let mut forward: vec3_t = [0.0; 3];
    let mut right: vec3_t = [0.0; 3];
    let mut up: vec3_t = [0.0; 3];
    let mut view: vec3_t = [0.0; 3];
    let mut focusAngles: vec3_t = [0.0; 3];
    let mut trace: trace_t = std::mem::zeroed();
    static mins: vec3_t = [-4.0, -4.0, -4.0];
    static maxs: vec3_t = [4.0, 4.0, 4.0];
    let mut focusPoint: vec3_t = [0.0; 3];
    let mut focusDist: f32;
    let forwardScale: f32;
    let sideScale: f32;

    cx.cg.refdef.vieworg[2] += cx.cg.predictedPlayerState.viewheight as f32;

    VectorCopy(cx.cg.refdefViewAngles.as_ptr(), focusAngles.as_mut_ptr());

    // if dead, look at killer
    if cx.cg.predictedPlayerState.stats[STAT_HEALTH as usize] <= 0 {
        focusAngles[YAW] = cx.cg.predictedPlayerState.stats[STAT_DEAD_YAW as usize] as f32;
        cx.cg.refdefViewAngles[YAW] = cx.cg.predictedPlayerState.stats[STAT_DEAD_YAW as usize] as f32;
    }

    if focusAngles[PITCH] > 45.0 {
        focusAngles[PITCH] = 45.0; // don't go too far overhead
    }
    AngleVectors(focusAngles.as_ptr(), forward.as_mut_ptr(), null_mut(), null_mut());

    VectorMA(cx.cg.refdef.vieworg.as_ptr(), FOCUS_DISTANCE as f32, forward.as_ptr(), focusPoint.as_mut_ptr());

    VectorCopy(cx.cg.refdef.vieworg.as_ptr(), view.as_mut_ptr());

    view[2] += 8.0;

    cx.cg.refdefViewAngles[PITCH] = (cx.cg.refdefViewAngles[PITCH] as f64 * 0.5) as f32;

    AngleVectors(cx.cg.refdefViewAngles.as_ptr(), forward.as_mut_ptr(), right.as_mut_ptr(), up.as_mut_ptr());

    forwardScale = ((cx.cv.cg_thirdPersonAngle.value / 180.0) as f64 * M_PI).cos() as f32;
    sideScale = ((cx.cv.cg_thirdPersonAngle.value / 180.0) as f64 * M_PI).sin() as f32;
    VectorMA(view.as_ptr(), -cx.cv.cg_thirdPersonRange.value * forwardScale, forward.as_ptr(), view.as_mut_ptr());
    VectorMA(view.as_ptr(), -cx.cv.cg_thirdPersonRange.value * sideScale, right.as_ptr(), view.as_mut_ptr());

    // trace a ray from the origin to the viewpoint to make sure the view isn't
    // in a solid block.  Use an 8 by 8 block to prevent the view from near clipping anything

    if cx.cv.cg_cameraMode.integer == 0 {
        CG_Trace(
            cx,
            &mut trace,
            cx.cg.refdef.vieworg.as_ptr(),
            addr_of!(mins) as *const vec_t,
            addr_of!(maxs) as *const vec_t,
            view.as_ptr(),
            cx.cg.predictedPlayerState.clientNum,
            MASK_SOLID,
        );

        if trace.fraction != 1.0 {
            VectorCopy(trace.endpos.as_ptr(), view.as_mut_ptr());
            view[2] = (view[2] as f64 + (1.0 - trace.fraction as f64) * 32.0) as f32;
            // try another trace to this position, because a tunnel may have the ceiling
            // close enogh that this is poking out

            CG_Trace(
                cx,
                &mut trace,
                cx.cg.refdef.vieworg.as_ptr(),
                addr_of!(mins) as *const vec_t,
                addr_of!(maxs) as *const vec_t,
                view.as_ptr(),
                cx.cg.predictedPlayerState.clientNum,
                MASK_SOLID,
            );
            VectorCopy(trace.endpos.as_ptr(), view.as_mut_ptr());
        }
    }

    VectorCopy(view.as_ptr(), cx.cg.refdef.vieworg.as_mut_ptr());

    // select pitch to look at focus point from vieword
    VectorSubtract(focusPoint.as_ptr(), cx.cg.refdef.vieworg.as_ptr(), focusPoint.as_mut_ptr());
    focusDist = ((focusPoint[0] * focusPoint[0] + focusPoint[1] * focusPoint[1]) as f64).sqrt() as f32;
    if focusDist < 1.0 {
        focusDist = 1.0; // should never happen
    }
    cx.cg.refdefViewAngles[PITCH] = (-180.0 / M_PI * (focusPoint[2] as f64).atan2(focusDist as f64)) as f32;
    cx.cg.refdefViewAngles[YAW] -= cx.cv.cg_thirdPersonAngle.value;
}

// this causes a compiler bug on mac MrC compiler
unsafe fn CG_StepOffset(mut cx: Cx) {
    let timeDelta: c_int;

    // smooth out stair climbing
    timeDelta = cx.cg.time.wrapping_sub(cx.cg.stepTime);
    if timeDelta < STEP_TIME {
        cx.cg.refdef.vieworg[2] -= cx.cg.stepChange * (STEP_TIME - timeDelta) as f32 / STEP_TIME as f32;
    }
}

/*
===============
CG_OffsetFirstPersonView

===============
*/
unsafe fn CG_OffsetFirstPersonView(mut cx: Cx) {
    let origin: *mut f32;
    let angles: *mut f32;
    let mut bob: f32;
    let mut ratio: f32;
    let mut delta: f32;
    let speed: f32;
    let f: f32;
    let mut predictedVelocity: vec3_t = [0.0; 3];
    let timeDelta: c_int;

    if (*cx.cg.snap).ps.pm_type == PM_INTERMISSION {
        return;
    }

    origin = cx.cg.refdef.vieworg.as_mut_ptr();
    angles = cx.cg.refdefViewAngles.as_mut_ptr();

    // if dead, fix the angle and don't add any kick
    if (*cx.cg.snap).ps.stats[STAT_HEALTH as usize] <= 0 {
        *angles.add(ROLL) = 40.0;
        *angles.add(PITCH) = -15.0;
        *angles.add(YAW) = (*cx.cg.snap).ps.stats[STAT_DEAD_YAW as usize] as f32;
        *origin.add(2) += cx.cg.predictedPlayerState.viewheight as f32;
        return;
    }

    // add angles based on weapon kick
    VectorAdd(angles, cx.cg.kick_angles.as_ptr(), angles);

    // add angles based on damage kick
    if cx.cg.damageTime != 0.0 {
        ratio = cx.cg.time as f32 - cx.cg.damageTime;
        if ratio < DAMAGE_DEFLECT_TIME as f32 {
            ratio /= DAMAGE_DEFLECT_TIME as f32;
            *angles.add(PITCH) += ratio * cx.cg.v_dmg_pitch;
            *angles.add(ROLL) += ratio * cx.cg.v_dmg_roll;
        } else {
            ratio = (1.0 - ((ratio - DAMAGE_DEFLECT_TIME as f32) / DAMAGE_RETURN_TIME as f32) as f64) as f32;
            if ratio > 0.0 {
                *angles.add(PITCH) += ratio * cx.cg.v_dmg_pitch;
                *angles.add(ROLL) += ratio * cx.cg.v_dmg_roll;
            }
        }
    }

    // add pitch based on fall kick
    // (#if 0 in the C)

    // add angles based on velocity
    VectorCopy(cx.cg.predictedPlayerState.velocity.as_ptr(), predictedVelocity.as_mut_ptr());

    delta = DotProduct(predictedVelocity.as_ptr(), cx.cg.refdef.viewaxis[0].as_ptr());
    *angles.add(PITCH) += delta * cx.cv.cg_runpitch.value;

    delta = DotProduct(predictedVelocity.as_ptr(), cx.cg.refdef.viewaxis[1].as_ptr());
    *angles.add(ROLL) -= delta * cx.cv.cg_runroll.value;

    // add angles based on bob

    // make sure the bob is visible even at low speeds
    speed = if cx.cg.xyspeed > 200.0 { cx.cg.xyspeed } else { 200.0 };

    delta = cx.cg.bobfracsin * cx.cv.cg_bobpitch.value * speed;
    if cx.cg.predictedPlayerState.pm_flags & PMF_DUCKED != 0 {
        delta *= 3.0; // crouching
    }
    *angles.add(PITCH) += delta;
    delta = cx.cg.bobfracsin * cx.cv.cg_bobroll.value * speed;
    if cx.cg.predictedPlayerState.pm_flags & PMF_DUCKED != 0 {
        delta *= 3.0; // crouching accentuates roll
    }
    if cx.cg.bobcycle & 1 != 0 {
        delta = -delta;
    }
    *angles.add(ROLL) += delta;

    //===================================

    // add view height
    *origin.add(2) += cx.cg.predictedPlayerState.viewheight as f32;

    // smooth out duck height changes
    timeDelta = cx.cg.time.wrapping_sub(cx.cg.duckTime);
    if timeDelta < DUCK_TIME {
        cx.cg.refdef.vieworg[2] -= cx.cg.duckChange * (DUCK_TIME - timeDelta) as f32 / DUCK_TIME as f32;
    }

    // add bob height
    bob = cx.cg.bobfracsin * cx.cg.xyspeed * cx.cv.cg_bobup.value;
    if bob > 6.0 {
        bob = 6.0;
    }

    *origin.add(2) += bob;

    // add fall height
    delta = cx.cg.time.wrapping_sub(cx.cg.landTime) as f32;
    if delta < LAND_DEFLECT_TIME as f32 {
        f = delta / LAND_DEFLECT_TIME as f32;
        cx.cg.refdef.vieworg[2] += cx.cg.landChange * f;
    } else if delta < (LAND_DEFLECT_TIME + LAND_RETURN_TIME) as f32 {
        delta -= LAND_DEFLECT_TIME as f32;
        f = (1.0 - (delta / LAND_RETURN_TIME as f32) as f64) as f32;
        cx.cg.refdef.vieworg[2] += cx.cg.landChange * f;
    }

    // add step offset
    CG_StepOffset(cx);

    // add kick offset

    VectorAdd(origin, cx.cg.kick_origin.as_ptr(), origin);

    // pivot the eye based on a neck length
    // (#if 0 in the C)
}

//======================================================================

pub unsafe extern "C" fn CG_ZoomDown_f(mut cx: Cx) {
    if cx.cg.zoomed != 0 {
        return;
    }
    cx.cg.zoomed = qtrue;
    cx.cg.zoomTime = cx.cg.time;
}

pub unsafe extern "C" fn CG_ZoomUp_f(mut cx: Cx) {
    if cx.cg.zoomed == 0 {
        return;
    }
    cx.cg.zoomed = qfalse;
    cx.cg.zoomTime = cx.cg.time;
}

/*
====================
CG_CalcFov

Fixed fov at intermissions, otherwise account for fov variable and zooms.
====================
*/
const WAVE_AMPLITUDE: c_int = 1;
const WAVE_FREQUENCY: f64 = 0.4;

unsafe fn CG_CalcFov(mut cx: Cx) -> c_int {
    let x: f32;
    let phase: f32;
    let v: f32;
    let contents: c_int;
    let mut fov_x: f32;
    let mut fov_y: f32;
    let mut zoomFov: f32;
    let f: f32;
    let inwater: c_int;

    if cx.cg.predictedPlayerState.pm_type == PM_INTERMISSION {
        // if in intermission, use a fixed value
        fov_x = 90.0;
    } else {
        // user selectable
        if cx.cgs.dmflags & DF_FIXED_FOV != 0 {
            // dmflag to prevent wide fov for all clients
            fov_x = 90.0;
        } else {
            fov_x = cx.cv.cg_fov.value;
            if fov_x < 1.0 {
                fov_x = 1.0;
            } else if fov_x > 160.0 {
                fov_x = 160.0;
            }
        }

        // account for zooms
        zoomFov = cx.cv.cg_zoomFov.value;
        if zoomFov < 1.0 {
            zoomFov = 1.0;
        } else if zoomFov > 160.0 {
            zoomFov = 160.0;
        }

        if cx.cg.zoomed != 0 {
            f = cx.cg.time.wrapping_sub(cx.cg.zoomTime) as f32 / ZOOM_TIME as f32;
            if f > 1.0 {
                fov_x = zoomFov;
            } else {
                fov_x = fov_x + f * (zoomFov - fov_x);
            }
        } else {
            f = cx.cg.time.wrapping_sub(cx.cg.zoomTime) as f32 / ZOOM_TIME as f32;
            if f > 1.0 {
                // fov_x = fov_x;
            } else {
                fov_x = zoomFov + f * (fov_x - zoomFov);
            }
        }
    }

    x = (cx.cg.refdef.width as f64 / ((fov_x / 360.0) as f64 * M_PI).tan()) as f32;
    fov_y = (cx.cg.refdef.height as f64).atan2(x as f64) as f32;
    fov_y = ((fov_y * 360.0) as f64 / M_PI) as f32;

    // warp if underwater
    contents = CG_PointContents(cx, cx.cg.refdef.vieworg.as_ptr(), -1);
    if contents & (CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA) != 0 {
        phase = (cx.cg.time as f64 / 1000.0 * WAVE_FREQUENCY * M_PI * 2.0) as f32;
        v = (WAVE_AMPLITUDE as f64 * (phase as f64).sin()) as f32;
        fov_x += v;
        fov_y -= v;
        inwater = qtrue as c_int;
    } else {
        inwater = qfalse as c_int;
    }

    // set it
    cx.cg.refdef.fov_x = fov_x;
    cx.cg.refdef.fov_y = fov_y;

    if cx.cg.zoomed == 0 {
        cx.cg.zoomSensitivity = 1.0;
    } else {
        cx.cg.zoomSensitivity = (cx.cg.refdef.fov_y as f64 / 75.0) as f32;
    }

    inwater
}

/*
===============
CG_DamageBlendBlob

===============
*/
unsafe fn CG_DamageBlendBlob(cx: Cx) {
    let t: c_int;
    let maxTime: c_int;
    let mut ent: refEntity_t;

    if cx.cg.damageValue == 0.0 {
        return;
    }

    //if (cg.cameraMode) {
    //	return;
    //}

    // ragePro systems can't fade blends, so don't obscure the screen
    if cx.cgs.glconfig.hardwareType == GLHW_RAGEPRO {
        return;
    }

    maxTime = DAMAGE_TIME;
    t = c_ftoi(cx.cg.time as f32 - cx.cg.damageTime);
    if t <= 0 || t >= maxTime {
        return;
    }

    ent = std::mem::zeroed();
    ent.reType = RT_SPRITE;
    ent.renderfx = RF_FIRST_PERSON;

    VectorMA(cx.cg.refdef.vieworg.as_ptr(), 8.0, cx.cg.refdef.viewaxis[0].as_ptr(), ent.origin.as_mut_ptr());
    VectorMA(ent.origin.as_ptr(), cx.cg.damageX * -8.0, cx.cg.refdef.viewaxis[1].as_ptr(), ent.origin.as_mut_ptr());
    VectorMA(ent.origin.as_ptr(), cx.cg.damageY * 8.0, cx.cg.refdef.viewaxis[2].as_ptr(), ent.origin.as_mut_ptr());

    ent.radius = cx.cg.damageValue * 3.0;
    ent.customShader = cx.cgs.media.viewBloodShader;
    ent.shaderRGBA[0] = 255;
    ent.shaderRGBA[1] = 255;
    ent.shaderRGBA[2] = 255;
    ent.shaderRGBA[3] = c_dtoi(200.0 * (1.0 - (t as f32 / maxTime as f32) as f64)) as byte;
    trap_R_AddRefEntityToScene(&ent);
}

/*
===============
CG_CalcViewValues

Sets cg.refdef view values
===============
*/
unsafe fn CG_CalcViewValues(mut cx: Cx) -> c_int {
    let ps: *mut playerState_t;

    memset(addr_of_mut!(cx.cg.refdef) as *mut c_void, 0, size_of::<refdef_t>());

    // strings for in game rendering
    // Q_strncpyz( cg.refdef.text[0], "Park Ranger", sizeof(cg.refdef.text[0]) );
    // Q_strncpyz( cg.refdef.text[1], "19", sizeof(cg.refdef.text[1]) );

    // calculate size of 3D view
    CG_CalcVrect(cx);

    ps = addr_of_mut!(cx.cg.predictedPlayerState);
    /*
    if (cg.cameraMode) { ... }
    */
    // intermission view
    if (*ps).pm_type == PM_INTERMISSION {
        VectorCopy((*ps).origin.as_ptr(), cx.cg.refdef.vieworg.as_mut_ptr());
        VectorCopy((*ps).viewangles.as_ptr(), cx.cg.refdefViewAngles.as_mut_ptr());
        AnglesToAxis(cx.cg.refdefViewAngles.as_ptr(), cx.cg.refdef.viewaxis.as_mut_ptr());
        return CG_CalcFov(cx);
    }

    cx.cg.bobcycle = ((*ps).bobCycle & 128) >> 7;
    cx.cg.bobfracsin = (((*ps).bobCycle & 127) as f64 / 127.0 * M_PI).sin().abs() as f32;
    cx.cg.xyspeed =
        (((*ps).velocity[0] * (*ps).velocity[0] + (*ps).velocity[1] * (*ps).velocity[1]) as f64).sqrt() as f32;

    VectorCopy((*ps).origin.as_ptr(), cx.cg.refdef.vieworg.as_mut_ptr());
    VectorCopy((*ps).viewangles.as_ptr(), cx.cg.refdefViewAngles.as_mut_ptr());

    if cx.cv.cg_cameraOrbit.integer != 0 {
        if cx.cg.time > cx.cg.nextOrbitTime {
            cx.cg.nextOrbitTime = cx.cg.time.wrapping_add(cx.cv.cg_cameraOrbitDelay.integer);
            cx.cv.cg_thirdPersonAngle.value += cx.cv.cg_cameraOrbit.value;
        }
    }
    // add error decay
    if cx.cv.cg_errorDecay.value > 0.0 {
        let t: c_int;
        let f: f32;

        t = cx.cg.time.wrapping_sub(cx.cg.predictedErrorTime);
        f = (cx.cv.cg_errorDecay.value - t as f32) / cx.cv.cg_errorDecay.value;
        if f > 0.0 && f < 1.0 {
            VectorMA(
                cx.cg.refdef.vieworg.as_ptr(),
                f,
                cx.cg.predictedError.as_ptr(),
                cx.cg.refdef.vieworg.as_mut_ptr(),
            );
        } else {
            cx.cg.predictedErrorTime = 0;
        }
    }

    if cx.cg.renderingThirdPerson != 0 {
        // back away from character
        CG_OffsetThirdPersonView(cx);
    } else {
        // offset for local bobbing and kicks
        CG_OffsetFirstPersonView(cx);
    }

    // position eye reletive to origin
    AnglesToAxis(cx.cg.refdefViewAngles.as_ptr(), cx.cg.refdef.viewaxis.as_mut_ptr());

    if cx.cg.hyperspace != 0 {
        cx.cg.refdef.rdflags |= RDF_NOWORLDMODEL | RDF_HYPERSPACE;
    }

    // field of view
    CG_CalcFov(cx)
}

/*
=====================
CG_PowerupTimerSounds
=====================
*/
unsafe fn CG_PowerupTimerSounds(cx: Cx) {
    let mut t: c_int;

    // powerup timers going away
    for i in 0..MAX_POWERUPS as usize {
        t = (*cx.cg.snap).ps.powerups[i];
        if t <= cx.cg.time {
            continue;
        }
        if t.wrapping_sub(cx.cg.time) >= POWERUP_BLINKS * POWERUP_BLINK_TIME {
            continue;
        }
        if t.wrapping_sub(cx.cg.time) / POWERUP_BLINK_TIME != t.wrapping_sub(cx.cg.oldTime) / POWERUP_BLINK_TIME {
            trap_S_StartSound(None, (*cx.cg.snap).ps.clientNum, CHAN_ITEM as c_int, cx.cgs.media.wearOffSound);
        }
    }
}

/*
=====================
CG_AddBufferedSound
=====================
*/
pub unsafe extern "C" fn CG_AddBufferedSound(mut cx: Cx, sfx: sfxHandle_t) {
    if sfx == 0 {
        return;
    }
    let slot = cx.cg.soundBufferIn as usize;
    cx.cg.soundBuffer[slot] = sfx;
    cx.cg.soundBufferIn = (cx.cg.soundBufferIn + 1) % MAX_SOUNDBUFFER;
    if cx.cg.soundBufferIn == cx.cg.soundBufferOut {
        cx.cg.soundBufferOut += 1;
    }
}

/*
=====================
CG_PlayBufferedSounds
=====================
*/
unsafe fn CG_PlayBufferedSounds(mut cx: Cx) {
    if cx.cg.soundTime < cx.cg.time {
        if cx.cg.soundBufferOut != cx.cg.soundBufferIn && cx.cg.soundBuffer[cx.cg.soundBufferOut as usize] != 0 {
            trap_S_StartLocalSound(cx.cg.soundBuffer[cx.cg.soundBufferOut as usize], CHAN_ANNOUNCER as c_int);
            let slot = cx.cg.soundBufferOut as usize;
            cx.cg.soundBuffer[slot] = 0;
            cx.cg.soundBufferOut = (cx.cg.soundBufferOut + 1) % MAX_SOUNDBUFFER;
            cx.cg.soundTime = cx.cg.time.wrapping_add(750);
        }
    }
}

//=========================================================================

/*
=================
CG_DrawActiveFrame

Generates and draws a game scene and status information at the given time.
=================
*/
pub unsafe extern "C" fn CG_DrawActiveFrame(
    mut cx: Cx,
    serverTime: c_int,
    stereoView: stereoFrame_t,
    demoPlayback: qboolean,
) {
    let inwater: c_int;

    cx.cg.time = serverTime;
    cx.cg.demoPlayback = demoPlayback;

    // update cvars
    CG_UpdateCvars(cx);

    // if we are only updating the screen as a loading
    // pacifier, don't even try to read snapshots
    if cx.cg.infoScreenText[0] != 0 {
        CG_DrawInformation(cx);
        return;
    }

    // any looped sounds will be respecified as entities
    // are added to the render list
    trap_S_ClearLoopingSounds(false);

    // clear all the render lists
    trap_R_ClearScene();

    // set up cg.snap and possibly cg.nextSnap
    CG_ProcessSnapshots(cx);

    // if we haven't received any snapshots yet, all
    // we can draw is the information screen
    if cx.cg.snap.is_null() || (*cx.cg.snap).snapFlags & SNAPFLAG_NOT_ACTIVE != 0 {
        CG_DrawInformation(cx);
        return;
    }

    // let the client system know what our weapon and zoom settings are
    trap_SetUserCmdValue(cx.cg.weaponSelect, cx.cg.zoomSensitivity);

    // this counter will be bumped for every valid scene we generate
    cx.cg.clientFrame = cx.cg.clientFrame.wrapping_add(1);

    // update cg.predictedPlayerState
    CG_PredictPlayerState(cx);

    // decide on third person view
    cx.cg.renderingThirdPerson =
        (cx.cv.cg_thirdPerson.integer != 0 || (*cx.cg.snap).ps.stats[STAT_HEALTH as usize] <= 0) as qboolean;

    // build cg.refdef
    inwater = CG_CalcViewValues(cx);

    // first person blend blobs, done after AnglesToAxis
    if cx.cg.renderingThirdPerson == 0 {
        CG_DamageBlendBlob(cx);
    }

    // build the render lists
    if cx.cg.hyperspace == 0 {
        CG_AddPacketEntities(cx); // adter calcViewValues, so predicted player state is correct
        CG_AddMarks(cx);
        CG_AddParticles(cx);
        CG_AddLocalEntities(cx);
    }
    CG_AddViewWeapon(cx, addr_of_mut!(cx.cg.predictedPlayerState));

    // add buffered sounds
    CG_PlayBufferedSounds(cx);

    // play buffered voice chats
    CG_PlayBufferedVoiceChats(cx);

    // finish up the rest of the refdef
    if cx.cg.testModelEntity.hModel != 0 {
        CG_AddTestModel(cx);
    }
    cx.cg.refdef.time = cx.cg.time;
    memcpy(
        cx.cg.refdef.areamask.as_mut_ptr() as *mut c_void,
        (*cx.cg.snap).areamask.as_ptr() as *const c_void,
        size_of_val(&cx.cg.refdef.areamask),
    );

    // warning sounds when powerup is wearing off
    CG_PowerupTimerSounds(cx);

    // update audio positions
    trap_S_Respatialize((*cx.cg.snap).ps.clientNum, &cx.cg.refdef.vieworg, &cx.cg.refdef.viewaxis, inwater);

    // make sure the lagometerSample and frame timing isn't done twice when in stereo
    if stereoView != STEREO_RIGHT {
        cx.cg.frametime = cx.cg.time.wrapping_sub(cx.cg.oldTime);
        if cx.cg.frametime < 0 {
            cx.cg.frametime = 0;
        }
        cx.cg.oldTime = cx.cg.time;
        CG_AddLagometerFrameInfo(cx);
    }
    if cx.cv.cg_timescale.value != cx.cv.cg_timescaleFadeEnd.value {
        if cx.cv.cg_timescale.value < cx.cv.cg_timescaleFadeEnd.value {
            cx.cv.cg_timescale.value += cx.cv.cg_timescaleFadeSpeed.value * cx.cg.frametime as f32 / 1000.0;
            if cx.cv.cg_timescale.value > cx.cv.cg_timescaleFadeEnd.value {
                cx.cv.cg_timescale.value = cx.cv.cg_timescaleFadeEnd.value;
            }
        } else {
            cx.cv.cg_timescale.value -= cx.cv.cg_timescaleFadeSpeed.value * cx.cg.frametime as f32 / 1000.0;
            if cx.cv.cg_timescale.value < cx.cv.cg_timescaleFadeEnd.value {
                cx.cv.cg_timescale.value = cx.cv.cg_timescaleFadeEnd.value;
            }
        }
        if cx.cv.cg_timescaleFadeSpeed.value != 0.0 {
            trap_Cvar_Set(c"timescale", cstr(va!(c!("%f"), cx.cv.cg_timescale.value as f64)));
        }
    }

    // actually issue the rendering calls
    CG_DrawActive(cx, stereoView);

    if cx.cv.cg_stats.integer != 0 {
        cg_printf!(c!("cg.clientFrame:%i\n"), cx.cg.clientFrame);
    }
}
